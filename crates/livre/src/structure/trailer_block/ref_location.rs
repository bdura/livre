use std::fmt::Debug;

/// Location of the indirect object that a reference points to. This type is used by the
/// reference-to-byte-offset mapping.
///
/// The PDF specification allows indirect objects to be included within an object stream.
/// Livre encodes that fact within the `RefLocation` object directly.
///
/// ## Side note: performance implication
///
/// We might be better off using two dedicated data structures instead of a single one with this
/// enum type, since it breaks the alignement... Do not get to attached to the `RefLocation` type,
/// it may be removed at some point.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RefLocation {
    /// Byte offset of the object in the file.
    Plain(usize),
    /// Object number of the object stream holding the object. The stream's header lists its
    /// objects by number, which is how the object is found: its index within the stream, also
    /// written in the cross-reference stream, is not kept.
    Compressed { stream_id: usize },
}
