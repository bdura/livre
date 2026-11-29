//! What decrypting an opened document needs, and the checks that open it.

use std::{borrow::Cow, fmt};

use winnow::{
    error::{ContextError, ErrMode, StrContext},
    ModalResult,
};

use super::{authenticates, decrypt_aes, decrypt_rc4, file_key, object_key, EncryptionDictionary};
use crate::{
    extraction::{Id, PDFString, ReferenceId},
    EncryptionError, Error,
};

/// How a string or a stream is decrypted, once its object key is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Only crypt filters, from version 4, choose `Identity` or `Aes128`; they are not read yet.
#[allow(dead_code)]
enum Method {
    /// Left as is.
    Identity,
    /// RC4 with the object key (Algorithm 1).
    Rc4,
    /// AES-128-CBC with the object key (Algorithm 1), lenient on malformed data.
    Aes128,
}

impl Method {
    /// Decrypt `bytes`, those of the indirect object `id`, with `file_key`.
    fn decrypt(self, file_key: &[u8], id: ReferenceId, bytes: &mut Vec<u8>) -> ModalResult<()> {
        match self {
            Self::Identity => Ok(()),
            Self::Rc4 => decrypt_rc4(&object_key(file_key, id, false), bytes),
            Self::Aes128 => decrypt_aes(&object_key(file_key, id, true), bytes),
        }
    }
}

/// The decryption state of a document the empty user password opens: its file key and the
/// method for its streams and for its strings (ISO 32000-2, 7.6).
///
/// Built by [`Encryption::open`] only, so holding one means the document authenticated.
/// `Debug` does not print the key.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Encryption {
    key: Vec<u8>,
    streams: Method,
    strings: Method,
}

impl fmt::Debug for Encryption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encryption")
            .field("streams", &self.streams)
            .field("strings", &self.strings)
            .finish_non_exhaustive()
    }
}

impl Encryption {
    /// Check that livre can decrypt the document described by `dictionary` and `id`, its
    /// trailer's `/ID`, then derive its key and authenticate the empty user password.
    ///
    /// # Errors
    ///
    /// In this order: [`EncryptionError::UnsupportedHandler`] unless `/Filter` is `Standard`;
    /// [`EncryptionError::UnsupportedVersion`] unless `/V` and `/R` are 1 or 2, and 2 or 3;
    /// [`Error::Parse`] if `/R`, `/O`, `/U`, `/P` or `/ID` is missing, if `/O` or `/U` is
    /// shorter than 32 bytes, or if `/Length` is not 40 to 128 bits;
    /// [`EncryptionError::PasswordRequired`] if the empty password does not authenticate.
    pub(crate) fn open(dictionary: &EncryptionDictionary, id: Option<&Id>) -> crate::Result<Self> {
        let EncryptionDictionary {
            filter,
            version,
            revision,
            length,
            owner,
            user,
            permissions,
        } = dictionary;

        if filter.0 != b"Standard" {
            return Err(Error::Encrypted(EncryptionError::UnsupportedHandler(
                filter.clone(),
            )));
        }

        let revision = revision.ok_or_else(|| malformed("encryption dictionary without /R"))?;
        // Adobe's own PDF 32000 pairs `/V 1` with `/R 3`.
        let revision = match (version, revision) {
            (1 | 2, 2) => 2,
            (1 | 2, 3) => 3,
            _ => {
                return Err(Error::Encrypted(EncryptionError::UnsupportedVersion {
                    version: *version,
                    revision,
                }))
            }
        };

        let owner = first_32_bytes(
            owner.as_ref(),
            "encryption /O missing or shorter than 32 bytes",
        )?;
        let user = first_32_bytes(
            user.as_ref(),
            "encryption /U missing or shorter than 32 bytes",
        )?;
        // `/P` is an unsigned 32-bit quantity, written signed: the low 32 bits are the flags.
        let permissions =
            permissions.ok_or_else(|| malformed("encryption dictionary without /P"))? as u32;
        let id = id
            .ok_or_else(|| malformed("encrypted document without /ID"))?
            .creation();

        let key = file_key(
            owner,
            permissions,
            id,
            revision,
            key_length(revision, *length)?,
            true,
        )?;
        if !authenticates(&key, user, id, revision)? {
            return Err(Error::Encrypted(EncryptionError::PasswordRequired));
        }

        Ok(Self {
            key,
            streams: Method::Rc4,
            strings: Method::Rc4,
        })
    }

    /// Decrypt the raw content of a stream of the indirect object `id`.
    pub(crate) fn decrypt_stream<'a>(
        &self,
        id: ReferenceId,
        bytes: &'a [u8],
    ) -> ModalResult<Cow<'a, [u8]>> {
        if self.streams == Method::Identity {
            return Ok(Cow::Borrowed(bytes));
        }
        let mut bytes = bytes.to_vec();
        self.streams.decrypt(&self.key, id, &mut bytes)?;
        Ok(Cow::Owned(bytes))
    }

    /// Decrypt a string held by the indirect object `id`.
    pub(crate) fn decrypt_string(
        &self,
        id: ReferenceId,
        mut bytes: Vec<u8>,
    ) -> ModalResult<Vec<u8>> {
        self.strings.decrypt(&self.key, id, &mut bytes)?;
        Ok(bytes)
    }
}

/// The file key's length in bytes (ISO 32000-2, Algorithm 2, and pdf.js): always 5 for
/// revision 2, else `/Length / 8`, 5 when absent.
fn key_length(revision: u8, length: Option<i64>) -> crate::Result<usize> {
    if revision == 2 {
        return Ok(5);
    }
    let Some(bits) = length else {
        return Ok(5);
    };
    match usize::try_from(bits / 8) {
        Ok(bytes @ 5..=16) => Ok(bytes),
        _ => Err(malformed("encryption /Length out of range")),
    }
}

/// The first 32 bytes of `/O` or `/U`, which revisions 2 to 4 use; else a parse error
/// labelled `label`.
fn first_32_bytes<'a>(
    string: Option<&'a PDFString>,
    label: &'static str,
) -> crate::Result<&'a [u8]> {
    string
        .and_then(|PDFString(bytes)| bytes.get(..32))
        .ok_or_else(|| malformed(label))
}

/// A malformed encryption dictionary or trailer, which is a parse error.
fn malformed(label: &'static str) -> Error {
    let mut error = ContextError::new();
    error.push(StrContext::Label(label));
    Error::Parse(ErrMode::Cut(error))
}
