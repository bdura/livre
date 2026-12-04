//! Lines and paragraphs from the text runs of [`livre`].
//!
//! `livre` yields a page's text as the PDF shows it: one [`Run`](livre::content::Run) per
//! shown string, with its position, its font and nothing added. A PDF records where glyphs
//! are drawn, not which words, lines or paragraphs they form, so everything built from runs
//! is inferred. This crate holds those heuristics, and `livre` none of them: `livre`
//! reports what the PDF says, this crate's output is heuristic, steered by [`Thresholds`].
//!
//! The crate reads runs through `livre`'s public API only.
//!
//! A page's plain text is three calls: collect its runs, [`group`] them into paragraphs,
//! [`join`] the paragraphs.
//!
//! ```
//! use livre::InMemoryDocument;
//! use livre_layout::{group, join, Thresholds};
//!
//! /// The plain text of each page of the PDF in `bytes`.
//! fn page_texts(bytes: &[u8]) -> Result<Vec<String>, livre::Error> {
//!     let doc = InMemoryDocument::from_bytes(bytes)?;
//!     let mut texts = Vec::new();
//!     for page in doc.pages()? {
//!         let text = page.text(&doc)?;
//!         let runs = text.runs().collect::<Result<Vec<_>, _>>()?;
//!         let paragraphs = group(&runs, text.fonts(), &Thresholds::default());
//!         texts.push(join(&paragraphs));
//!     }
//!     Ok(texts)
//! }
//! # let bytes = std::fs::read("../livre/tests/resources/letter.pdf").unwrap();
//! # assert!(!page_texts(&bytes)?.concat().is_empty());
//! # Ok::<(), livre::Error>(())
//! ```

// The crate's README and the repository's README copy the example above, the one compiled:
// change it here first.
#![forbid(unsafe_code)]

mod boundary;
mod geometry;
mod group;
mod lines;
mod paragraphs;
#[cfg(test)]
mod testing;

pub use boundary::Boundary;
pub use group::{group, join};
pub use lines::{lines, Joint, Line, LineCondition, RunGap};
pub use paragraphs::{paragraphs, LineStep, Paragraph, ParagraphCondition};

/// The knobs of the grouping rules.
///
/// Every distance is measured in the frame of the previous run or line and divided by its
/// drawn font size, the length of its `up` vector, before it is compared to a threshold: the
/// fields are fractions of that size, so they hold whatever the page's units and orientation.
///
/// The defaults are starting values, to be tuned on real documents, not settled ones.
///
/// The struct is `#[non_exhaustive]`, so other values start from the defaults and are
/// assigned field by field, the form the demo's "copy" button gives:
///
/// ```
/// use livre_layout::Thresholds;
///
/// let mut thresholds = Thresholds::default();
/// thresholds.alignment_tolerance = 0.8;
/// thresholds.max_leading = 2.6;
/// # assert_ne!(thresholds, Thresholds::default());
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Thresholds {
    /// How far a run's start may lie from the line's baseline, across it, for the run to join
    /// the line. A fraction of the drawn font size; loose enough by default to keep a
    /// superscript on its line.
    pub baseline_tolerance: f32,
    /// The gap along the baseline, from one run's end to the next one's start, above which a
    /// space is inserted between them; a smaller gap is kerning. A gap backwards by more than
    /// this starts a new line. A fraction of the drawn font size.
    pub space_gap: f32,
    /// How far a line's start may lie from the previous line's start, along the baseline, for
    /// the line to join its paragraph. A fraction of the drawn font size.
    pub alignment_tolerance: f32,
    /// How far below the previous line a line may lie, across the baseline, for the line to
    /// join its paragraph. A fraction of the drawn font size.
    pub max_leading: f32,
    /// How much two consecutive lines' drawn font sizes may differ for them to share a
    /// paragraph, so that a heading stays out of the body under it. A relative difference
    /// between the two sizes.
    pub size_tolerance: f32,
}

/// Starting values: 0.5, 0.2, 0.5, 2.0 and 0.05, in field order.
impl Default for Thresholds {
    fn default() -> Self {
        Self {
            baseline_tolerance: 0.5,
            space_gap: 0.2,
            alignment_tolerance: 0.5,
            max_leading: 2.0,
            size_tolerance: 0.05,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_default_has_the_starting_values() {
        let thresholds = Thresholds::default();
        assert_eq!(thresholds.baseline_tolerance, 0.5);
        assert_eq!(thresholds.space_gap, 0.2);
        assert_eq!(thresholds.alignment_tolerance, 0.5);
        assert_eq!(thresholds.max_leading, 2.0);
        assert_eq!(thresholds.size_tolerance, 0.05);
    }
}
