use std::{borrow::Cow, fmt::Debug};

use winnow::{
    ascii::line_ending,
    combinator::{delimited, trace},
    error::{ContextError, ErrMode},
    token::take,
    BStr, ModalResult, Parser,
};

use crate::{
    extraction::{extract, multicomment0, Extract, FromRawDict},
    filtering::{Crypt, DecodeParms, Filter, Filtering},
    follow_refs::{Build, BuildFromRawDict, Builder, BuilderParser, StreamCrypt},
};

use super::{MaybeArray, Nil, RawDict};

/// The `StreamConfig` contains everything needed to read the stream content, starting with the
/// `length` of the encoded content, and the filters that should be apply for decoding.
///
/// The full stream dictionary is represented by the [`StreamDict`] instance.
///
/// Reading the content is two steps, so that a stream can be decrypted in between: take the
/// `/Length` bytes, then run the filters.
#[derive(Debug, PartialEq, Eq)]
pub struct StreamConfig {
    length: usize,
    /// Applied in order, each carrying its `/DecodeParms` entry.
    filters: Vec<Filter>,
}

/// The keys as written: `/Filter` and `/DecodeParms` are still parallel here.
#[derive(FromRawDict, BuildFromRawDict)]
struct StreamKeys {
    length: usize,
    #[livre(from = MaybeArray<Filter>, default)]
    filter: Vec<Filter>,
    /// `None` where an array entry is `null`.
    #[livre(from = MaybeArray<Option<DecodeParms>>, default)]
    decode_parms: Vec<Option<DecodeParms>>,
}

impl TryFrom<StreamKeys> for StreamConfig {
    type Error = ErrMode<ContextError>;

    /// Pair each filter with its `/DecodeParms` entry.
    ///
    /// The two arrays may differ in length, which is tolerated: a missing entry
    /// means no parameters, extra entries are dropped without being validated.
    /// The mismatch is logged only when `/DecodeParms` is present, since an
    /// absent one is the usual way to give no filter parameters.
    ///
    /// Invalid parameters for their filter are an [`ErrMode::Cut`].
    fn try_from(keys: StreamKeys) -> Result<Self, Self::Error> {
        let StreamKeys {
            length,
            filter,
            decode_parms,
        } = keys;

        if filter.len() != decode_parms.len() && !decode_parms.is_empty() {
            tracing::warn!(
                filters = filter.len(),
                decode_parms = decode_parms.len(),
                "/DecodeParms does not match /Filter in length"
            );
        }

        let mut params = decode_parms.into_iter();
        let filters = filter
            .into_iter()
            .map(|filter| match params.next().flatten() {
                Some(p) => filter
                    .with_params(p)
                    .map_err(|()| ErrMode::Cut(ContextError::new())),
                None => Ok(filter),
            })
            .collect::<Result<_, _>>()?;

        Ok(Self { length, filters })
    }
}

impl<'de> FromRawDict<'de> for StreamConfig {
    fn from_raw_dict(dict: &mut RawDict<'de>) -> ModalResult<Self> {
        StreamKeys::from_raw_dict(dict)?.try_into()
    }
}

impl BuildFromRawDict for StreamConfig {
    fn build_from_raw_dict<B>(dict: &mut RawDict<'_>, builder: &B) -> ModalResult<Self>
    where
        B: Builder,
    {
        StreamKeys::build_from_raw_dict(dict, builder)?.try_into()
    }
}

impl StreamConfig {
    /// The stream's `/Crypt` filter, if it has one.
    ///
    /// ISO 32000-2, 7.4.10, puts it first in `/Filter`; the first one found is taken wherever it
    /// stands.
    pub(crate) fn crypt_filter(&self) -> Option<&Crypt> {
        self.filters.iter().find_map(|filter| match filter {
            Filter::Crypt(crypt) => Some(crypt),
            _ => None,
        })
    }

    /// Take the `stream … endstream` block and return the `/Length` bytes it holds, as written.
    fn take_content<'i>(&self, input: &mut &'i BStr) -> ModalResult<&'i [u8]> {
        trace(
            "livre-stream-content",
            delimited(
                (multicomment0, b"stream", line_ending),
                take(self.length),
                (multicomment0, b"endstream"),
            ),
        )
        .parse_next(input)
    }

    /// Run the filters over `content` in order.
    ///
    /// Without filters, `content` is copied once; otherwise the first filter reads it in place.
    /// A filter that fails is an [`ErrMode::Cut`].
    fn decode(&self, content: Cow<'_, [u8]>) -> ModalResult<Vec<u8>> {
        let mut decoded = content;
        for filter in &self.filters {
            decoded = filter
                .decode(&decoded)
                .map(Cow::Owned)
                .map_err(|_| ErrMode::Cut(ContextError::new()))?;
        }
        Ok(decoded.into_owned())
    }
}

/// Represents the dictionary part of the stream. A PDF stream is made of two parts:
///
/// 1. A dictionary that contains stream-specific properties (e.g. length of the encoded content,
///    filters, etc)
/// 2. The encoded stream content itself. You'll need the former to extract it, in particular the
///    `length` field.
///
/// In Livre, `StreamDict<T>` is a generic container for the former.
#[derive(Debug, PartialEq, Eq, FromRawDict, BuildFromRawDict)]
struct StreamDict<T> {
    #[livre(flatten)]
    config: StreamConfig,
    #[livre(flatten)]
    structured: T,
}

/// A PDF object that stores arbitrary content, as well as some (optional) structured data.
///
/// PDF streams can be used to:
///
/// - store page content (any dictionary field may contain point to an indirect object)
/// - store cross-references (the entries of ISO 32000-2, Table 17, are direct objects; trailer
///   entries such as `/Root` are references)
///
/// In Livre, PDF-specific structured properties are considered implementation details, and an
/// extracted stream only contains what you need, that is:
///
/// - the structured data, if any
/// - the actual, decoded content
#[derive(PartialEq, Clone)]
pub struct Stream<T> {
    pub structured: T,
    pub content: Vec<u8>,
}

impl<T> Debug for Stream<T>
where
    T: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let utfish = String::from_utf8_lossy(&self.content[..100.min(self.content.len())]);

        f.debug_struct("Stream")
            .field("structured", &self.structured)
            .field("content", &utfish)
            .finish()
    }
}

impl<T> Stream<T> {
    /// Parses a stream, turning its raw dictionary into a [`StreamDict`] with `read_dict`.
    ///
    /// `Extract` and `Build` differ in that step, and in `decrypter`: the builder whose
    /// [`decrypt_stream`](Builder::decrypt_stream) runs on the raw content before the filters,
    /// `None` on the `Extract` path. The `livre-stream` trace and the content extraction are
    /// shared here.
    fn parse_with<'de, B>(
        input: &mut &'de BStr,
        // `FnMut`, not `FnOnce`: `trace` needs a parser it can call repeatedly.
        mut read_dict: impl FnMut(&mut RawDict<'de>) -> ModalResult<StreamDict<T>>,
        decrypter: Option<&B>,
    ) -> ModalResult<Self>
    where
        B: Builder,
    {
        trace("livre-stream", move |i: &mut &'de BStr| {
            let mut dict: RawDict = extract(i)?;
            // Read before `read_dict`, which may pop `/Type` for `T`.
            let is_type = |name: &[u8]| {
                dict.get(b"Type".as_slice())
                    .is_some_and(|kind| kind.is_name(name))
            };
            // ISO 32000-2, 7.5.8.2: a cross-reference stream is never encrypted.
            let decrypter = decrypter.filter(|_| !is_type(b"XRef"));
            let metadata = decrypter.is_some() && is_type(b"Metadata");
            let StreamDict { config, structured } = read_dict(&mut dict)?;

            let crypt_filter = config.crypt_filter();
            // ISO 32000-2, 7.4.10: a `/Crypt` filter without `/Name` is `/Identity`, which
            // leaves the stream as written.
            let decrypter = decrypter.filter(|_| crypt_filter.is_none_or(|c| c.name().is_some()));
            let crypt = StreamCrypt {
                filter: crypt_filter.and_then(Crypt::name),
                metadata,
            };

            let raw = config.take_content(i)?;
            let content = match decrypter {
                Some(builder) => builder.decrypt_stream(raw, crypt)?,
                None => Cow::Borrowed(raw),
            };
            let content = config.decode(content)?;

            Ok(Self {
                structured,
                content,
            })
        })
        .parse_next(input)
    }
}

impl<'de, T> Extract<'de> for Stream<T>
where
    T: FromRawDict<'de>,
{
    fn extract(input: &mut &'de BStr) -> ModalResult<Self> {
        Self::parse_with(input, StreamDict::from_raw_dict, None::<&()>)
    }
}

impl<T> Build for Stream<T>
where
    T: BuildFromRawDict,
{
    fn build<B>(input: &mut &BStr, builder: &B) -> ModalResult<Self>
    where
        B: Builder,
    {
        Self::parse_with(
            input,
            |dict| StreamDict::build_from_raw_dict(dict, builder),
            Some(builder),
        )
    }
}

impl Extract<'_> for Stream<()> {
    fn extract(input: &mut &'_ BStr) -> ModalResult<Self> {
        let Stream {
            structured: Nil,
            content,
        } = extract(input)?;

        Ok(Self {
            structured: (),
            content,
        })
    }
}

impl Build for Stream<()> {
    fn build<B>(input: &mut &BStr, builder: &B) -> ModalResult<Self>
    where
        B: Builder,
    {
        let Stream {
            structured: Nil,
            content,
        } = builder.as_parser().parse_next(input)?;

        Ok(Self {
            structured: (),
            content,
        })
    }
}

#[cfg(test)]
mod tests {

    use std::{collections::HashMap, fmt::Debug, io::Write};

    use flate2::{write::ZlibEncoder, Compression};
    use indoc::indoc;
    use rstest::rstest;

    use crate::{
        extraction::{extract, Name, ReferenceId},
        filtering::{FlateDecode, FlateParams},
        follow_refs::testing::XorBuilder,
    };

    use super::*;

    /// A `/FlateDecode` filter per entry of `decode_parms`, each with that entry attached.
    fn flate_config(length: usize, decode_parms: Vec<Option<DecodeParms>>) -> StreamConfig {
        // An absent `/DecodeParms` still means one filter.
        let decode_parms = if decode_parms.is_empty() {
            vec![None]
        } else {
            decode_parms
        };
        let filters = decode_parms
            .into_iter()
            .map(|params| {
                let filter = Filter::FlateDecode(FlateDecode::default());
                match params {
                    Some(p) => filter.with_params(p).unwrap(),
                    None => filter,
                }
            })
            .collect();
        StreamConfig { length, filters }
    }

    fn params(predictor: u8, columns: usize) -> DecodeParms {
        DecodeParms {
            name: None,
            flate: FlateParams {
                predictor,
                colors: 1,
                bits_per_component: 8,
                columns,
            },
        }
    }

    fn crypt(name: Option<&str>) -> Filter {
        Filter::Crypt(Crypt {
            name: name.map(Name::from),
        })
    }

    #[rstest]
    #[case(b"<</Length 2/SomeOtherKey/Test>>", StreamConfig{length: 2, filters: vec![]})]
    #[case(b"<</Length 42>>", StreamConfig{length: 42, filters: vec![]})]
    #[case(b"<<  /SomeRandomKey (some text...)/Length 42>>", StreamConfig{length: 42, filters: vec![]})]
    #[case(b"<</Length 3/Filter/FlateDecode>>", flate_config(3, vec![]))]
    #[case(
        b"<</Length 3/Filter /FlateDecode /DecodeParms <</Predictor 12/Columns 4>>>>",
        flate_config(3, vec![Some(params(12, 4))]),
    )]
    #[case(
        b"<</Length 3/Filter [/FlateDecode /FlateDecode] /DecodeParms [null <</Columns 5>>]>>",
        StreamConfig {
            length: 3,
            filters: vec![Filter::FlateDecode(FlateDecode::default()); 2],
        },
    )]
    #[case(
        b"<</Length 3/Filter/FlateDecode/DecodeParms<</EarlyChange 0/Predictor 2/Columns 3>>>>",
        flate_config(3, vec![Some(params(2, 3))]),
    )]
    #[case(
        b"<</Length 3/Filter /FlateDecode /DecodeParms <</Predictor 0>>>>",
        StreamConfig {
            length: 3,
            filters: vec![Filter::FlateDecode(FlateDecode::default())],
        },
    )]
    // `/DecodeParms` shorter than `/Filter`: the second filter has no parameters.
    #[case(
        b"<</Length 3/Filter [/FlateDecode /FlateDecode] /DecodeParms <</Predictor 12/Columns 4>>>>",
        StreamConfig {
            length: 3,
            filters: vec![
                Filter::FlateDecode(FlateDecode::default()).with_params(params(12, 4)).unwrap(),
                Filter::FlateDecode(FlateDecode::default()),
            ],
        },
    )]
    // `/DecodeParms` longer than `/Filter`: the extra entry is not validated.
    #[case(
        b"<</Length 3/Filter /FlateDecode /DecodeParms [null <</Predictor 99>>]>>",
        StreamConfig {
            length: 3,
            filters: vec![Filter::FlateDecode(FlateDecode::default())],
        },
    )]
    #[case::crypt(
        b"<</Length 3/Filter /Crypt>>",
        StreamConfig { length: 3, filters: vec![crypt(None)] },
    )]
    #[case::crypt_identity(
        b"<</Length 3/Filter /Crypt /DecodeParms <</Name /Identity>>>>",
        StreamConfig { length: 3, filters: vec![crypt(Some("Identity"))] },
    )]
    // Each filter keeps its own entry: no `/Name` on Flate, no predictor on Crypt.
    #[case::crypt_then_flate(
        b"<</Length 3/Filter [/Crypt /FlateDecode] /DecodeParms [<</Name /StdCF>> <</Predictor 12/Columns 4>>]>>",
        StreamConfig {
            length: 3,
            filters: vec![
                crypt(Some("StdCF")),
                Filter::FlateDecode(FlateDecode::default()).with_params(params(12, 4)).unwrap(),
            ],
        },
    )]
    fn stream_config(#[case] input: &[u8], #[case] expected: StreamConfig) {
        let result = extract(&mut input.as_ref()).unwrap();
        assert_eq!(expected, result);
    }

    #[test]
    fn invalid_decode_parms_cut() {
        let input = b"<</Length 3/Filter/FlateDecode/DecodeParms<</Predictor 99>>>>";
        let result: ModalResult<StreamConfig> = extract(&mut input.as_slice().as_ref());
        assert!(matches!(result, Err(ErrMode::Cut(_))), "{result:?}");
    }

    /// Two 4-byte rows, PNG-Up predicted, then zlib-compressed.
    fn png_up_rows() -> (Vec<u8>, Vec<u8>) {
        let raw = vec![1, 2, 3, 4, 2, 3, 4, 5];
        let predicted = [2, 1, 2, 3, 4, 2, 1, 1, 1, 1];

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&predicted).unwrap();

        (encoder.finish().unwrap(), raw)
    }

    fn predicted_stream(decode_parms: &str) -> (Vec<u8>, Vec<u8>) {
        let (compressed, raw) = png_up_rows();

        let mut input = format!(
            "<</Length {}/Filter/FlateDecode/DecodeParms{decode_parms}>>stream\n",
            compressed.len()
        )
        .into_bytes();
        input.extend_from_slice(&compressed);
        input.extend_from_slice(b"\nendstream\n");

        (input, raw)
    }

    #[test]
    fn stream_undoes_predictor() {
        let (input, raw) = predicted_stream("<</Predictor 12/Columns 4>>");

        let Stream { content, .. }: Stream<()> = extract(&mut input.as_slice().as_ref()).unwrap();

        assert_eq!(raw, content);
    }

    #[test]
    fn stream_undoes_predictor_behind_reference() {
        let (input, raw) = predicted_stream(" 5 0 R");

        let mut builder: HashMap<ReferenceId, &BStr> = HashMap::new();
        builder.insert(
            ReferenceId::first(5),
            b"5 0 obj\n<</Predictor 12/Columns 4>>\nendobj"
                .as_slice()
                .as_ref(),
        );

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(raw, content);
    }

    #[test]
    fn stream_length_behind_reference() {
        let input = b"<</Length 5 0 R>>stream\n0123456789\nendstream\n";

        let mut builder: HashMap<ReferenceId, &BStr> = HashMap::new();
        builder.insert(
            ReferenceId::first(5),
            b"5 0 obj\n10\nendobj".as_slice().as_ref(),
        );

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(b"0123456789", content.as_slice());
    }

    /// Without a builder the reference cannot be followed, and must not be misread as the
    /// integer it starts with.
    #[test]
    fn stream_length_reference_without_builder_fails() {
        let input = b"<</Length 10 0 R>>stream\n0123456789\nendstream\n";

        let result: ModalResult<Stream<()>> = extract(&mut input.as_slice().as_ref());

        assert!(result.is_err(), "{result:?}");
    }

    /// A stream whose dictionary is `<<{entries}/Length …>>` and whose content is `content`.
    fn raw_stream(entries: &str, content: &[u8]) -> Vec<u8> {
        let mut input = format!("<<{entries}/Length {}>>stream\n", content.len()).into_bytes();
        input.extend_from_slice(content);
        input.extend_from_slice(b"\nendstream\n");
        input
    }

    #[test]
    fn build_decrypts_an_unfiltered_stream() {
        let input = raw_stream("", b"0123456789");
        let builder = XorBuilder::default();

        let built: Stream<()> = Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();
        let extracted: Stream<()> = extract(&mut input.as_slice().as_ref()).unwrap();

        assert_eq!(built.content, XorBuilder::xor(b"0123456789"));
        assert_eq!(extracted.content, b"0123456789");
    }

    #[test]
    fn build_decrypts_before_the_filters() {
        let (compressed, raw) = png_up_rows();
        let input = raw_stream(
            "/Filter/FlateDecode/DecodeParms<</Predictor 12/Columns 4>>",
            &XorBuilder::xor(&compressed),
        );
        let builder = XorBuilder::default();

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(content, raw);
        assert_eq!(
            builder.streams.borrow()[0].bytes,
            XorBuilder::xor(&compressed)
        );
    }

    #[test]
    fn build_does_not_decrypt_a_cross_reference_stream() {
        let input = raw_stream("/Type/XRef", b"0123456789");
        let builder = XorBuilder::default();

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(content, b"0123456789");
        assert!(builder.streams.borrow().is_empty());
    }

    #[rstest]
    #[case::metadata("/Type/Metadata", true)]
    #[case::untyped("", false)]
    #[case::other_type("/Type/XObject", false)]
    #[case::metadata_subtype("/Subtype/Metadata", false)]
    fn build_tells_the_hook_about_metadata(#[case] entries: &str, #[case] metadata: bool) {
        let input = raw_stream(entries, b"0");
        let builder = XorBuilder::default();

        let _: Stream<()> = Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        let streams = builder.streams.borrow();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].metadata, metadata);
        assert_eq!(streams[0].filter, None);
    }

    /// `/Crypt` passes bytes through on the `Extract` path, which has no decryption.
    #[test]
    fn crypt_stream_extracts_unchanged() {
        let input = raw_stream("/Filter/Crypt", b"0123456789");

        let Stream { content, .. }: Stream<()> = extract(&mut input.as_slice().as_ref()).unwrap();

        assert_eq!(content, b"0123456789");
    }

    #[rstest]
    #[case::unnamed("/Filter/Crypt")]
    #[case::identity("/Filter/Crypt/DecodeParms<</Name/Identity>>")]
    fn build_does_not_decrypt_an_identity_crypt_filter(#[case] entries: &str) {
        let input = raw_stream(entries, b"0123456789");
        let builder = XorBuilder::default();

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(content, b"0123456789");
        assert!(builder.streams.borrow().is_empty());
    }

    #[test]
    fn build_hands_the_crypt_filter_name_to_the_hook() {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"0123456789").unwrap();
        let compressed = encoder.finish().unwrap();
        let input = raw_stream(
            "/Filter[/Crypt/FlateDecode]/DecodeParms[<</Name/StdCF>> null]",
            &XorBuilder::xor(&compressed),
        );
        let builder = XorBuilder::default();

        let Stream { content, .. }: Stream<()> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(content, b"0123456789");
        assert_eq!(builder.streams.borrow()[0].filter, Some("StdCF".into()));
    }

    /// `/Type` is read without being taken: the structured part still sees it.
    #[derive(Debug, PartialEq, BuildFromRawDict)]
    struct Typed {
        r#type: Name,
    }

    #[test]
    fn build_leaves_type_to_the_structured_part() {
        let input = raw_stream("/Type/Metadata", b"0");
        let builder = XorBuilder::default();

        let Stream { structured, .. }: Stream<Typed> =
            Stream::build(&mut input.as_slice().as_ref(), &builder).unwrap();

        assert_eq!(structured.r#type, b"Metadata".into());
        assert!(builder.streams.borrow()[0].metadata);
    }

    #[derive(Debug, PartialEq, FromRawDict)]
    struct TestStruct {
        test: bool,
    }

    #[rstest]
    #[case(
        indoc! {b"
            <</Length 10/Test true>> stream
            0123456789
            endstream
        "},
        b"0123456789",
        TestStruct {test: true},
    )]
    #[case(
        indoc! {b"
            <</Length 1/Test false /Test2 false>>stream
            0
            endstream
        "},
        b"0",
        TestStruct { test: false},
    )]
    #[case(b"<</Length 1/Test true/Test2 false>>stream\n0\nendstream", b"0", Nil)]
    #[case(b"<</Length 1/Test false/Root true>>stream\n0\nendstream", b"0", Nil)]
    #[case(
        b"<</Length 1/Test true>> % data follows\nstream\n0\n% end\nendstream",
        b"0",
        TestStruct { test: true },
    )]
    #[case(
        b"<</Length 10/Test/Test>> stream\n0123456789\nendstream\n",
        b"0123456789",
        Nil
    )]
    #[case(
        b"<</Length 10/Test/Test>> stream\n0123456789\nendstream\n",
        b"0123456789",
        Nil
    )]
    fn stream<'de, T>(
        #[case] input: &'de [u8],
        #[case] expected_stream: &'static [u8],
        #[case] expected_structured: T,
    ) where
        T: FromRawDict<'de> + Debug + PartialEq,
    {
        let Stream {
            content,
            structured,
        } = extract(&mut input.as_ref()).unwrap();

        assert_eq!(expected_stream, content);
        assert_eq!(expected_structured, structured);
    }
}
