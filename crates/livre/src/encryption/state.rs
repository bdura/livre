//! What decrypting an opened document needs, and the checks that open it.

use std::{borrow::Cow, collections::HashMap, fmt};

use winnow::{
    error::{ContextError, ErrMode, StrContext},
    ModalResult,
};

use super::{
    authenticates, decrypt_aes, decrypt_rc4, file_key, object_key, CryptFilterDictionary,
    CryptFilterMethod, EncryptionDictionary, Permissions, Revision,
};
use crate::{
    extraction::{Id, Map, Name, PDFString, ReferenceId},
    follow_refs::StreamCrypt,
    EncryptionError, Error,
};

/// How a string or a stream is decrypted, once its object key is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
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

/// The decryption state of a document the empty user password opens: its file key, the
/// method for its streams and for its strings, and those of its named crypt filters
/// (ISO 32000-2, 7.6).
///
/// Built by [`Encryption::open`] only, so holding one means the document authenticated.
/// `Debug` does not print the key.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Encryption {
    key: Vec<u8>,
    streams: Method,
    strings: Method,
    /// The method of each `/CF` entry, for a stream whose `/Crypt` filter names one.
    filters: HashMap<Name, Method>,
    /// Whether streams of `/Type /Metadata` are encrypted: `/EncryptMetadata`, from revision 4.
    encrypt_metadata: bool,
    permissions: Permissions,
    /// The indirect object holding the encryption dictionary, whose strings are not encrypted
    /// (ISO 32000-2, 7.6.2); `None` when the trailer holds the dictionary itself.
    dictionary: Option<ReferenceId>,
}

impl fmt::Debug for Encryption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encryption")
            .field("streams", &self.streams)
            .field("strings", &self.strings)
            .field("filters", &self.filters)
            .field("encrypt_metadata", &self.encrypt_metadata)
            .field("permissions", &self.permissions)
            .field("dictionary", &self.dictionary)
            .finish_non_exhaustive()
    }
}

impl Encryption {
    /// Check that livre can decrypt the document described by `dictionary` and `id`, its
    /// trailer's `/ID`, then derive its key and authenticate the empty user password.
    ///
    /// `object` is the indirect object `dictionary` was read from, if the trailer refers to
    /// it: the state [`decrypts`](Self::decrypts) every object but that one.
    ///
    /// Version 4 resolves `/StmF` and `/StrF` through `/CF`. A filter without `/CFM`, with
    /// `/CFM /None`, or a name `/CF` lacks, is read as `/Identity`, with a warning.
    ///
    /// # Errors
    ///
    /// In this order: [`EncryptionError::UnsupportedHandler`] unless `/Filter` is `Standard`;
    /// [`EncryptionError::UnsupportedVersion`] unless `/V` and `/R` are 1 or 2 and 2 or 3, or
    /// both 4; [`EncryptionError::UnsupportedCryptFilter`] if a `/CF` entry's `/CFM` is
    /// neither `None`, `V2` nor `AESV2`, used or not; [`Error::Parse`] if `/R`, `/O`, `/U`,
    /// `/P` or `/ID` is missing, if `/O` or `/U` is shorter than 32 bytes, or if the key length
    /// is not 40 to 128 bits; [`EncryptionError::PasswordRequired`] if the empty password does
    /// not authenticate.
    pub(crate) fn open(
        dictionary: &EncryptionDictionary,
        object: Option<ReferenceId>,
        id: Option<&Id>,
    ) -> crate::Result<Self> {
        let EncryptionDictionary {
            filter,
            version,
            revision,
            length,
            owner,
            user,
            permissions,
            crypt_filters,
            stream_filter,
            string_filter,
            encrypt_metadata,
        } = dictionary;

        if filter.0 != b"Standard" {
            return Err(Error::Encrypted(EncryptionError::UnsupportedHandler(
                filter.clone(),
            )));
        }

        let revision = revision.ok_or_else(|| malformed("encryption dictionary without /R"))?;
        // Adobe's own PDF 32000 pairs `/V 1` with `/R 3`.
        let revision = match (version, revision) {
            (1 | 2, 2) => Revision::R2,
            (1 | 2, 3) => Revision::R3,
            (4, 4) => Revision::R4,
            _ => {
                return Err(Error::Encrypted(EncryptionError::UnsupportedVersion {
                    version: *version,
                    revision,
                }))
            }
        };

        // Before version 4, `/CF`, `/StmF`, `/StrF` and `/EncryptMetadata` mean nothing.
        let (filters, streams, strings, encrypt_metadata) = match revision {
            Revision::R2 | Revision::R3 => (HashMap::new(), Method::Rc4, Method::Rc4, true),
            Revision::R4 => {
                let filters = methods(crypt_filters.as_ref())?;
                let streams = resolve(stream_filter, &filters);
                let strings = resolve(string_filter, &filters);
                (filters, streams, strings, *encrypt_metadata)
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
        let permissions =
            permissions.ok_or_else(|| malformed("encryption dictionary without /P"))?;
        let id = id
            .ok_or_else(|| malformed("encrypted document without /ID"))?
            .creation();

        let stream_filter_length = crypt_filters
            .as_ref()
            .and_then(|filters| filters.get(stream_filter))
            .and_then(|filter| filter.length);
        let key_length = key_length(revision, *length, stream_filter_length)?;
        let key = file_key(
            owner,
            permissions.bits(),
            id,
            revision,
            key_length,
            encrypt_metadata,
        )?;
        if !authenticates(&key, user, id, revision)? {
            return Err(Error::Encrypted(EncryptionError::PasswordRequired));
        }

        Ok(Self {
            key,
            streams,
            strings,
            filters,
            encrypt_metadata,
            permissions,
            dictionary: object,
        })
    }

    /// Whether the strings and streams of the indirect object `id` are encrypted: all are, but
    /// those of the encryption dictionary's own object.
    pub(crate) fn decrypts(&self, id: ReferenceId) -> bool {
        self.dictionary != Some(id)
    }

    /// What `/P` grants.
    pub(crate) fn permissions(&self) -> Permissions {
        self.permissions
    }

    /// Decrypt the raw content of a stream of the indirect object `id`, described by `crypt`.
    ///
    /// The stream's own crypt filter, if it names one, overrides `/StmF`, still with the object
    /// key (pdf.js does the same, though 7.4.10 says the key is used as is). A metadata stream
    /// of a document whose `/EncryptMetadata` is false is left as is.
    ///
    /// # Errors
    ///
    /// Fails with a cut error if the cipher refuses the object key.
    pub(crate) fn decrypt_stream<'a>(
        &self,
        id: ReferenceId,
        bytes: &'a [u8],
        crypt: StreamCrypt<'_>,
    ) -> ModalResult<Cow<'a, [u8]>> {
        if crypt.metadata && !self.encrypt_metadata {
            return Ok(Cow::Borrowed(bytes));
        }
        let method = match crypt.filter {
            Some(name) => resolve(name, &self.filters),
            None => self.streams,
        };
        if method == Method::Identity {
            return Ok(Cow::Borrowed(bytes));
        }
        let mut bytes = bytes.to_vec();
        method.decrypt(&self.key, id, &mut bytes)?;
        Ok(Cow::Owned(bytes))
    }

    /// Decrypt a string held by the indirect object `id`.
    ///
    /// # Errors
    ///
    /// Fails with a cut error if the cipher refuses the object key.
    pub(crate) fn decrypt_string(
        &self,
        id: ReferenceId,
        mut bytes: Vec<u8>,
    ) -> ModalResult<Vec<u8>> {
        self.strings.decrypt(&self.key, id, &mut bytes)?;
        Ok(bytes)
    }
}

/// The method of each crypt filter of `/CF` (ISO 32000-2, 7.6.6, Table 25).
///
/// A filter without `/CFM`, or with `/CFM /None`, is the identity, with a warning, as pdf.js
/// reads it. Any `/CFM` but `None`, `V2` and `AESV2` fails with
/// [`EncryptionError::UnsupportedCryptFilter`], whether or not a stream or string uses it.
fn methods(filters: Option<&Map<CryptFilterDictionary>>) -> crate::Result<HashMap<Name, Method>> {
    let Some(filters) = filters else {
        return Ok(HashMap::new());
    };
    filters
        .iter()
        .map(|(name, CryptFilterDictionary { method, .. })| {
            let method = match method {
                Some(CryptFilterMethod::V2) => Method::Rc4,
                Some(CryptFilterMethod::AesV2) => Method::Aes128,
                Some(unsupported @ (CryptFilterMethod::AesV3 | CryptFilterMethod::Other(_))) => {
                    return Err(Error::Encrypted(EncryptionError::UnsupportedCryptFilter(
                        unsupported.name(),
                    )))
                }
                Some(CryptFilterMethod::None) | None => {
                    tracing::warn!(filter = %name, "crypt filter without a method, read as /Identity");
                    Method::Identity
                }
            };
            Ok((name.clone(), method))
        })
        .collect()
}

/// The method of the crypt filter `name`: `Identity` is reserved, any other name is looked up
/// in `filters`, and one missing there is the identity, with a warning, as pdf.js reads it.
fn resolve(name: &Name, filters: &HashMap<Name, Method>) -> Method {
    if name.0 == b"Identity" {
        return Method::Identity;
    }
    filters.get(name).copied().unwrap_or_else(|| {
        tracing::warn!(filter = %name, "crypt filter missing from /CF, read as /Identity");
        Method::Identity
    })
}

/// The file key's length in bytes (ISO 32000-2, Algorithm 2, and pdf.js): always 5 for
/// revision 2, else `/Length / 8`. Absent, 5 before revision 4; from revision 4, the
/// `/Length` of the `/StmF` crypt filter, `stream_filter_length`, in bytes when below 40 and in
/// bits otherwise, else 16.
fn key_length(
    revision: Revision,
    length: Option<i64>,
    stream_filter_length: Option<i64>,
) -> crate::Result<usize> {
    let bytes = match (revision, length, stream_filter_length) {
        (Revision::R2, _, _) => 5,
        (_, Some(bits), _) => bits / 8,
        (Revision::R3, None, _) => 5,
        (Revision::R4, None, Some(bytes @ ..40)) => bytes,
        (Revision::R4, None, Some(bits)) => bits / 8,
        (Revision::R4, None, None) => 16,
    };
    match usize::try_from(bytes) {
        Ok(bytes @ 5..=16) => Ok(bytes),
        _ => Err(malformed("encryption key length out of range")),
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

#[cfg(test)]
impl Encryption {
    /// `plaintext` encrypted with `method` as a string or stream of the indirect object `id`;
    /// AES pads it and uses a zero initialisation vector.
    pub(crate) fn encrypt(&self, method: Method, id: ReferenceId, plaintext: &[u8]) -> Vec<u8> {
        use aes::Aes128;
        use cbc::cipher::{BlockModeEncrypt, InOutBuf, KeyIvInit};

        let mut bytes = plaintext.to_vec();
        match method {
            Method::Identity => bytes,
            // RC4 is its own inverse.
            Method::Rc4 => {
                decrypt_rc4(&object_key(&self.key, id, false), &mut bytes).unwrap();
                bytes
            }
            Method::Aes128 => {
                let padding = 16 - bytes.len() % 16;
                bytes.extend(std::iter::repeat_n(padding as u8, padding));
                let key = object_key(&self.key, id, true);
                let mut encryptor =
                    cbc::Encryptor::<Aes128>::new_from_slices(&key, &[0; 16]).unwrap();
                let (blocks, _) = InOutBuf::from(bytes.as_mut_slice()).into_chunks();
                encryptor.encrypt_blocks_inout(blocks);
                [[0; 16].as_slice(), &bytes].concat()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use tracing_test::traced_test;

    use super::*;
    use crate::encryption::testing::{open_v4, AES_U};

    #[rstest]
    #[case::aes(
        "/Length 128/CF<</StdCF<</CFM/AESV2/Length 16>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Aes128, Method::Aes128)
    )]
    // No top-level `/Length`: the crypt filter's, in bytes, sets the key length.
    #[case::rc4_16_bytes(
        "/CF<</StdCF<</CFM/V2/Length 16>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Rc4, Method::Rc4)
    )]
    // Some writers give the crypt filter's `/Length` in bits.
    #[case::length_in_bits(
        "/CF<</StdCF<</CFM/V2/Length 128>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Rc4, Method::Rc4)
    )]
    // No `/Length` anywhere: 16 bytes.
    #[case::no_length(
        "/CF<</StdCF<</CFM/AESV2>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Aes128, Method::Aes128)
    )]
    #[case::identity_strings(
        "/CF<</StdCF<</CFM/AESV2/Length 16>>>>/StmF/StdCF/StrF/Identity",
        (Method::Aes128, Method::Identity)
    )]
    #[case::defaults("", (Method::Identity, Method::Identity))]
    fn crypt_filters_resolve(#[case] entries: &str, #[case] expected: (Method, Method)) {
        let encryption = open_v4(entries, AES_U).unwrap();
        assert_eq!((encryption.streams, encryption.strings), expected);
        assert_eq!(encryption.key.len(), 16);
    }

    #[traced_test]
    #[rstest]
    #[case::method_none(
        "/CF<</StdCF<</CFM/None>>>>/StmF/StdCF/StrF/StdCF",
        "crypt filter without a method"
    )]
    #[case::no_method(
        "/CF<</StdCF<</Length 16>>>>/StmF/StdCF/StrF/StdCF",
        "crypt filter without a method"
    )]
    #[case::missing(
        "/CF<</StdCF<</CFM/AESV2>>>>/StmF/Missing/StrF/Missing",
        "crypt filter missing from /CF"
    )]
    fn unusable_crypt_filter_is_identity(#[case] entries: &str, #[case] warning: &str) {
        let encryption = open_v4(entries, AES_U).unwrap();
        assert_eq!(
            (encryption.streams, encryption.strings),
            (Method::Identity, Method::Identity)
        );
        assert!(logs_contain(warning));
    }

    #[test]
    fn debug_does_not_print_the_key() {
        let debug = format!("{:?}", open_v4("", AES_U).unwrap());
        assert!(debug.starts_with("Encryption {"), "{debug}");
        assert!(!debug.contains("key"), "{debug}");
    }

    #[test]
    fn every_object_is_decrypted_but_the_encryption_dictionary() {
        let dictionary = ReferenceId::new(12, 0);
        let encryption = Encryption {
            dictionary: Some(dictionary),
            ..open_v4("", AES_U).unwrap()
        };
        assert!(!encryption.decrypts(dictionary));
        assert!(encryption.decrypts(ReferenceId::new(2, 0)));
    }
}
