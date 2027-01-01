//! Reads what is in a picture: QR codes, or else text. The tray lets a process of its own do this,
//! because it takes a lot of memory, and because a picture can hold anything.

use super::picture::Picture;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Nothing,
    Text(String),
    /// What the QR codes say, one line for each.
    Code(String),
}

/// A code wins over the text around it, such as "Scan me".
pub fn read(
    picture: &Picture,
    codes: fn(&Picture) -> Vec<String>,
    text: fn(&Picture) -> Result<String, String>,
) -> Result<Found, String> {
    let codes: Vec<_> = codes(picture)
        .into_iter()
        .filter(|code| !code.trim().is_empty())
        .collect();
    if !codes.is_empty() {
        return Ok(Found::Code(codes.join("\n")));
    }
    let text = text(picture)?;
    Ok(if text.trim().is_empty() {
        Found::Nothing
    } else {
        Found::Text(text)
    })
}

impl Found {
    /// What to copy.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Nothing => None,
            Self::Text(text) | Self::Code(text) => Some(text),
        }
    }

    /// How many lines have something in them.
    pub fn lines(&self) -> usize {
        let lines = self.text().unwrap_or_default().lines();
        lines.filter(|line| !line.trim().is_empty()).count()
    }

    /// What the user reads after it was copied.
    pub fn says(&self) -> String {
        match self {
            Self::Nothing => "No text or QR code found".into(),
            Self::Text(_) => match self.lines() {
                1 => "Copied 1 line of text".into(),
                lines => format!("Copied {lines} lines of text"),
            },
            Self::Code(code) => format!("Copied from the QR code: {}", short(code)),
        }
    }
}

/// On one line, and without signs that would show it as something else.
pub fn plain(text: &str) -> String {
    let is_shown = |letter: &char| !is_hidden(*letter);
    let letter = |letter: char| if letter.is_control() { ' ' } else { letter };
    text.trim().chars().filter(is_shown).map(letter).collect()
}

/// The beginning, on one line and without signs that would show it as something else.
fn short(code: &str) -> String {
    const MOST: usize = 48;
    let code = plain(code);
    let mut letters = code.chars();
    let mut short: String = letters.by_ref().take(MOST).collect();
    if letters.next().is_some() {
        short.push('…');
    }
    short
}

// Between the two processes. The picture goes the way of `message`.

pub fn write_answer(answer: &Result<Found, String>) -> String {
    match answer {
        Ok(Found::Nothing) => "nothing\n".into(),
        Ok(Found::Text(text)) => format!("text\n{text}"),
        Ok(Found::Code(code)) => format!("code\n{code}"),
        Err(reason) => format!("failed\n{reason}"),
    }
}

/// `None` if the process ended before it was done.
pub fn read_answer(answer: &str) -> Option<Result<Found, String>> {
    let (kind, rest) = answer.split_once('\n')?;
    match kind {
        "nothing" => Some(Ok(Found::Nothing)),
        "text" => Some(Ok(Found::Text(rest.into()))),
        "code" => Some(Ok(Found::Code(rest.into()))),
        "failed" => Some(Err(rest.into())),
        _ => None,
    }
}

/// Letters that nobody sees, or that turn the ones after them around.
pub(super) fn is_hidden(letter: char) -> bool {
    matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn blank() -> Picture {
        Picture::new(2, 1, vec![255; 8]).unwrap()
    }

    #[test]
    fn a_code_wins_over_text() {
        let text = |_: &Picture| Ok("Scan me".into());
        let read = |codes, text| read(&blank(), codes, text);
        let code = Found::Code("a\nb".into());
        assert_eq!(
            read(|_| vec!["a".into(), " ".into(), "b".into()], text),
            Ok(code)
        );
        assert_eq!(
            read(|_| Vec::new(), text),
            Ok(Found::Text("Scan me".into()))
        );
        assert_eq!(
            read(|_| Vec::new(), |_| Ok(" \n".into())),
            Ok(Found::Nothing)
        );
        assert_eq!(read(|_| Vec::new(), |_| Err("no".into())), Err("no".into()));
        // Then the engine for text is not even needed.
        assert!(read(|_| vec!["a".into()], |_| Err("no".into())).is_ok());
    }

    #[test]
    fn it_says_what_was_copied() {
        let text = |text: &str| Found::Text(text.into()).says();
        assert_eq!(text("a"), "Copied 1 line of text");
        assert_eq!(text("a\n\nb\n"), "Copied 2 lines of text");
        let code = |code: &str| Found::Code(code.into()).says();
        assert_eq!(
            code("https://example.com"),
            "Copied from the QR code: https://example.com"
        );
        // Nothing hides where a link leads.
        assert_eq!(
            code("a\u{202e}b\nc\u{200b}"),
            "Copied from the QR code: ab c"
        );
        assert!(code(&"x".repeat(99)).ends_with("xx…"));
    }

    proptest! {
        #[test]
        fn answers_survive(text in "\\PC{0,20}\n?\\PC{0,20}") {
            for answer in [
                Ok(Found::Nothing),
                Ok(Found::Text(text.clone())),
                Ok(Found::Code(text.clone())),
                Err(text.clone()),
            ] {
                prop_assert_eq!(read_answer(&write_answer(&answer)), Some(answer));
            }
            let _ = read_answer(&text);
        }
    }
}
