//! Typing text on the picture, including through input methods.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, MouseDownEvent, Pixels, UTF16Selection,
    Window,
};

use super::{Editor, measure};
use crate::{
    core::{
        document::{Font, ItemId, Shape, turned_size},
        geometry::{Orientation, Point, point},
        settings,
        text_edit::TextEdit,
    },
    platform::text::{Caret, SystemText},
    ui::keys::{
        Backspace, CopyLetters, CutLetters, DeleteForward, Go, NewLine, PasteLetters, SelectAll,
    },
};

pub struct Typing {
    pub id: ItemId,
    pub edit: TextEdit,
}

/// Where a text is on the picture.
struct Place {
    at: Point,
    /// Before turning.
    size: (f32, f32),
    turned: Orientation,
    letters: f32,
    font: Font,
}

impl Place {
    /// From the text's own coordinates to the picture.
    fn outward(&self, inside: Point) -> Point {
        let turned = self.turned.point(inside, self.size);
        point(self.at.x + turned.x, self.at.y + turned.y)
    }

    fn inward(&self, at: Point) -> Point {
        let turned = point(at.x - self.at.x, at.y - self.at.y);
        self.turned.point_before(turned, self.size)
    }

    fn contains(&self, at: Point, slack: f32) -> bool {
        let (width, height) = turned_size(self.size, self.turned);
        let (x, y) = (at.x - self.at.x, at.y - self.at.y);
        x >= -slack && y >= -slack && x <= width + slack && y <= height + slack
    }
}

impl Editor {
    fn place_of(&self, id: ItemId) -> Option<Place> {
        let item = self.document.item(id)?;
        match &item.shape {
            Shape::Text {
                at,
                size,
                turned,
                font,
                ..
            } => Some(Place {
                at: *at,
                size: *size,
                turned: *turned,
                font: font.clone(),
                letters: item.size,
            }),
            _ => None,
        }
    }

    /// Starts a new text with its first line in the middle of `at`.
    pub(super) fn start_typing(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        let half = self.settings.tool(settings::Tool::Text).size * 0.6;
        self.document.begin();
        let at = point(at.x, at.y - half);
        let (id, _) = self.add(settings::Tool::Text, at, at);
        self.document.update(id, measure);
        self.type_in(id, "", window, cx);
    }

    pub(super) fn edit_text(
        &mut self,
        id: ItemId,
        at: Option<Point>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settle(cx);
        let Some(item) = self.document.item(id) else {
            return;
        };
        let Shape::Text { text, .. } = &item.shape else {
            return;
        };
        let text = text.clone();
        self.document.begin();
        self.type_in(id, &text, window, cx);
        if let Some(at) = at {
            self.put_cursor(at, false);
        }
    }

    fn type_in(&mut self, id: ItemId, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = None;
        self.typing = Some(Typing {
            id,
            edit: TextEdit::new(text),
        });
        window.focus(&self.focus, cx);
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    /// Everything typed since the start becomes one undo step. Empty text leaves nothing.
    pub(super) fn finish_typing(&mut self, cx: &mut Context<Self>) {
        let Some(Typing { id, edit }) = self.typing.take() else {
            return;
        };
        self.drag = None;
        if edit.text().trim().is_empty() {
            self.document.delete(id);
        }
        self.document.commit();
        cx.notify();
    }

    /// Changes the text being typed and shows it.
    fn edit(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut TextEdit),
    ) {
        let Some(typing) = &mut self.typing else {
            return;
        };
        let before = typing.edit.clone();
        change(&mut typing.edit);
        if typing.edit == before {
            return;
        }
        if typing.edit.text() == before.text() {
            window.notify_text_selection_changed(&self.focus);
        } else {
            let new = typing.edit.text().into();
            self.document.update(typing.id, |item| {
                if let Shape::Text { text, .. } = &mut item.shape {
                    *text = new;
                }
                measure(item);
            });
            window.notify_text_input_changed(&self.focus);
        }
        self.changed(cx);
    }

    /// Returns true if the click was on the text being typed.
    pub(super) fn click_in_typing(
        &mut self,
        at: Point,
        event: &MouseDownEvent,
        window: &Window,
    ) -> bool {
        let Some(place) = self.typing.as_ref().and_then(|t| self.place_of(t.id)) else {
            return false;
        };
        if !place.contains(at, self.slack(6.0)) {
            return false;
        }
        self.put_cursor(at, event.modifiers.shift);
        if event.click_count == 3
            && let Some(typing) = &mut self.typing
        {
            typing.edit.select_all();
        }
        window.notify_text_selection_changed(&self.focus);
        true
    }

    pub(super) fn drag_in_typing(&mut self, at: Point) {
        self.put_cursor(at, true);
    }

    fn put_cursor(&mut self, at: Point, extend: bool) {
        let Some(place) = self.typing.as_ref().and_then(|t| self.place_of(t.id)) else {
            return;
        };
        let inside = place.inward(at);
        if let Some(Typing { edit, .. }) = &mut self.typing {
            let to =
                SystemText.position_at(edit.text(), place.letters, &place.font, inside.x, inside.y);
            let selection = edit.selection();
            let anchor = match (extend, edit.is_reversed()) {
                (false, _) => to,
                (true, false) => selection.start,
                (true, true) => selection.end,
            };
            edit.finish_marked();
            edit.select(anchor..to);
        }
    }

    /// The cursor, as two points on the picture.
    pub(super) fn caret(&self) -> Option<(Point, Point)> {
        let Typing { id, edit } = self.typing.as_ref()?;
        let place = self.place_of(*id)?;
        let Caret { x, y, height } =
            SystemText.caret(edit.text(), place.letters, &place.font, edit.cursor());
        Some((
            place.outward(point(x, y)),
            place.outward(point(x, y + height)),
        ))
    }

    /// Boxes behind a range of letters, one for each line, as opposite corners.
    fn boxes(&self, range: Range<usize>) -> Vec<(Point, Point)> {
        let Some(Typing { id, edit }) = &self.typing else {
            return Vec::new();
        };
        let Some(place) = self.place_of(*id) else {
            return Vec::new();
        };
        let mut boxes = Vec::new();
        let mut start = 0;
        for line in edit.text().split('\n') {
            let end = start + line.len();
            let (from, to) = (range.start.max(start), range.end.min(end));
            if from < to {
                let left = SystemText.caret(edit.text(), place.letters, &place.font, from);
                let right = SystemText.caret(edit.text(), place.letters, &place.font, to);
                boxes.push((
                    place.outward(point(left.x, left.y)),
                    place.outward(point(right.x, right.y + right.height)),
                ));
            }
            start = end + 1;
        }
        boxes
    }

    pub(super) fn selected_letters(&self) -> Vec<(Point, Point)> {
        let range = self.typing.as_ref().map(|typing| typing.edit.selection());
        range.map(|range| self.boxes(range)).unwrap_or_default()
    }

    /// Lines under text that an input method has not finished.
    pub(super) fn unfinished_letters(&self) -> Vec<(Point, Point)> {
        let range = self.typing.as_ref().and_then(|typing| typing.edit.marked());
        range.map(|range| self.boxes(range)).unwrap_or_default()
    }

    /// Connects the keys that work while typing.
    pub(super) fn with_typing(element: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use gpui::InteractiveElement;
        element
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.edit(window, cx, TextEdit::backspace);
            }))
            .on_action(cx.listener(|this, _: &DeleteForward, window, cx| {
                this.edit(window, cx, TextEdit::delete);
            }))
            .on_action(cx.listener(|this, _: &NewLine, window, cx| {
                this.edit(window, cx, |edit| edit.replace(None, "\n"));
            }))
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
                this.edit(window, cx, TextEdit::select_all);
            }))
            .on_action(cx.listener(|this, go: &Go, window, cx| {
                this.edit(window, cx, |edit| edit.go(go.0, go.1));
            }))
            .on_action(cx.listener(|this, _: &CopyLetters, _, cx| {
                this.copy_letters(cx);
            }))
            .on_action(cx.listener(|this, _: &CutLetters, window, cx| {
                if this.copy_letters(cx) {
                    this.edit(window, cx, |edit| edit.replace(None, ""));
                }
            }))
            .on_action(cx.listener(|this, _: &PasteLetters, window, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.edit(window, cx, |edit| edit.replace(None, &text));
                }
            }))
    }

    fn copy_letters(&mut self, cx: &mut Context<Self>) -> bool {
        let letters = self
            .typing
            .as_ref()
            .map(|typing| typing.edit.selected_text())
            .filter(|letters| !letters.is_empty());
        if let Some(letters) = letters {
            cx.write_to_clipboard(ClipboardItem::new_string(letters.into()));
            return true;
        }
        false
    }

    fn byte_range(&self, range: &Range<usize>) -> Range<usize> {
        match &self.typing {
            Some(typing) => typing.edit.from_utf16(range.start)..typing.edit.from_utf16(range.end),
            None => 0..0,
        }
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        match &self.typing {
            Some(typing) => typing.edit.to_utf16(range.start)..typing.edit.to_utf16(range.end),
            None => 0..0,
        }
    }
}

/// Input methods count in UTF-16.
impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.byte_range(&range);
        let text = self.typing.as_ref()?.edit.text().get(range.clone())?;
        let text = text.to_string();
        *adjusted = Some(self.to_utf16(&range));
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let edit = &self.typing.as_ref()?.edit;
        Some(UTF16Selection {
            range: self.to_utf16(&edit.selection()),
            reversed: edit.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.byte_range(&range);
        self.edit(window, cx, |edit| edit.select(range));
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let edit = &self.typing.as_ref()?.edit;
        Some(edit.to_utf16(edit.text().len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let range = self.typing.as_ref()?.edit.marked()?;
        Some(self.to_utf16(&range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, TextEdit::finish_marked);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.byte_range(&range));
        self.edit(window, cx, |edit| edit.replace(range, text));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.byte_range(&range));
        // The selection is counted inside the new text.
        let new = TextEdit::new(text);
        let selected = selected.map(|s| new.from_utf16(s.start)..new.from_utf16(s.end));
        self.edit(window, cx, |edit| {
            edit.replace_marked(range, text, selected)
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The input method shows its list of words here.
        let Typing { id, edit } = self.typing.as_ref()?;
        let place = self.place_of(*id)?;
        let start = edit.from_utf16(range.start);
        let Caret { x, y, height } =
            SystemText.caret(edit.text(), place.letters, &place.font, start);
        Some(Bounds::from_corners(
            self.to_window(place.outward(point(x, y))),
            self.to_window(place.outward(point(x + 1.0, y + height))),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let Typing { id, edit } = self.typing.as_ref()?;
        let place = self.place_of(*id)?;
        let inside = place.inward(self.to_picture(at));
        let index =
            SystemText.position_at(edit.text(), place.letters, &place.font, inside.x, inside.y);
        Some(edit.to_utf16(index))
    }
}
