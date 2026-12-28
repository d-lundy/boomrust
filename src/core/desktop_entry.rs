//! What a `.desktop` file says about a program on Linux, after the Desktop Entry Specification.

/// A program that belongs in a list for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// The program and its arguments, without places for files.
    pub command: Vec<String>,
    /// Where it wants to start.
    pub folder: Option<String>,
    /// It is only there if this program is.
    pub needs: Option<String>,
}

/// `languages` are the endings of a translated name, the best one first, such as `de_AT` and `de`.
/// `desktops` are the names of the current one. `None` for what the list should not have.
pub fn read(text: &str, languages: &[String], desktops: &[&str]) -> Option<Entry> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == "[Desktop Entry]")?;
    let pairs: Vec<_> = lines
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim_end(), value.trim_start()))
        .collect();
    let value = |wanted: &str| {
        let mut all = pairs.iter();
        all.find(|(key, _)| *key == wanted).map(|(_, value)| *value)
    };
    let is_true = |key| value(key) == Some("true");
    let has_desktop = |key| {
        let mut names = value(key)?.split(';');
        Some(names.any(|name| desktops.contains(&name)))
    };
    if value("Type") != Some("Application")
        || is_true("NoDisplay")
        || is_true("Hidden")
        // There is no standard way to open a terminal.
        || is_true("Terminal")
        || has_desktop("OnlyShowIn") == Some(false)
        || has_desktop("NotShowIn") == Some(true)
    {
        return None;
    }
    let mut translated = languages.iter().map(|language| format!("Name[{language}]"));
    let name = translated.find_map(|key| value(&key)).or(value("Name"))?;
    let name = plain(name);
    let command = command(&plain(value("Exec")?), &name)?;
    let text = |key| value(key).filter(|text| !text.is_empty()).map(plain);
    Some(Entry {
        command,
        folder: text("Path"),
        needs: text("TryExec"),
        name,
    })
}

/// The endings to look for, from what `LC_ALL`, `LC_MESSAGES` or `LANG` says, such as `sr_RS.UTF-8@latin`.
pub fn languages(locale: &str) -> Vec<String> {
    let (rest, kind) = match locale.split_once('@') {
        Some((rest, kind)) => (rest, Some(kind)),
        None => (locale, None),
    };
    let rest = rest.split('.').next().unwrap_or_default();
    let language = rest.split('_').next().unwrap_or_default();
    let mut all = Vec::new();
    for base in [rest, language] {
        all.extend(kind.map(|kind| format!("{base}@{kind}")));
        all.push(base.to_owned());
    }
    all.retain(|one| !one.is_empty() && !one.starts_with('@'));
    all.dedup();
    all
}

/// Resolves what a backslash means in a text.
fn plain(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            // It means something in the next step.
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// The words of a command. No shell is involved. `None` if a quote is never closed, or nothing is left.
fn command(line: &str, name: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut is_quoted = false;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                is_quoted = !is_quoted;
                word.get_or_insert_default();
            }
            '\\' => word.get_or_insert_default().extend(letters.next()),
            // The standard does not have these two outside of quotes, but desktops take them.
            '\'' if !is_quoted => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next()? {
                        '\'' => break,
                        letter => word.push(letter),
                    }
                }
            }
            ' ' | '\t' | '\n' if !is_quoted => words.extend(word.take()),
            '%' => match letters.next_if(|code| "%cfFuUdDnNikvm".contains(*code)) {
                Some('c') => word.get_or_insert_default().push_str(name),
                None | Some('%') => word.get_or_insert_default().push('%'),
                // A place for files, links or an icon, which there are not.
                Some(_) => {}
            },
            _ => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    let is_right = !is_quoted && words.first().is_some_and(|program| !program.is_empty());
    is_right.then_some(words)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn entry(more: &str) -> Option<Entry> {
        let text = format!(
            "# A comment\n[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\n\
             Name[de_AT]=Ordner\nExec=files --new %U\n{more}\n[Desktop Action new]\nName=New\nHidden=true\n"
        );
        read(&text, &languages("de_DE.UTF-8"), &["ubuntu", "GNOME"])
    }

    #[test]
    fn commands_are_split_as_desktops_do() {
        let split = |line: &str| command(line, "Name").unwrap_or_default();
        let wine = r"env A=1 wine C:\\\\Start\\ Menu\\\\App.lnk";
        assert_eq!(
            split(&plain(wine)),
            ["env", "A=1", "wine", r"C:\Start Menu\App.lnk"]
        );
        assert_eq!(
            split("sh -c 'a \"b' \"it's\""),
            ["sh", "-c", "a \"b", "it's"]
        );
        assert!(split("sh 'a").is_empty());
    }

    #[test]
    fn a_program_has_a_name_and_a_command() {
        let found = entry("").unwrap();
        assert_eq!(found.name, "Dateien");
        assert_eq!(found.command, ["files", "--new"]);
        assert!(found.needs.is_none() && found.folder.is_none());
        let found = entry("TryExec=/opt/my\\sfiles\nPath=/opt").unwrap();
        assert_eq!(found.folder.as_deref(), Some("/opt"));
        assert_eq!(found.needs.as_deref(), Some("/opt/my files"));
    }

    #[test]
    fn some_are_not_for_this_list() {
        for hidden in [
            "NoDisplay=true",
            "Hidden=true",
            "Terminal=true",
            "OnlyShowIn=KDE;XFCE;",
            "NotShowIn=KDE;GNOME;",
        ] {
            assert_eq!(entry(hidden), None, "{hidden}");
        }
        for shown in ["OnlyShowIn=KDE;GNOME;", "NotShowIn=KDE;", "NoDisplay=false"] {
            assert!(entry(shown).is_some(), "{shown}");
        }
        let only = |text| read(text, &[], &[]);
        assert_eq!(only("Type=Application\nName=A\nExec=a"), None);
        assert_eq!(only("[Desktop Entry]\nType=Link\nName=A\nExec=a"), None);
        assert_eq!(only("[Desktop Entry]\nType=Application\nName=A"), None);
        assert_eq!(only("[Desktop Entry]\nType=Application\nExec=a"), None);
    }

    #[test]
    fn a_command_is_split_into_words() {
        let words = |line| command(line, "My App");
        let is = |line, right: &[&str]| assert_eq!(words(line).unwrap(), right, "{line}");
        is("a  b\tc", &["a", "b", "c"]);
        is(r#""/opt/My App/run" --x"#, &["/opt/My App/run", "--x"]);
        is(
            r#"sh -c "echo \"\$HOME\" 100%""#,
            &["sh", "-c", r#"echo "$HOME" 100%"#],
        );
        is("a %f --name=%c 5%% %i", &["a", "--name=My App", "5%"]);
        is(r#"sh -c "a %u; b""#, &["sh", "-c", "a ; b"]);
        is(r#"a """#, &["a", ""]);
        assert_eq!(words(r#"a "b"#), None);
        assert_eq!(words(" %U "), None);
        assert_eq!(words(r#""" a"#), None);
    }

    #[test]
    fn a_language_has_several_endings() {
        assert_eq!(languages("de_AT.UTF-8"), ["de_AT", "de"]);
        let serbian = ["sr_RS@latin", "sr_RS", "sr@latin", "sr"];
        assert_eq!(languages("sr_RS.UTF-8@latin"), serbian);
        assert_eq!(languages("C"), ["C"]);
        assert!(languages("").is_empty() && languages("@x").is_empty());
    }

    proptest! {
        #[test]
        fn no_file_breaks_it(line in "(Name|Exec|Name\\[de\\]|TryExec|OnlyShowIn)=\\PC{0,40}", locale in "\\PC{0,20}") {
            let text = format!("[Desktop Entry]\nType=Application\nName=A\nExec=a\n{line}\n");
            let _ = read(&text, &languages(&locale), &["GNOME"]);
            // The first one counts, so this one always wins.
            let first = format!("[Desktop Entry]\n{line}\nType=Application\nName=A\nExec=a\n");
            if let Some(found) = read(&first, &languages(&locale), &["GNOME"]) {
                prop_assert!(!found.command[0].is_empty());
            }
        }
    }
}
