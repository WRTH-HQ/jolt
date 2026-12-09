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

/// An escape that stands for no character, as a range of bytes in the
/// literal.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidEscape(pub Range<usize>);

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
        let character = literal[at..end]
            .chars()
            .next()
            .expect("`at` is before the end");
        at += character.len_utf8();
        if character != '\\' {
            text.push(character);
            continue;
        }
        let start = at - 1;
        let Some(escape) = literal[at..end].chars().next() else {
            return Err(InvalidEscape(start..at));
        };
        at += escape.len_utf8();
        let tail = &literal[at..end];
        let (digits, length) = match escape {
            'x' => (tail.get(..2), 2),
            'u' => match tail.strip_prefix('{') {
                Some(braced) => {
                    let digits = braced.split_once('}').map(|(digits, _)| digits);
                    (digits, digits.map_or(1, |digits| digits.len() + 2))
                }
                None => (tail.get(..4), 4),
            },
            _ => {
                text.extend(short_escape(escape));
                continue;
            }
        };
        let code = digits.filter(|digits| digits.chars().all(|c| c.is_ascii_hexdigit()));
        let code = code.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let Some(character) = code.and_then(char::from_u32) else {
            return Err(InvalidEscape(start..(at + length).min(end)));
        };
        text.push(character);
        at += length;
    }
    Ok(text)
}

/// What the character after a `\\` stands for. `None` for a line break:
/// a `\\` before one joins the two lines.
fn short_escape(escape: char) -> Option<char> {
    match escape {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'b' => Some('\u{8}'),
        'f' => Some('\u{c}'),
        'v' => Some('\u{b}'),
        '0' => Some('\0'),
        '\n' => None,
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::{InvalidEscape, number, string, template_piece, whole};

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
            ("\"two \\\nlines\"", "two lines"),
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
            (r#""\xZZ""#, 1..5),
            (r#""ab\u12""#, 3..7),
            (r#""\u{110000}""#, 1..11),
            (r#""\u{}""#, 1..5),
            (r#""\uD800""#, 1..7),
            (r#""\x41\u{""#, 5..8),
        ];
        for (literal, range) in cases {
            assert_eq!(string(literal), Err(InvalidEscape(range)), "{literal}");
        }
    }

    // types #strings
    #[test]
    fn template_pieces_lose_their_marks() {
        assert_eq!(template_piece("`whole`").as_deref(), Ok("whole"));
        assert_eq!(template_piece("`head ${").as_deref(), Ok("head "));
        assert_eq!(template_piece("} middle ${").as_deref(), Ok(" middle "));
        assert_eq!(template_piece("}\\n\\`\\${`").as_deref(), Ok("\n`${"));
        assert_eq!(template_piece("}\\xZZ`"), Err(InvalidEscape(1..5)));
    }
}
