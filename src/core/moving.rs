//! Settings and snippets in one file, to take to another computer.
//!
//! Some things stay behind: they belong to one computer, are private, or could do harm in a file from
//! somebody else.

use toml_edit::{DocumentMut, Item, Table, TableLike, value};

use super::{
    settings::{SHORTCUT_KEYS, Settings},
    snippets::{self, Snippet},
};

/// What the file is called at first.
pub const NAME: &str = "boomrust-settings.toml";
/// More than settings and snippets can have together.
pub const MOST_BYTES: u64 = 10 * 1024 * 1024;

const HEAD: &str =
    "# The settings and snippets of boomrust. To use them, open General in its Settings.\n";
/// Says what kind of file it is, and which version of it.
const KIND: &str = "boomrust_settings";
const VERSION: i64 = 1;
const SYSTEM: &str = "system";
const SETTINGS: &str = "settings";
const SNIPPETS: &str = "snippet";

/// Tables and their keys. A whole table has no key.
const STAYS: [(&str, &str); 8] = [
    // It runs in a shell, so nobody should get one from a file. It can also have a password in it.
    ("", "command"),
    // Other computers have other folders.
    ("save", "folder"),
    ("save", "last_folder"),
    // Turning these off deletes what is kept, and turning them on keeps what is private.
    ("toolbox", "clipboard_history"),
    ("history", ""),
    ("", "recent_captures"),
    ("", "list_captures"),
    // For looking for problems on this one.
    ("", "log"),
];

/// What a file has.
#[derive(Debug)]
pub struct Moved {
    settings: Table,
    pub snippets: Vec<Snippet>,
    /// The system it is from, such as `macos`.
    system: String,
}

fn read(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())
}

/// Takes one out.
fn take(from: &mut Table, table: &str, key: &str) -> Option<Item> {
    match (table, key) {
        ("", key) => from.remove(key),
        (table, "") => from.remove(table),
        (table, key) => from.get_mut(table)?.as_table_like_mut()?.remove(key),
    }
}

fn put(into: &mut Table, table: &str, key: &str, item: Item) {
    match (table, key) {
        ("", key) | (key, "") => {
            into.insert(key, item);
        }
        (table, key) => {
            let table = into
                .entry(table)
                .or_insert_with(|| Item::Table(Table::new()));
            if let Some(table) = table.as_table_like_mut() {
                table.insert(key, item);
            }
        }
    }
}

/// Removes comments. They are for this computer, and nobody expects them to leave it.
fn without_comments(table: &mut dyn TableLike) {
    for (mut key, item) in table.iter_mut() {
        key.leaf_decor_mut().clear();
        key.dotted_decor_mut().clear();
        if let Some(value) = item.as_value_mut() {
            value.decor_mut().clear();
        }
        if let Some(table) = item.as_table_mut() {
            table.decor_mut().clear();
        }
        if let Some(table) = item.as_table_like_mut() {
            without_comments(table);
        }
    }
}

/// Puts the text of the settings file and the snippets together. `system` is this one.
pub fn write(settings: &str, snippets: &[Snippet], system: &str) -> Result<String, String> {
    let mut settings = read(settings)?.as_table().clone();
    for (table, key) in STAYS {
        take(&mut settings, table, key);
    }
    without_comments(&mut settings);
    settings.decor_mut().clear();
    let mut file = read(&snippets::add("", snippets)?)?;
    let list = file.remove(SNIPPETS);
    file.insert(KIND, value(VERSION));
    file.insert(SYSTEM, value(system));
    file.insert(SETTINGS, Item::Table(settings));
    if let Some(list) = list {
        file.insert(SNIPPETS, list);
    }
    Ok(format!("{HEAD}{file}"))
}

impl Moved {
    pub fn read(text: &str) -> Result<Self, String> {
        const OTHER: &str = "This is not a file with settings that boomrust saved.";
        let file = read(text).map_err(|_| OTHER)?;
        match file.get(KIND).and_then(Item::as_integer) {
            Some(VERSION) => {}
            Some(newer) if newer > VERSION => {
                return Err("It is from a newer boomrust. Update this one first.".into());
            }
            _ => return Err(OTHER.into()),
        }
        let mut settings = Table::new();
        for (key, item) in file
            .get(SETTINGS)
            .and_then(Item::as_table_like)
            .into_iter()
            .flat_map(|table| table.iter())
        {
            settings.insert(key, item.clone());
        }
        // The file can come from anybody.
        for (table, key) in STAYS {
            take(&mut settings, table, key);
        }
        without_comments(&mut settings);
        let moved = Self {
            settings,
            snippets: snippets::parse(text)?,
            system: file
                .get(SYSTEM)
                .and_then(Item::as_str)
                .unwrap_or_default()
                .into(),
        };
        // Nothing may be changed before it is clear that all of it can be used.
        moved.settings_over("", "")?;
        Ok(moved)
    }

    /// Other systems have other keys, and use some shortcuts themselves.
    pub fn has_shortcuts_for(&self, system: &str) -> bool {
        self.system == system
    }

    /// The new text of a settings file. What stays on each computer comes from the `old` text.
    pub fn settings_over(&self, old: &str, system: &str) -> Result<String, String> {
        let mut old = read(old)?.as_table().clone();
        let mut new = DocumentMut::from(self.settings.clone());
        let mut stay = STAYS.to_vec();
        if !self.has_shortcuts_for(system) {
            stay.extend(SHORTCUT_KEYS.map(|key| ("", key)));
        }
        for (table, key) in stay {
            take(&mut new, table, key);
            if let Some(item) = take(&mut old, table, key) {
                put(&mut new, table, key, item);
            }
        }
        let text = new.to_string();
        Settings::parse(&text)?;
        Ok(text)
    }

    /// How many snippets are not in the list yet.
    pub fn count_new(&self, old: &[Snippet]) -> usize {
        snippets::missing(old, &self.snippets).len()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::core::settings::Switch;

    const MINE: &str = r##"# Mine
shortcut = "cmd+shift+5" # often
command = "upload --token abc \"$1\""
recent_captures = true
log = true
sounds = true

[save]
# Not for others
folder = "/Users/me/Pictures"
format = "jpg"

[toolbox]
clipboard_history = true
color_picker = true

[history]
save = true
days = 30

[tools.pen]
size = 9
"##;

    fn snippet(name: &str) -> Snippet {
        Snippet::new(name, "Some\n\"text\" # 1")
    }

    #[test]
    fn what_belongs_to_one_computer_stays() {
        let file = write(MINE, &[snippet("a")], "macos").unwrap();
        for private in [
            "token", "/Users", "history", "Mine", "often", "others", "log", "recent",
        ] {
            assert!(!file.contains(private), "{private}:\n{file}");
        }
        let moved = Moved::read(&file).unwrap();
        assert_eq!(moved.snippets, [snippet("a")]);

        let new = Settings::parse(&moved.settings_over("", "macos").unwrap());
        let (new, bad) = new.unwrap();
        assert!(bad.is_empty() && new.sounds && new.color_picker);
        assert_eq!(
            new.shortcut.to_string(),
            "cmd+shift+5"
                .parse::<crate::core::shortcut::Shortcut>()
                .unwrap()
                .to_string()
        );
        assert_eq!((new.command, new.folder), (None, None));
        assert!(!new.clipboard_history && !new.save_history && !new.log);
    }

    #[test]
    fn a_computer_keeps_its_own() {
        let file = write(
            "sounds = true\ncopy_shortcut = \"cmd+shift+6\"",
            &[],
            "windows",
        )
        .unwrap();
        let moved = Moved::read(&file).unwrap();
        let text = moved.settings_over(MINE, "macos").unwrap();
        let (new, bad) = Settings::parse(&text).unwrap();
        let (old, old_bad) = Settings::parse(MINE).unwrap();
        // On Windows, the folder is none.
        assert_eq!(bad, old_bad);
        // The shortcuts too, because they are from another system.
        assert_eq!((new.shortcut, new.copy_shortcut), (old.shortcut, None));
        assert_eq!((&new.command, &new.folder), (&old.command, &old.folder));
        assert_eq!(new.history_days, 30);
        assert!(new.clipboard_history && new.save_history && new.recent_captures);
        // The rest is what the file says, also where it says nothing.
        assert!(new.sounds && !new.is_on(Switch::ColorPicker));
        let same = moved.settings_over(MINE, "windows").unwrap();
        assert!(Settings::parse(&same).unwrap().0.copy_shortcut.is_some());
    }

    #[test]
    fn a_dangerous_file_does_no_harm() {
        let text = format!(
            "{KIND} = 1\nsettings.command = \"rm\"\nsettings.save = {{ folder = \"/x\" }}\n\
             settings.toolbox.clipboard_history = true\nsettings.history.save = true\n"
        );
        let moved = Moved::read(&text).unwrap();
        let (new, _) = Settings::parse(&moved.settings_over("", "").unwrap()).unwrap();
        assert_eq!(new, Settings::default());
    }

    #[test]
    fn other_files_are_refused() {
        for text in [
            "",
            "x",
            "\u{0}",
            "sounds = true",
            "boomrust_settings = \"1\"",
        ] {
            assert!(Moved::read(text).unwrap_err().starts_with("This is not"));
        }
        let newer = Moved::read("boomrust_settings = 2").unwrap_err();
        assert!(newer.contains("newer"));
        assert!(Moved::read("boomrust_settings = 1\nsnippet = [1]").is_err());
        assert!(
            Moved::read("boomrust_settings = 1\n")
                .unwrap()
                .snippets
                .is_empty()
        );
        let empty = Moved::read(&write("", &[], "linux").unwrap()).unwrap();
        // A broken file of this computer is not written over.
        assert!(empty.settings_over("a = ", "linux").is_err());
    }

    proptest! {
        #[test]
        fn snippets_survive(all in prop::collection::vec((".*", "(?s).*"), 0..8)) {
            let all: Vec<_> = all.iter().map(|(name, text)| Snippet::new(name, text)).collect();
            let moved = Moved::read(&write(MINE, &all, "linux").unwrap()).unwrap();
            prop_assert!(all.iter().all(|one| moved.snippets.contains(one)));
            prop_assert_eq!(moved.count_new(&all), 0);
        }
    }
}
