//! Quick search: how well a name fits what was typed.

/// Something that can be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// What the user reads.
    pub name: String,
    /// How the system finds it: a file, or a name that only the system understands.
    pub place: String,
}

/// By name, each only once, and without boomrust itself, which the user is looking at.
pub fn sorted(mut programs: Vec<Program>) -> Vec<Program> {
    programs.retain(|program| !program.name.trim().is_empty() && program.name != "boomrust");
    programs.sort_by_cached_key(|program| (program.name.to_lowercase(), program.place.clone()));
    programs.dedup();
    programs
}

/// Lower is better. `None` if it does not fit. Everything fits an empty text equally well.
pub fn rank(name: &str, typed: &str) -> Option<u32> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Some(0);
    }
    let lower = name.to_lowercase();
    if lower == typed {
        return Some(0);
    }
    if lower.starts_with(&typed) {
        return Some(1);
    }
    let words = words(name);
    let initials: String = words
        .iter()
        .filter_map(|word| word.chars().next())
        .collect();
    if typed.chars().count() > 1 && initials.starts_with(&typed) {
        return Some(2);
    }
    let starts = |typed: &str| words.iter().any(|word| word.starts_with(typed));
    if typed.split_whitespace().all(starts) {
        return Some(3);
    }
    let has = |typed: &str| lower.contains(typed);
    typed.split_whitespace().all(has).then_some(4)
}

/// `TextEdit` has two, as `Text Edit` has.
fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut was_small = false;
    for letter in name.chars() {
        let starts = !letter.is_alphanumeric() || (was_small && letter.is_uppercase());
        if starts && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if letter.is_alphanumeric() {
            word.extend(letter.to_lowercase());
        }
        was_small = letter.is_lowercase() || letter.is_numeric();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn the_best_name_comes_first() {
        let order = |typed: &str, names: &[&str]| {
            let ranks: Vec<_> = names.iter().map(|name| rank(name, typed)).collect();
            assert!(ranks.is_sorted(), "{typed}: {ranks:?}");
            assert!(ranks.iter().all(Option::is_some), "{typed}: {ranks:?}");
        };
        order(
            "code",
            &["Code", "CodeEdit", "Visual Studio Code", "Barcodes"],
        );
        order("te", &["Terminal", "TextEdit", "Notes and Texts", "Notes"]);
        assert_eq!(rank("Visual Studio Code", "vsc"), Some(2));
        assert_eq!(rank("Visual Studio Code", "code vis"), Some(3));
        assert_eq!(rank("Visual Studio Code", "code x"), None);
        assert_eq!(rank("Übersicht", " übe"), Some(1));
        assert_eq!(rank("Notes", ""), Some(0));
        assert_eq!(rank("Notes", "nose"), None);
    }

    #[test]
    fn the_list_has_each_program_once() {
        let one = |name: &str, place: &str| Program {
            name: name.into(),
            place: place.into(),
        };
        let all = sorted(vec![
            one("music", "/b"),
            one("Books", "/a"),
            one("music", "/b"),
            one("music", "/c"),
            one("boomrust", "/d"),
            one(" ", "/e"),
        ]);
        let right = [one("Books", "/a"), one("music", "/b"), one("music", "/c")];
        assert_eq!(all, right);
    }

    proptest! {
        #[test]
        fn a_part_of_a_name_always_finds_it(name in "\\PC{1,30}", from in 0usize..30, long in 1usize..30) {
            let part: String = name.chars().skip(from).take(long).collect();
            // Some letters look different in small, depending on what is next to them.
            if part.is_ascii() {
                prop_assert!(rank(&name, &part).is_some());
            }
            let _ = rank(&part, &name);
        }
    }
}
