use thiserror::Error;
use winnow::error::{ContextError, ErrMode};

use crate::content::ContentError;

/// Any error livre returns, as one type that implements [`std::error::Error`].
///
/// The parsing functions return winnow's `ModalResult`, whose error does not. It converts
/// into this type, so `?` works on both in a function that returns [`Result`].
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The document, or an object followed from it, could not be parsed.
    // winnow's `Display` is nearly empty; `Debug` at least names the failing context.
    #[error("could not parse the PDF: {0:?}")]
    Parse(ErrMode<ContextError>),
    /// A page's content stream stops making sense at `offset`, a byte offset into the
    /// decoded content: what follows is not an operator livre can read.
    #[error("could not parse the content stream past byte {offset}: {error:?}")]
    Operators {
        /// Where the unreadable operator starts, operands included.
        offset: usize,
        /// The parsing error it raised.
        error: ErrMode<ContextError>,
    },
    /// The document is encrypted (its trailer has an `/Encrypt` entry). Livre does not decrypt,
    /// so its streams and strings cannot be read.
    #[error("the document is encrypted, which livre does not support")]
    Encrypted,
    /// The operators were read, but do not form valid text objects.
    #[error(transparent)]
    Content(#[from] ContentError),
}

impl From<ErrMode<ContextError>> for Error {
    fn from(error: ErrMode<ContextError>) -> Self {
        Self::Parse(error)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
