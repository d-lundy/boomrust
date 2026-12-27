//! What the user's own command printed.

/// The first web address in the output, if there is one.
pub fn link(output: &str) -> Option<&str> {
    output
        .split_whitespace()
        .find(|word| word.starts_with("https://") || word.starts_with("http://"))
}

/// The end of what a command said about its failure, short enough for a dialog.
pub fn reason(output: &str) -> String {
    const LONGEST: usize = 400;
    let output = output.trim();
    let skipped = output.chars().count().saturating_sub(LONGEST);
    let end: String = output.chars().skip(skipped).collect();
    if skipped > 0 {
        format!("…{end}")
    } else {
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_link_is_found() {
        assert_eq!(
            link("done: https://a.example/x.png\nhttp://b"),
            Some("https://a.example/x.png")
        );
        assert_eq!(link("file:///tmp/x httpsnot"), None);
    }

    #[test]
    fn a_long_reason_keeps_its_end() {
        assert_eq!(reason(" no \n"), "no");
        let long = reason(&format!("{}end", "é".repeat(500)));
        assert!(long.starts_with('…') && long.ends_with("end"));
        assert_eq!(long.chars().count(), 401);
    }
}
