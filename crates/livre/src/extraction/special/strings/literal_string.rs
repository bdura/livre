use std::{borrow::Cow, fmt::Debug};

use winnow::{
    combinator::{empty, opt, peek, trace},
    dispatch,
    error::{ContextError, ErrMode},
    token::{any, take_till, take_while},
    BStr, ModalResult, Parser,
};

use crate::extraction::{
    extract,
    utilities::{escaped_sequence, Parentheses},
    Extract,
};

/// Struct that represent a PDF "literal string", ie one represented within
/// parentheses.
///
/// Note that although they are named `Strings` in the PDF specification, [`LiteralString`]s
/// are not necessarily valid UTF-8 and, as such, not represetable by a Rust [`String`].
///
/// No attempt to decode the string is made at this point. Livre represents
/// this data structure as plain bytes (see intro to PDF strings module).
///
/// # Examples
///
/// From the specification:
///
/// ```text
/// (These \
/// two strings \
/// are the same.)
/// (These two strings are the same.)
///
/// (This string has an end-of-line at the end of it.
/// )
/// (So does this one.\n)
///
/// (This string contains \245two octal characters\307.)
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct LiteralString(pub Vec<u8>);

impl Debug for LiteralString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LiteralString({})", String::from_utf8_lossy(&self.0))?;
        Ok(())
    }
}

impl From<String> for LiteralString {
    fn from(value: String) -> Self {
        Self(value.into_bytes())
    }
}

impl<'a> From<&'a str> for LiteralString {
    fn from(value: &'a str) -> Self {
        Self(value.as_bytes().to_vec())
    }
}

impl<'a> From<Cow<'a, str>> for LiteralString {
    fn from(value: Cow<'a, str>) -> Self {
        Self(value.as_bytes().to_vec())
    }
}

impl<'a> From<Cow<'a, [u8]>> for LiteralString {
    fn from(value: Cow<'a, [u8]>) -> Self {
        Self(value.to_vec())
    }
}

impl Extract<'_> for LiteralString {
    fn extract(input: &mut &BStr) -> ModalResult<Self> {
        // NOTE: we have to parse the entire sequence first, otherwise we would not
        // know what to do with a closing parenthesis.
        // This contrast with the extraction strategy for `Vec<T>` for instance,
        // since in that case we can just match the opening bracket, keep applying
        // the parser for T, and finally match on the closing bracket.
        let Parentheses(mut inner) = extract(input)?;

        trace(
            "livre-literal-string",
            escaped_sequence(take_till(0.., b'\\'), b'\\'.void(), escape_string).map(Self::from),
        )
        .parse_next(&mut inner)
        .map_err(ErrMode::Backtrack)
    }
}

static EMPTY: &[u8] = b"";
static NEWLINE: &[u8] = b"\n";
static RETURN: &[u8] = b"\r";
static TAB: &[u8] = b"\t";
static BACKSPACE: &[u8] = b"\x08";
static FORM_FEED: &[u8] = b"\x0c";
static LEFT_PAR: &[u8] = b"(";
static RIGHT_PAR: &[u8] = b")";
static BACKSLASH: &[u8] = b"\\";

/// What the escape sequence after a backslash stands for (ISO 32000-2, 7.3.4.2, Table 3).
///
/// A backslash at the end of a line continues the string on the next: the end of line,
/// CR, LF or CR LF, is dropped. Any other byte after a backslash is not an escape: the
/// backslash is dropped and the byte left in the input, read as it stands.
fn escape_string<'de>(input: &mut &'de BStr) -> Result<Cow<'de, [u8]>, ContextError> {
    dispatch! {peek(any);
        b'\n' => any.value(Cow::Borrowed(EMPTY)),
        b'\r' => (any, opt(b'\n')).value(Cow::Borrowed(EMPTY)),
        b'n' => any.value(Cow::Borrowed(NEWLINE)),
        b'r' => any.value(Cow::Borrowed(RETURN)),
        b't' => any.value(Cow::Borrowed(TAB)),
        b'b' => any.value(Cow::Borrowed(BACKSPACE)),
        b'f' => any.value(Cow::Borrowed(FORM_FEED)),
        b'(' => any.value(Cow::Borrowed(LEFT_PAR)),
        b')' => any.value(Cow::Borrowed(RIGHT_PAR)),
        b'\\' => any.value(Cow::Borrowed(BACKSLASH)),
        b'0'..b'8' => parse_octal.map(|n| Cow::Owned(vec![n])),
        _ => empty.value(Cow::Borrowed(EMPTY)),
    }
    .parse_next(input)
}

/// Parse up to 3 bytes to get the number represented by the underlying octal code.
///
/// NOTE: the PDF specs allow 1 to 3 digits for the octal escape sequence.
/// Contrary to Hexadecimal Strings, missing digits are interpreted as *leading* zeros.
fn parse_octal(input: &mut &BStr) -> Result<u8, ContextError> {
    trace("livre-octal", |i: &mut &BStr| {
        let num = take_while(1..=3, b'0'..b'8').parse_next(i)?;

        // Three octal digits reach 0o777, past `u8`: "high-order overflow shall be ignored"
        // (ISO 32000-2, 7.3.4.2), so the value is truncated to its low byte.
        let n = num
            .iter()
            .fold(0u16, |n, &digit| n * 8 + u16::from(digit - b'0'));
        Ok(n as u8)
    })
    .parse_next(input)
}

#[cfg(test)]
mod tests {

    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(b"1", 0o1)]
    #[case(b"17", 0o17)]
    #[case(b"137", 0o137)]
    #[case(b"777", 0o777u16 as u8)]
    #[case(b"400", 0)]
    fn octal_parsing(#[case] input: &[u8], #[case] expected: u8) {
        let num = parse_octal(&mut input.as_ref()).unwrap();
        assert_eq!(expected, num);
    }

    #[rstest]
    #[case(b"(abcd)", b"abcd")]
    #[case(b"(test)", b"test")]
    #[case(b"(test\n)", b"test\n")]
    #[case(b"(test (with inner parenthesis))", b"test (with inner parenthesis)")]
    #[case(b"(\\0533)", b"+3")]
    #[case(b"(te\\\\st)", b"te\\st")]
    #[case(b"(te\\\nst)", b"test")]
    #[case(b"(!3\\(.!530)", b"!3(.!530")]
    #[case(b"(a\\tb)", b"a\tb")]
    #[case(b"(a\\bb)", b"a\x08b")]
    #[case(b"(a\\fb)", b"a\x0cb")]
    #[case(b"(a\\nb\\rc)", b"a\nb\rc")]
    #[case(b"(te\\\rst)", b"test")]
    #[case(b"(te\\\r\nst)", b"test")]
    #[case(b"(\\000\\t\\000\\b\\000\\f)", b"\x00\t\x00\x08\x00\x0c")]
    // An unknown escape drops the backslash and keeps the character.
    #[case(b"(a\\qb)", b"aqb")]
    fn literal_string(#[case] input: &[u8], #[case] expected: &[u8]) {
        let LiteralString(inner) = extract(&mut input.as_ref()).unwrap();
        assert_eq!(expected, &inner);
    }

    #[rstest]
    #[case("abcd", "LiteralString(abcd)")]
    #[case("test", "LiteralString(test)")]
    fn literal_string_debug<T: Into<LiteralString>>(#[case] input: T, #[case] expected: &str) {
        let result = input.into();
        assert_eq!(format!("{result:?}"), expected);
    }
}
