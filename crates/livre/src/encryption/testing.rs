//! Fixtures for tests of the Standard security handler: what qpdf wrote in the encrypted
//! rewrites of `text.pdf` under `tests/resources/`, and encryption states opened from it.

use super::{decrypt_rc4, file_key, key::PADDING, Encryption, EncryptionDictionary, Revision};
use crate::extraction::{extract, Id};

/// The `/ID` element qpdf writes with `--static-id`, twice, in every fixture.
pub(crate) const QPDF_ID: &str = "31415926535897932384626433832795";

/// `/O` of `text-rc4-40.pdf`.
pub(crate) const RC4_40_O: &str =
    "c92422687facee686e373f10b5c7d04738053152f7e2ee30e11c69ec442576ab";
/// `/U` of `text-rc4-40.pdf`.
pub(crate) const RC4_40_U: &str =
    "b3d9fa366906ef42f354c6deb74c59075eaf334eb7c04356ba0d7f3dd8b51d0a";

/// `/O` of `text-aes-128.pdf`, which `text-rc4-128.pdf` and `text-aes-128-cleartext.pdf` share.
pub(crate) const AES_O: &str = "566fa873ee33c797cd3b904fdadf814afa34df9a38f6ed41b984e2c6da2aa6f5";
/// `/U` of `text-aes-128.pdf` and `text-rc4-128.pdf`, for a 16-byte key with metadata encrypted.
pub(crate) const AES_U: &str = "e21cc3d13b0faa9934db7d20f11e333e0021446990b9e4114071a4d9104984c1";
/// `/U` of `text-aes-128-cleartext.pdf`, for a 16-byte key with metadata in the clear.
pub(crate) const CLEARTEXT_U: &str =
    "b7ae61ae5fe831ccd7979c155d4f926c0021446990b9e4114071a4d9104984c1";

/// The bytes written in `s`, two hexadecimal digits each, spaces ignored.
pub(crate) fn unhex(s: &str) -> Vec<u8> {
    let s = s.replace(' ', "");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// `bytes` as lowercase hexadecimal digits.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The trailer's `/ID` entry of every encrypted fixture.
pub(crate) fn id_entry() -> String {
    format!("/ID[<{QPDF_ID}><{QPDF_ID}>]")
}

/// The `/U` of a revision 2 dictionary whose empty user password opens with `/O` `owner`,
/// `/P` `permissions` and the first `/ID` element `id` (Algorithm 4).
pub(crate) fn revision_2_user(owner: &[u8], permissions: u32, id: &[u8]) -> Vec<u8> {
    let key = file_key(owner, permissions, id, Revision::R2, 5, true).unwrap();
    let mut user = PADDING.to_vec();
    decrypt_rc4(&key, &mut user).unwrap();
    user
}

/// The state opened from a version 4 dictionary written directly in the trailer, with the AES
/// fixtures' `/O`, `/P` and `/ID`, `user` for `/U`, and `entries` for the crypt filters. The
/// empty password opens it only with a 16-byte key.
pub(crate) fn open_v4(entries: &str, user: &str) -> crate::Result<Encryption> {
    let dictionary = format!("<</Filter/Standard/V 4/R 4/O<{AES_O}>/U<{user}>/P -4{entries}>>");
    let dictionary: EncryptionDictionary = extract(&mut dictionary.as_bytes().as_ref()).unwrap();
    let id = format!("[<{QPDF_ID}><{QPDF_ID}>]");
    let id: Id = extract(&mut id.as_bytes().as_ref()).unwrap();
    Encryption::open(&dictionary, None, Some(&id))
}
