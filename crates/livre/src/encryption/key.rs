//! Key derivation and the user password check (Algorithms 1, 2, 4 and 5).

use md5::{Digest, Md5};
use winnow::ModalResult;

use super::{decrypt::decrypt_rc4, invalid_key};
use crate::extraction::ReferenceId;

/// The 32 bytes that pad a password, and the whole of an empty one
/// (ISO 32000-2, Algorithm 2, step a).
pub(crate) const PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

/// Appended to the object key's input when the cipher is AES (Algorithm 1, step b).
const AES_SALT: [u8; 4] = *b"sAlT";

/// A revision of the Standard security handler livre reads: the `/R` its algorithms branch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Revision {
    R2,
    R3,
    R4,
}

/// The file key of revisions 2 to 4 for the empty user password (Algorithm 2).
///
/// `owner` is `/O`, `permissions` is `/P` read as an unsigned 32-bit number,
/// `id` is the first element of the trailer's `/ID`, and `length` is the key
/// length in bytes: always 5 for revision 2, `/Length / 8` otherwise.
/// `encrypt_metadata` (`/EncryptMetadata`) only matters from revision 4.
///
/// Fails with a cut error if `length` is 0 or larger than an MD5 digest (16).
pub(crate) fn file_key(
    owner: &[u8],
    permissions: u32,
    id: &[u8],
    revision: Revision,
    length: usize,
    encrypt_metadata: bool,
) -> ModalResult<Vec<u8>> {
    if length == 0 {
        return Err(invalid_key());
    }

    let mut hasher = Md5::new();
    hasher.update(PADDING);
    hasher.update(owner);
    hasher.update(permissions.to_le_bytes());
    hasher.update(id);
    if revision == Revision::R4 && !encrypt_metadata {
        hasher.update([0xFF; 4]);
    }
    let mut digest = hasher.finalize();

    let key = digest.get(..length).ok_or_else(invalid_key)?;
    if revision == Revision::R2 {
        return Ok(key.to_vec());
    }

    // ISO 32000-2, Algorithm 2, step h: revision 3 and above re-hash 50 times, over the
    // first `length` bytes only.
    for _ in 0..50 {
        digest = Md5::digest(&digest[..length]);
    }
    Ok(digest[..length].to_vec())
}

/// Whether `key`, from [`file_key`], opens the document: the user password
/// check of Algorithms 4 (revision 2) and 5 (revisions 3 and 4) against `/U`.
///
/// Revision 2 compares all 32 bytes of `/U`, later revisions only the first
/// 16. A `/U` too short for the comparison does not authenticate.
///
/// Fails with a cut error if RC4 refuses `key`.
pub(crate) fn authenticates(
    key: &[u8],
    user: &[u8],
    id: &[u8],
    revision: Revision,
) -> ModalResult<bool> {
    if revision == Revision::R2 {
        let mut expected = PADDING;
        decrypt_rc4(key, &mut expected)?;
        return Ok(user == expected);
    }

    let mut hasher = Md5::new();
    hasher.update(PADDING);
    hasher.update(id);
    let mut expected: [u8; 16] = hasher.finalize().into();

    decrypt_rc4(key, &mut expected)?;
    let mut pass_key = key.to_vec();
    for i in 1..=19u8 {
        for (byte, original) in pass_key.iter_mut().zip(key) {
            *byte = original ^ i;
        }
        decrypt_rc4(&pass_key, &mut expected)?;
    }

    Ok(user.get(..16) == Some(expected.as_slice()))
}

/// The key of one string or stream (Algorithm 1), from the file key and the
/// id of the indirect object that holds it.
///
/// Its length is that of `file_key` plus 5, at most 16.
pub(crate) fn object_key(file_key: &[u8], id: ReferenceId, aes: bool) -> Vec<u8> {
    let mut hasher = Md5::new();
    hasher.update(file_key);
    hasher.update(object_suffix(id));
    if aes {
        hasher.update(AES_SALT);
    }
    let digest = hasher.finalize();

    let length = (file_key.len() + 5).min(digest.len());
    digest[..length].to_vec()
}

/// The low-order 3 bytes of the object number then the low-order 2 bytes of
/// the generation, each low-order byte first.
fn object_suffix(id: ReferenceId) -> [u8; 5] {
    let [o0, o1, o2, ..] = id.object.to_le_bytes();
    let [g0, g1] = id.generation.to_le_bytes();
    [o0, o1, o2, g0, g1]
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    /// The bytes written in `s`, two hexadecimal digits each, spaces ignored.
    fn hex(s: &str) -> Vec<u8> {
        let s = s.replace(' ', "");
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The parameters of one document's encryption dictionary and `/ID`.
    struct Params {
        owner: Vec<u8>,
        user: Vec<u8>,
        permissions: i32,
        id: Vec<u8>,
        revision: Revision,
        length: usize,
        encrypt_metadata: bool,
    }

    impl Params {
        fn authenticates(&self) -> bool {
            let key = file_key(
                &self.owner,
                self.permissions as u32,
                &self.id,
                self.revision,
                self.length,
                self.encrypt_metadata,
            )
            .unwrap();
            authenticates(&key, &self.user, &self.id, self.revision).unwrap()
        }
    }

    /// Adobe's `PDF32000_2008.pdf`.
    fn adobe() -> Params {
        Params {
            owner: hex("63981688733872DEC7983D3C6EB1F412CC535EA2DAA2AB171E2BBC4E36B21887"),
            user: hex("D64AB15C7434FFE1732E6388274F64C428BF4E5E4E758A4164004E56FFFA0108"),
            permissions: -28,
            id: hex("9597C618BC90AFA4A078CA72B2DD061C"),
            revision: Revision::R3,
            length: 5,
            encrypt_metadata: true,
        }
    }

    /// The `/ID` qpdf writes with `--static-id`, in every fixture.
    const QPDF_ID: &str = "31415926535897932384626433832795";

    /// `tests/resources/text-rc4-40.pdf`.
    fn rc4_40() -> Params {
        Params {
            owner: hex("c92422687facee686e373f10b5c7d04738053152f7e2ee30e11c69ec442576ab"),
            user: hex("b3d9fa366906ef42f354c6deb74c59075eaf334eb7c04356ba0d7f3dd8b51d0a"),
            permissions: -4,
            id: hex(QPDF_ID),
            revision: Revision::R2,
            length: 5,
            encrypt_metadata: true,
        }
    }

    /// `tests/resources/text-aes-128.pdf`.
    fn aes_128() -> Params {
        Params {
            owner: hex("566fa873ee33c797cd3b904fdadf814afa34df9a38f6ed41b984e2c6da2aa6f5"),
            user: hex("e21cc3d13b0faa9934db7d20f11e333e0021446990b9e4114071a4d9104984c1"),
            permissions: -4,
            id: hex(QPDF_ID),
            revision: Revision::R4,
            length: 16,
            encrypt_metadata: true,
        }
    }

    /// `tests/resources/text-aes-128-cleartext.pdf`, with `/EncryptMetadata false`.
    fn aes_128_cleartext() -> Params {
        Params {
            owner: hex("566fa873ee33c797cd3b904fdadf814afa34df9a38f6ed41b984e2c6da2aa6f5"),
            user: hex("b7ae61ae5fe831ccd7979c155d4f926c0021446990b9e4114071a4d9104984c1"),
            permissions: -4,
            id: hex(QPDF_ID),
            revision: Revision::R4,
            length: 16,
            encrypt_metadata: false,
        }
    }

    /// `tests/resources/text-aes-128-user.pdf`, whose user password is not empty.
    fn aes_128_user() -> Params {
        Params {
            owner: hex("0ba3835f88f90388e74e54584125ce142be0de24c6b0d37746e075b891756671"),
            user: hex("763f954d16622015ee88b60b3eb8f7590021446990b9e4114071a4d9104984c1"),
            permissions: -4,
            id: hex(QPDF_ID),
            revision: Revision::R4,
            length: 16,
            encrypt_metadata: true,
        }
    }

    #[test]
    fn padding_matches_the_specification() {
        assert_eq!(
            PADDING.as_slice(),
            hex("28 BF 4E 5E 4E 75 8A 41 64 00 4E 56 FF FA 01 08 2E 2E 00 B6 D0 68 3E 80 2F 0C A9 FE 64 53 69 7A"),
        );
    }

    #[rstest]
    #[case::adobe(adobe())]
    #[case::rc4_40(rc4_40())]
    #[case::aes_128(aes_128())]
    #[case::aes_128_cleartext(aes_128_cleartext())]
    fn the_empty_password_authenticates(#[case] params: Params) {
        assert!(params.authenticates());
    }

    #[rstest]
    #[case::adobe_owner(Params { owner: { let mut o = adobe().owner; o[0] ^= 1; o }, ..adobe() })]
    #[case::adobe_permissions(Params { permissions: -32, ..adobe() })]
    #[case::cleartext_with_metadata(Params { encrypt_metadata: true, ..aes_128_cleartext() })]
    #[case::user_password(aes_128_user())]
    fn other_parameters_do_not_authenticate(#[case] params: Params) {
        assert!(!params.authenticates());
    }

    #[rstest]
    #[case(0)]
    #[case(17)]
    fn a_key_length_outside_the_digest_is_an_error(#[case] length: usize) {
        assert!(file_key(b"", 0, b"", Revision::R3, length, true).is_err());
    }

    #[test]
    fn a_short_user_entry_does_not_authenticate() {
        let params = aes_128();
        let key = file_key(
            &params.owner,
            params.permissions as u32,
            &params.id,
            Revision::R4,
            16,
            true,
        )
        .unwrap();
        assert!(!authenticates(&key, &params.user[..15], &params.id, Revision::R4).unwrap());
    }

    #[test]
    fn suffix_is_low_order_first() {
        assert_eq!(
            object_suffix(ReferenceId::new(258, 7)),
            [0x02, 0x01, 0x00, 0x07, 0x00]
        );
    }

    #[rstest]
    #[case(5, 10)]
    #[case(16, 16)]
    fn object_key_length(#[case] n: usize, #[case] expected: usize) {
        let key = vec![0x42; n];
        assert_eq!(
            object_key(&key, ReferenceId::new(12, 0), false).len(),
            expected
        );
        assert_eq!(
            object_key(&key, ReferenceId::new(12, 0), true).len(),
            expected
        );
    }

    #[test]
    fn aes_salts_the_object_key() {
        let key = [0x42; 16];
        let id = ReferenceId::new(12, 0);
        assert_ne!(object_key(&key, id, true), object_key(&key, id, false));
    }
}
