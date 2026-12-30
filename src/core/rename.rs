//! New names for many files. Nothing on the disk changes before `run`, and that either renames all of them or
//! none.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use super::files;

/// More would make the window slow, and nobody could check them.
pub const MOST: usize = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Small,
    Capital,
    /// Each word begins with a capital letter.
    Words,
}

/// What becomes of a name. The ending, such as `.jpg`, always stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    Replace {
        old: String,
        new: String,
    },
    Add {
        before: String,
        after: String,
    },
    /// Counts in the order of the list. Without a text, the old name stays behind the number.
    Number {
        text: String,
        first: u32,
    },
    Case(Case),
}

impl Rule {
    /// `position` counts from 0, and `count` says how many digits all numbers need.
    fn apply(&self, name: &str, position: usize, count: usize) -> String {
        match self {
            Self::Replace { old, .. } if old.is_empty() => name.to_owned(),
            Self::Replace { old, new } => name.replace(old, new),
            Self::Add { before, after } => format!("{before}{name}{after}"),
            Self::Number { text, first } => {
                let number = |position: usize| u64::from(*first) + position as u64;
                let digits = number(count.saturating_sub(1)).to_string().len();
                let number = format!("{:0digits$}", number(position));
                match text.is_empty() {
                    true => format!("{number} {name}"),
                    false => format!("{text} {number}"),
                }
            }
            Self::Case(Case::Small) => name.to_lowercase(),
            Self::Case(Case::Capital) => name.to_uppercase(),
            Self::Case(Case::Words) => in_words(name),
        }
    }
}

fn in_words(name: &str) -> String {
    let mut new = String::with_capacity(name.len());
    let mut is_inside = false;
    for letter in name.chars() {
        if is_inside {
            new.extend(letter.to_lowercase());
        } else {
            new.extend(letter.to_uppercase());
        }
        // An apostrophe is part of a word.
        is_inside = letter.is_alphanumeric() || is_inside && matches!(letter, '\'' | '’');
    }
    new
}

/// What a system does with names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Windows,
    Linux,
}

impl System {
    pub const HERE: Self = if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Linux
    };

    /// Names with the same key are the same file, or could be. Some disks on a Mac do tell `a` from `A`, but
    /// nobody wants both.
    fn key(self, name: &OsStr) -> OsString {
        match (self, name.to_str()) {
            (Self::Mac | Self::Windows, Some(name)) => name.to_lowercase().into(),
            _ => name.to_owned(),
        }
    }

    /// Why a file can't have this name.
    fn problem(self, old: &str, new: &str) -> Option<&'static str> {
        const SIGNS: &str = "Windows allows none of these in a name: < > : \" / \\ | ? *";
        if new.is_empty() || new == "." || new == ".." {
            return Some("Nothing is left of the name");
        }
        if new.contains('/') {
            return Some(match self {
                Self::Windows => SIGNS,
                _ => "A name can't have a slash",
            });
        }
        if new.contains('\0') {
            return Some("This name has a sign that can't be shown");
        }
        let length = match self {
            Self::Linux => new.len(),
            _ => new.encode_utf16().count(),
        };
        if length > 255 {
            return Some("This name is too long");
        }
        match self {
            // The Finder shows it as a slash.
            Self::Mac if new.contains(':') && !old.contains(':') => {
                Some("A name can't have a colon on a Mac")
            }
            Self::Windows if new.contains(['<', '>', ':', '"', '\\', '|', '?', '*']) => Some(SIGNS),
            Self::Windows if new.chars().any(|sign| sign < ' ') => {
                Some("This name has a sign that can't be shown")
            }
            Self::Windows if new.ends_with(['.', ' ']) => {
                Some("Windows allows no dot and no space at the end of a name")
            }
            Self::Windows if is_device(new) => Some("Windows keeps this name for itself"),
            _ => None,
        }
    }
}

/// Windows has some names for devices, also with any ending.
fn is_device(name: &str) -> bool {
    let first = name.split('.').next().unwrap_or(name).trim_end();
    let first = first.to_uppercase();
    if matches!(
        &*first,
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let port = first
        .strip_prefix("COM")
        .or_else(|| first.strip_prefix("LPT"));
    let mut rest = port.unwrap_or_default().chars();
    matches!(
        (rest.next(), rest.next()),
        (Some('0'..='9' | '¹' | '²' | '³'), None)
    )
}

/// A file with the name that it would get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub new: PathBuf,
    /// Why this can't be done. As long as there is one, no file is renamed.
    pub problem: Option<&'static str>,
}

impl Row {
    pub fn changes(&self) -> bool {
        self.path != self.new
    }
}

/// The name of a file for people.
pub fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// What `rule` makes of these files. Only looks at the disk.
pub fn plan(files: &[PathBuf], rule: &Rule, system: System) -> Vec<Row> {
    let mut rows: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(position, path)| row(path, rule, position, files.len(), system))
        .collect();
    let key = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        path.with_file_name(system.key(name))
    };
    let mut wanted: HashMap<PathBuf, usize> = HashMap::new();
    for row in &rows {
        *wanted.entry(key(&row.new)).or_default() += 1;
    }
    let old: HashSet<_> = rows.iter().map(|row| key(&row.path)).collect();
    for row in &mut rows {
        if row.problem.is_some() || !row.changes() {
            continue;
        }
        let new = key(&row.new);
        if wanted[&new] > 1 {
            row.problem = Some("Another file here would have the same name");
        } else if !old.contains(&new) && row.new.symlink_metadata().is_ok() {
            row.problem = Some("There is already a file with this name");
        }
    }
    rows
}

fn row(path: &Path, rule: &Rule, position: usize, count: usize, system: System) -> Row {
    let stays = |problem| Row {
        path: path.to_owned(),
        new: path.to_owned(),
        problem,
    };
    let Some(old) = path.file_name().and_then(OsStr::to_str) else {
        return stays(Some("This name has signs that can't be shown"));
    };
    let (name, ending) = split(old);
    let new = rule.apply(name, position, count);
    if new == name {
        return stays(None);
    }
    // Only an ending is no name.
    let whole = match new.trim().is_empty() {
        true => String::new(),
        false => format!("{new}{ending}"),
    };
    let problem = system.problem(old, &whole);
    Row {
        // Also a name that is not possible is shown, but never as a path to somewhere else.
        new: match whole.contains(['/', '\\']) || matches!(&*whole, "" | "." | "..") {
            true => path.to_owned(),
            false => path.with_file_name(whole),
        },
        path: path.to_owned(),
        problem,
    }
}

/// The name, and its ending with the dot. A dot at the beginning only hides a file.
fn split(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        // Not in `Report no. 2`.
        Some((before, ending))
            if !before.is_empty()
                && (1..=16).contains(&ending.len())
                && ending.chars().all(char::is_alphanumeric) =>
        {
            name.split_at(before.len())
        }
        _ => (name, ""),
    }
}

/// `Picture 2` comes before `Picture 10`.
pub fn sort(files: &mut [PathBuf]) {
    files.sort_by_cached_key(|path| (parts(&name_of(path)), path.clone()));
}

/// Texts and numbers in turns. Numbers can be longer than any type, so they are compared by their length first.
fn parts(name: &str) -> Vec<(String, usize, String)> {
    let mut parts = Vec::new();
    let name = name.to_lowercase();
    let mut rest = &*name;
    while !rest.is_empty() {
        let text = rest.find(|sign: char| sign.is_ascii_digit());
        let (text, after) = rest.split_at(text.unwrap_or(rest.len()));
        let end = after.find(|sign: char| !sign.is_ascii_digit());
        let (number, after) = after.split_at(end.unwrap_or(after.len()));
        let number = number.trim_start_matches('0');
        parts.push((text.to_owned(), number.len(), number.to_owned()));
        rest = after;
    }
    parts
}

/// What went wrong, and which files don't have their old name because of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub path: PathBuf,
    pub reason: String,
    /// Old and present path. Empty in all but the rarest cases, because everything is taken back.
    pub left: Vec<(PathBuf, PathBuf)>,
}

/// Renames these files from the first path to the second. `rename` must never replace a file.
///
/// Files can have each other's names, so each waits until its new name is free. Where they wait for each
/// other in a circle, one steps aside for a moment. If anything fails, all is taken back.
pub fn run(
    files: &[(PathBuf, PathBuf)],
    system: System,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), Failed> {
    let key = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        path.with_file_name(system.key(name))
    };
    let files: Vec<_> = files.iter().filter(|(old, new)| old != new).collect();
    let mut now: Vec<PathBuf> = files.iter().map(|(old, _)| old.clone()).collect();
    let used: HashMap<_, _> = files.iter().map(|(old, _)| key(old)).zip(0..).collect();
    let waits: HashMap<_, usize> = files.iter().map(|(_, new)| key(new)).zip(0..).collect();
    // Each step from and to, for the way back.
    let mut steps: Vec<(usize, PathBuf)> = Vec::new();
    let mut is_done = vec![false; files.len()];
    let mut step = |now: &mut Vec<PathBuf>, at: usize, to: PathBuf| {
        rename(&now[at], &to).map(|()| {
            steps.push((at, std::mem::replace(&mut now[at], to)));
        })
    };
    let result = (|| {
        let free = |at: usize| !used.contains_key(&key(&files[at].1));
        let mut ready: Vec<usize> = (0..files.len()).filter(|at| free(*at)).rev().collect();
        let mut next = 0;
        loop {
            while let Some(at) = ready.pop() {
                step(&mut now, at, files[at].1.clone()).map_err(|error| (at, error))?;
                is_done[at] = true;
                // Its old name is free now, unless it was gone already because it had stepped aside.
                if let Some(other) = waits.get(&key(&files[at].0))
                    && !is_done[*other]
                {
                    ready.push(*other);
                }
            }
            let Some(at) = (next..files.len()).find(|at| !is_done[*at]) else {
                return Ok(());
            };
            next = at;
            aside(&files[at].0, |to| step(&mut now, at, to)).map_err(|error| (at, error))?;
            match waits.get(&key(&files[at].0)) {
                Some(other) => ready.push(*other),
                // Only if two want the same name. Then this fails, and all is taken back.
                None => ready.push(at),
            }
        }
    })();
    let Err((at, error)) = result else {
        return Ok(());
    };
    for (at, before) in steps.into_iter().rev() {
        if rename(&now[at], &before).is_ok() {
            now[at] = before;
        }
    }
    let left = files.iter().zip(now).filter(|((old, _), now)| old != now);
    Err(Failed {
        path: files[at].0.clone(),
        reason: match error.kind() {
            io::ErrorKind::AlreadyExists => "There is already a file with the new name.".into(),
            _ => files::reason(&error),
        },
        left: left.map(|((old, _), now)| (old.clone(), now)).collect(),
    })
}

/// Finds a free name next to a file. It is short, so that it fits anywhere.
fn aside(path: &Path, mut step: impl FnMut(PathBuf) -> io::Result<()>) -> io::Result<()> {
    let name = path.file_name().and_then(OsStr::to_str);
    let (_, ending) = name.map_or(("", ""), split);
    let mut result = Ok(());
    for number in 1..100 {
        result = step(path.with_file_name(format!("boomrust renames this {number}{ending}")));
        match &result {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            _ => break,
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use proptest::prelude::*;

    use super::*;

    fn names(names: &[&str], rule: &Rule, system: System) -> Vec<(String, Option<&'static str>)> {
        let files: Vec<_> = names
            .iter()
            .map(|name| Path::new("/nowhere").join(name))
            .collect();
        let rows = plan(&files, rule, system).into_iter();
        rows.map(|row| (name_of(&row.new), row.problem)).collect()
    }

    fn all_good(old: &[&str], rule: &Rule, new: &[&str]) {
        for system in [System::Mac, System::Windows, System::Linux] {
            let good: Vec<_> = new.iter().map(|name| ((*name).to_owned(), None)).collect();
            assert_eq!(names(old, rule, system), good, "{system:?}");
        }
    }

    fn replace(old: &str, new: &str) -> Rule {
        let [old, new] = [old, new].map(String::from);
        Rule::Replace { old, new }
    }

    #[test]
    fn rules_leave_the_ending() {
        let old = [
            "IMG_1.JPG",
            ".hidden",
            "no ending",
            "a.tar.gz",
            "Report no. 2",
        ];
        all_good(&old, &replace("", "x"), &old);
        let new = [
            "IMG-1.JPG",
            ".hidden",
            "no ending",
            "a.tar.gz",
            "Report no. 2",
        ];
        all_good(&old, &replace("_", "-"), &new);
        let add = Rule::Add {
            before: "new ".into(),
            after: "!".into(),
        };
        let new = [
            "new IMG_1!.JPG",
            "new .hidden!",
            "new no ending!",
            "new a.tar!.gz",
            "new Report no. 2!",
        ];
        all_good(&old, &add, &new);
        let new = [
            "img_1.JPG",
            ".hidden",
            "no ending",
            "a.tar.gz",
            "report no. 2",
        ];
        all_good(&old, &Rule::Case(Case::Small), &new);
        all_good(
            &["it's a DAY.txt", "élan ÉTÉ-two.md"],
            &Rule::Case(Case::Words),
            &["It's A Day.txt", "Élan Été-Two.md"],
        );
        all_good(&["straße.md"], &Rule::Case(Case::Capital), &["STRASSE.md"]);
    }

    #[test]
    fn numbers_have_the_same_length() {
        let old: Vec<_> = (0..11).map(|number| format!("{number}.png")).collect();
        let old: Vec<_> = old.iter().map(|name| &**name).collect();
        let rule = |text: &str, first| Rule::Number {
            text: text.into(),
            first,
        };
        let new = names(&old, &rule("Trip", 1), System::Linux);
        assert_eq!(new[0].0, "Trip 01.png");
        assert_eq!(new[10].0, "Trip 11.png");
        assert_eq!(names(&old, &rule("", 1), System::Mac)[8].0, "09 8.png");
        assert_eq!(names(&old, &rule("a", 95), System::Mac)[0].0, "a 095.png");
        let last = names(&old, &rule("a", u32::MAX), System::Mac);
        assert_eq!(last[10].0, "a 4294967305.png");
        assert_eq!(names(&["x.y"], &rule("a", 1), System::Mac)[0].0, "a 1.y");
    }

    #[test]
    fn names_that_can_not_be_are_said_before() {
        let problem = |rule: &Rule, system| names(&["a.txt"], rule, system)[0].1.is_some();
        for (new, mac, windows, linux) in [
            ("b", false, false, false),
            ("b/c", true, true, true),
            ("../b", true, true, true),
            ("", true, true, true),
            (" ", true, true, true),
            ("b\0", true, true, true),
            ("b:c", true, true, false),
            ("b?", false, true, false),
            ("b\\c", false, true, false),
            ("b\n", false, true, false),
            ("nul", false, true, false),
            ("Com1", false, true, false),
            ("com¹", false, true, false),
            ("com12", false, false, false),
            ("console", false, false, false),
        ] {
            let rule = replace("a", new);
            assert_eq!(problem(&rule, System::Mac), mac, "{new:?}");
            assert_eq!(problem(&rule, System::Windows), windows, "{new:?}");
            assert_eq!(problem(&rule, System::Linux), linux, "{new:?}");
        }
        for (length, letter, mac, linux) in [
            (251, "b", false, false),
            (252, "b", true, true),
            (200, "ß", false, true),
        ] {
            let rule = replace("a", &letter.repeat(length));
            assert_eq!(problem(&rule, System::Mac), mac);
            assert_eq!(problem(&rule, System::Linux), linux);
        }
        // Without an ending, the dot would be the last sign.
        let dot = Rule::Add {
            before: String::new(),
            after: ".".into(),
        };
        assert!(names(&["a"], &dot, System::Windows)[0].1.is_some());
        // What was there before is no reason to stop.
        let slash = names(&["1:2 a"], &replace("a", "b"), System::Mac);
        assert_eq!(slash, [("1:2 b".into(), None)]);
    }

    #[test]
    fn no_name_is_there_twice() {
        let same = |old: &[&str], rule: &Rule, system| {
            let rows = names(old, rule, system).into_iter();
            rows.map(|(_, problem)| problem.is_some())
                .collect::<Vec<_>>()
        };
        let rule = replace("a", "b");
        assert_eq!(same(&["a.x", "b.x"], &rule, System::Linux), [true, false]);
        assert_eq!(same(&["a.x", "B.X"], &rule, System::Linux), [false; 2]);
        assert_eq!(same(&["a.x", "B.X"], &rule, System::Mac), [true, false]);
        assert_eq!(same(&["aa", "ab"], &rule, System::Linux), [true; 2]);
        // The old name of a file that moves away is free.
        assert_eq!(
            same(&["a", "aa"], &replace("a", "aa"), System::Linux),
            [false; 2]
        );
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("a.txt");
        std::fs::write(folder.path().join("b.txt"), "").unwrap();
        let rows = plan(std::slice::from_ref(&old), &rule, System::HERE);
        assert!(rows[0].problem.is_some());
        let rows = plan(&[old], &replace("a", "c"), System::HERE);
        assert_eq!(rows[0].problem, None);
    }

    #[test]
    fn lists_are_in_the_order_of_people() {
        let order = [
            "a 1",
            "a 2",
            "a 10",
            "a 0010b",
            "a 99999999999999999999999",
            "B",
            "c",
        ];
        let mut files: Vec<_> = order.iter().rev().map(PathBuf::from).collect();
        sort(&mut files);
        assert_eq!(files, order.map(PathBuf::from));
    }

    /// A folder in memory: names by their key, with what is in the file.
    struct Folder {
        system: System,
        files: RefCell<HashMap<OsString, (String, u32)>>,
        /// The step that fails.
        fails: Cell<Option<u32>>,
    }

    impl Folder {
        fn new(names: &[&str], system: System) -> Self {
            let files = names.iter().zip(0..).map(|(name, content)| {
                let key = system.key(OsStr::new(name));
                (key, ((*name).to_owned(), content))
            });
            Self {
                system,
                files: RefCell::new(files.collect()),
                fails: Cell::new(None),
            }
        }

        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            if let Some(steps) = self.fails.get() {
                self.fails.set(steps.checked_sub(1));
                if steps == 0 {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
            }
            let mut files = self.files.borrow_mut();
            let [old, new] = [from, to].map(|path| self.system.key(path.file_name().unwrap()));
            if files.contains_key(&new) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            let (_, content) = files.remove(&old).ok_or(io::ErrorKind::NotFound)?;
            files.insert(new, (name_of(to), content));
            Ok(())
        }

        fn all(&self) -> Vec<(u32, String)> {
            let files = self.files.borrow();
            let mut all: Vec<_> = files
                .values()
                .map(|(name, content)| (*content, name.clone()))
                .collect();
            all.sort();
            all
        }
    }

    fn pairs(old: &[&str], new: &[&str]) -> Vec<(PathBuf, PathBuf)> {
        old.iter()
            .zip(new)
            .map(|(old, new)| (Path::new("/x").join(old), Path::new("/x").join(new)))
            .collect()
    }

    #[test]
    fn files_can_have_each_others_names() {
        for (old, new) in [
            (["a", "b", "c"], ["b", "a", "c"]),
            (["a", "b", "c"], ["b", "c", "a"]),
            (["a", "b", "c"], ["b", "c", "d"]),
            (["a", "b", "c"], ["A", "B", "c"]),
            (["a.x", "b.x", "c"], ["B.x", "a.x", "C"]),
        ] {
            for system in [System::Mac, System::Linux] {
                let folder = Folder::new(&old, system);
                run(&pairs(&old, &new), system, |from, to| {
                    folder.rename(from, to)
                })
                .unwrap();
                let right: Vec<_> = (0..).zip(new.map(String::from)).collect();
                assert_eq!(folder.all(), right);
                run(&pairs(&new, &old), system, |from, to| {
                    folder.rename(from, to)
                })
                .unwrap();
                let right: Vec<_> = (0..).zip(old.map(String::from)).collect();
                assert_eq!(folder.all(), right, "undone");
            }
        }
    }

    #[test]
    fn a_file_that_can_not_go_back_is_named() {
        let folder = Folder::new(&["a", "b"], System::Linux);
        let files = pairs(&["a", "b"], &["c", "d"]);
        let steps = Cell::new(0);
        let failed = run(&files, System::Linux, |from, to| {
            steps.set(steps.get() + 1);
            // The disk is pulled out after the first file.
            if steps.get() > 1 {
                return Err(io::ErrorKind::NotFound.into());
            }
            folder.rename(from, to)
        });
        let failed = failed.unwrap_err();
        assert_eq!(failed.path, Path::new("/x/b"));
        assert_eq!(failed.left, [("/x/a".into(), "/x/c".into())]);
    }

    proptest! {
        /// All or nothing, whatever the names are and wherever it fails.
        #[test]
        fn nothing_is_lost(
            new in proptest::sample::subsequence(
                ["a", "B", "c", "D", "e", "f", "A", "b", "g"].map(String::from).to_vec(), 6,
            ).prop_shuffle(),
            fails in proptest::option::of(0..12u32),
            is_mac: bool,
        ) {
            let old = ["a", "b", "c", "d", "e", "f"];
            let system = if is_mac { System::Mac } else { System::Linux };
            let new: Vec<_> = new.iter().map(|name| &**name).collect();
            let folder = Folder::new(&old, system);
            folder.fails.set(fails);
            let result = run(&pairs(&old, &new), system, |from, to| folder.rename(from, to));
            let mut names: Vec<_> = if result.is_ok() { new.clone() } else { old.to_vec() }
                .into_iter()
                .map(String::from)
                .collect();
            // It can also fail on the way back, and then it says so.
            for (before, now) in result.err().into_iter().flat_map(|failed| failed.left) {
                let at = old.iter().position(|name| **name == name_of(&before));
                names[at.unwrap()] = name_of(&now);
            }
            let right: Vec<_> = (0..).zip(names).collect();
            prop_assert_eq!(folder.all(), right);
            let keys: HashSet<_> = new.iter().map(|name| system.key(OsStr::new(name))).collect();
            if keys.len() == new.len() && fails.is_none() {
                prop_assert!(result_is_new(&folder, &new));
            }
        }

        #[test]
        fn any_name_and_rule_is_safe(name in "[^/\0]{1,40}", old in ".{0,3}", new in ".{0,5}") {
            let file = Path::new("/nowhere").join(&name);
            // No file has a name such as "..", or "C:" on Windows.
            prop_assume!(file.file_name() == Some(OsStr::new(&name)));
            // Windows itself reads a path as only Windows does.
            let others = [System::Mac, System::Linux].into_iter().filter(|_| cfg!(not(windows)));
            for system in others.chain([System::Windows]) {
                let rows = plan(std::slice::from_ref(&file), &replace(&old, &new), system);
                prop_assert_eq!(rows[0].new.parent(), Some(Path::new("/nowhere")));
            }
        }
    }

    fn result_is_new(folder: &Folder, new: &[&str]) -> bool {
        let all = folder.all();
        all.iter().zip(new).all(|((_, name), new)| name == new)
    }
}
