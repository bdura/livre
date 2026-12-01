//! The user access permissions of `/P` (ISO 32000-2, 7.6.4.2, Table 22).

use winnow::{BStr, ModalResult, Parser};

use crate::{
    extraction::{extract, Extract},
    follow_refs::build_via_extract,
};

/// What the encryption dictionary's `/P` grants a user who opened the document with the user
/// password, which is the only way livre opens one.
///
/// Bits are numbered from 1, low-order first, and a set bit grants the permission. Bit 10,
/// formerly extraction for accessibility, has no accessor since readers "shall ignore this
/// bit"; [`bits`](Self::bits) still carries it.
///
/// Livre does not enforce these flags: it extracts text whatever they say. ISO 32000-2,
/// 7.6.4.1, puts the duty on the reader, which here is the caller:
///
/// > Once the document has been opened and decrypted successfully, a PDF reader technically
/// > has access to the entire contents of the document. There is nothing inherent in PDF
/// > encryption that enforces the document permissions specified in the encryption
/// > dictionary. PDF readers shall respect the intent of the document creator by restricting
/// > user access to an encrypted PDF file according to the permissions contained in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions(u32);

impl Permissions {
    /// The flags as read from `/P`: its low 32 bits.
    pub(crate) const fn new(bits: u32) -> Self {
        Self(bits)
    }

    /// The raw flags, "an unsigned 32-bit quantity": a `/P` written as a negative integer
    /// reads as its two's complement.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// Whether bit `n`, numbered from 1, is set.
    fn bit(self, n: u32) -> bool {
        self.0 & (1 << (n - 1)) != 0
    }

    /// Bit 3: print the document. From revision 3, possibly at low quality only, as
    /// [`print_high_quality`](Self::print_high_quality) tells.
    pub fn print(self) -> bool {
        self.bit(3)
    }

    /// Bit 4: modify the contents, other than what [`annotate`](Self::annotate),
    /// [`fill_forms`](Self::fill_forms) and [`assemble`](Self::assemble) control.
    pub fn modify(self) -> bool {
        self.bit(4)
    }

    /// Bit 5: copy or otherwise extract text and graphics.
    ///
    /// Table 22 makes an exception for assistive technology: a reader serving it "should
    /// behave as if this bit was set to 1".
    pub fn copy(self) -> bool {
        self.bit(5)
    }

    /// Bit 6: add or modify annotations and fill in form fields; with
    /// [`modify`](Self::modify), also create or modify form fields.
    pub fn annotate(self) -> bool {
        self.bit(6)
    }

    /// Bit 9: fill in existing form fields, even if [`annotate`](Self::annotate) is false.
    /// Revision 3 and above; revision 2 writes it as 1.
    pub fn fill_forms(self) -> bool {
        self.bit(9)
    }

    /// Bit 11: assemble the document — insert, rotate or delete pages, create bookmarks or
    /// thumbnails. Revision 3 and above; revision 2 writes it as 1.
    pub fn assemble(self) -> bool {
        self.bit(11)
    }

    /// Bit 12: print at full quality. Revision 3 and above; revision 2 writes it as 1.
    pub fn print_high_quality(self) -> bool {
        self.bit(12)
    }
}

/// `/P` keeps its low 32 bits, so a value written signed or unsigned reads the same.
impl Extract<'_> for Permissions {
    fn extract(input: &mut &BStr) -> ModalResult<Self> {
        extract.map(|p: i64| Self::new(p as u32)).parse_next(input)
    }
}

build_via_extract!(Permissions);

#[cfg(test)]
mod tests {
    use super::*;

    /// The permissions of a `/P` written as the signed integer `p`.
    fn from_p(p: i32) -> Permissions {
        Permissions::new(p as u32)
    }

    /// Every accessor, in declaration order.
    fn accessors(permissions: Permissions) -> [bool; 7] {
        [
            permissions.print(),
            permissions.modify(),
            permissions.copy(),
            permissions.annotate(),
            permissions.fill_forms(),
            permissions.assemble(),
            permissions.print_high_quality(),
        ]
    }

    #[test]
    fn all_but_the_reserved_low_bits_grant_everything() {
        assert_eq!(accessors(from_p(-4)), [true; 7]);
    }

    #[test]
    fn bits_are_unsigned() {
        assert_eq!(from_p(-4).bits(), 0xFFFF_FFFC);
    }

    #[rstest::rstest]
    // ISO 32000-2's example.
    #[case(-44, true, false, true, false)]
    // Adobe's PDF32000_2008.pdf.
    #[case(-28, true, false, false, true)]
    fn first_four_flags(
        #[case] p: i32,
        #[case] print: bool,
        #[case] modify: bool,
        #[case] copy: bool,
        #[case] annotate: bool,
    ) {
        let permissions = from_p(p);
        assert_eq!(
            (
                permissions.print(),
                permissions.modify(),
                permissions.copy(),
                permissions.annotate()
            ),
            (print, modify, copy, annotate)
        );
    }

    #[test]
    fn bits_3_to_6_and_9_to_12_clear_grant_nothing() {
        assert_eq!(accessors(from_p(-3904)), [false; 7]);
    }

    #[rstest::rstest]
    #[case::signed(b"-4")]
    #[case::unsigned(b"4294967292")]
    fn reads_p_signed_or_unsigned(#[case] input: &[u8]) {
        let permissions: Permissions = extract(&mut input.as_ref()).unwrap();
        assert_eq!(permissions.bits(), 0xFFFF_FFFC);
    }
}
