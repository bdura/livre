//! The encryption dictionary, as written in the file.

use winnow::{BStr, ModalResult, Parser};

use super::Permissions;
use crate::{
    extraction::{extract, Extract, FromRawDict, Map, Name, PDFString},
    follow_refs::{build_via_extract, BuildFromRawDict},
};

/// A document's encryption dictionary, the value of the trailer's `/Encrypt` entry
/// (ISO 32000-2, 7.6.2, Table 20, and 7.6.4.2, Table 21).
///
/// Only the entries livre needs to decrypt the `/Standard` security handler are read.
/// Whether livre supports them is decided when the document is opened, so reading accepts
/// any value: `/V`, `/R` and `/Length` are kept as written, and a crypt filter's unknown
/// method is kept by name. The entries specific to the Standard handler are optional here
/// so that a dictionary of another handler still reads, and is refused for its `/Filter`.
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
    /// `/U`, derived from the user password and `/O`; checks the user password.
    #[livre(rename = "U")]
    pub user: Option<PDFString>,
    /// `/P`, the permission flags (7.6.4.2, Table 22).
    #[livre(rename = "P")]
    pub permissions: Option<Permissions>,
    /// `/CF`, the crypt filters of version 4, by name. `Identity` is reserved and need not
    /// appear.
    #[livre(rename = "CF")]
    pub crypt_filters: Option<Map<CryptFilterDictionary>>,
    /// `/StmF`, the crypt filter of streams that do not name their own.
    #[livre(rename = "StmF", default = Name::from("Identity"))]
    pub stream_filter: Name,
    /// `/StrF`, the crypt filter of strings.
    #[livre(rename = "StrF", default = Name::from("Identity"))]
    pub string_filter: Name,
    /// Whether streams of `/Type /Metadata` are encrypted too; from revision 4 only.
    #[livre(default = true)]
    pub encrypt_metadata: bool,
}

/// A crypt filter dictionary, an entry of `/CF` (ISO 32000-2, 7.6.6, Table 25).
#[derive(Debug, Clone, PartialEq, FromRawDict, BuildFromRawDict)]
#[non_exhaustive]
pub struct CryptFilterDictionary {
    /// `/CFM`, the method.
    #[livre(rename = "CFM")]
    pub method: Option<CryptFilterMethod>,
    /// The key length. Table 25 contradicts itself: in **bytes** for the Standard handler,
    /// yet 128, in bits, when `/CFM` is `AESV2`. Writers use both.
    pub length: Option<i64>,
}

/// A crypt filter's `/CFM`, the method that decrypts its data (ISO 32000-2, 7.6.6, Table 25).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CryptFilterMethod {
    /// `None`: the application does not decrypt the data, the security handler does.
    None,
    /// `V2`: RC4.
    V2,
    /// `AESV2`: AES-128-CBC.
    AesV2,
    /// `AESV3`: AES-256-CBC, from version 5.
    AesV3,
    /// Any other name, kept as written.
    Other(Name),
}

impl CryptFilterMethod {
    /// The name the method is written as.
    pub fn name(&self) -> Name {
        match self {
            Self::None => "None".into(),
            Self::V2 => "V2".into(),
            Self::AesV2 => "AESV2".into(),
            Self::AesV3 => "AESV3".into(),
            Self::Other(name) => name.clone(),
        }
    }
}

/// Any name reads: one Table 25 does not list is [`CryptFilterMethod::Other`].
impl Extract<'_> for CryptFilterMethod {
    fn extract(input: &mut &BStr) -> ModalResult<Self> {
        extract
            .map(|name: Name| match name.0.as_slice() {
                b"None" => Self::None,
                b"V2" => Self::V2,
                b"AESV2" => Self::AesV2,
                b"AESV3" => Self::AesV3,
                _ => Self::Other(name),
            })
            .parse_next(input)
    }
}

build_via_extract!(CryptFilterMethod);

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
                permissions: Some(Permissions::new(0xFFFF_FFFC)),
                crypt_filters: None,
                stream_filter: "Identity".into(),
                string_filter: "Identity".into(),
                encrypt_metadata: true,
            }
        );
    }

    #[test]
    fn reads_crypt_filters() {
        let input =
            b"<</Filter/Standard/V 4/R 4/CF<</StdCF<</AuthEvent/DocOpen/CFM/AESV2/Length 16>>\
            /Other<<>>>>/StmF/StdCF/StrF/Other/EncryptMetadata false>>";
        let dictionary: EncryptionDictionary = extract(&mut input.as_slice().as_ref()).unwrap();
        let filters = dictionary.crypt_filters.unwrap();
        assert_eq!(
            filters[b"StdCF".as_slice()],
            CryptFilterDictionary {
                method: Some(CryptFilterMethod::AesV2),
                length: Some(16),
            }
        );
        assert_eq!(
            filters[b"Other".as_slice()],
            CryptFilterDictionary {
                method: None,
                length: None,
            }
        );
        assert_eq!(dictionary.stream_filter, "StdCF".into());
        assert_eq!(dictionary.string_filter, "Other".into());
        assert!(!dictionary.encrypt_metadata);
    }

    #[rstest::rstest]
    #[case(b"/None", CryptFilterMethod::None)]
    #[case(b"/V2", CryptFilterMethod::V2)]
    #[case(b"/AESV2", CryptFilterMethod::AesV2)]
    #[case(b"/AESV3", CryptFilterMethod::AesV3)]
    #[case(b"/Foo", CryptFilterMethod::Other("Foo".into()))]
    fn reads_any_method(#[case] input: &[u8], #[case] expected: CryptFilterMethod) {
        let method: CryptFilterMethod = extract(&mut input.as_ref()).unwrap();
        assert_eq!(method.name(), expected.name());
        assert_eq!(method, expected);
    }

    #[test]
    fn reads_another_handler() {
        let input = b"<</Filter/Adobe.PubSec/SubFilter/adbe.pkcs7.s5/V 4>>";
        let dictionary: EncryptionDictionary = extract(&mut input.as_slice().as_ref()).unwrap();
        assert_eq!(dictionary.filter, "Adobe.PubSec".into());
        assert_eq!(dictionary.revision, None);
    }
}
