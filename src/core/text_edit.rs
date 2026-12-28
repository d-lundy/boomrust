//! The text being typed on a picture, with a cursor, a selection and input method support.
//!
//! Positions are byte offsets. macOS counts in UTF-16, so there are conversions.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Long enough for any note on a picture, and for a snippet.
const LONGEST: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextEdit {
    text: String,
    /// Where the selection started, and where the cursor is.
    anchor: usize,
    cursor: usize,
    /// Text an input method has not finished yet.
    marked: Option<Range<usize>>,
    /// Whether the last change had no room for everything.
    was_cut: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Start,
    End,
}

impl TextEdit {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            anchor: text.len(),
            cursor: text.len(),
            marked: None,
            was_cut: false,
        }
    }

    pub fn was_cut(&self) -> bool {
        self.was_cut
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    pub fn is_reversed(&self) -> bool {
        self.cursor < self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.anchor = self.floor(range.start);
        self.cursor = self.floor(range.end);
    }

    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Replaces `range`, or the unfinished text, or the selection.
    pub fn replace(&mut self, range: Option<Range<usize>>, new: &str) {
        let range = self.target(range);
        let fitting = self.fitting(new, &range);
        self.was_cut = !new.is_empty() && fitting.len() < new.replace("\r\n", "\n").len();
        if self.was_cut && fitting.is_empty() {
            // Else what is selected would be lost for nothing.
            return;
        }
        let new = fitting;
        self.text.replace_range(range.clone(), &new);
        self.anchor = range.start + new.len();
        self.cursor = self.anchor;
        self.marked = None;
    }

    /// Like `replace`, but the new text is not finished. `selected` is inside the new text.
    pub fn replace_marked(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
    ) {
        let start = self.target(range.clone()).start;
        self.replace(range, new);
        let end = self.cursor;
        self.marked = (end > start).then_some(start..end);
        if let Some(selected) = selected {
            self.select(
                start.saturating_add(selected.start).min(end)
                    ..start.saturating_add(selected.end).min(end),
            );
        }
    }

    pub fn finish_marked(&mut self) {
        self.marked = None;
    }

    pub fn backspace(&mut self) {
        if self.selection().is_empty() {
            self.anchor = self.before(self.cursor);
        }
        self.replace(Some(self.selection()), "");
    }

    pub fn delete(&mut self) {
        if self.selection().is_empty() {
            self.anchor = self.after(self.cursor);
        }
        self.replace(Some(self.selection()), "");
    }

    pub fn go(&mut self, to: Move, extend: bool) {
        let selection = self.selection();
        let collapse = !extend && !selection.is_empty();
        self.cursor = match to {
            Move::Left if collapse => selection.start,
            Move::Right if collapse => selection.end,
            Move::Left => self.before(self.cursor),
            Move::Right => self.after(self.cursor),
            Move::WordLeft => self.word_before(self.cursor),
            Move::WordRight => self.word_after(self.cursor),
            Move::LineStart => self.line_start(self.cursor),
            Move::LineEnd => self.line_end(self.cursor),
            Move::Start => 0,
            Move::End => self.text.len(),
            Move::Up => match self.line_start(self.cursor) {
                0 => 0,
                start => self.same_column(self.line_start(start - 1)),
            },
            Move::Down => match self.line_end(self.cursor) {
                end if end == self.text.len() => end,
                end => self.same_column(end + 1),
            },
        };
        if !extend {
            self.anchor = self.cursor;
        }
        self.marked = None;
    }

    /// Selects the word here, or what is between two words.
    pub fn select_word(&mut self, at: usize) {
        let at = self.floor(at);
        let mut words = self.text.split_word_bound_indices();
        let word = words.find(|(start, word)| at < start + word.len());
        let range = word.map_or(at..at, |(start, word)| start..start + word.len());
        self.select(range);
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn to_utf16(&self, at: usize) -> usize {
        self.text[..self.floor(at)].encode_utf16().count()
    }

    pub fn from_utf16(&self, at: usize) -> usize {
        let mut units = 0;
        for (index, letter) in self.text.char_indices() {
            if units >= at {
                return index;
            }
            units += letter.len_utf16();
        }
        self.text.len()
    }

    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        let (start, end) = (self.floor(range.start), self.floor(range.end));
        start.min(end)..start.max(end)
    }

    /// Keeps the text within its longest length.
    fn fitting(&self, new: &str, replaced: &Range<usize>) -> String {
        let new = new.replace("\r\n", "\n").replace('\r', "\n");
        let room = LONGEST.saturating_sub(self.text.len() - replaced.len());
        let mut end = new.len().min(room);
        while !new.is_char_boundary(end) {
            end -= 1;
        }
        new[..end].into()
    }

    /// The nearest position at or before `at` that does not split a character.
    fn floor(&self, at: usize) -> usize {
        let mut at = at.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..]
            .graphemes(true)
            .next()
            .map_or(at, |letter| at + letter.len())
    }

    /// The start of the word before `at`, skipping spaces, as on Windows.
    fn word_before(&self, at: usize) -> usize {
        let words = self.text[..at].split_word_bound_indices();
        let mut words = words.rev().filter(|(_, word)| !word.trim().is_empty());
        words.next().map_or(0, |(index, _)| index)
    }

    /// The start of the word after the one at `at`.
    fn word_after(&self, at: usize) -> usize {
        let words = self.text[at..].split_word_bound_indices();
        let mut words = words.skip(1).filter(|(_, word)| !word.trim().is_empty());
        words
            .next()
            .map_or(self.text.len(), |(index, _)| at + index)
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |index| index + 1)
    }

    fn line_end(&self, at: usize) -> usize {
        self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |index| at + index)
    }

    /// The position in the line starting at `start` with as many letters before it.
    fn same_column(&self, start: usize) -> usize {
        let line = self.line_start(self.cursor)..self.cursor;
        let column = self.text[line].graphemes(true).count();
        self.text[start..self.line_end(start)]
            .grapheme_indices(true)
            .nth(column)
            .map_or(self.line_end(start), |(index, _)| start + index)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[derive(Clone, Debug)]
    enum Step {
        Type(String),
        Replace(usize, usize, String),
        Mark(String, usize, usize),
        Backspace,
        Delete,
        Go(Move, bool),
        Select(usize, usize),
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let text = "[a-c\né日👩‍👩‍👧é]{0,5}";
        let moves = prop::sample::select(vec![
            Move::Left,
            Move::Right,
            Move::Up,
            Move::Down,
            Move::WordLeft,
            Move::WordRight,
            Move::LineStart,
            Move::LineEnd,
            Move::Start,
            Move::End,
        ]);
        prop::collection::vec(
            prop_oneof![
                text.prop_map(Step::Type),
                (0usize..40, 0usize..40, text).prop_map(|(a, b, t)| Step::Replace(a, b, t)),
                (text, 0usize..9, 0usize..9).prop_map(|(t, a, b)| Step::Mark(t, a, b)),
                Just(Step::Backspace),
                Just(Step::Delete),
                (moves, any::<bool>()).prop_map(|(to, extend)| Step::Go(to, extend)),
                (0usize..40, 0usize..40).prop_map(|(a, b)| Step::Select(a, b)),
            ],
            0..30,
        )
    }

    proptest! {
        #[test]
        fn positions_always_stay_between_letters(steps in steps()) {
            let mut edit = TextEdit::default();
            for step in steps {
                match step {
                    Step::Type(text) => edit.replace(None, &text),
                    Step::Replace(a, b, text) => edit.replace(Some(a..b), &text),
                    Step::Mark(text, a, b) => edit.replace_marked(None, &text, Some(a..b)),
                    Step::Backspace => edit.backspace(),
                    Step::Delete => edit.delete(),
                    Step::Go(to, extend) => edit.go(to, extend),
                    Step::Select(a, b) => edit.select(a..b),
                }
                let _ = edit.selected_text();
                if let Some(marked) = edit.marked() {
                    let _ = &edit.text()[marked];
                }
                let cursor = edit.cursor();
                prop_assert_eq!(edit.from_utf16(edit.to_utf16(cursor)), cursor);
            }
        }
    }

    #[test]
    fn an_input_method_replaces_its_unfinished_text() {
        let mut edit = TextEdit::new("ab");
        edit.replace_marked(None, "に", None);
        edit.replace_marked(None, "にほ", Some(0..3));
        assert_eq!(edit.marked(), Some(2..8));
        assert_eq!(edit.selected_text(), "に");
        edit.replace(None, "日本");
        assert_eq!((edit.text(), edit.marked()), ("ab日本", None));
    }

    #[test]
    fn a_family_emoji_is_one_letter() {
        let mut edit = TextEdit::new("a👩‍👩‍👧");
        edit.backspace();
        assert_eq!(edit.text(), "a");
    }

    #[test]
    fn up_and_down_keep_the_column() {
        let mut edit = TextEdit::new("abcd\nx\nefgh");
        edit.select(3..3);
        edit.go(Move::Down, false);
        assert_eq!(edit.cursor(), 6);
        edit.go(Move::Down, false);
        assert_eq!(edit.cursor(), 8);
        edit.go(Move::Up, true);
        assert_eq!(edit.selected_text(), "\ne");
    }

    #[test]
    fn very_long_text_is_cut() {
        let mut edit = TextEdit::default();
        edit.replace(None, &"é".repeat(LONGEST));
        assert_eq!(edit.text().len(), LONGEST);
        assert!(edit.was_cut());
        edit.backspace();
        assert!(!edit.was_cut());
        // A file can have more. Then nothing is lost, and it can only get shorter.
        let mut edit = TextEdit::new(&"word ".repeat(LONGEST));
        let old = edit.text().to_owned();
        edit.select(0..4);
        edit.replace(None, "a");
        assert!(edit.was_cut() && edit.text() == old);
        edit.backspace();
        assert_eq!(edit.text(), &old[4..]);
    }
}
