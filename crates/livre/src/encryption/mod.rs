//! The Standard security handler (ISO 32000-2, 7.6.3 and 7.6.4), for
//! revisions 2 to 4.
//!
//! [`EncryptionDictionary`] is the trailer's `/Encrypt` as written;
//! [`Encryption`] is what an opened document needs to decrypt, built from it
//! by the checks that decide whether livre supports the document.
//!
//! Below them, `key` and `decrypt` are pure functions over byte slices: the
//! file key, the user password check, the per-object key, and RC4 and
//! AES-128-CBC decryption. They know nothing of documents or builders, and,
//! outside tests, are the only place that touches the `md-5`, `rc4`, `aes`
//! and `cbc` crates.

use winnow::error::{ContextError, ErrMode, StrContext};

mod decrypt;
mod dictionary;
mod key;
mod permissions;
mod state;
#[cfg(test)]
pub(crate) mod testing;

pub use dictionary::{CryptFilterDictionary, CryptFilterMethod, EncryptionDictionary};
pub use permissions::Permissions;
pub(crate) use state::Encryption;
#[cfg(test)]
pub(crate) use state::Method;

use decrypt::{decrypt_aes, decrypt_rc4};
use key::{authenticates, file_key, object_key, Revision};

/// The error for a key the ciphers refuse, which no retry can mend.
fn invalid_key() -> ErrMode<ContextError> {
    let mut error = ContextError::new();
    error.push(StrContext::Label("invalid encryption key length"));
    ErrMode::Cut(error)
}
