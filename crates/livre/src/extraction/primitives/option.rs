use winnow::{
    combinator::{alt, trace},
    BStr, ModalResult, Parser,
};

use super::Extract;

/// Note: this conflicts with the definition of the unit type, and may be removed
/// at some point.
///
/// `null` reads as `None`: a dictionary entry whose value is `null` is equivalent to an absent
/// entry (ISO 32000-2, 7.3.7 and 7.3.9).
impl<'de, T> Extract<'de> for Option<T>
where
    T: Extract<'de>,
{
    fn extract(input: &mut &'de BStr) -> ModalResult<Self> {
        trace(
            "livre-optional",
            alt((T::extract.map(Some), b"null".map(|_| None))),
        )
        .parse_next(input)
    }
}

#[cfg(test)]
mod tests {

    use crate::extraction::extract;
    use rstest::rstest;

    #[rstest]
    #[case(b"true", Some(true))]
    #[case(b"false", Some(false))]
    #[case(b"null", None)]
    fn opt_bool(#[case] input: &[u8], #[case] expected: Option<bool>) {
        let parsed = extract(&mut input.as_ref()).unwrap();
        assert_eq!(expected, parsed);
    }

    #[rstest]
    #[case(b"-23", Some(-23))]
    #[case(b"42", Some(42))]
    #[case(b"null", None)]
    fn opt_i32(#[case] input: &[u8], #[case] expected: Option<i32>) {
        let parsed = extract(&mut input.as_ref()).unwrap();
        assert_eq!(expected, parsed);
    }
}
