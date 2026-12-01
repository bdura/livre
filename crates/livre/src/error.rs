use thiserror::Error;
use winnow::error::{ContextError, ErrMode};

use crate::{content::ContentError, extraction::Name};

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
    /// The document is encrypted (its trailer has an `/Encrypt` entry) in a way livre cannot
    /// decrypt; the [`EncryptionError`] says why.
    #[error("the document is encrypted: {0}")]
    Encrypted(EncryptionError),
    /// The operators were read, but do not form valid text objects.
    #[error(transparent)]
    Content(#[from] ContentError),
}

/// Why livre cannot decrypt a document.
///
/// Livre decrypts documents protected by the `/Standard` security handler, versions 1, 2 and 4,
/// whose user password is empty. A malformed encryption dictionary is not one of these
/// reasons but an [`Error::Parse`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum EncryptionError {
    /// The encryption dictionary's `/Filter` names a security handler other than `/Standard`,
    /// such as a public-key handler (ISO 32000-2, 7.6.5).
    #[error("the security handler /{0} is not supported (only /Standard is)")]
    UnsupportedHandler(Name),
    /// The pair of `/V` (the algorithm) and `/R` (the revision of the Standard handler) is not
    /// one livre reads.
    #[error(
        "version {version}, revision {revision} of the Standard security handler is not \
         supported (livre reads versions 1, 2 and 4)"
    )]
    UnsupportedVersion {
        /// The dictionary's `/V`.
        version: i64,
        /// The dictionary's `/R`.
        revision: i64,
    },
    /// A crypt filter uses a method (`/CFM`) livre does not implement.
    #[error("the crypt filter method /{0} is not supported")]
    UnsupportedCryptFilter(Name),
    /// The empty user password does not open the document, and livre cannot take another.
    #[error("the document needs a password, which livre cannot take")]
    PasswordRequired,
}

impl From<ErrMode<ContextError>> for Error {
    fn from(error: ErrMode<ContextError>) -> Self {
        Self::Parse(error)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
