//! One line to type in, also through input methods. It tells its window when the text has changed.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter,
    FocusHandle, MouseButton, Pixels, Role, SharedString, UTF16Selection, Window, canvas, div,
    prelude::*, px,
};

use super::{
    controls::{CONTROL, CORNER, Colors},
    icons,
    keys::{
        Backspace, CopyLetters, CutLetters, DeleteForward, Go, PasteLetters, SEARCH, SelectAll,
    },
};
use crate::core::text_edit::TextEdit;

pub struct Changed;

pub struct SearchField {
    pub focus: FocusHandle,
    edit: TextEdit,
    /// Also what an empty field shows.
    pub name: &'static str,
    is_search: bool,
    /// For screen readers: what Return would do now.
    pub description: SharedString,
}

impl EventEmitter<Changed> for SearchField {}

impl SearchField {
    /// `name` is also what an empty field shows.
    pub fn new(name: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = Self::resting(name, cx);
        window.focus(&this.focus, cx);
        this
    }

    /// One that waits until the user goes there.
    pub fn resting(name: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            edit: TextEdit::default(),
            name,
            is_search: true,
            description: SharedString::default(),
        }
    }

    /// The same for a name, with what it is now.
    pub fn for_name(
        name: &'static str,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            edit: TextEdit::new(&flat(text)),
            is_search: false,
            ..Self::new(name, window, cx)
        }
    }

    /// The same, but it waits until the user goes there.
    pub fn resting_name(name: &'static str, text: &str, cx: &mut Context<Self>) -> Self {
        Self {
            edit: TextEdit::new(&flat(text)),
            is_search: false,
            ..Self::resting(name, cx)
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.edit = TextEdit::default();
        cx.notify();
    }

    pub fn text(&self) -> &str {
        self.edit.text()
    }

    fn change(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut TextEdit),
    ) {
        let before = self.edit.clone();
        change(&mut self.edit);
        if self.edit == before {
            return;
        }
        if self.edit.text() == before.text() {
            window.notify_text_selection_changed(&self.focus);
        } else {
            window.notify_text_input_changed(&self.focus);
            cx.emit(Changed);
        }
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let letters = self.edit.selected_text();
        if !letters.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(letters.into()));
        }
        !letters.is_empty()
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        self.edit.from_utf16(range.start)..self.edit.from_utf16(range.end)
    }

    fn utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.edit.to_utf16(range.start)..self.edit.to_utf16(range.end)
    }
}

/// There is only one line.
fn flat(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ")
}

impl Render for SearchField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let text = self.edit.text();
        let selection = self.edit.selection();
        let marked = self.edit.marked();
        let part = |range: Range<usize>| div().flex_none().child(text[range].to_owned());
        let caret = div().flex_none().w(px(1.5)).h(px(16.0)).bg(colors.focus);
        let is_marked = marked.is_some();
        let has_focus = self.focus.is_focused(window);
        let (behind, letters) = colors.selection();
        let chosen = part(selection.clone()).bg(behind).text_color(letters);
        let line = div()
            .flex()
            .items_center()
            .overflow_hidden()
            .flex_1()
            .min_w_0()
            .child(part(0..selection.start))
            .when(selection.is_empty() && has_focus, |line| line.child(caret))
            .when(!selection.is_empty(), |line| line.child(chosen))
            .child(part(selection.end..text.len()))
            // An input method has not finished it yet.
            .when(is_marked, |line| {
                line.border_b_1().border_color(colors.quiet)
            })
            .when(text.is_empty(), |line| {
                line.child(div().text_color(colors.hint).child(self.name))
            });
        let (entity, focus) = (cx.entity(), self.focus.clone());
        let input = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let handler = ElementInputHandler::new(bounds, entity.clone());
                window.handle_input(&focus, handler, cx);
            },
        );
        div()
            .id("search")
            .debug_selector(|| "search".into())
            .role(if self.is_search {
                Role::SearchInput
            } else {
                Role::TextInput
            })
            .aria_label(self.name)
            .aria_value(text.to_owned())
            .aria_description(self.description.clone())
            .key_context(SEARCH)
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.change(window, cx, TextEdit::backspace);
            }))
            .on_action(cx.listener(|this, _: &DeleteForward, window, cx| {
                this.change(window, cx, TextEdit::delete);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
                this.change(window, cx, TextEdit::select_all);
            }))
            .on_action(cx.listener(|this, go: &Go, window, cx| {
                this.change(window, cx, |edit| edit.go(go.0, go.1));
            }))
            .on_action(cx.listener(|this, _: &CopyLetters, _, cx| {
                this.copy(cx);
            }))
            .on_action(cx.listener(|this, _: &CutLetters, window, cx| {
                if this.copy(cx) {
                    this.change(window, cx, |edit| edit.replace(None, ""));
                }
            }))
            .on_action(cx.listener(|this, _: &PasteLetters, window, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.change(window, cx, |edit| edit.replace(None, &flat(&text)));
                }
            }))
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.0))
            .h(px(CONTROL))
            .px(px(8.0))
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_1()
            .border_color(colors.edge)
            .focus(|field| field.border_color(colors.focus))
            .cursor_text()
            .when(self.is_search, |field| {
                field.child(icons::icon(icons::SEARCH, colors.quiet))
            })
            .child(line)
            .child(input.absolute().size_full())
    }
}

/// Input methods count in UTF-16.
impl EntityInputHandler for SearchField {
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
        self.change(window, cx, |edit| edit.replace(range, &flat(text)));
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
        let text = flat(text);
        // The selection is counted inside the new text.
        let new = TextEdit::new(&text);
        let selected = selected.map(|s| new.from_utf16(s.start)..new.from_utf16(s.end));
        self.change(window, cx, |edit| {
            edit.replace_marked(range, &text, selected);
        });
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        field: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The input method shows its list of words below the field.
        Some(field)
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
