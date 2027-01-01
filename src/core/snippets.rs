//! Texts that the user saved to copy them again and again. They are in one file that people can read
//! and edit.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use super::{
    files::{self, LocalTime},
    history,
};

/// Far more than anybody finds again.
const MOST: usize = 2000;
const MOST_BYTES: u64 = 8 * 1024 * 1024;
const LONGEST_NAME: usize = 60;
const LIST: &str = "snippet";
const TOO_MANY: &str = "There can be 2000 snippets at most.";

const DATE: &str = "{date}";
const TIME: &str = "{time}";
const COPIED: &str = "{clipboard}";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    pub name: String,
    pub text: String,
}

impl Snippet {
    /// Without a name, it is called like its first words.
    pub fn new(name: &str, text: &str) -> Self {
        let name = history::line(name, LONGEST_NAME);
        Self {
            name: if name.is_empty() {
                history::line(text, LONGEST_NAME)
            } else {
                name
            },
            text: text.into(),
        }
    }

    /// Whether something is filled in when it is copied.
    pub fn has_places(&self) -> bool {
        [DATE, TIME, COPIED]
            .iter()
            .any(|place| self.text.contains(place))
    }

    pub fn needs_copied(&self) -> bool {
        self.text.contains(COPIED)
    }

    /// The text with today's date and so on. What was copied is put in as it is, also if it has such
    /// words itself.
    pub fn filled(&self, now: LocalTime, copied: Option<&str>) -> String {
        let date = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
        let time = format!("{:02}:{:02}", now.hour, now.minute);
        let places = [
            (DATE, &*date),
            (TIME, &*time),
            (COPIED, copied.unwrap_or_default()),
        ];
        let mut out = String::with_capacity(self.text.len());
        let mut rest = &*self.text;
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let place = places.iter().find(|(place, _)| rest.starts_with(place));
            let (known, new) = place.copied().unwrap_or(("{", "{"));
            out.push_str(new);
            rest = &rest[known.len()..];
        }
        out + rest
    }
}

/// What to do with the file. The old one is given whole, because the file can have changed meanwhile.
#[derive(Clone, Debug)]
pub enum Edit {
    Add(Snippet),
    Change(Snippet, Snippet),
    Remove(Snippet),
}

pub struct SnippetFile {
    path: PathBuf,
}

impl SnippetFile {
    /// It is next to the settings.
    pub fn beside(settings: &Path) -> Self {
        Self {
            path: settings.with_file_name("snippets.toml"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// By name.
    pub fn load(&self) -> Result<Vec<Snippet>, String> {
        let mut all = parse(&files::read_text(&self.path, MOST_BYTES)?)?;
        all.sort_by_cached_key(|snippet| snippet.name.to_lowercase());
        Ok(all)
    }

    /// Adds those that are not there yet, all or none.
    pub fn add(&self, new: &[Snippet]) -> Result<(), String> {
        files::rewrite(&self.path, MOST_BYTES, |old| add(old, new))
    }

    /// A file that boomrust does not understand is never written to.
    pub fn save(&self, edit: &Edit) -> Result<(), String> {
        files::rewrite(&self.path, MOST_BYTES, |old| apply(old, edit))
    }
}

/// Those of `new` that are not in `old`, each once.
pub fn missing(old: &[Snippet], new: &[Snippet]) -> Vec<Snippet> {
    let key = |one: &Snippet| (one.name.clone(), one.text.clone());
    let mut known: HashSet<_> = old.iter().map(key).collect();
    let new = new.iter().filter(|one| known.insert(key(one)));
    new.cloned().collect()
}

/// Adds those that are not there yet, all or none.
pub fn add(old: &str, new: &[Snippet]) -> Result<String, String> {
    let there = parse(old)?;
    let new = missing(&there, new);
    if there.len() + new.len() > MOST {
        return Err(TOO_MANY.into());
    }
    let mut file = read(old)?;
    let list = list_of(&mut file)?;
    for new in new {
        push(list, &new);
    }
    Ok(file.to_string())
}

fn read(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())
}

pub fn parse(text: &str) -> Result<Vec<Snippet>, String> {
    let file = read(text)?;
    let Some(list) = file.get(LIST) else {
        return Ok(Vec::new());
    };
    let list = list.as_array_of_tables().ok_or(NO_LIST)?;
    let all: Option<Vec<_>> = list.iter().map(snippet).collect();
    all.ok_or_else(|| "One of the snippets has no name or no text.".into())
}

const NO_LIST: &str = "“snippet” is not a list there.";

fn snippet(table: &Table) -> Option<Snippet> {
    let text = |key| Some(table.get(key)?.as_str()?.to_owned());
    Some(Snippet {
        name: text("name")?,
        text: text("text")?,
    })
}

fn list_of(file: &mut DocumentMut) -> Result<&mut ArrayOfTables, &'static str> {
    file.entry(LIST)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or(NO_LIST)
}

fn write(table: &mut Table, new: &Snippet) {
    for (key, text) in [("name", &new.name), ("text", &new.text)] {
        let mut new = value(text);
        // Keep a comment that follows the old value.
        if let (Some(old), Some(new)) =
            (table.get(key).and_then(Item::as_value), new.as_value_mut())
        {
            *new.decor_mut() = old.decor().clone();
        }
        table[key] = new;
    }
}

fn push(list: &mut ArrayOfTables, new: &Snippet) {
    let mut table = Table::new();
    write(&mut table, new);
    list.push(table);
}

fn prefix(table: &Table) -> Option<&str> {
    table.decor().prefix()?.as_str()
}

/// Comments above a snippet that an empty line separates from it. They are about more than this one.
fn heading(table: &Table) -> Option<String> {
    let before = prefix(table)?;
    let (heading, _) = before.rsplit_once("\n\n")?;
    (!heading.trim().is_empty()).then(|| format!("{heading}\n\n"))
}

/// Everything else in the file stays, comments too.
pub fn apply(old: &str, edit: &Edit) -> Result<String, String> {
    let count = parse(old)?.len();
    let mut file = read(old)?;
    let list = list_of(&mut file)?;
    let place = |list: &ArrayOfTables, wanted: &Snippet| {
        let mut all = list.iter();
        all.position(|table| snippet(table).as_ref() == Some(wanted))
            .ok_or("The file was changed meanwhile, and this snippet is no longer in it.")
    };
    match edit {
        Edit::Add(_) if count >= MOST => {
            return Err(TOO_MANY.into());
        }
        Edit::Add(new) => {
            push(list, new);
        }
        Edit::Change(old, new) => {
            let at = place(list, old)?;
            write(list.get_mut(at).ok_or(NO_LIST)?, new);
        }
        Edit::Remove(old) => {
            let at = place(list, old)?;
            let heading = list.get(at).and_then(heading);
            list.remove(at);
            let Some(heading) = heading else {
                return Ok(file.to_string());
            };
            if let Some(next) = list.get_mut(at) {
                let own = prefix(next).unwrap_or_default().trim_start_matches('\n');
                let both = format!("{heading}{own}");
                next.decor_mut().set_prefix(both);
            } else {
                let end = file.trailing().as_str().unwrap_or_default();
                let both = format!("{heading}{end}");
                file.set_trailing(both);
            }
        }
    }
    Ok(file.to_string())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const NOW: LocalTime = LocalTime {
        year: 2026,
        month: 3,
        day: 7,
        hour: 9,
        minute: 5,
        second: 1,
    };

    fn one(name: &str, text: &str) -> Snippet {
        Snippet::new(name, text)
    }

    #[test]
    fn places_are_filled_in() {
        let filled = |text, copied| one("", text).filled(NOW, copied);
        assert_eq!(
            filled("{date} {time}, {x} {", None),
            "2026-03-07 09:05, {x} {"
        );
        // What was copied is not looked at.
        assert_eq!(
            filled("<{clipboard}>{{date}}", Some("{date}")),
            "<{date}>{2026-03-07}"
        );
        assert_eq!(filled("<{clipboard}>", None), "<>");
        assert!(one("", "a {clipboard}").needs_copied());
        assert!(!one("", "{date}").needs_copied());
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(one(" My\nname ", "x").name, "My name");
        assert_eq!(one(" ", "Dear all,\n\nthanks").name, "Dear all, thanks");
        let long = one("", &"word ".repeat(50)).name;
        assert!(long.ends_with('…') && long.len() < 80, "{long}");
    }

    #[test]
    fn the_file_keeps_everything_else() {
        let folder = tempfile::tempdir().unwrap();
        let file = SnippetFile::beside(&folder.path().join("settings.toml"));
        assert_eq!(file.load(), Ok(Vec::new()));
        let (first, second) = (one("b", "two\nlines\n"), one("A", "\"quoted\" \\ text"));
        file.save(&Edit::Add(first.clone())).unwrap();
        file.save(&Edit::Add(second.clone())).unwrap();
        assert_eq!(file.load(), Ok(vec![second.clone(), first.clone()]));

        let text = std::fs::read_to_string(file.path()).unwrap();
        std::fs::write(file.path(), format!("# Mine\nother = 1\n{text}# The end\n")).unwrap();
        let new = one("b", "new");
        file.save(&Edit::Change(first.clone(), new.clone()))
            .unwrap();
        file.save(&Edit::Remove(second.clone())).unwrap();
        assert_eq!(file.load(), Ok(vec![new]));
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(text.starts_with("# Mine\nother = 1\n") && text.ends_with("# The end\n"));
        // Somebody else was faster.
        assert!(file.save(&Edit::Remove(first.clone())).is_err());
        assert!(file.save(&Edit::Change(first, second)).is_err());
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), text);
    }

    #[test]
    fn a_heading_stays_without_its_first_snippet() {
        let of = |name: &str| format!("[[snippet]]\nname = \"{name}\"\ntext = \"{name}\"\n");
        let (a, b, c) = (of("a"), of("b"), of("c"));
        let file = format!("# Work\n\n# about a\n{a}\n# about b\n{b}\n# Home\n\n{c}");
        let without = |file: &str, name: &str| apply(file, &Edit::Remove(one(name, name))).unwrap();
        let no_a = without(&file, "a");
        assert_eq!(no_a, format!("# Work\n\n# about b\n{b}\n# Home\n\n{c}"));
        let no_c = without(&no_a, "c");
        assert_eq!(no_c, format!("# Work\n\n# about b\n{b}\n# Home\n\n"));
        assert!(without(&no_c, "b").contains("# Home"));
        assert!(!without(&no_c, "b").contains("about b"));
        // Only its own comment goes with it.
        assert_eq!(
            without(&format!("{a}\n# about b\n{b}\n{c}"), "b"),
            format!("{a}\n{c}")
        );
    }

    #[test]
    fn comments_in_a_snippet_stay() {
        let old = "[[snippet]] # one\nname = \"a\" # short\ntext = \"b\" # long\n";
        let new = apply(old, &Edit::Change(one("a", "b"), one("c", "d"))).unwrap();
        let right = "[[snippet]] # one\nname = \"c\" # short\ntext = \"d\" # long\n";
        assert_eq!(new, right);
    }

    #[test]
    fn the_file_never_gets_too_large_to_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = SnippetFile::beside(&folder.path().join("settings.toml"));
        let text = "x".repeat(MOST_BYTES as usize - 100);
        file.save(&Edit::Add(one("a", &text))).unwrap();
        assert!(file.save(&Edit::Add(one("b", &text[..200]))).is_err());
        assert_eq!(file.load().unwrap().len(), 1);
    }

    #[test]
    fn a_strange_file_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let file = SnippetFile::beside(&folder.path().join("settings.toml"));
        for text in [
            "[[snippet]]\nname = \"a\"\n",
            "snippet = 3",
            "[snippet]\nname = \"a\"\ntext = \"b\"",
            "[[snippet]",
        ] {
            std::fs::write(file.path(), text).unwrap();
            assert!(file.load().is_err(), "{text}");
            assert!(file.save(&Edit::Add(one("a", "b"))).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(file.path()).unwrap(), text);
        }
    }

    #[test]
    fn there_is_a_limit() {
        let one_more = "[[snippet]]\nname = \"a\"\ntext = \"b\"\n";
        let add = Edit::Add(one("a", "b"));
        assert!(apply(&one_more.repeat(MOST - 1), &add).is_ok());
        assert!(apply(&one_more.repeat(MOST), &add).is_err());
    }

    proptest! {
        #[test]
        fn any_text_comes_back(name in any::<String>(), text in any::<String>(), other in any::<String>()) {
            let (first, second) = (one(&name, &text), one(&other, &name));
            let file = apply("", &Edit::Add(first.clone())).unwrap();
            let file = apply(&file, &Edit::Add(second.clone())).unwrap();
            prop_assert_eq!(parse(&file).unwrap(), [first.clone(), second.clone()]);
            let file = apply(&file, &Edit::Change(second, first.clone())).unwrap();
            prop_assert_eq!(parse(&file).unwrap(), [first.clone(), first.clone()]);
            let file = apply(&file, &Edit::Remove(first.clone())).unwrap();
            prop_assert_eq!(parse(&file).unwrap(), [first]);
        }

        #[test]
        fn filling_in_never_fails(text in "[{}a-z]{0,40}|\\PC{0,20}", copied in "\\PC{0,20}") {
            let filled = one("", &text).filled(NOW, Some(&copied));
            if !text.contains('{') {
                prop_assert_eq!(filled, text);
            }
        }

        #[test]
        fn no_file_breaks_it(text in "(\\[\\[snippet\\]\\]\n|name = |text = |\"a\"\n|=|\\PC{0,3}){0,12}") {
            let _ = parse(&text);
            let _ = apply(&text, &Edit::Add(one("a", "b")));
        }
    }
}
