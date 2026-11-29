//! The encryption dictionary, as written in the file.

use crate::{
    extraction::{FromRawDict, Name, PDFString},
    follow_refs::BuildFromRawDict,
};

/// A document's encryption dictionary, the value of the trailer's `/Encrypt` entry
/// (ISO 32000-2, 7.6.2, Tables 20 and 21).
///
/// Only the entries livre needs to decrypt the `/Standard` security handler are read, and
/// each is kept as written: whether livre supports them is decided when the document is
/// opened. The entries specific to the Standard handler are optional here so that a
/// dictionary of another handler still reads, and is refused for its `/Filter`.
///
/// Its strings are never encrypted (7.6.2): build it with a builder that does not decrypt.
#[derive(Debug, Clone, PartialEq, FromRawDict, BuildFromRawDict)]
#[non_exhaustive]
pub struct EncryptionDictionary {
    /// The security handler, `Standard` for the password-based one.
    pub filter: Name,
    /// `/V`, the algorithm: 1 and 2 are RC4, 4 uses crypt filters, 5 is AES-256. Absent, 0,
    /// an undocumented algorithm.
    #[livre(rename = "V", default)]
    pub version: i64,
    /// `/R`, the revision of the Standard security handler.
    #[livre(rename = "R")]
    pub revision: Option<i64>,
    /// The file key's length in **bits**, a multiple of 8 from 40 to 128.
    pub length: Option<i64>,
    /// `/O`, derived from the owner and user passwords.
    #[livre(rename = "O")]
    pub owner: Option<PDFString>,
    /// `/U`, derived from the user password; checks it.
    #[livre(rename = "U")]
    pub user: Option<PDFString>,
    /// `/P`, the permission flags, an unsigned 32-bit quantity usually written as a negative
    /// number (7.6.4.2, Table 22).
    #[livre(rename = "P")]
    pub permissions: Option<i64>,
}

#[cfg(test)]
mod tests {
    use crate::extraction::extract;

    use super::*;

    #[test]
    fn reads_a_standard_dictionary() {
        let input = b"<</Filter/Standard/V 2/R 3/Length 128/O<0102>/U(ab)/P -4>>";
        let dictionary: EncryptionDictionary = extract(&mut input.as_slice().as_ref()).unwrap();
        assert_eq!(
            dictionary,
            EncryptionDictionary {
                filter: "Standard".into(),
                version: 2,
                revision: Some(3),
                length: Some(128),
                owner: Some(PDFString(vec![1, 2])),
                user: Some(PDFString(b"ab".to_vec())),
                permissions: Some(-4),
            }
        );
    }

    #[test]
    fn reads_another_handler() {
        let input = b"<</Filter/Adobe.PubSec/SubFilter/adbe.pkcs7.s5/V 4>>";
        let dictionary: EncryptionDictionary = extract(&mut input.as_slice().as_ref()).unwrap();
        assert_eq!(dictionary.filter, "Adobe.PubSec".into());
        assert_eq!(dictionary.revision, None);
    }
}
