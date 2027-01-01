//! Changes to copied text: letters, lines, JSON and how text is written in links and files.

use std::{collections::HashSet, fmt::Write};

use unicode_segmentation::UnicodeSegmentation;

use super::link;

/// JSON with more things in each other is refused. Written out, it would be mostly spaces.
const DEEPEST: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextChange {
    Upper,
    Lower,
    Title,
    Sentence,
    Trim,
    NoEmptyLines,
    NoDoubleLines,
    Sort,
    Reverse,
    Join,
    Json,
    ShortJson,
    ToBase64,
    FromBase64,
    ToLink,
    FromLink,
    CleanLink,
}

impl TextChange {
    pub const ALL: [Self; 17] = [
        Self::Upper,
        Self::Lower,
        Self::Title,
        Self::Sentence,
        Self::Trim,
        Self::NoEmptyLines,
        Self::NoDoubleLines,
        Self::Sort,
        Self::Reverse,
        Self::Join,
        Self::Json,
        Self::ShortJson,
        Self::ToBase64,
        Self::FromBase64,
        Self::ToLink,
        Self::FromLink,
        Self::CleanLink,
    ];

    /// What the user reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Upper => "UPPER CASE",
            Self::Lower => "lower case",
            Self::Title => "Capitalize Every Word",
            Self::Sentence => "Capitalize sentences",
            Self::Trim => "Remove spaces at the edges",
            Self::NoEmptyLines => "Remove empty lines",
            Self::NoDoubleLines => "Remove repeated lines",
            Self::Sort => "Sort lines",
            Self::Reverse => "Reverse the lines",
            Self::Join => "One line",
            Self::Json => "Format JSON",
            Self::ShortJson => "Shorten JSON",
            Self::ToBase64 => "To Base64",
            Self::FromBase64 => "From Base64",
            Self::ToLink => "Encode for a link",
            Self::FromLink => "Decode from a link",
            Self::CleanLink => "Clean link",
        }
    }

    /// The new text, or why there is none.
    pub fn apply(self, text: &str) -> Result<String, String> {
        let lines = || text.lines();
        Ok(match self {
            Self::Upper => text.to_uppercase(),
            Self::Lower => text.to_lowercase(),
            Self::Title => words(text),
            Self::Sentence => sentences(text),
            Self::Trim => {
                let lines: Vec<_> = lines().map(str::trim).collect();
                lines.join("\n").trim().to_owned()
            }
            Self::NoEmptyLines => together(text, lines().filter(|line| !line.trim().is_empty())),
            Self::NoDoubleLines => {
                let mut seen = HashSet::new();
                together(text, lines().filter(|line| seen.insert(*line)))
            }
            Self::Sort => {
                // Large and small letters belong together, as in a list that a person makes.
                let mut all: Vec<_> = lines().map(|line| (line.to_lowercase(), line)).collect();
                all.sort();
                together(text, all.into_iter().map(|(_, line)| line))
            }
            Self::Reverse => together(text, lines().rev()),
            Self::Join => {
                let lines: Vec<_> = lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                lines.join(" ")
            }
            Self::Json => json(text, true)?,
            Self::ShortJson => json(text, false)?,
            Self::ToBase64 => to_base64(text.as_bytes()),
            Self::FromBase64 => readable(from_base64(text).ok_or("This is not Base64.")?)?,
            Self::ToLink => to_link(text),
            Self::FromLink => readable(from_link(text).ok_or("This has a % without a number.")?)?,
            Self::CleanLink => {
                link::cleaned(text).ok_or("This is not a link that says who sent or opened it.")?
            }
        })
    }
}

/// Lines with a line end between them, and after the last one if the text had one there.
fn together<'a>(text: &str, lines: impl Iterator<Item = &'a str>) -> String {
    let mut all = lines.collect::<Vec<_>>().join("\n");
    if text.ends_with('\n') && !all.is_empty() {
        all.push('\n');
    }
    all
}

fn readable(bytes: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(bytes).ok();
    // A zero would end the text for some programs.
    text.filter(|text| !text.contains('\0'))
        .ok_or_else(|| "What is in it is not text.".into())
}

fn words(text: &str) -> String {
    let mut new = String::with_capacity(text.len());
    for part in text.split_word_bounds() {
        let mut letters = part.chars();
        if let Some(first) = letters.next() {
            new.extend(first.to_uppercase());
        }
        new += &letters.as_str().to_lowercase();
    }
    new
}

/// The first letter of the text, of each line, and after a full stop with a space is large.
fn sentences(text: &str) -> String {
    let mut new = String::with_capacity(text.len());
    let mut is_begin = true;
    let mut has_ended = false;
    for letter in text.chars() {
        if letter == '\n' || (has_ended && letter.is_whitespace()) {
            is_begin = true;
        }
        // A quote or a bracket can close after the end.
        has_ended = ".!?…。".contains(letter) || (has_ended && "\"'”’)»".contains(letter));
        if is_begin && letter.is_alphanumeric() {
            new.extend(letter.to_uppercase());
            is_begin = false;
        } else {
            new.extend(letter.to_lowercase());
        }
    }
    new
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = three
            .iter()
            .fold(0, |all, byte| all << 8 | u32::from(*byte));
        let all = all << (8 * (3 - three.len()));
        for at in 0..4 {
            text.push(if at <= three.len() {
                LETTERS[(all >> (18 - 6 * at) & 63) as usize].into()
            } else {
                '='
            });
        }
    }
    text
}

/// Also what is made for links, with line ends in it, or without the `=` at the end.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut all, mut count) = (0u32, 0);
    let text = text.trim().trim_end_matches('=');
    for letter in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        let letter = match letter {
            b'-' => b'+',
            b'_' => b'/',
            letter => letter,
        };
        let value = LETTERS.iter().position(|one| *one == letter)?;
        all = all << 6 | value as u32;
        count += 1;
        if count == 4 {
            bytes.extend_from_slice(&all.to_be_bytes()[1..]);
            (all, count) = (0, 0);
        }
    }
    match count {
        0 => {}
        2 => bytes.push((all >> 4) as u8),
        3 => bytes.extend_from_slice(&((all >> 2) as u16).to_be_bytes()),
        _ => return None,
    }
    (!bytes.is_empty()).then_some(bytes)
}

fn to_link(text: &str) -> String {
    let mut new = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            new.push(byte.into());
        } else {
            let _ = write!(new, "%{byte:02X}");
        }
    }
    new
}

fn from_link(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let mut digit = || char::from(rest.next()?).to_digit(16);
                (digit()? << 4 | digit()?) as u8
            }
            // In a form, a plus is a space.
            b'+' => b' ',
            byte => byte,
        });
    }
    Some(bytes)
}

/// Writes JSON again, with a line for each thing or without any spaces. Numbers, texts and the order
/// stay exactly as they are.
fn json(text: &str, is_wide: bool) -> Result<String, String> {
    /// What may come next.
    #[derive(Clone, Copy, PartialEq)]
    enum Next {
        Value,
        /// After `[`, which may also end at once.
        ValueOrEnd,
        Name,
        /// After `{`, which may also end at once.
        NameOrEnd,
        Colon,
        /// A comma, or the end of what is open.
        More,
    }
    let wrong = |rest: &str| {
        let line = text[..text.len() - rest.len()].matches('\n').count() + 1;
        match rest {
            "" => "This JSON is not complete.".to_string(),
            _ => format!("This is not JSON: line {line}."),
        }
    };
    let mut new = String::with_capacity(text.len());
    // Each one is the letter that ends it.
    let mut open: Vec<char> = Vec::new();
    let mut next = Next::Value;
    // A byte that some programs put at the beginning of a file.
    let mut rest = text.trim_start_matches('\u{feff}');
    let line = |new: &mut String, deep: usize| {
        if is_wide {
            new.push('\n');
            new.extend(std::iter::repeat_n("  ", deep));
        }
    };
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        let Some(letter) = rest.chars().next() else {
            break;
        };
        if next == Next::More && open.is_empty() {
            return Err(wrong(rest));
        }
        let can_end = matches!(next, Next::More | Next::ValueOrEnd | Next::NameOrEnd);
        if can_end && open.last() == Some(&letter) {
            open.pop();
            if next == Next::More {
                line(&mut new, open.len());
            }
            new.push(letter);
            next = Next::More;
            rest = &rest[1..];
            continue;
        }
        if matches!(next, Next::ValueOrEnd | Next::NameOrEnd) {
            line(&mut new, open.len());
        }
        match next {
            Next::More if letter == ',' => {
                new.push(',');
                line(&mut new, open.len());
                next = match open.last() {
                    Some('}') => Next::Name,
                    _ => Next::Value,
                };
                rest = &rest[1..];
            }
            Next::Colon if letter == ':' => {
                new.push_str(if is_wide { ": " } else { ":" });
                next = Next::Value;
                rest = &rest[1..];
            }
            Next::Name | Next::NameOrEnd => {
                let length = text_length(rest).ok_or_else(|| wrong(rest))?;
                new += &rest[..length];
                next = Next::Colon;
                rest = &rest[length..];
            }
            Next::Value | Next::ValueOrEnd if matches!(letter, '{' | '[') => {
                if open.len() == DEEPEST {
                    return Err("This JSON has too many things in each other.".into());
                }
                new.push(letter);
                (next, rest) = (
                    if letter == '{' {
                        open.push('}');
                        Next::NameOrEnd
                    } else {
                        open.push(']');
                        Next::ValueOrEnd
                    },
                    &rest[1..],
                );
            }
            Next::Value | Next::ValueOrEnd => {
                let length = text_length(rest)
                    .or_else(|| word_length(rest))
                    .ok_or_else(|| wrong(rest))?;
                new += &rest[..length];
                next = Next::More;
                rest = &rest[length..];
            }
            Next::More | Next::Colon => return Err(wrong(rest)),
        }
    }
    if next != Next::More || !open.is_empty() {
        return Err(wrong(""));
    }
    Ok(new)
}

/// How long the text in quotes is at the beginning of this, with the quotes.
fn text_length(json: &str) -> Option<usize> {
    let bytes = json.as_bytes();
    if bytes.first() != Some(&b'"') {
        return None;
    }
    let mut at = 1;
    loop {
        match bytes.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => match bytes.get(at + 1)? {
                b'u' => {
                    let digits = bytes.get(at + 2..at + 6)?;
                    digits.iter().all(u8::is_ascii_hexdigit).then_some(())?;
                    at += 6;
                }
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => at += 2,
                _ => return None,
            },
            0..0x20 => return None,
            _ => at += 1,
        }
    }
}

/// How long the number, `true`, `false` or `null` is at the beginning of this.
fn word_length(json: &str) -> Option<usize> {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
    let length = json.find(|letter| !is_part(letter)).unwrap_or(json.len());
    let word = &json[..length];
    (matches!(word, "true" | "false" | "null") || is_number(word)).then_some(length)
}

fn is_number(word: &str) -> bool {
    let word = word.strip_prefix('-').unwrap_or(word);
    let (word, power) = match word.split_once(['e', 'E']) {
        Some((word, power)) => (word, Some(power.strip_prefix(['+', '-']).unwrap_or(power))),
        None => (word, None),
    };
    let (whole, part) = match word.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (word, None),
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && part.is_none_or(digits)
        && power.is_none_or(digits)
}

#[cfg(test)]
mod tests {
    use super::{TextChange::*, *};

    fn to(change: TextChange, text: &str) -> String {
        change.apply(text).unwrap()
    }

    #[test]
    fn letters_change() {
        let text = "hello WORLD. it's Me!\nstraße 3.5 (\"yes.\" no)";
        assert_eq!(
            to(Upper, text),
            "HELLO WORLD. IT'S ME!\nSTRASSE 3.5 (\"YES.\" NO)"
        );
        assert_eq!(
            to(Lower, text),
            "hello world. it's me!\nstraße 3.5 (\"yes.\" no)"
        );
        assert_eq!(
            to(Title, text),
            "Hello World. It's Me!\nStraße 3.5 (\"Yes.\" No)"
        );
        assert_eq!(
            to(Sentence, text),
            "Hello world. It's me!\nStraße 3.5 (\"yes.\" No)"
        );
    }

    #[test]
    fn lines_change() {
        assert_eq!(to(Trim, "\n  a b \n\t c\n\n"), "a b\nc");
        assert_eq!(to(NoEmptyLines, "a\n\n  \n b\n"), "a\n b\n");
        assert_eq!(to(NoDoubleLines, "b\na\nb\n\na"), "b\na\n");
        assert_eq!(to(Sort, "pear\nApple\nbanana"), "Apple\nbanana\npear");
        assert_eq!(to(Reverse, "1\r\n2\r\n3\r\n"), "3\n2\n1\n");
        assert_eq!(to(Join, " a\n\n b\r\nc "), "a b c");
        let link = "https://example.com/a";
        assert_eq!(to(CleanLink, &format!("{link}?utm_source=mail")), link);
        for change in TextChange::ALL {
            // Nothing to do is no reason to fail, except where a certain kind of text is needed.
            let is_for_all = !matches!(change, Json | ShortJson | FromBase64 | CleanLink);
            assert_eq!(change.apply("").is_ok(), is_for_all, "{change:?}");
        }
    }

    #[test]
    fn json_is_written_again() {
        let text = " {\"b\":[1.50, -0e+3,{ }],\"a\" : {\"\\u00e9\\\"\":null}, \"c\":[ ] }\n";
        let wide = "{\n  \"b\": [\n    1.50,\n    -0e+3,\n    {}\n  ],\n  \"a\": {\n    \
                    \"\\u00e9\\\"\": null\n  },\n  \"c\": []\n}";
        let short = "{\"b\":[1.50,-0e+3,{}],\"a\":{\"\\u00e9\\\"\":null},\"c\":[]}";
        assert_eq!(to(Json, text), wide);
        assert_eq!(to(ShortJson, text), short);
        assert_eq!(to(Json, "\u{feff}\"é\""), "\"é\"");
        for (bad, reason) in [
            ("", "not complete"),
            ("{\"a\":", "not complete"),
            ("[1", "not complete"),
            ("[1,\n2,]", "line 2"),
            ("{\"a\" 1}", "line 1"),
            ("{a:1}", "line 1"),
            ("[1 2]", "line 1"),
            ("{\"a\":1]", "line 1"),
            ("1 2", "line 1"),
            ("hello", "line 1"),
            ("\n\n[tru]", "line 3"),
            ("01", "line 1"),
            ("\"\\x\"", "line 1"),
            ("\"a", "line 1"),
        ] {
            let said = Json.apply(bad).unwrap_err();
            assert!(said.contains(reason), "{bad}: {said}");
        }
        let deep = |count: usize| "[".repeat(count) + &"]".repeat(count);
        assert!(Json.apply(&deep(DEEPEST)).is_ok());
        assert!(Json.apply(&deep(DEEPEST + 1)).is_err());
    }

    #[test]
    fn encodings_go_there_and_back() {
        for (text, base64) in [
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("ÿ?>é", "w78/PsOp"),
        ] {
            assert_eq!(to(ToBase64, text), base64);
            assert_eq!(to(FromBase64, base64), text);
        }
        assert_eq!(to(FromBase64, " w78_\nPsOp\n"), "ÿ?>é");
        assert_eq!(to(FromBase64, "Zg"), "f");
        for bad in ["Z", "Zm9v!", "/w==", "Zg==Zg==", "AAAA"] {
            assert!(FromBase64.apply(bad).is_err(), "{bad}");
        }
        assert_eq!(to(ToLink, "a b&ü/~"), "a%20b%26%C3%BC%2F~");
        assert_eq!(to(FromLink, "a%20b+%26%c3%BC"), "a b &ü");
        for bad in ["%", "%2", "%zz", "%+1", "%ff", "%00"] {
            assert!(FromLink.apply(bad).is_err(), "{bad}");
        }
    }

    /// Random text from the letters that matter. Whatever comes in, nothing breaks.
    #[test]
    fn random_text_is_fine() {
        let letters: Vec<char> = "ab Zß.\n\r\t\"\\{}[],:%2F+=-0e1é\u{301}\u{1f600}ntrue"
            .chars()
            .collect();
        let mut seed = 9u32;
        let mut random = move |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        };
        for _ in 0..20_000 {
            let text: String = (0..random(14))
                .map(|_| letters[random(letters.len())])
                .collect();
            for change in TextChange::ALL {
                let _ = change.apply(&text);
            }
            if !text.is_empty() {
                assert_eq!(to(FromBase64, &to(ToBase64, &text)), text);
            }
            assert_eq!(to(FromLink, &to(ToLink, &text)), text);
            // The same is JSON for the library that everyone uses, with the same meaning.
            let known = serde_json::from_str::<serde_json::Value>(&text).ok();
            let short = ShortJson.apply(&text).ok();
            assert_eq!(known.is_some(), short.is_some(), "{text:?}");
            if let (Some(known), Some(short)) = (known, short) {
                let wide = to(Json, &text);
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&wide).unwrap(),
                    known
                );
                assert_eq!(to(ShortJson, &wide), short);
            }
        }
    }
}
