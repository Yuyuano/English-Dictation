//! Answer normalization and comparison (pure functions, no I/O).
//!
//! Rules (documented and locked by unit tests):
//! - curly quotes are normalized to straight quotes;
//! - full-width ASCII characters are folded to half-width;
//! - zero-width and BOM characters are removed;
//! - leading/trailing punctuation (ASCII and CJK) is stripped;
//! - runs of whitespace collapse to one space;
//! - comparison is case-insensitive;
//! - internal punctuation (`don't`, `well-known`) is preserved;
//! - an empty user answer is always wrong.
use crate::error::AppResult;

/// Punctuation that is ignored when it appears at either end of an answer.
const STRIP_PUNCTUATION: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~、。，！？；：（）《》【】「」『』·—…．";

fn fold_char(c: char) -> Option<char> {
    match c {
        // Curly quotes -> straight quotes.
        '\u{2018}' | '\u{2019}' | '\u{02bc}' => Some('\''), // ’ ‘ ʼ
        '\u{201c}' | '\u{201d}' => Some('"'),
        // Full-width ASCII block -> half-width.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0),
        // Ideographic space -> normal space.
        '\u{3000}' => Some(' '),
        // Zero-width / BOM noise is dropped entirely.
        '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' => None,
        other => Some(other),
    }
}

/// Normalize an answer for comparison.
pub fn normalize_answer(text: &str) -> String {
    let folded: String = text
        .chars()
        .filter_map(fold_char)
        .collect::<String>()
        .trim()
        .to_string();

    let trimmed = folded.trim_matches(|c: char| {
        c.is_whitespace() || STRIP_PUNCTUATION.contains(c)
    });

    // Collapse whitespace runs (including any remaining non-ASCII whitespace).
    let mut collapsed = String::with_capacity(trimmed.len());
    let mut pending_space = false;
    for c in trimmed.chars() {
        if c.is_whitespace() {
            if !collapsed.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            collapsed.push(' ');
            pending_space = false;
        }
        // Lowercase char-by-char (to_lowercase may yield multiple chars).
        for lowercase in c.to_lowercase() {
            collapsed.push(lowercase);
        }
    }
    collapsed
}

/// Whether `user` matches `truth` under normalization.
pub fn check_answer(user: &str, truth: &str) -> bool {
    let normalized_user = normalize_answer(user);
    !normalized_user.is_empty() && normalized_user == normalize_answer(truth)
}

/// Normalize a submitted answer and reject it when blank.
pub fn normalize_user_answer(text: &str) -> AppResult<String> {
    let normalized = normalize_answer(text);
    if normalized.is_empty() {
        return Err(crate::error::AppError::invalid_input("请先输入拼写"));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_outer_whitespace() {
        assert_eq!(normalize_answer("  Apple  "), "apple");
    }

    #[test]
    fn strips_outer_punctuation_but_keeps_inner() {
        assert_eq!(normalize_answer("apple."), "apple");
        assert_eq!(normalize_answer("Well-Known!"), "well-known");
        assert_eq!(normalize_answer("（apple）"), "apple");
        assert_eq!(normalize_answer("…apple…"), "apple");
        assert_eq!(normalize_answer("\"apple\""), "apple");
    }

    #[test]
    fn normalizes_typographic_quotes() {
        assert_eq!(normalize_answer("don\u{2019}t"), "don't");
        assert_eq!(normalize_answer("apple\u{2019}s"), "apple's");
    }

    #[test]
    fn collapses_whitespace_runs() {
        assert_eq!(normalize_answer("a   b"), "a b");
        assert_eq!(normalize_answer("look\u{3000}forward to"), "look forward to");
    }

    #[test]
    fn folds_full_width_characters() {
        assert_eq!(normalize_answer("ａｐｐｌｅ"), "apple");
        assert_eq!(normalize_answer("ｌｏｏｋ　ｆｏｒｗａｒｄ"), "look forward");
    }

    #[test]
    fn removes_zero_width_noise() {
        assert_eq!(normalize_answer("a\u{200b}p\u{feff}ple"), "apple");
    }

    #[test]
    fn check_answer_rules() {
        assert!(check_answer("Apple.", "apple"));
        assert!(check_answer("apple", "Apple"));
        assert!(check_answer("  look   forward to ", "look forward to"));
        assert!(!check_answer("apples", "apple"));
        assert!(!check_answer("", "apple"));
        assert!(!check_answer("   ", "apple"));
        assert!(!check_answer("…", "apple"));
    }

    #[test]
    fn normalize_user_answer_rejects_blank() {
        assert!(normalize_user_answer("   ").is_err());
        assert_eq!(normalize_user_answer("  Apple ").unwrap_or_default(), "apple");
    }
}
