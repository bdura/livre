use std::{
    borrow::{Borrow, Cow},
    fmt::Debug,
    ops::Deref,
};

use winnow::{
    ascii::hex_uint,
    combinator::{preceded, trace},
    error::{ContextError, ErrMode, StrContext},
    token::{take, take_till},
    BStr, ModalResult, Parser,
};

use crate::extraction::{utilities::escaped_sequence, Extract};

/// In the PDF specification, a *Name* represents a dictionary key,
/// or a (sub-)type specification. It uses an escape scheme using
/// a NUMBER SIGN (`#`) as the escape key.
///
/// The specification defines it as "an atomic symbol uniquely defined
/// by a sequence of any characters (8-bit values) except null (character
/// code 0)" (ISO 32000-2, 7.3.5). When written, a `#` and every character
/// that is not regular, that is white-space (NUL, HT, LF, FF, CR, SP) and
/// the delimiters `( ) < > [ ] { } / %`, shall be written as `#` followed
/// by its 2-digit hexadecimal code. Otherwise a `<` could not be told
/// apart from the start of a hex string or dictionary.
#[derive(PartialEq, Hash, Eq, Clone)]
pub struct Name(pub Vec<u8>);

/// Implements [`Extract`] for a fieldless enum written in PDF as a [`Name`], mapping each
/// name to a variant under the given `trace` label. Any other name is a backtrack error,
/// with the input already consumed past the name.
///
/// ```text
/// name_enum!(PageLayout, "livre-page-layout":
///     SinglePage => b"SinglePage",
///     OneColumn => b"OneColumn",
/// );
/// ```
macro_rules! name_enum {
    ($ty:ty, $label:literal: $($variant:ident => $name:literal),+ $(,)?) => {
        impl $crate::extraction::Extract<'_> for $ty {
            fn extract(input: &mut &::winnow::BStr) -> ::winnow::ModalResult<Self> {
                ::winnow::Parser::parse_next(
                    &mut ::winnow::combinator::trace($label, move |i: &mut &::winnow::BStr| {
                        let $crate::extraction::Name(value) = $crate::extraction::extract(i)?;

                        let res = match value.as_slice() {
                            $($name => Self::$variant,)+
                            _ => ::winnow::combinator::fail(i)?,
                        };

                        Ok(res)
                    }),
                    input,
                )
            }
        }
    };
}

pub(crate) use name_enum;

impl Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = String::from_utf8_lossy(&self.0);
        write!(f, "Name({text})")
    }
}

/// The name's bytes as text, without the leading `/`; invalid UTF-8 is replaced.
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.0))
    }
}

impl<'de> Extract<'de> for Name {
    fn recognize(input: &mut &'de BStr) -> ModalResult<&'de [u8]> {
        trace(
            "livre-recognize-name",
            (b'/', take_till(1.., b"\r\n \t/<>[](%")).take(),
        )
        .parse_next(input)
    }

    fn extract(input: &mut &'de BStr) -> ModalResult<Self> {
        Self::extract_borrowed
            .map(|name| Self(name.into_owned()))
            .parse_next(input)
    }
}

impl Name {
    /// Extract a name's decoded bytes, borrowed from the input unless it holds `#` escapes.
    ///
    /// # Errors
    ///
    /// Every failure backtracks, with the `name` label: input that is not a name, and a `#`
    /// not followed by two hexadecimal digits alike.
    pub(crate) fn extract_borrowed<'de>(input: &mut &'de BStr) -> ModalResult<Cow<'de, [u8]>> {
        trace("livre-name", move |i: &mut &'de BStr| {
            let content = preceded(b'/', take_till(1.., b"\r\n \t/<>[](%")).parse_next(i)?;

            escaped_sequence(take_till(0.., b'#'), b'#'.void(), escape_name)
                .parse_next(&mut content.as_ref())
        })
        .context(StrContext::Label("name"))
        .parse_next(input)
        .map_err(ErrMode::Backtrack)
    }
}

/// Sound because `Vec<u8>` and `[u8]` hash and compare alike. Lets a map keyed by `Name` be
/// queried with a byte slice, without allocating a key.
impl Borrow<[u8]> for Name {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

fn escape_name<'de>(input: &mut &'de BStr) -> Result<Cow<'de, [u8]>, ContextError> {
    let mut num = take(2usize).parse_next(input)?;
    let n = hex_uint(&mut num)?;

    Ok(Cow::Owned(vec![n]))
}

impl Deref for Name {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<Name> for String {
    fn from(Name(value): Name) -> Self {
        String::from_utf8_lossy(&value).to_string()
    }
}

impl<T> From<T> for Name
where
    T: AsRef<[u8]>,
{
    fn from(value: T) -> Self {
        let value = value.as_ref();
        Self(value.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case(b"/Name1", "Name1")]
    #[case(b"/ASomewhatLongerName", "ASomewhatLongerName")]
    #[case(
        b"/A;Name_With-Various***Characters?",
        "A;Name_With-Various***Characters?"
    )]
    #[case(b"/1.2", "1.2")]
    #[case(b"/$$", "$$")]
    #[case(b"/@pattern", "@pattern")]
    #[case(b"/.notdef", ".notdef")]
    #[case(b"/Lime#20Green\n", "Lime Green")]
    #[case(b"/paired#28#29parentheses", "paired()parentheses")]
    #[case(b"/The_Key_of_F#23_Minor", "The_Key_of_F#_Minor")]
    #[case(b"/Name% comment\n", "Name")]
    #[case(b"/A#42", "AB")]
    fn name(#[case] input: &[u8], #[case] result: &str) {
        let name = Name::extract(&mut input.as_ref()).unwrap();
        assert_eq!(name, result.into());
        assert_eq!(format!("{name:?}"), format!("Name({result})"));
    }
}
