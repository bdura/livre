//! RC4 and AES-128-CBC decryption with an object key.

use aes::Aes128;
use cbc::cipher::{BlockModeDecrypt, InOutBuf, KeyIvInit};
use rc4::{KeyInit, Rc4, StreamCipher};
use winnow::ModalResult;

use super::invalid_key;

/// The AES block size, which is also the length of the initialisation vector.
const BLOCK: usize = 16;

/// Decrypt `data` in place with RC4.
///
/// Fails with a cut error if `key` is empty or longer than 256 bytes.
pub(crate) fn decrypt_rc4(key: &[u8], data: &mut [u8]) -> ModalResult<()> {
    let mut cipher = Rc4::new_from_slice(key).map_err(|_| invalid_key())?;
    cipher.apply_keystream(data);
    Ok(())
}

/// Decrypt `data` in place with AES-128 in CBC mode, its first 16 bytes being
/// the initialisation vector, and strip the RFC 8018 padding.
///
/// Lenient, so that one malformed string does not fail the object holding it;
/// each of these warns:
///
/// - data shorter than one block decrypts to nothing;
/// - a trailing partial block is dropped;
/// - invalid padding is left in place.
///
/// Fails with a cut error if `key` is not 16 bytes long.
pub(crate) fn decrypt_aes(key: &[u8], data: &mut Vec<u8>) -> ModalResult<()> {
    let Some((iv, rest)) = data.split_first_chunk_mut::<BLOCK>() else {
        tracing::warn!(length = data.len(), "AES data shorter than one block");
        data.clear();
        return Ok(());
    };

    let mut decryptor =
        cbc::Decryptor::<Aes128>::new_from_slices(key, iv.as_slice()).map_err(|_| invalid_key())?;

    let (blocks, tail) = InOutBuf::from(rest).into_chunks();
    let tail = tail.len();
    decryptor.decrypt_blocks_inout(blocks);

    if tail != 0 {
        tracing::warn!(length = tail, "AES data ends with a partial block, dropped");
    }
    let end = data.len() - tail;
    data.truncate(end);
    data.drain(..BLOCK);

    match padding(data) {
        Some(padding) => data.truncate(data.len() - padding),
        None => tracing::warn!("AES data has invalid padding, kept"),
    }
    Ok(())
}

/// The length of the RFC 8018 padding that ends `data`, if it is valid:
/// `n` bytes of value `n`, from 1 to 16.
fn padding(data: &[u8]) -> Option<usize> {
    let &last = data.last()?;
    let n = usize::from(last);
    if !(1..=BLOCK).contains(&n) || n > data.len() {
        return None;
    }
    data[data.len() - n..]
        .iter()
        .all(|&byte| byte == last)
        .then_some(n)
}

#[cfg(test)]
mod tests {
    use cbc::cipher::BlockModeEncrypt;
    use rstest::rstest;
    use tracing_test::traced_test;

    use super::*;

    /// NIST SP 800-38A, F.2.2 (CBC-AES128.Decrypt): the key.
    const KEY: [u8; 16] = [
        0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf, 0x4f,
        0x3c,
    ];
    /// F.2.2: the initialisation vector.
    const IV: [u8; 16] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
        0x0f,
    ];
    /// F.2.2: the first ciphertext block.
    const CIPHERTEXT: [u8; 16] = [
        0x76, 0x49, 0xab, 0xac, 0x81, 0x19, 0xb2, 0x46, 0xce, 0xe9, 0x8e, 0x9b, 0x12, 0xe9, 0x19,
        0x7d,
    ];
    /// F.2.2: the first plaintext block.
    const PLAINTEXT: [u8; 16] = [
        0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17,
        0x2a,
    ];

    /// The IV followed by `plaintext` encrypted with [`KEY`], which must be
    /// whole blocks: no padding is added.
    fn encrypt(plaintext: &[u8]) -> Vec<u8> {
        let mut data = plaintext.to_vec();
        let mut encryptor = cbc::Encryptor::<Aes128>::new_from_slices(&KEY, &IV).unwrap();
        let (blocks, tail) = InOutBuf::from(data.as_mut_slice()).into_chunks();
        assert!(tail.is_empty());
        encryptor.encrypt_blocks_inout(blocks);
        [IV.as_slice(), &data].concat()
    }

    /// [`PLAINTEXT`] then a whole block of padding.
    fn padded() -> Vec<u8> {
        [PLAINTEXT.as_slice(), &[16; 16]].concat()
    }

    #[test]
    fn rc4_known_answer() {
        let mut data = *b"Plaintext";
        decrypt_rc4(b"Key", &mut data).unwrap();
        assert_eq!(data, [0xBB, 0xF3, 0x16, 0xE8, 0xD9, 0x40, 0xAF, 0x0A, 0xD3]);
    }

    #[test]
    fn rc4_refuses_an_empty_key() {
        assert!(decrypt_rc4(b"", &mut [0; 4]).is_err());
    }

    #[test]
    #[traced_test]
    fn aes_round_trips_a_padded_block() {
        let mut data = encrypt(&padded());
        assert_eq!(data[16..32], CIPHERTEXT);

        decrypt_aes(&KEY, &mut data).unwrap();

        assert_eq!(data, PLAINTEXT);
        assert!(!logs_contain("AES data"));
    }

    #[test]
    #[traced_test]
    fn aes_shorter_than_a_block_decrypts_to_nothing() {
        let mut data = vec![0; 15];
        decrypt_aes(&KEY, &mut data).unwrap();
        assert!(data.is_empty());
        assert!(logs_contain("AES data shorter than one block"));
    }

    #[test]
    #[traced_test]
    fn aes_drops_a_trailing_partial_block() {
        let mut data = encrypt(&padded());
        data.extend_from_slice(&[0xAA; 5]);

        decrypt_aes(&KEY, &mut data).unwrap();

        assert_eq!(data, PLAINTEXT);
        assert!(logs_contain("AES data ends with a partial block"));
    }

    #[traced_test]
    #[rstest]
    #[case::zero([0; 16])]
    #[case::too_large([17; 16])]
    #[case::inconsistent({ let mut b = [2; 16]; b[14] = 3; b })]
    fn aes_keeps_invalid_padding(#[case] last: [u8; 16]) {
        let plaintext = [PLAINTEXT.as_slice(), &last].concat();
        let mut data = encrypt(&plaintext);

        decrypt_aes(&KEY, &mut data).unwrap();

        assert_eq!(data, plaintext);
        assert!(logs_contain("AES data has invalid padding"));
    }

    #[test]
    #[traced_test]
    fn aes_with_only_an_iv_has_invalid_padding() {
        let mut data = IV.to_vec();
        decrypt_aes(&KEY, &mut data).unwrap();
        assert!(data.is_empty());
        assert!(logs_contain("AES data has invalid padding"));
    }

    #[test]
    fn aes_refuses_a_key_of_the_wrong_size() {
        let mut data = encrypt(&padded());
        assert!(decrypt_aes(&KEY[..5], &mut data).is_err());
    }
}
