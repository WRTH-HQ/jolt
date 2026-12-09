//! The values that number and string literals stand for.

use std::ops::Range;

/// The value of a number literal. `text` is the literal as the lexer
/// accepted it: `1_000`, `0xFF`, `.5`, `1e3`.
pub fn number(text: &str) -> f64 {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    let radix = match digits.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0b" | "0B") => 2,
        Some("0o" | "0O") => 8,
        _ => return digits.parse().expect("the lexer accepted the number"),
    };
    let mut value = 0.0;
    for digit in digits[2..].chars() {
        let digit = digit.to_digit(radix).expect("the lexer accepted the digit");
        value = value * f64::from(radix) + f64::from(digit);
    }
    value
}

/// The value of a number literal written as a whole number: digits only,
/// in any base. `None` for one with a `.` or an exponent. One too large for
/// any integer type gives a value too large for any of them.
// types #numbers
pub fn whole(text: &str) -> Option<i128> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    let (radix, digits) = match digits.get(..2) {
        Some("0x" | "0X") => (16, &digits[2..]),
        Some("0b" | "0B") => (2, &digits[2..]),
        Some("0o" | "0O") => (8, &digits[2..]),
        _ => (10, &digits[..]),
    };
    if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    Some(i128::from_str_radix(digits, radix).unwrap_or(i128::MAX))
}

/// An escape that stands for no character.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidEscape {
    /// Where the escape is, in bytes of the literal.
    pub range: Range<usize>,
    pub kind: EscapeKind,
}

/// Why an escape stands for no character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeKind {
    /// The digits after `\x` or `\u` are missing, or name no character.
    Code,
    /// One half of a character written as two `\u` escapes, without the
    /// other.
    HalfPair,
    /// A digit, other than a `\0` with no digit behind it.
    Digit,
}

/// The text of a string literal. `literal` is the literal with its quotes.
pub fn string(literal: &str) -> Result<String, InvalidEscape> {
    text_before(literal, literal.len() - 1)
}

/// The text of one piece of a template string. `piece` is the piece as the
/// lexer cut it, with the mark on each side: a backtick or `}` in front,
/// and a backtick or `${` behind.
// types #strings
pub fn template_piece(piece: &str) -> Result<String, InvalidEscape> {
    let closing = if piece.ends_with("${") { 2 } else { 1 };
    text_before(piece, piece.len() - closing)
}

/// The text from the second character of `literal` up to `end`, with its
/// escapes replaced by what they stand for.
fn text_before(literal: &str, end: usize) -> Result<String, InvalidEscape> {
    let mut text = String::with_capacity(end);
    let mut at = 1;
    while at < end {
        let rest = &literal[at..end];
        let character = rest.chars().next().expect("`at` is before the end");
        at += character.len_utf8();
        match character {
            '\\' => {
                let (escaped, length) = escape(&rest[1..]).map_err(|(length, kind)| {
                    let range = at - 1..at + length;
                    InvalidEscape { range, kind }
                })?;
                text.extend(escaped);
                at += length;
            }
            // A line break in a template string is one `\n`.
            '\r' => {
                text.push('\n');
                at += usize::from(rest[1..].starts_with('\n'));
            }
            _ => text.push(character),
        }
    }
    Ok(text)
}

/// An escape that stands for no character: how many bytes after the `\\`
/// belong to it, and why.
type Unread = (usize, EscapeKind);

/// What an escape stands for, and how many bytes it takes. `tail` is the
/// text after the `\\`. An escape that stands for no character gives the
/// bytes to point at.
fn escape(tail: &str) -> Result<(Option<char>, usize), Unread> {
    let Some(first) = tail.chars().next() else {
        return Err((0, EscapeKind::Code));
    };
    let after = &tail[first.len_utf8()..];
    let next_is_digit = after.starts_with(|c: char| c.is_ascii_digit());
    let character = match first {
        'x' => return code(tail, 1, 2),
        'u' if after.starts_with('{') => {
            let digits = after[1..].split_once('}').map(|(digits, _)| digits);
            let length = digits.map_or(2, |digits| digits.len() + 3);
            let code = digits.and_then(hex).ok_or((length, EscapeKind::Code))?;
            let character = with_code(code).map_err(|kind| (length, kind))?;
            return Ok((Some(character), length));
        }
        'u' => return pair(tail).unwrap_or_else(|| code(tail, 1, 4)),
        '0' if !next_is_digit => Some('\0'),
        '0' => return Err((2, EscapeKind::Digit)),
        '1'..='9' => return Err((1, EscapeKind::Digit)),
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'b' => Some('\u{8}'),
        'f' => Some('\u{c}'),
        'v' => Some('\u{b}'),
        // A `\\` before a line break joins the two lines.
        '\r' if after.starts_with('\n') => return Ok((None, 2)),
        '\n' | '\r' | '\u{2028}' | '\u{2029}' => None,
        other => Some(other),
    };
    Ok((character, first.len_utf8()))
}

/// The character with the code that `count` hex digits give, `from` bytes
/// into `tail`.
fn code(tail: &str, from: usize, count: usize) -> Result<(Option<char>, usize), Unread> {
    let written: usize = tail[from..].chars().take(count).map(char::len_utf8).sum();
    let length = from + written;
    let digits = Some(&tail[from..length]).filter(|digits| digits.len() == count);
    let code = digits.and_then(hex).ok_or((length, EscapeKind::Code))?;
    let character = with_code(code).map_err(|kind| (length, kind))?;
    Ok((Some(character), length))
}

/// The character that `\uD83D\uDE00` stands for: two halves, each of
/// four hex digits. `tail` is the text after the first `\\`. `None` when
/// `tail` does not start with the first half of a pair.
fn pair(tail: &str) -> Option<Result<(Option<char>, usize), Unread>> {
    let high = hex(tail.get(1..5)?).filter(|high| (0xD800..0xDC00).contains(high))?;
    let low = tail
        .get(5..11)
        .and_then(|low| hex(low.strip_prefix("\\u")?));
    let Some(low) = low.filter(|low| (0xDC00..0xE000).contains(low)) else {
        return Some(Err((5, EscapeKind::HalfPair)));
    };
    let code = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
    let character = char::from_u32(code).expect("two halves give a character");
    Some(Ok((Some(character), 11)))
}

/// The number that hex digits give.
fn hex(digits: &str) -> Option<u32> {
    let all_hex = digits.chars().all(|digit| digit.is_ascii_hexdigit());
    if digits.is_empty() || !all_hex {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn with_code(code: u32) -> Result<char, EscapeKind> {
    let kind = match code {
        0xD800..0xE000 => EscapeKind::HalfPair,
        _ => EscapeKind::Code,
    };
    char::from_u32(code).ok_or(kind)
}

#[cfg(test)]
mod tests {
    use super::{EscapeKind, InvalidEscape, number, string, template_piece, whole};

    // types #primitive-types
    #[test]
    fn number_literals_have_their_value() {
        let cases = [
            ("42", 42.0),
            ("9.99", 9.99),
            (".5", 0.5),
            ("1e3", 1000.0),
            ("2.5E-3", 0.0025),
            ("18_000_000_000", 18e9),
            ("0xFF", 255.0),
            ("0b1010", 10.0),
            ("0o17", 15.0),
            ("0xFFFF_FFFF", 4294967295.0),
        ];
        for (text, expected) in cases {
            assert_eq!(number(text), expected, "{text}");
        }
    }

    // types #numbers
    #[test]
    fn whole_numbers_are_told_from_the_rest() {
        assert_eq!(whole("42"), Some(42));
        assert_eq!(
            whole("18_446_744_073_709_551_615"),
            Some(i128::from(u64::MAX))
        );
        assert_eq!(whole("0xFF"), Some(255));
        assert_eq!(whole("0b1010"), Some(10));
        assert_eq!(whole("18446744073709551616"), Some(1 << 64));
        assert_eq!(whole(&"9".repeat(60)), Some(i128::MAX));
        assert_eq!(whole("1.0"), None);
        assert_eq!(whole("1e3"), None);
        assert_eq!(whole(".5"), None);
    }

    // types #strings
    #[test]
    fn string_literals_have_their_text() {
        let cases = [
            (r#""plain""#, "plain"),
            (r#"'single'"#, "single"),
            (r#""a\nb\tc""#, "a\nb\tc"),
            (r#""quote \" and \\""#, "quote \" and \\"),
            (r#""\x41B\u{1F600}!""#, "AB\u{1F600}!"),
            (r#""héllo \u{e9}""#, "h\u{e9}llo \u{e9}"),
            (r#""\uD83D\uDE00 \ud83d\ude00""#, "\u{1F600} \u{1F600}"),
            (r#""a\0b""#, "a\0b"),
            (r#""\q""#, "q"),
        ];
        for (literal, expected) in cases {
            assert_eq!(string(literal).as_deref(), Ok(expected), "{literal}");
        }
    }

    // types #strings
    #[test]
    fn escapes_that_stand_for_no_character_are_found() {
        let cases = [
            (r#""\xZZ""#, 1..5, EscapeKind::Code),
            (r#""ab\u12""#, 3..7, EscapeKind::Code),
            (r#""\u{110000}""#, 1..11, EscapeKind::Code),
            (r#""\u{}""#, 1..5, EscapeKind::Code),
            (r#""\x41\u{""#, 5..8, EscapeKind::Code),
            (r#""\x€""#, 1..6, EscapeKind::Code),
            (r#""\xaé""#, 1..6, EscapeKind::Code),
            (r#""\u123é""#, 1..8, EscapeKind::Code),
            (r#""\uD800""#, 1..7, EscapeKind::HalfPair),
            (r#""\uDE00\uD83D""#, 1..7, EscapeKind::HalfPair),
            (r#""\uD83D\u0041""#, 1..7, EscapeKind::HalfPair),
            (r#""\u{D800}""#, 1..9, EscapeKind::HalfPair),
            (r#""a\1""#, 2..4, EscapeKind::Digit),
            (r#""\01""#, 1..4, EscapeKind::Digit),
            (r#""\8""#, 1..3, EscapeKind::Digit),
        ];
        for (literal, range, kind) in cases {
            let expected = Err(InvalidEscape { range, kind });
            assert_eq!(string(literal), expected, "{literal}");
        }
    }

    // types #strings
    #[test]
    fn template_pieces_lose_their_marks() {
        assert_eq!(template_piece("`whole`").as_deref(), Ok("whole"));
        assert_eq!(template_piece("`head ${").as_deref(), Ok("head "));
        assert_eq!(template_piece("} middle ${").as_deref(), Ok(" middle "));
        assert_eq!(template_piece("}\\n\\`\\${`").as_deref(), Ok("\n`${"));
        let expected = Err(InvalidEscape {
            range: 1..5,
            kind: EscapeKind::Code,
        });
        assert_eq!(template_piece("}\\xZZ`"), expected);
    }

    // types #strings
    #[test]
    fn a_line_break_in_a_template_is_one_character() {
        assert_eq!(
            template_piece("`a\r\nb\rc\nd`").as_deref(),
            Ok("a\nb\nc\nd")
        );
        assert_eq!(template_piece("`a\\r\\n`").as_deref(), Ok("a\r\n"));
    }

    // types #strings
    #[test]
    fn a_line_that_ends_with_its_mark_joins_the_next() {
        let cases = [
            "\"two \\\nlines\"",
            "\"two \\\r\nlines\"",
            "\"two \\\rlines\"",
            "\"two \\\u{2028}lines\"",
        ];
        for literal in cases {
            assert_eq!(string(literal).as_deref(), Ok("two lines"), "{literal:?}");
        }
    }
}
