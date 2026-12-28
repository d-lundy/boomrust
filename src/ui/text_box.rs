//! A field for a text with several lines, also through input methods. Long lines are broken where the field ends.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    HighlightStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Role, ScrollHandle,
    SharedString, StyledText, TextLayout, UTF16Selection, Window, canvas, div, fill, point,
    prelude::*, px, size,
};

use super::{
    controls::{CORNER, Colors},
    keys::{
        Backspace, CopyLetters, CutLetters, DeleteForward, Go, NewLine, PasteLetters, Redo,
        SelectAll, TEXT_BOX, Undo,
    },
};
use crate::core::text_edit::{Move, TextEdit};

const MOST_STEPS: usize = 200;

pub struct TextBox {
    pub focus: FocusHandle,
    edit: TextEdit,
    name: &'static str,
    /// What an empty field shows.
    hint: SharedString,
    /// How it was before each change, and what was undone.
    before: Vec<TextEdit>,
    undone: Vec<TextEdit>,
    /// Letters that follow each other are undone together.
    is_typing: bool,
    /// Where each letter is. `None` until it was drawn once.
    layout: Option<TextLayout>,
    scroll: ScrollHandle,
    /// The cursor has moved, and has to be in sight.
    follows: bool,
}

impl TextBox {
    pub fn new(name: &'static str, hint: &'static str, text: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            edit: TextEdit::new(text),
            name,
            hint: hint.into(),
            before: Vec::new(),
            undone: Vec::new(),
            is_typing: false,
            layout: None,
            scroll: ScrollHandle::new(),
            follows: true,
        }
    }

    pub fn text(&self) -> &str {
        self.edit.text()
    }

    /// Whether the last change had no room for everything.
    pub fn was_cut(&self) -> bool {
        self.edit.was_cut()
    }

    fn change(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut TextEdit),
    ) {
        let old = self.edit.clone();
        change(&mut self.edit);
        if self.edit == old {
            return;
        }
        self.follows = true;
        if self.edit.text() == old.text() {
            self.is_typing = false;
            window.notify_text_selection_changed(&self.focus);
        } else {
            let new = &self.edit;
            let is_letter = new.text().len() > old.text().len()
                && new.text()[..new.cursor()]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric);
            if !(self.is_typing && is_letter) {
                self.before.push(old);
                if self.before.len() > MOST_STEPS {
                    self.before.remove(0);
                }
            }
            self.is_typing = is_letter;
            self.undone.clear();
            window.notify_text_input_changed(&self.focus);
        }
        cx.notify();
    }

    fn step(&mut self, back: bool, window: &Window, cx: &mut Context<Self>) {
        let (from, to) = if back {
            (&mut self.before, &mut self.undone)
        } else {
            (&mut self.undone, &mut self.before)
        };
        let Some(mut edit) = from.pop() else {
            return;
        };
        edit.finish_marked();
        to.push(std::mem::replace(&mut self.edit, edit));
        self.is_typing = false;
        self.follows = true;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn paste(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            // Not one with what was typed before.
            self.is_typing = false;
            self.change(window, cx, |edit| edit.replace(None, &text));
            self.is_typing = false;
        }
    }

    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let letters = self.edit.selected_text();
        if !letters.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(letters.into()));
        }
        !letters.is_empty()
    }

    /// The letter at a place in the window.
    fn at(&self, place: Point<Pixels>) -> Option<usize> {
        // The hint is not the text.
        let layout = self.layout.as_ref().filter(|_| !self.text().is_empty())?;
        Some(
            layout
                .index_for_position(place)
                .unwrap_or_else(|nearest| nearest),
        )
    }

    fn go(&mut self, go: Go, window: &Window, cx: &mut Context<Self>) {
        let Go(to, extend) = go;
        // A broken line is several ones for the eye.
        let there = match to {
            Move::Up => self.line_away(-1.0),
            Move::Down => self.line_away(1.0),
            _ => None,
        };
        self.change(window, cx, |edit| match there {
            Some(at) if extend => edit.select(edit.anchor()..at),
            Some(at) => edit.select(at..at),
            None => edit.go(to, extend),
        });
    }

    fn line_away(&self, by: f32) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        let place = layout.position_for_index(self.edit.cursor())?;
        let line = layout.line_height();
        let there = point(place.x, place.y + line * (by + 0.5));
        let bounds = layout.bounds();
        if there.y < bounds.top() {
            Some(0)
        } else if there.y > bounds.bottom() {
            Some(self.text().len())
        } else {
            self.at(there)
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(at) = self.at(event.position) else {
            return;
        };
        let extend = event.modifiers.shift;
        self.change(window, cx, |edit| match event.click_count {
            1 if extend => edit.select(edit.anchor()..at),
            1 => edit.select(at..at),
            2 => edit.select_word(at),
            _ => {
                edit.select(at..at);
                edit.go(Move::LineStart, false);
                edit.go(Move::LineEnd, true);
            }
        });
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button == Some(MouseButton::Left)
            && self.focus.is_focused(window)
            && let Some(at) = self.at(event.position)
        {
            self.change(window, cx, |edit| edit.select(edit.anchor()..at));
        }
    }

    fn caret(&self) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let place = layout.position_for_index(self.edit.cursor())?;
        Some(Bounds::new(place, size(px(1.5), layout.line_height())))
    }

    /// Scrolls until the cursor is in sight. It counts from the next picture on.
    fn follow(&mut self, caret: Bounds<Pixels>, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.follows) {
            return;
        }
        let seen = self.scroll.bounds();
        let mut offset = self.scroll.offset();
        let space = px(8.0);
        if caret.top() < seen.top() + space {
            offset.y += seen.top() + space - caret.top();
        } else if caret.bottom() > seen.bottom() - space {
            offset.y -= caret.bottom() + space - seen.bottom();
        } else {
            return;
        }
        offset.y = offset.y.min(px(0.0));
        self.scroll.set_offset(offset);
        // Right now the window is being drawn, and would not hear it.
        let this = cx.entity();
        cx.defer(move |cx| this.update(cx, |_, cx| cx.notify()));
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        self.edit.from_utf16(range.start)..self.edit.from_utf16(range.end)
    }

    fn utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.edit.to_utf16(range.start)..self.edit.to_utf16(range.end)
    }
}

impl Render for TextBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let text = self.edit.text().to_owned();
        let is_empty = text.is_empty();
        let shown = if is_empty {
            StyledText::new(self.hint.clone())
        } else {
            let (behind, letters) = colors.selection();
            let chosen = HighlightStyle {
                background_color: Some(behind),
                color: Some(letters),
                ..HighlightStyle::default()
            };
            // An input method has not finished it yet.
            let unfinished = HighlightStyle {
                underline: Some(gpui::UnderlineStyle {
                    thickness: px(1.0),
                    ..gpui::UnderlineStyle::default()
                }),
                ..HighlightStyle::default()
            };
            let selection = self.edit.selection();
            let part = match self.edit.marked() {
                Some(marked) => Some((marked, unfinished)),
                None => (!selection.is_empty()).then_some((selection, chosen)),
            };
            StyledText::new(text).with_highlights(part)
        };
        self.layout = Some(shown.layout().clone());
        let (entity, focus) = (cx.entity(), self.focus.clone());
        let has_caret = self.edit.selection().is_empty() || self.edit.marked().is_some();
        let input = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let handler = ElementInputHandler::new(bounds, entity.clone());
                window.handle_input(&focus, handler, cx);
                let Some(caret) = entity.read(cx).caret() else {
                    return;
                };
                if has_caret && focus.is_focused(window) {
                    window.paint_quad(fill(caret, colors.focus));
                }
                entity.update(cx, |this, cx| this.follow(caret, cx));
            },
        );
        div()
            .id("text-box")
            .debug_selector(|| "text-box".into())
            .role(Role::MultilineTextInput)
            .aria_label(self.name)
            .aria_value(self.edit.text().to_owned())
            .key_context(TEXT_BOX)
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.change(window, cx, TextEdit::backspace);
            }))
            .on_action(cx.listener(|this, _: &DeleteForward, window, cx| {
                this.change(window, cx, TextEdit::delete);
            }))
            .on_action(cx.listener(|this, _: &NewLine, window, cx| {
                this.change(window, cx, |edit| edit.replace(None, "\n"));
            }))
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
                this.change(window, cx, TextEdit::select_all);
            }))
            .on_action(cx.listener(|this, go: &Go, window, cx| this.go(*go, window, cx)))
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &Redo, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &CopyLetters, _, cx| {
                this.copy(cx);
            }))
            .on_action(cx.listener(|this, _: &CutLetters, window, cx| {
                if this.copy(cx) {
                    this.change(window, cx, |edit| edit.replace(None, ""));
                }
            }))
            .on_action(cx.listener(|this, _: &PasteLetters, window, cx| this.paste(window, cx)))
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .size_full()
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_1()
            .border_color(colors.edge)
            .focus(|field| field.border_color(colors.focus))
            .cursor_text()
            .child(
                div()
                    .relative()
                    .min_h_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .when(is_empty, |text| text.text_color(colors.hint))
                    .child(shown)
                    .child(input.absolute().size_full()),
            )
    }
}

/// Input methods count in UTF-16.
impl EntityInputHandler for TextBox {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.bytes(&range);
        let text = self.edit.text().get(range.clone())?.to_owned();
        *adjusted = Some(self.utf16(&range));
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16(&self.edit.selection()),
            reversed: self.edit.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.bytes(&range);
        self.change(window, cx, |edit| edit.select(range));
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.edit.to_utf16(self.edit.text().len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        Some(self.utf16(&self.edit.marked()?))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, TextEdit::finish_marked);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.bytes(&range));
        self.change(window, cx, |edit| edit.replace(range, text));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.bytes(&range));
        // The selection is counted inside the new text.
        let new = TextEdit::new(text);
        let selected = selected.map(|s| new.from_utf16(s.start)..new.from_utf16(s.end));
        self.change(window, cx, |edit| {
            edit.replace_marked(range, text, selected);
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        field: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The input method shows its list of words below that.
        let at = self.bytes(&range).start;
        let layout = self.layout.as_ref();
        let place = layout.and_then(|layout| layout.position_for_index(at));
        Some(match (place, self.caret()) {
            (Some(place), Some(caret)) => Bounds::new(place, caret.size),
            _ => field,
        })
    }

    fn character_index_for_point(
        &mut self,
        place: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.edit.to_utf16(self.at(place)?))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::ui::{keys::bind, stand_in::keys};

    fn open<'a>(
        cx: &'a mut TestAppContext,
        text: &str,
    ) -> (Entity<TextBox>, &'a mut VisualTestContext) {
        cx.update(bind);
        let text = text.to_owned();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let view = TextBox::new("Text", "Type here", &text, cx);
            window.focus(&view.focus, cx);
            view
        });
        cx.simulate_resize(size(px(200.0), px(120.0)));
        cx.run_until_parked();
        (view, cx)
    }

    fn text(view: &Entity<TextBox>, cx: &mut VisualTestContext) -> String {
        view.update(cx, |view, _| view.text().to_owned())
    }

    fn cursor(view: &Entity<TextBox>, cx: &mut VisualTestContext) -> usize {
        view.update(cx, |view, _| view.edit.cursor())
    }

    #[gpui::test]
    fn several_lines_are_typed(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "");
        assert!(view.update(cx, |view, _| view.caret()).is_some());
        cx.simulate_input("one");
        keys(cx, "enter");
        cx.simulate_input("two");
        assert_eq!(text(&view, cx), "one\ntwo");
        keys(cx, "up");
        assert_eq!(cursor(&view, cx), 3);
        keys(cx, "up");
        assert_eq!(cursor(&view, cx), 0);
        keys(cx, "shift-down backspace");
        assert_eq!(text(&view, cx), "two");
        keys(cx, "cmd-z cmd-z cmd-z");
        assert_eq!(text(&view, cx), "one");
        keys(cx, "cmd-shift-z cmd-shift-z cmd-shift-z cmd-shift-z");
        assert_eq!(text(&view, cx), "two");
    }

    #[gpui::test]
    fn a_broken_line_is_several_ones(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, &"word ".repeat(40));
        keys(cx, "cmd-up");
        assert_eq!(cursor(&view, cx), 0);
        keys(cx, "down");
        let second = cursor(&view, cx);
        assert!((5..100).contains(&second), "{second}");
        // The cursor stays in sight at both ends.
        for (key, is_down) in [("cmd-down", true), ("cmd-up", false)] {
            keys(cx, key);
            cx.run_until_parked();
            view.update(cx, |view, _| {
                assert_eq!(view.scroll.offset().y < px(-2.0), is_down);
                let (caret, seen) = (view.caret().unwrap(), view.scroll.bounds());
                assert!(caret.top() >= seen.top() && caret.bottom() <= seen.bottom());
            });
        }
    }

    #[gpui::test]
    fn the_mouse_selects(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "one two\nthree");
        let place = |cx: &mut VisualTestContext, at| {
            view.update(cx, |view, _| {
                let layout = view.layout.as_ref().unwrap();
                layout.position_for_index(at).unwrap() + point(px(1.0), px(4.0))
            })
        };
        let selected = |cx: &mut VisualTestContext| {
            view.update(cx, |view, _| view.edit.selected_text().to_owned())
        };
        let (from, to) = (place(cx, 4), place(cx, 10));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        assert_eq!(selected(cx), "two\nth");
        cx.simulate_click(from, Modifiers::default());
        assert_eq!(selected(cx), "");
        cx.simulate_click(to, Modifiers::shift());
        assert_eq!(selected(cx), "two\nth");
        for (count, right) in [(2, "two"), (3, "one two")] {
            cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: Modifiers::default(),
                click_count: count,
                first_mouse: false,
            });
            assert_eq!(selected(cx), right);
        }
        // Below the text is its end.
        cx.simulate_click(point(px(100.0), px(110.0)), Modifiers::default());
        assert_eq!(cursor(&view, cx), 13);
    }

    #[gpui::test]
    fn an_input_method_can_write_here(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "a\n");
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.replace_and_mark_text_in_range(None, "に", None, window, cx);
                assert_eq!(view.marked_text_range(window, cx), Some(2..3));
                view.replace_text_in_range(None, "日本", window, cx);
                assert_eq!(view.marked_text_range(window, cx), None);
                assert_eq!(view.text_length_utf16(window, cx), Some(4));
            });
        });
        assert_eq!(text(&view, cx), "a\n日本");
    }
}
