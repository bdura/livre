use std::borrow::Cow;

use winnow::{
    error::{ContextError, ErrMode},
    BStr, ModalResult, Parser,
};

use crate::extraction::{Name, Reference};

use super::Build;

/// Trait that can follow references.
///
/// A `Builder` holds every information to follow references and extract indirect objects.
/// It usually involves a mapping between [`ReferenceId`](crate::extraction::ReferenceId)s
/// and their locations within the input file.
pub trait Builder: Sized {
    /// Build an object from the input. Direct analogue to the
    /// [`extract`](crate::extraction::extract) function.
    fn build<T>(&self, input: &mut &BStr) -> ModalResult<T>
    where
        T: Build,
    {
        T::build(input, self)
    }

    /// Follow a reference and extract it directly.
    ///
    /// This method checks that the reference is known to the builder, and returns a parsing error
    /// if that is not the case, where ISO 32000-2, 7.3.10, treats a reference to an undefined
    /// object as `null`. It includes the mechanism to extract a *indirect object*.
    ///
    /// This method is usually the one that is used in practice.
    fn build_reference<T>(&self, reference: Reference<T>) -> ModalResult<T>
    where
        T: Build;

    /// Decrypt the raw content of a stream, before its filters run.
    ///
    /// `bytes` are exactly the stream's `/Length` bytes, as written in the file. The stream
    /// parser does not call this hook:
    ///
    /// - for a cross-reference stream (ISO 32000-2, 7.5.8.2);
    /// - for a stream whose `/Crypt` filter has no `/Name`, or names `/Identity` (7.4.10
    ///   and Table 26), which leaves it as written;
    /// - on the [`Extract`](crate::extraction::Extract) path, which has no builder.
    ///
    /// The default returns `bytes` unchanged and borrowed, which is right for an unencrypted
    /// document.
    ///
    /// # Errors
    ///
    /// An `Err` fails the whole stream.
    fn decrypt_stream<'a>(
        &self,
        bytes: &'a [u8],
        stream: StreamCrypt<'_>,
    ) -> ModalResult<Cow<'a, [u8]>> {
        let _ = stream;
        Ok(Cow::Borrowed(bytes))
    }

    /// Decrypt a string, after its escapes or hexadecimal digits are decoded.
    ///
    /// [`Build`] calls it for [`LiteralString`](crate::extraction::LiteralString),
    /// [`HexadecimalString`](crate::extraction::HexadecimalString) and
    /// [`PDFString`](crate::extraction::PDFString). Strings read with
    /// [`Extract`](crate::extraction::Extract), such as those of a content stream, never reach
    /// it.
    ///
    /// The default returns `bytes` unchanged, which is right for an unencrypted document.
    ///
    /// # Errors
    ///
    /// An `Err` fails the string, and with it the object holding it.
    fn decrypt_string(&self, bytes: Vec<u8>) -> ModalResult<Vec<u8>> {
        Ok(bytes)
    }
}

/// What a stream's dictionary says about its own encryption, as handed to
/// [`Builder::decrypt_stream`].
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct StreamCrypt<'a> {
    /// The `/Name` of the stream's `/Crypt` filter, unless it is `/Identity` or absent.
    pub filter: Option<&'a Name>,
    /// Whether the stream's `/Type` is `/Metadata`.
    pub metadata: bool,
}

/// The unit type is a context-less builder, making `().as_parser` somewhat equivalent to
/// `extact`: it will simply error if there is any reference to instantiate.
impl Builder for () {
    fn build_reference<T>(&self, _: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        Err(ErrMode::Backtrack(ContextError::new()))
    }
}

/// Extension trait for the [`Builder`] trait, declaring the `as_parser` method.
///
/// With this trait in scope, any builder can become a parser. The `as_parser` method takes a
/// shared reference to self, so you can re-use it multiple times.
///
/// This is not added to the `Builder` trait directly, to keep it object-safe.
pub trait BuilderParser: Sized {
    fn as_parser(&self) -> LivreBuilder<'_, Self> {
        LivreBuilder(self)
    }
}

/// Actual implementation of the [`BuilderParser`] trait on [`Builder`].
impl<B> BuilderParser for B where B: Builder {}

/// `LivreBuilder` wraps a generic [`Builder`] type to make it implement [winnow's `Parser`](Parser) trait.
/// You should not have to create this type yourself. Instead, call [`as_parser`](BuilderParser::as_parser)
/// on the builder.
///
/// `LivreBuilder` merely defers parsing to the wrapped builder. Its value is in making it
/// compatible with the rest of the [`winnow`] ecosystem.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct LivreBuilder<'b, B>(&'b B);

impl<T, B> Parser<&BStr, T, ErrMode<ContextError>> for LivreBuilder<'_, B>
where
    B: Builder,
    T: Build,
{
    fn parse_next(&mut self, input: &mut &BStr) -> ModalResult<T, ContextError> {
        self.0.build(input)
    }
}
