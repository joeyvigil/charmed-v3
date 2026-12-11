//! Cleans and checks the text people write about themselves.

use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};

/// One line of text: trimmed, with no line breaks or other invisible characters.
pub fn line(what: &str, text: &str, max: usize) -> Result<String> {
    let text: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !is_invisible(*c))
        // Phones type a curly apostrophe. With a plain one, the same title is always written the same.
        .map(|c| if c == '’' { '\'' } else { c })
        .collect();
    check(what, text, max)
}

/// Text that may have paragraphs.
pub fn paragraphs(what: &str, text: &str, max: usize) -> Result<String> {
    let text: String = text
        .replace("\r\n", "\n")
        .trim()
        .chars()
        .filter(|c| *c == '\n' || !is_invisible(*c))
        .collect();
    check(what, text, max)
}

fn check(what: &str, text: String, max: usize) -> Result<String> {
    if text.chars().count() > max {
        return Err(Error::invalid(format!(
            "Your {what} can have up to {max} characters."
        )));
    }
    if is_blocked(&text) {
        return Err(Error::invalid(format!(
            "Your {what} has a word we don't allow."
        )));
    }
    Ok(text)
}

/// Control characters, and the marks that flip the direction of the text around them.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}' | '\u{FEFF}')
}

/// A short list of slurs and threats, carried over from v1. It finds whole words only, so "grape" and "Scunthorpe"
/// pass, but also common disguises: dots or spaces between letters, repeated letters, digits for letters. It's a first layer, not a judge.
static BLOCKED: LazyLock<Regex> = LazyLock::new(|| {
    let words: Vec<String> = include_str!("blocked_words.txt")
        .lines()
        .map(|w| {
            simplify(w)
                .chars()
                .map(String::from)
                .collect::<Vec<_>>()
                .join(r"[\W_]*")
        })
        .collect();
    Regex::new(&format!(r"\b(?:{})\b", words.join("|"))).expect("the word list is valid")
});

fn is_blocked(text: &str) -> bool {
    BLOCKED.is_match(&simplify(text))
}

/// Lowercase, digits read as the letters they stand in for, and repeated letters folded into one.
fn simplify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            '0' => 'o',
            '1' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '7' => 't',
            c => c,
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_slurs_and_their_disguises() {
        for text in [
            "you are a retard",
            "f a g g o t",
            "r.e.t.a.r.d",
            "retaaaard",
            "stupid n1gger",
            "such a Wh0re",
            "f@g",
        ] {
            assert!(is_blocked(text), "{text}");
        }
    }

    #[test]
    fn leaves_innocent_text_alone() {
        for text in [
            "Let's grab coffee in Scunthorpe, Massachusetts",
            "I saw a therapist about grape allergies",
            "meet at 7pm on the 1st, it cost $5",
            "pa55 the salt please",
            "Baldur's Gate 3, D&D and Catan",
        ] {
            assert!(!is_blocked(text), "{text}");
        }
    }

    #[test]
    fn cleans_text() {
        assert_eq!(
            line("name", "  Sam \n\t Lee\u{202E} ", 40).unwrap(),
            "Sam Lee"
        );
        assert_eq!(
            paragraphs("bio", " One\r\n\r\nTwo\u{0} ", 40).unwrap(),
            "One\n\nTwo"
        );
        assert!(
            line("name", &"é".repeat(40), 40).is_ok(),
            "counts characters, not bytes"
        );
        assert!(line("name", &"é".repeat(41), 40).is_err());
    }
}
