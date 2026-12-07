use winnow::{
    combinator::{alt, fail, peek, preceded},
    dispatch,
    token::any,
    BStr, ModalResult, Parser,
};

use crate::{
    extraction::{multicomment0, Brackets, Extract},
    follow_refs::{Build, Builder, BuilderParser},
};

use super::{
    map::{Map, RawDict},
    name::Name,
    refs::Reference,
    stream::Stream,
    strings::{HexadecimalString, LiteralString},
};

/// A type that can represent *any* PDF object.
///
/// Mainly for testing purposes, since the whole point of Livre is to provide a type-safe
/// implementation for PDF extraction.
///
/// Because of the stated goal, Livre's implementation for PDF objects **owns its data**
/// for simplicity.
///
/// From the specification:
///
/// > PDF syntax includes nine basic types of objects: boolean values, integers, real numbers,
/// > strings, names, arrays, dictionaries, streams, and the null object. Objects may be labelled
/// > so that they can be referred to by other objects. A labelled object is called an indirect object
/// > (see 7.3.10, "Indirect objects")
///
/// Extracting and building an `Object` run the same routine. Building hands the builder to
/// every string and stream, at any depth, so an `Object` read from an encrypted document
/// holds plaintext. A reference stays [`Object::Indirect`] either way, with one exception: a
/// stream's `/Length` written as a reference is followed by the builder, so such a stream
/// builds but fails to extract.
///
/// Arrays and dictionaries nested more than 64 deep, in any mix, are an error. Before an
/// array or a dictionary is descended into, the balanced-delimiter scan measures it whole,
/// and that scan gives up past 64 levels: the parser's recursion is bounded by the scan's
/// limit, so no input can overflow the stack.
#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    Null,
    Boolean(bool),
    Integer(i32),
    Real(f32),
    String(Vec<u8>),
    Name(Name),
    Array(Vec<Object>),
    Dictionary(Map<Object>),
    Stream(Stream<Map<Object>>),
    Indirect(Reference<Object>),
}

impl From<()> for Object {
    fn from(_: ()) -> Self {
        Self::Null
    }
}

impl From<i32> for Object {
    fn from(value: i32) -> Self {
        Self::Integer(value)
    }
}

impl From<f32> for Object {
    fn from(value: f32) -> Self {
        Self::Real(value)
    }
}

impl From<LiteralString> for Object {
    fn from(LiteralString(inner): LiteralString) -> Self {
        Self::String(inner)
    }
}

impl From<Name> for Object {
    fn from(value: Name) -> Self {
        Self::Name(value)
    }
}

impl<T> From<Vec<T>> for Object
where
    Object: From<T>,
{
    fn from(value: Vec<T>) -> Self {
        let array = value.into_iter().map(Object::from).collect();
        Self::Array(array)
    }
}

impl<T> From<Map<T>> for Object
where
    Object: From<T>,
{
    fn from(value: Map<T>) -> Self {
        let map = value
            .into_iter()
            .map(|(k, v)| (k, Object::from(v)))
            .collect();
        Self::Dictionary(map)
    }
}

impl<K, V> FromIterator<(K, V)> for Object
where
    Name: From<K>,
    Object: From<V>,
{
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let map = iter
            .into_iter()
            .map(|(k, v)| (Name::from(k), Object::from(v)))
            .collect();
        Self::Dictionary(map)
    }
}

impl From<Stream<Map<Object>>> for Object {
    fn from(value: Stream<Map<Object>>) -> Self {
        Self::Stream(value)
    }
}

impl From<Stream<()>> for Object {
    fn from(value: Stream<()>) -> Self {
        let Stream { content, .. } = value;
        Self::Stream(Stream {
            structured: Map::new(),
            content,
        })
    }
}

impl From<bool> for Object {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}

impl From<String> for Object {
    fn from(value: String) -> Self {
        Self::String(value.into())
    }
}

impl From<&str> for Object {
    fn from(value: &str) -> Self {
        Self::String(value.into())
    }
}

impl From<HexadecimalString> for Object {
    fn from(HexadecimalString(value): HexadecimalString) -> Self {
        Self::String(value)
    }
}

impl From<Reference<Object>> for Object {
    fn from(value: Reference<Object>) -> Self {
        Self::Indirect(value)
    }
}

impl Extract<'_> for Object {
    /// Parse any object as [`Build`](crate::follow_refs::Build) does, with the unit builder
    /// `()`, which decrypts nothing and follows no reference.
    fn extract(input: &mut &BStr) -> ModalResult<Self> {
        Self::parse(input, &())
    }
}

impl Object {
    /// Parse any object, handing `builder` to every string, array, dictionary and stream it
    /// holds, at any depth.
    ///
    /// Strings pass through [`Builder::decrypt_string`] and streams through
    /// [`Builder::decrypt_stream`]; `builder` follows a stream's `/Length` written as a
    /// reference. Every other reference is kept as [`Object::Indirect`].
    ///
    /// # Errors
    ///
    /// Input that is not an object backtracks. Errors from `builder`'s decryption hooks, and
    /// from following a stream's `/Length`, propagate.
    pub(crate) fn parse<B>(input: &mut &BStr, builder: &B) -> ModalResult<Self>
    where
        B: Builder,
    {
        dispatch! {peek(any);
            b'n' => b"null".map(|_| Object::Null),
            b't' | b'f' => bool::extract.map(Object::Boolean),
            b'0'..=b'9' => alt((Reference::extract.map(Object::from), number)),
            b'+' | b'-' | b'.' => number,
            b'(' => builder.as_parser().map(|LiteralString(bytes)| Object::String(bytes)),
            b'/' => Name::extract.map(Object::from),
            b'<' => alt((
                |i: &mut &BStr| map_or_stream(i, builder),
                builder.as_parser().map(|HexadecimalString(bytes)| Object::String(bytes)),
            )),
            // `Object` sets `Build::FOLLOW` to `false`, so each item comes back through
            // this routine and a reference item is kept. The scan comes first: it bounds the
            // nesting, which the descent alone does not.
            b'[' => preceded(peek(Brackets::recognize), builder.as_parser().map(Object::Array)),
            _ => fail,
        }
        .parse_next(input)
    }
}

fn number(input: &mut &BStr) -> ModalResult<Object> {
    alt((
        f32::extract
            .with_taken()
            .verify_map(|(x, bytes)| bytes.contains(&b'.').then_some(x))
            .map(Object::from),
        i32::extract.map(Object::from),
    ))
    .parse_next(input)
}

fn map_or_stream<B>(input: &mut &BStr, builder: &B) -> ModalResult<Object>
where
    B: Builder,
{
    // Recognise the `<<...>>` block without fully parsing it, save the start position,
    // then peek past optional whitespace for the `stream` keyword. This lets us dispatch
    // to the right parser with a single parse of the dictionary bytes.
    let start = *input;
    // Use `RawDict::recognize` rather than `Map<Object>::recognize`: the latter defaults to
    // calling `extract` and discarding the result (expensive), while `RawDict::recognize`
    // delegates to `DoubleAngles::recognize`, which simply scans for the closing `>>`.
    RawDict::recognize(input)?;

    let is_stream = preceded(multicomment0, peek(b"stream"))
        .parse_next(input)
        .is_ok();

    *input = start;

    if is_stream {
        Stream::<Map<Object>>::build(input, builder).map(Object::Stream)
    } else {
        Map::<Object>::build(input, builder).map(Object::Dictionary)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use indoc::indoc;
    use rstest::rstest;

    use super::*;
    use crate::{extraction::ReferenceId, follow_refs::testing::XorBuilder};

    /// `depth` containers nested in each other, each opened by `open(level)` and closed by
    /// `close(level)`, the outermost at level 0.
    fn nested(
        depth: usize,
        open: fn(usize) -> &'static [u8],
        close: fn(usize) -> &'static [u8],
    ) -> Vec<u8> {
        let mut input = Vec::new();
        for level in 0..depth {
            input.extend_from_slice(open(level));
        }
        for level in (0..depth).rev() {
            input.extend_from_slice(close(level));
        }
        input
    }

    fn arrays(depth: usize) -> Vec<u8> {
        nested(depth, |_| b"[", |_| b"]")
    }

    fn dictionaries(depth: usize) -> Vec<u8> {
        nested(depth, |_| b"<</A ", |_| b">>")
    }

    fn alternating(depth: usize) -> Vec<u8> {
        nested(
            depth,
            |level| if level % 2 == 0 { b"[" } else { b"<</A " },
            |level| if level % 2 == 0 { b"]" } else { b">>" },
        )
    }

    #[test]
    fn arrays_nest_down_to_the_limit() {
        let input = arrays(64);
        let mut input = BStr::new(&input);

        Object::extract.parse_next(&mut input).unwrap();
        assert!(input.is_empty());
    }

    #[rstest]
    #[case::arrays_past_the_limit(arrays(65))]
    #[case::arrays(arrays(100_000))]
    #[case::dictionaries(dictionaries(100_000))]
    #[case::alternating(alternating(100_000))]
    fn deep_nesting_is_an_error(#[case] input: Vec<u8>) {
        assert!(Object::extract.parse_next(&mut BStr::new(&input)).is_err());
    }

    #[test]
    fn deep_nesting_is_an_error_when_built() {
        let input = arrays(100_000);
        let builder = XorBuilder::default();

        assert!(Object::build(&mut BStr::new(&input), &builder).is_err());
    }

    #[rstest]
    #[case((), Object::Null)]
    #[case(true, Object::Boolean(true))]
    #[case(42, Object::Integer(42))]
    #[case(-42.0, Object::Real(-42.0))]
    #[case("test".to_string(), Object::String("test".into()))]
    #[case(Name::from("test"), Object::Name([0x74, 0x65, 0x73, 0x74].into()))]
    #[case(vec![0, 0], Object::Array(vec![Object::Integer(0), Object::Integer(0)]))]
    fn into_object<T>(#[case] v: T, #[case] expected: Object)
    where
        T: Into<Object>,
    {
        assert_eq!(expected, v.into())
    }

    #[rstest]
    #[case(b"null", ())]
    #[case(b"1", 1i32)]
    #[case(b"1.0", 1.0f32)]
    #[case(b".5", 0.5f32)]
    #[case(b"-.5", -0.5f32)]
    #[case(b"[true 1]", vec![Object::Boolean(true), Object::Integer(1)])]
    #[case(b"(test)", "test")]
    #[case(b"/test", Name::from("test"))]
    #[case(
        indoc!{b"
            <<
            /bool true
            /int 1
            >>
        "},
        vec![("bool", Object::Boolean(true)), ("int", Object::Integer(1))].into_iter().collect::<Object>()
    )]
    #[case(b"0 0 R", Reference::<Object>::from((0, 0)))]
    #[case(
        b"<</bool true % a comment\n/int 1>>",
        vec![("bool", Object::Boolean(true)), ("int", Object::Integer(1))].into_iter().collect::<Object>()
    )]
    #[case(
        b"<</Length 1>>\n% data follows\nstream\n0\nendstream",
        Stream {
            content: b"0".into(),
            structured: (),
        }
    )]
    #[case(
        indoc!{b"
            <</Length 1>>stream
            0
            endstream
        "},
        Stream {
            content: b"0".into(),
            structured: (),
        }
    )]
    #[case(
        indoc!{b"
            <</Length 1/Test (test)>>stream
            0
            endstream
        "},
        Stream::<Map<Object>> {
            content: b"0".into(),
            structured: vec![
                (Name::from("Test"), Object::from("test"))
            ].into_iter().collect(),
        }
    )]
    fn parse_object(#[case] input: &[u8], #[case] expected: impl Into<Object>) {
        let expected: Object = expected.into();
        let result = Object::extract.parse_next(&mut input.into()).unwrap();

        assert_eq!(expected, result);
    }

    fn xored(text: &[u8]) -> Object {
        Object::String(XorBuilder::xor(text))
    }

    fn dictionary(entries: impl IntoIterator<Item = (&'static str, Object)>) -> Object {
        entries.into_iter().collect()
    }

    #[rstest]
    #[case::string(b"(abc)", xored(b"abc"))]
    #[case::hexadecimal(b"<616263>", xored(b"abc"))]
    #[case::array(
        b"[(abc) <616263> 1 9 0 R /abc]",
        Object::Array(vec![
            xored(b"abc"),
            xored(b"abc"),
            Object::Integer(1),
            Object::Indirect((9, 0).into()),
            Object::Name("abc".into()),
        ])
    )]
    #[case::dictionary(
        b"<</S (abc) /N /abc /I 1.5 /R 9 0 R /D <</S <616263> /A [(abc)]>>>>",
        dictionary([
            ("S", xored(b"abc")),
            ("N", Object::Name("abc".into())),
            ("I", Object::Real(1.5)),
            ("R", Object::Indirect((9, 0).into())),
            (
                "D",
                dictionary([("S", xored(b"abc")), ("A", Object::Array(vec![xored(b"abc")]))]),
            ),
        ])
    )]
    fn built_strings_pass_through_decrypt_string(#[case] input: &[u8], #[case] expected: Object) {
        let builder = XorBuilder::default();
        let built = Object::build(&mut input.into(), &builder).unwrap();
        assert_eq!(built, expected);
    }

    /// The unit builder of `extract` cannot follow `/Length 5 0 R`; a builder that knows
    /// object 5 can.
    #[test]
    fn indirect_length_builds_but_does_not_extract() {
        let input = b"<</Length 5 0 R /K (k)>>stream\nabc\nendstream".as_slice();
        let builder: HashMap<ReferenceId, &BStr> =
            [((5, 0).into(), b"5 0 obj\n3\nendobj".as_slice().into())].into();

        let built = Object::build(&mut input.into(), &builder).unwrap();
        assert_eq!(
            built,
            Object::Stream(Stream {
                structured: [(Name::from("K"), Object::from("k"))].into(),
                content: b"abc".into(),
            })
        );
        assert!(Object::extract.parse_next(&mut input.into()).is_err());
    }
}
