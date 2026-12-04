use crate::{
    extraction::{FromRawDict, Id, OptRef, Reference},
    structure::{Catalog, EncryptionDictionary},
};

/// PDF file trailer.
///
/// The trailer of a PDF file enables a PDF processor to quickly find the cross-reference
/// table and certain special objects. In the case of an updated PDF, the full trailer is
/// repeated (be it modified or not), hence only the last trailer of the document is necessary
/// for comprehension.
///
/// The trailer is read before any object can be located, so it derives `FromRawDict` alone
/// and no reference is followed. The specification agrees (ISO 32000-2, Table 15): `/Size`
/// shall not be an indirect reference and `/Prev` shall be a direct object, so a reference
/// written there is an error. `/Root` is the opposite case, it shall be an indirect reference.
#[derive(Debug, Clone, PartialEq, FromRawDict)]
#[non_exhaustive]
pub struct Trailer {
    /// From the specification (ISO 32000-2, 7.5.5, Table 15):
    ///
    /// > The total number of entries in the PDF file’s cross-reference table,
    /// > as defined by the combination of the original section and all
    /// > update sections. Equivalently, this value shall be 1 greater
    /// > than the highest object number defined in the PDF file.
    /// >
    /// > Any object in a cross-reference section whose number is greater than
    /// > this value shall be ignored and defined to be missing by a PDF reader.
    ///
    /// Shall not be an indirect reference.
    pub size: usize,

    /// The byte offset from the beginning of the PDF file to the beginning
    /// of the previous cross-reference stream.
    ///
    /// Shall be a direct object.
    pub prev: Option<usize>,

    /// Reference to the PDF catalog. Shall be an indirect reference.
    pub root: Reference<Catalog>,

    /// The document's encryption dictionary, present if and only if the document is encrypted
    /// (ISO 32000-2, 7.5.5, Table 15).
    ///
    /// It may be written as a reference, which the trailer cannot follow: the document
    /// resolves it once the cross-reference table is complete, with a builder that does not
    /// decrypt, since the dictionary's strings are not encrypted (7.6.2).
    pub encrypt: Option<OptRef<EncryptionDictionary>>,

    // The PDF file’s [information dictionary](Info).
    // Not required.
    // pub info: Option<Reference<Info>>,
    /// The PDF identifier.
    ///
    /// The trailer's `ID` entry (ISO 32000-2, 7.5.5, Table 15) adds constraints on the format of
    /// the identifier that its own clause, 14.4, leaves out:
    ///
    /// > Each PDF file identifier byte-string shall have a minimum length of 16 bytes.
    /// > If there is an Encrypt entry, this array and the two byte-strings shall be
    /// > direct objects and shall be unencrypted.
    #[livre(rename = "ID")]
    pub id: Option<Id>,
}

#[cfg(test)]
mod tests {

    use std::fmt::Debug;

    use indoc::indoc;
    use rstest::rstest;

    use crate::extraction::{extract, Extract};

    use super::*;

    #[rstest]
    #[case(
        indoc!{b"
            <</Size 92813
            /Root 90794 0 R
            /Info 90792 0 R
            /ID[<2B552B55><0a122B55>]
            /Prev 116
            /Type/XRef
            /W[ 1 3 0]
            /Index[ 1 1 7 1 14 1 16 1 91807 1006]
            /Length 1>>\
        "},
        Trailer {
            size: 92813,
            id: Some([[0x2b, 0x55, 0x2b, 0x55], [0x0a, 0x12, 0x2b, 0x55]].into()),
            prev: Some(116),
            root: Reference::from((90794, 0)),
            encrypt: None,
            //info: TypedReference::new(90792, 0), 
        }
    )]
    #[case(
        b"<</Size 20/Root 19 0 R/Info 17 0 R/ID[(wGTA+sYbZlnB9/8BA8gMhw==)(wGTA+sYbZlnB9/8BA8gMhw==)]>>",
        Trailer {
            size: 20,
            id: Some([b"wGTA+sYbZlnB9/8BA8gMhw==", b"wGTA+sYbZlnB9/8BA8gMhw=="].into()),
            prev: None,
            root: Reference::from((19, 0)),
            encrypt: None,
        }
    )]
    fn extraction<'de, T>(#[case] input: &'de [u8], #[case] expected: T)
    where
        T: Extract<'de> + Debug + PartialEq,
    {
        let result = extract(&mut input.as_ref()).unwrap();
        assert_eq!(expected, result);
    }
}
