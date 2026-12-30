//! Finds what is different between two texts: which lines, and which words in them.

use std::{collections::HashMap, hash::Hash, ops::Range};

use unicode_segmentation::UnicodeSegmentation;

/// More would keep the user waiting, and nobody could read it.
const MOST_BYTES: usize = 4 * 1024 * 1024;
const MOST_LINES: usize = 200_000;
/// How many lines may differ before the search stops. Time and memory grow with its square.
const MOST_STEPS: usize = 2_000;
/// The same for the words of a line, which happens each time that the line is drawn.
const MOST_WORD_STEPS: usize = 200;
/// A longer line is cut around its first difference.
const LONGEST: usize = 1_000;
/// How much of it stands before that.
const LEAD: usize = 60;

/// One line of the comparison, with the positions of the lines in both texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Same(usize, usize),
    Changed(usize, usize),
    Old(usize),
    New(usize),
}

impl Row {
    pub fn in_old(self) -> Option<usize> {
        match self {
            Self::Same(old, _) | Self::Changed(old, _) | Self::Old(old) => Some(old),
            Self::New(_) => None,
        }
    }

    pub fn in_new(self) -> Option<usize> {
        match self {
            Self::Same(_, new) | Self::Changed(_, new) | Self::New(new) => Some(new),
            Self::Old(_) => None,
        }
    }
}

/// A line as it is shown, and which parts of it are different.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub marks: Vec<Range<usize>>,
}

pub struct Comparison {
    old: String,
    new: String,
    old_lines: Vec<Range<usize>>,
    new_lines: Vec<Range<usize>>,
    pub rows: Vec<Row>,
    /// The first row of each difference.
    pub places: Vec<usize>,
    /// They differ so much that some lines count as changed although they are in both.
    pub is_rough: bool,
}

impl Comparison {
    /// Nothing if the texts are too long.
    pub fn new(old: String, new: String) -> Option<Self> {
        if old.len().max(new.len()) > MOST_BYTES {
            return None;
        }
        let [old_lines, new_lines] = [&old, &new].map(|text| lines(text));
        if old_lines.len().max(new_lines.len()) > MOST_LINES {
            return None;
        }
        let (numbers, new_numbers) = numbers(
            old_lines.iter().map(|line| &old[line.clone()]),
            new_lines.iter().map(|line| &new[line.clone()]),
        );
        let (changes, is_rough) = changes(&numbers, &new_numbers, MOST_STEPS);
        let mut rows = Vec::with_capacity(old_lines.len().max(new_lines.len()));
        let mut places = Vec::with_capacity(changes.len());
        let (mut at, mut new_at) = (0, 0);
        let end = (
            numbers.len()..numbers.len(),
            new_numbers.len()..new_numbers.len(),
        );
        for (gone, come) in changes.into_iter().chain([end]) {
            rows.extend(
                (at..gone.start)
                    .zip(new_at..come.start)
                    .map(|(a, b)| Row::Same(a, b)),
            );
            if !gone.is_empty() || !come.is_empty() {
                places.push(rows.len());
            }
            let both = gone.len().min(come.len());
            let (gone_alone, come_alone) = (gone.start + both, come.start + both);
            rows.extend(
                gone.clone()
                    .zip(come.clone())
                    .map(|(a, b)| Row::Changed(a, b)),
            );
            rows.extend((gone_alone..gone.end).map(Row::Old));
            rows.extend((come_alone..come.end).map(Row::New));
            (at, new_at) = (gone.end, come.end);
        }
        Some(Self {
            old,
            new,
            old_lines,
            new_lines,
            rows,
            places,
            is_rough,
        })
    }

    /// The same down to the last sign, also at the ends of the lines.
    pub fn is_same(&self) -> bool {
        self.old == self.new
    }

    /// How a row looks on both sides.
    pub fn sides(&self, row: Row) -> [Option<Line>; 2] {
        let old = row.in_old().and_then(|at| self.old_lines.get(at));
        let new = row.in_new().and_then(|at| self.new_lines.get(at));
        let old = old.map(|line| &self.old[line.clone()]);
        let new = new.map(|line| &self.new[line.clone()]);
        match (old, new) {
            (Some(old), Some(new)) => both(old, new).map(Some),
            // The whole line is different, so no part of it stands out.
            (old, new) => [old, new].map(|line| line.map(cut)),
        }
    }
}

/// Where the lines are, without their ends.
fn lines(text: &str) -> Vec<Range<usize>> {
    let start = text.as_ptr() as usize;
    text.lines()
        .map(|line| {
            let at = line.as_ptr() as usize - start;
            at..at + line.len()
        })
        .collect()
}

/// Equal things get equal numbers, which are faster to compare.
fn numbers<T: Hash + Eq>(
    old: impl Iterator<Item = T>,
    new: impl Iterator<Item = T>,
) -> (Vec<u32>, Vec<u32>) {
    let mut known = HashMap::new();
    let mut number = |thing: T| {
        let next = known.len() as u32;
        *known.entry(thing).or_insert(next)
    };
    let old = old.map(&mut number).collect();
    (old, new.map(&mut number).collect())
}

type Change = (Range<usize>, Range<usize>);

/// The parts that are not in both, in their order, and whether it gave up before it found the shortest way
/// from one to the other. This is the algorithm of Eugene W. Myers, "An O(ND) Difference Algorithm and Its
/// Variations", 1986.
fn changes(old: &[u32], new: &[u32], most: usize) -> (Vec<Change>, bool) {
    // Mostly, only a small part in the middle is different.
    let same = |(a, b): &(&u32, &u32)| a == b;
    let start = old.iter().zip(new).take_while(same).count();
    let (old, new) = (&old[start..], &new[start..]);
    let end = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take_while(same)
        .count();
    let (old, new) = (&old[..old.len() - end], &new[..new.len() - end]);
    let whole = || vec![(start..start + old.len(), start..start + new.len())];
    match (old.is_empty(), new.is_empty()) {
        (true, true) => return (Vec::new(), false),
        (true, false) | (false, true) => return (whole(), false),
        (false, false) => {}
    }
    let Some(pairs) = pairs(old, new, most) else {
        return (whole(), true);
    };
    let mut changes = Vec::new();
    let (mut at, mut new_at) = (0, 0);
    for (a, b) in pairs.into_iter().rev().chain([(old.len(), new.len())]) {
        if at < a || new_at < b {
            changes.push((start + at..start + a, start + new_at..start + b));
        }
        (at, new_at) = (a + 1, b + 1);
    }
    (changes, false)
}

/// What stays, from the end to the start. Nothing if more than `most` things have to go or come.
fn pairs(old: &[u32], new: &[u32], most: usize) -> Option<Vec<(usize, usize)>> {
    let (width, height) = (old.len(), new.len());
    let most = most.min(width + height);
    // How far each diagonal got. Diagonal `k` is at `k + most + 1`.
    let mut far = vec![0_u32; 2 * most + 3];
    let at = |k: isize| (k + most as isize + 1) as usize;
    // Whether a diagonal goes on from the one above, which means that something new came.
    let from_above = |far: &dyn Fn(isize) -> u32, k: isize, step: isize| {
        k == -step || k != step && far(k - 1) < far(k + 1)
    };
    let mut steps: Vec<Vec<u32>> = Vec::new();
    let mut is_done = false;
    for step in 0..=most as isize {
        steps.push(far[at(-step)..=at(step)].to_vec());
        for k in (-step..=step).step_by(2) {
            let mut x = match from_above(&|k| far[at(k)], k, step) {
                true => far[at(k + 1)] as usize,
                false => far[at(k - 1)] as usize + 1,
            };
            let mut y = (x as isize - k) as usize;
            while x < width && y < height && old[x] == new[y] {
                (x, y) = (x + 1, y + 1);
            }
            far[at(k)] = x as u32;
            is_done |= x >= width && y >= height;
        }
        if is_done {
            break;
        }
    }
    if !is_done {
        return None;
    }
    // Back on the same way.
    let mut pairs = Vec::new();
    let (mut x, mut y) = (width, height);
    for (step, far) in steps.iter().enumerate().rev() {
        let step = step as isize;
        let k = x as isize - y as isize;
        let far = |k: isize| far[(k + step) as usize];
        let (before_x, before_y) = if step == 0 {
            (0, 0)
        } else if from_above(&far, k, step) {
            let x = far(k + 1) as usize;
            (x, (x as isize - k - 1) as usize)
        } else {
            let x = far(k - 1) as usize;
            (x, (x as isize - k + 1) as usize)
        };
        while x > before_x && y > before_y {
            (x, y) = (x - 1, y - 1);
            pairs.push((x, y));
        }
        (x, y) = (before_x, before_y);
    }
    Some(pairs)
}

/// Two lines that belong together.
fn both(old: &str, new: &str) -> [Line; 2] {
    let same = old.char_indices().zip(new.chars());
    let first = same
        .take_while(|((_, a), b)| a == b)
        .last()
        .map_or(0, |((at, letter), _)| at + letter.len_utf8());
    if old == new {
        return [old, new].map(cut);
    }
    let [old, new] = [old, new].map(|line| Part::of(line, first));
    let [words, new_words] = [&old, &new].map(|part| part.text.split_word_bounds());
    let (numbers, new_numbers) = numbers(words, new_words);
    let (changes, _) = changes(&numbers, &new_numbers, MOST_WORD_STEPS);
    let (gone, come): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
    [(old, gone), (new, come)].map(|(part, words)| {
        // From words to letters.
        let mut ends = vec![0];
        ends.extend(
            part.text
                .split_word_bound_indices()
                .map(|(at, word)| at + word.len()),
        );
        let marks = words
            .into_iter()
            .map(|words| ends[words.start]..ends[words.end]);
        part.show(marks.filter(|mark| !mark.is_empty()))
    })
}

fn cut(line: &str) -> Line {
    Part::of(line, 0).show(std::iter::empty())
}

/// What is shown of a line.
struct Part<'a> {
    text: &'a str,
    is_start: bool,
    is_end: bool,
}

impl<'a> Part<'a> {
    /// `around` is a place that has to be seen.
    fn of(line: &'a str, around: usize) -> Self {
        if line.len() <= LONGEST {
            return Self {
                text: line,
                is_start: true,
                is_end: true,
            };
        }
        let start = line.floor_char_boundary(around.saturating_sub(LEAD));
        let end = line.floor_char_boundary(start + LONGEST);
        Self {
            text: &line[start..end],
            is_start: start == 0,
            is_end: end == line.len(),
        }
    }

    fn show(&self, marks: impl Iterator<Item = Range<usize>>) -> Line {
        let before = if self.is_start { "" } else { "…" };
        let after = if self.is_end { "" } else { "…" };
        let shift = before.len();
        Line {
            text: format!("{before}{}{after}", self.text),
            marks: marks
                .map(|mark| mark.start + shift..mark.end + shift)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn compare(old: &str, new: &str) -> Comparison {
        Comparison::new(old.into(), new.into()).unwrap()
    }

    fn marked(line: &Line) -> Vec<&str> {
        line.marks
            .iter()
            .map(|mark| &line.text[mark.clone()])
            .collect()
    }

    #[test]
    fn lines_go_and_come() {
        let all = compare("a\nb\nc\nd\n", "a\nc\nx\ny\nd\ne");
        assert_eq!(
            all.rows,
            [
                Row::Same(0, 0),
                Row::Old(1),
                Row::Same(2, 1),
                Row::New(2),
                Row::New(3),
                Row::Same(3, 4),
                Row::New(5),
            ]
        );
        assert_eq!(all.places, [1, 3, 6]);
        assert!(!all.is_same() && !all.is_rough);
        assert_eq!(all.sides(all.rows[1])[1], None);
        assert_eq!(all.sides(all.rows[1])[0].as_ref().unwrap().text, "b");
    }

    #[test]
    fn only_the_different_words_are_marked() {
        let all = compare(
            "one\nthe red house is old",
            "one\nthe blue house is very old",
        );
        assert_eq!(all.rows, [Row::Same(0, 0), Row::Changed(1, 1)]);
        let [Some(old), Some(new)] = all.sides(all.rows[1]) else {
            panic!()
        };
        assert_eq!(marked(&old), ["red"]);
        assert_eq!(marked(&new), ["blue", " very"]);
        assert!(
            all.sides(all.rows[0])
                .iter()
                .flatten()
                .all(|line| line.marks.is_empty())
        );
    }

    #[test]
    fn the_ends_of_lines_are_no_difference_in_a_line() {
        let all = compare("a\r\nb\r\n", "a\nb");
        assert!(all.places.is_empty() && !all.is_same());
        let all = compare("a", "a");
        assert!(all.places.is_empty() && all.is_same());
        assert_eq!(compare("", "").rows, []);
        assert_eq!(compare("", "a").rows, [Row::New(0)]);
    }

    #[test]
    fn a_long_line_is_cut_where_it_differs() {
        let start = "é".repeat(5_000);
        let all = compare(&format!("{start}one{start}"), &format!("{start}two{start}"));
        let sides = all.sides(all.rows[0]).map(Option::unwrap);
        for (side, word) in sides.iter().zip(["one", "two"]) {
            assert!(side.text.len() < LONGEST + 10);
            assert!(side.text.starts_with("…é") && side.text.ends_with("é…"));
            assert!(marked(side).concat().contains(word), "{side:?}");
        }
        let all = compare(&start, "");
        let line = all.sides(all.rows[0])[0].clone().unwrap();
        assert!(line.text.starts_with('é') && line.text.ends_with('…'));
    }

    #[test]
    fn large_texts_end_soon() {
        let old: String = (0..100_000).map(|line| format!("{line}\n")).collect();
        let new: String = (0..100_000).map(|line| format!("{}\n", line * 2)).collect();
        let start = std::time::Instant::now();
        let all = compare(&old, &new);
        assert!(all.is_rough);
        assert_eq!(all.rows.len(), 100_000);
        // Far less in a program for users.
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
        assert!(Comparison::new("a".repeat(MOST_BYTES + 1), String::new()).is_none());
        assert!(Comparison::new(String::new(), "\n".repeat(MOST_LINES + 1)).is_none());
    }

    proptest! {
        #[test]
        fn both_texts_are_whole(old in "[ab\n ]{0,40}", new in "[ab\n ]{0,40}") {
            let all = compare(&old, &new);
            let side = |side: usize| -> Vec<String> {
                let rows = all.rows.iter();
                rows.filter_map(|row| all.sides(*row)[side].clone()).map(|line| line.text).collect()
            };
            prop_assert_eq!(side(0), old.lines().collect::<Vec<_>>());
            prop_assert_eq!(side(1), new.lines().collect::<Vec<_>>());
            for row in &all.rows {
                if let Row::Same(a, b) = row {
                    prop_assert_eq!(old.lines().nth(*a), new.lines().nth(*b));
                }
            }
            prop_assert_eq!(all.places.is_empty(), old.lines().eq(new.lines()));
        }

        /// It finds the shortest way, like the slow one that fills a table.
        #[test]
        fn nothing_is_marked_for_no_reason(
            old in proptest::collection::vec(0_u32..4, 0..24),
            new in proptest::collection::vec(0_u32..4, 0..24),
        ) {
            let (changes, is_rough) = changes(&old, &new, 100);
            prop_assert!(!is_rough);
            let mut table = vec![vec![0; new.len() + 1]; old.len() + 1];
            for a in 0..old.len() {
                for b in 0..new.len() {
                    table[a + 1][b + 1] = match old[a] == new[b] {
                        true => table[a][b] + 1,
                        false => table[a][b + 1].max(table[a + 1][b]),
                    };
                }
            }
            let gone: usize = changes.iter().map(|(gone, _)| gone.len()).sum();
            let come: usize = changes.iter().map(|(_, come)| come.len()).sum();
            prop_assert_eq!(old.len() - gone, table[old.len()][new.len()]);
            prop_assert_eq!(new.len() - come, table[old.len()][new.len()]);
        }

        #[test]
        fn every_line_can_be_shown(old in "\\PC{0,30}", new in "\\PC{0,30}", times in 1_usize..80) {
            let (old, new) = (old.repeat(times), format!("{}{new}", old.repeat(times)));
            for side in both(&old, &new) {
                for mark in &side.marks {
                    prop_assert!(side.text.get(mark.clone()).is_some());
                }
            }
        }
    }
}
