//! The computations of the Standard security handler (ISO 32000-2, 7.6.3 and
//! 7.6.4), for revisions 2 to 4: the file key, the user password check, the
//! per-object key, and RC4 and AES-128-CBC decryption.
//!
//! Pure functions over byte slices: they know nothing of documents or
//! builders. They are the only place that touches the `md-5`, `rc4`, `aes`
//! and `cbc` crates.

use winnow::error::{ContextError, ErrMode, StrContext};

mod decrypt;
mod key;

pub(crate) use decrypt::{decrypt_aes, decrypt_rc4};
pub(crate) use key::{authenticates, file_key, object_key, PADDING};

/// The error for a key the ciphers refuse, which no retry can mend.
fn invalid_key() -> ErrMode<ContextError> {
    let mut error = ContextError::new();
    error.push(StrContext::Label("invalid encryption key length"));
    ErrMode::Cut(error)
}
