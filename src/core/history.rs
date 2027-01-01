//! What was copied before: the list, its limits, and how it goes from one process to another.
//!
//! Texts are in memory, and in one encrypted file if the user wants to keep them. Of a picture, there is only a description here. The picture itself is in an
//! encrypted file, see `vault`.

use std::{
    io::{self, Read, Write},
    sync::Arc,
};

/// All texts together, with what belongs to them.
pub const MOST_MEMORY: usize = 2 * 1024 * 1024;
/// A longer text is not kept, so that it does not push out all others.
pub const LONGEST_TEXT: usize = 1024 * 1024;
/// A text whose formatting is longer is kept without it.
pub const LONGEST_LOOK: usize = 128 * 1024;
/// A larger file is not kept.
pub const LARGEST_PICTURE: u64 = 50 * 1024 * 1024;
/// What an entry needs apart from its text.
const EACH: usize = 128;
const MOST_ENTRIES: u32 = 10_000;
const DAY: u64 = 24 * 60 * 60;

/// How a text looks, for programs that can show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    Html(Arc<[u8]>),
    Rtf(Arc<[u8]>),
}

impl Look {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Html(bytes) | Self::Rtf(bytes) => bytes,
        }
    }
}

/// A picture in the vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub width: u32,
    pub height: u32,
    /// What it and its preview need on the disk.
    pub size: u64,
    /// The same for the same picture. A new version of boomrust may count differently, and then keeps it
    /// twice.
    pub mark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text(Arc<str>, Option<Look>),
    Picture(Kept),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Also the name of the picture's file.
    pub id: u64,
    /// When it was copied last, in seconds since 1970.
    pub time: u64,
    pub is_pinned: bool,
    pub content: Content,
}

impl Entry {
    fn memory(&self) -> usize {
        match &self.content {
            Content::Text(text, look) => {
                EACH + text.len() + look.as_ref().map_or(0, |look| look.bytes().len())
            }
            Content::Picture(_) => EACH,
        }
    }

    fn disk(&self) -> u64 {
        match &self.content {
            Content::Text(..) => 0,
            Content::Picture(kept) => kept.size,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub entries: usize,
    pub days: u32,
    /// For all pictures together, in bytes.
    pub disk: u64,
}

/// Which list a window shows. Both use the same kind of files, in folders of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// What was copied.
    Copied,
    /// The last captures.
    Recent,
}

impl Source {
    pub const ALL: [Self; 2] = [Self::Copied, Self::Recent];

    /// The kind of its window.
    pub fn window(self) -> &'static str {
        match self {
            Self::Copied => "history",
            Self::Recent => "recent",
        }
    }

    /// The kind of an editor for one of its pictures.
    pub fn editor(self) -> &'static str {
        match self {
            Self::Copied => "edit-history",
            Self::Recent => "edit-recent",
        }
    }

    pub fn of_window(kind: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.window() == kind)
    }

    pub fn of_editor(kind: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.editor() == kind)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Copied => "Clipboard History",
            Self::Recent => "Recent Captures",
        }
    }

    /// The title of a message when something went wrong.
    pub fn trouble(self) -> &'static str {
        match self {
            Self::Copied => "The clipboard history can't run",
            Self::Recent => "Recent captures can't be kept",
        }
    }
}

/// Numbers of pictures that nobody needs any more.
pub type Gone = Vec<u64>;

/// The newest entry is the first.
#[derive(Debug)]
pub struct History {
    entries: Vec<Entry>,
    limits: Limits,
    last_id: u64,
}

impl History {
    /// `last_id` is the last one of a history before this one.
    pub fn new(limits: Limits, last_id: u64) -> Self {
        Self {
            entries: Vec::new(),
            limits,
            last_id,
        }
    }

    /// Goes on with saved entries.
    pub fn restore(limits: Limits, last_id: u64, entries: Vec<Entry>) -> Self {
        let last_id = entries.iter().map(|entry| entry.id).fold(last_id, u64::max);
        Self {
            entries,
            limits,
            last_id,
        }
    }

    pub fn last_id(&self) -> u64 {
        self.last_id
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The number for a picture that is about to be saved.
    pub fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    pub fn set_limits(&mut self, limits: Limits, now: u64) -> Gone {
        self.limits = limits;
        self.tidy(now)
    }

    pub fn add_text(&mut self, text: &str, look: Option<Look>, now: u64) -> Gone {
        if text.trim().is_empty() || text.len() > LONGEST_TEXT {
            return Vec::new();
        }
        let look = look.filter(|look| (1..=LONGEST_LOOK).contains(&look.bytes().len()));
        let is_it =
            |entry: &Entry| matches!(&entry.content, Content::Text(old, _) if **old == *text);
        let mut entry = match self.entries.iter().position(is_it) {
            Some(at) => self.entries.remove(at),
            None => Entry {
                id: self.next_id(),
                time: now,
                is_pinned: false,
                content: Content::Text(text.into(), None),
            },
        };
        entry.time = now;
        // Copied from the history without its look, it still has one here.
        if let Content::Text(_, old) = &mut entry.content
            && look.is_some()
        {
            *old = look;
        }
        self.entries.insert(0, entry);
        self.tidy(now)
    }

    /// `id` is from `next_id`. If the same picture is here already, the new file is the one to delete.
    pub fn add_picture(&mut self, id: u64, kept: Kept, now: u64) -> Gone {
        let is_it = |entry: &Entry| match &entry.content {
            Content::Picture(old) => {
                (old.mark, old.width, old.height) == (kept.mark, kept.width, kept.height)
            }
            Content::Text(..) => false,
        };
        let mut gone = Vec::new();
        let entry = match self.entries.iter().position(is_it) {
            Some(at) => {
                gone.push(id);
                let mut entry = self.entries.remove(at);
                entry.time = now;
                entry
            }
            None => Entry {
                id,
                time: now,
                is_pinned: false,
                content: Content::Picture(kept),
            },
        };
        self.entries.insert(0, entry);
        gone.extend(self.tidy(now));
        gone
    }

    /// Pinned entries are never thrown away, so they may use only half of the room. `false` if there is
    /// not enough.
    pub fn pin(&mut self, id: u64, on: bool) -> bool {
        let Some(at) = self.entries.iter().position(|entry| entry.id == id) else {
            return true;
        };
        if on {
            let pinned = self.entries.iter().filter(|entry| entry.is_pinned);
            let with = pinned.chain([&self.entries[at]]);
            let (count, memory, disk) = with.fold((0, 0, 0), |(count, memory, disk), entry| {
                (count + 1, memory + entry.memory(), disk + entry.disk())
            });
            if count > self.limits.entries / 2
                || memory > MOST_MEMORY / 2
                || disk > self.limits.disk / 2
            {
                return false;
            }
        }
        self.entries[at].is_pinned = on;
        true
    }

    pub fn remove(&mut self, id: u64) -> Gone {
        self.keep(|entry| entry.id != id)
    }

    /// Everything that is not pinned.
    pub fn clear(&mut self) -> Gone {
        self.keep(|entry| entry.is_pinned)
    }

    /// When the next entry is too old, so that nobody has to look before that.
    pub fn next_end(&self) -> Option<u64> {
        let times = self.entries.iter().filter(|entry| !entry.is_pinned);
        let oldest = times.map(|entry| entry.time).min()?;
        Some(oldest + u64::from(self.limits.days) * DAY)
    }

    /// Throws away what is too old or too much, the oldest first.
    pub fn tidy(&mut self, now: u64) -> Gone {
        let oldest = now.saturating_sub(u64::from(self.limits.days) * DAY);
        let limits = self.limits;
        let pinned = self.entries.iter().filter(|entry| entry.is_pinned);
        let (mut count, mut memory, mut disk) = pinned.fold((0, 0, 0), |sum, entry| {
            (sum.0 + 1, sum.1 + entry.memory(), sum.2 + entry.disk())
        });
        let (pinned_memory, pinned_disk) = (memory, disk);
        let (mut has_room, mut has_disk) = (true, true);
        self.keep(|entry| {
            if entry.is_pinned {
                return true;
            }
            if entry.time <= oldest && limits.days > 0 {
                return false;
            }
            // What has no room even alone must not take all the others with it.
            if pinned_memory + entry.memory() > MOST_MEMORY
                || entry.disk() > 0 && pinned_disk + entry.disk() > limits.disk
            {
                return false;
            }
            has_room &= count < limits.entries && memory + entry.memory() <= MOST_MEMORY;
            // Pictures must not push out texts.
            let is_picture = entry.disk() > 0;
            has_disk &= !is_picture || disk + entry.disk() <= limits.disk;
            if !has_room || is_picture && !has_disk {
                return false;
            }
            count += 1;
            memory += entry.memory();
            disk += entry.disk();
            true
        })
    }

    fn keep(&mut self, mut is_kept: impl FnMut(&Entry) -> bool) -> Gone {
        let mut gone = Vec::new();
        self.entries.retain(|entry| {
            let is_kept = is_kept(entry);
            if !is_kept && matches!(entry.content, Content::Picture(_)) {
                gone.push(entry.id);
            }
            is_kept
        });
        // A long list should not keep its memory for ever.
        self.entries.shrink_to(self.entries.len() + 16);
        gone
    }
}

/// Hands the list to a window.
pub fn write(to: &mut impl Write, entries: &[Entry]) -> io::Result<()> {
    let length = |bytes: &[u8]| (bytes.len() as u32).to_le_bytes();
    to.write_all(&(entries.len() as u32).to_le_bytes())?;
    for entry in entries {
        to.write_all(&entry.id.to_le_bytes())?;
        to.write_all(&entry.time.to_le_bytes())?;
        to.write_all(&[u8::from(entry.is_pinned)])?;
        match &entry.content {
            Content::Text(text, look) => {
                let (kind, look) = match look {
                    None => (0, [].as_slice()),
                    Some(Look::Html(bytes)) => (1, &**bytes),
                    Some(Look::Rtf(bytes)) => (2, &**bytes),
                };
                to.write_all(&[kind])?;
                to.write_all(&length(text.as_bytes()))?;
                to.write_all(text.as_bytes())?;
                to.write_all(&length(look))?;
                to.write_all(look)?;
            }
            Content::Picture(kept) => {
                to.write_all(&[3])?;
                to.write_all(&kept.width.to_le_bytes())?;
                to.write_all(&kept.height.to_le_bytes())?;
                to.write_all(&kept.size.to_le_bytes())?;
                to.write_all(&kept.mark.to_le_bytes())?;
            }
        }
    }
    to.flush()
}

/// `None` if it is broken.
pub fn read(from: &mut impl Read) -> Option<Vec<Entry>> {
    let count = number(from)?;
    if count > MOST_ENTRIES {
        return None;
    }
    let mut left = 2 * MOST_MEMORY;
    let mut bytes = |from: &mut _, longest: usize| {
        let length = number(from)? as usize;
        left = left.checked_sub(length)?;
        (length <= longest).then_some(())?;
        // Grow with what arrives, so a false size cannot claim memory.
        let mut bytes = Vec::new();
        let taken = Read::take(from, length as u64).read_to_end(&mut bytes);
        (taken.ok()? == length).then_some(bytes)
    };
    let mut entries = Vec::new();
    for _ in 0..count {
        let (id, time) = (long(from)?, long(from)?);
        let [is_pinned, kind] = some(from)?;
        let content = match kind {
            0..=2 => {
                let text = String::from_utf8(bytes(from, LONGEST_TEXT)?).ok()?;
                let look = bytes(from, LONGEST_LOOK)?.into();
                let look = match kind {
                    0 => None,
                    1 => Some(Look::Html(look)),
                    _ => Some(Look::Rtf(look)),
                };
                Content::Text(text.into(), look)
            }
            3 => Content::Picture(Kept {
                width: number(from)?,
                height: number(from)?,
                size: long(from)?,
                mark: long(from)?,
            }),
            _ => return None,
        };
        entries.push(Entry {
            id,
            time,
            is_pinned: is_pinned != 0,
            content,
        });
    }
    Some(entries)
}

fn some<const N: usize>(from: &mut impl Read) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn number(from: &mut impl Read) -> Option<u32> {
    some(from).map(u32::from_le_bytes)
}

fn long(from: &mut impl Read) -> Option<u64> {
    some(from).map(u64::from_le_bytes)
}

/// Finds entries: every word has to be in it, in any order. Large and small letters are the same.
#[derive(Clone, Debug, Default)]
pub struct Search(Vec<String>);

impl Search {
    pub fn new(text: &str) -> Self {
        Self(text.split_whitespace().map(str::to_lowercase).collect())
    }

    pub fn finds(&self, entry: &Entry) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let text = match &entry.content {
            Content::Text(text, _) => text.to_lowercase(),
            Content::Picture(kept) => format!("picture {}x{}", kept.width, kept.height),
        };
        self.0.iter().all(|word| text.contains(word.as_str()))
    }
}

pub fn is_link(text: &str) -> bool {
    let text = text.trim();
    let is_web = ["https://", "http://"].iter().any(|start| {
        text.get(..start.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(start))
    });
    is_web && !text.contains(char::is_whitespace)
}

/// How long ago something was copied.
pub fn ago(seconds: u64) -> String {
    match (seconds / 60, seconds / 3600, seconds / DAY) {
        (0, ..) => "Just now".into(),
        (minutes, 0, _) => format!("{minutes} min ago"),
        (_, hours, 0) => format!("{hours} h ago"),
        (.., 1) => "1 day ago".into(),
        (.., days) => format!("{days} days ago"),
    }
}

/// The start of a text for one line of the list, without line breaks and without signs that would turn
/// or hide what follows.
pub fn line(text: &str, longest: usize) -> String {
    let mut line = String::new();
    let mut letters = 0;
    for word in text.split_whitespace() {
        if letters > 0 {
            line.push(' ');
        }
        for letter in word
            .chars()
            .filter(|letter| !super::reading::is_hidden(*letter))
        {
            if letters == longest {
                line.push('…');
                return line;
            }
            line.push(letter);
            letters += 1;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const LIMITS: Limits = Limits {
        entries: 5,
        days: 7,
        disk: 1000,
    };

    fn texts(history: &History) -> Vec<&str> {
        let entries = history.entries().iter();
        let texts = entries.map(|entry| match &entry.content {
            Content::Text(text, _) => &**text,
            Content::Picture(_) => "picture",
        });
        texts.collect()
    }

    fn picture(size: u64, mark: u64) -> Kept {
        Kept {
            width: 3,
            height: 2,
            size,
            mark,
        }
    }

    #[test]
    fn the_same_text_moves_to_the_top() {
        let mut history = History::new(LIMITS, 0);
        for text in ["a", "b", "a", " \n", ""] {
            history.add_text(text, None, 100);
        }
        assert_eq!(texts(&history), ["a", "b"]);
        let look = Some(Look::Html(b"<b>b</b>".as_slice().into()));
        history.add_text("b", look.clone(), 101);
        assert_eq!(texts(&history), ["b", "a"]);
        history.add_text("b", None, 101);
        let content = &history.entries()[0].content;
        assert_eq!(content, &Content::Text("b".into(), look));
        let long = "x".repeat(LONGEST_TEXT + 1);
        history.add_text(&long, None, 102);
        assert_eq!(history.entries().len(), 2);
    }

    #[test]
    fn the_oldest_go_first_but_never_pinned_ones() {
        let mut history = History::new(LIMITS, 0);
        for (time, text) in (100..).zip(["a", "b", "c", "d", "e", "f"]) {
            history.add_text(text, None, time);
            if text == "a" {
                let id = history.entries()[0].id;
                assert!(history.pin(id, true));
            }
        }
        assert_eq!(texts(&history), ["f", "e", "d", "c", "a"]);
        assert_eq!(history.next_end(), Some(102 + 7 * DAY));
        history.tidy(103 + 7 * DAY);
        assert_eq!(texts(&history), ["f", "e", "a"]);
        // Two are the half of five.
        let [f, e] = [0, 1].map(|at| history.entries()[at].id);
        assert!(history.pin(f, true));
        assert!(!history.pin(e, true));
        assert!(history.pin(f, false));
        history.clear();
        assert_eq!(texts(&history), ["a"]);
        assert_eq!(history.next_end(), None);
    }

    #[test]
    fn texts_never_need_more_memory_than_allowed() {
        let mut history = History::new(
            Limits {
                entries: 10_000,
                ..LIMITS
            },
            0,
        );
        for n in 0..20 {
            let text = n.to_string() + &"x".repeat(LONGEST_TEXT / 4);
            history.add_text(&text, None, 100);
            let memory: usize = history.entries().iter().map(Entry::memory).sum();
            assert!(memory <= MOST_MEMORY);
        }
        assert_eq!(history.entries().len(), 7);
    }

    #[test]
    fn pictures_leave_with_their_files() {
        let mut history = History::new(LIMITS, 0);
        let first = history.next_id();
        assert!(history.add_picture(first, picture(600, 1), 100).is_empty());
        let same = history.next_id();
        assert_eq!(history.add_picture(same, picture(600, 1), 101), [same]);
        history.add_text("a", None, 102);
        let second = history.next_id();
        // There is no room for both, but texts stay.
        assert_eq!(history.add_picture(second, picture(600, 2), 103), [first]);
        assert_eq!(texts(&history), ["picture", "a"]);
        assert_eq!(history.remove(second), [second]);
        let third = history.next_id();
        history.add_picture(third, picture(500, 3), 104);
        assert!(history.pin(third, true));
        let fewer = Limits {
            disk: 100,
            ..LIMITS
        };
        assert!(history.set_limits(fewer, 105).is_empty(), "it is pinned");
        assert!(history.clear().is_empty());
        assert_eq!(history.remove(third), [third]);
    }

    #[test]
    fn what_never_fits_takes_nothing_with_it() {
        let mut history = History::new(LIMITS, 0);
        let pinned = history.next_id();
        history.add_picture(pinned, picture(450, 1), 100);
        assert!(history.pin(pinned, true));
        let small = history.next_id();
        history.add_picture(small, picture(300, 2), 101);
        let large = history.next_id();
        assert_eq!(history.add_picture(large, picture(600, 3), 102), [large]);
        assert_eq!(texts(&history), ["picture", "picture"]);
    }

    #[test]
    fn a_search_finds_all_words_in_any_order() {
        let entry = |content| Entry {
            id: 1,
            time: 1,
            is_pinned: false,
            content,
        };
        let text = entry(Content::Text("Hello wide World, ÄÖÜ".into(), None));
        for (words, found) in [
            ("", true),
            ("  ", true),
            ("world hello", true),
            ("äö", true),
            ("hello moon", false),
        ] {
            assert_eq!(Search::new(words).finds(&text), found, "{words}");
        }
        let picture = entry(Content::Picture(picture(1, 1)));
        assert!(Search::new("pict").finds(&picture));
        assert!(!Search::new("hello").finds(&picture));
    }

    #[test]
    fn links_and_times_are_told() {
        assert!(is_link(" https://example.com/a?b=c\n") && is_link("HTTP://a"));
        for text in [
            "https://a b",
            "example.com",
            "ftp://a",
            "",
            "ü",
            "httpsü://",
        ] {
            assert!(!is_link(text), "{text}");
        }
        let times = [0, 59, 60, 3599, 3600, 86_399, 86_400, 200_000];
        let told = [
            "Just now",
            "Just now",
            "1 min ago",
            "59 min ago",
            "1 h ago",
            "23 h ago",
            "1 day ago",
            "2 days ago",
        ];
        assert_eq!(times.map(ago), told);
    }

    #[test]
    fn a_line_shows_no_breaks_and_hides_nothing() {
        assert_eq!(line("  a\n\tb  c ", 10), "a b c");
        assert_eq!(line("abcdef", 3), "abc…");
        assert_eq!(line("abc", 3), "abc");
        assert_eq!(line("a\u{202e}b", 9), "ab");
    }

    fn content() -> impl Strategy<Value = Content> {
        let look = prop_oneof![
            Just(None),
            prop::collection::vec(any::<u8>(), 0..9).prop_map(|b| Some(Look::Html(b.into()))),
            prop::collection::vec(any::<u8>(), 0..9).prop_map(|b| Some(Look::Rtf(b.into()))),
        ];
        prop_oneof![
            (any::<String>(), look).prop_map(|(text, look)| Content::Text(text.into(), look)),
            any::<(u32, u32, u64, u64)>().prop_map(|(width, height, size, mark)| {
                Content::Picture(Kept {
                    width,
                    height,
                    size,
                    mark,
                })
            }),
        ]
    }

    proptest! {
        #[test]
        fn the_list_survives_the_way_to_a_window(
            parts in prop::collection::vec((any::<(u64, u64, bool)>(), content()), 0..6),
            noise in prop::collection::vec(any::<u8>(), 0..200),
        ) {
            let entries: Vec<_> = parts.into_iter().map(|((id, time, is_pinned), content)| {
                Entry { id, time, is_pinned, content }
            }).collect();
            let mut bytes = Vec::new();
            write(&mut bytes, &entries).unwrap();
            prop_assert_eq!(read(&mut bytes.as_slice()), Some(entries));
            if !bytes.is_empty() {
                bytes.pop();
                prop_assert_eq!(read(&mut bytes.as_slice()), None);
            }
            let _ = read(&mut noise.as_slice());
        }

        #[test]
        fn no_limit_is_ever_broken(
            steps in prop::collection::vec((0u8..6, 0u64..8, 0u64..400), 0..60),
        ) {
            let mut history = History::new(LIMITS, 0);
            let mut files = Vec::new();
            let mut now = 1000;
            for (what, which, size) in steps {
                let id = history.entries().get(which as usize).map_or(0, |entry| entry.id);
                let gone = match what {
                    0 | 1 => history.add_text(&which.to_string(), None, now),
                    2 => {
                        let id = history.next_id();
                        files.push(id);
                        history.add_picture(id, picture(size + 1, which), now)
                    }
                    3 => {
                        history.pin(id, size % 2 == 0);
                        Vec::new()
                    }
                    4 => history.remove(id),
                    _ => {
                        now += size * 1000;
                        history.tidy(now)
                    }
                };
                for id in gone {
                    let at = files.iter().position(|file| *file == id);
                    prop_assert!(at.is_some(), "only files that there are, and each once");
                    files.remove(at.unwrap());
                }
                let entries = history.entries();
                prop_assert!(entries.len() <= LIMITS.entries);
                prop_assert!(entries.iter().map(Entry::disk).sum::<u64>() <= LIMITS.disk);
                let mut left: Vec<_> =
                    entries.iter().filter(|entry| entry.disk() > 0).map(|entry| entry.id).collect();
                left.sort_unstable();
                files.sort_unstable();
                prop_assert_eq!(&left, &files);
            }
        }
    }
}
