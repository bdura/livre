//! The entry points: runs to paragraphs, paragraphs to text.

use livre::content::{Fonts, Run};

use crate::{lines, paragraphs, Paragraph, Thresholds};

/// Groups a page's `runs` into lines, then the lines into paragraphs.
///
/// The same as [`paragraphs`]`(`[`lines`]`(runs, fonts, thresholds), thresholds)`: see
/// there for the rules.
///
/// The paragraphs come in content stream order: the order of each paragraph's first run in
/// `runs`. That is the order the PDF draws them in, not reading order; in two columns
/// written row by row, for instance, they interleave. A caller wanting another order sorts
/// the list, by [`Paragraph::bounds`] for instance, then hands it to [`join`].
pub fn group(runs: &[Run], fonts: &Fonts, thresholds: &Thresholds) -> Vec<Paragraph> {
    paragraphs(lines(runs, fonts, thresholds), thresholds)
}

/// The paragraphs' [texts](Paragraph::text), in the order given, separated by a blank line.
///
/// The order is the caller's: nothing is sorted. There is no separator after the last
/// paragraph. [`paragraphs`] leaves blank lines out, so the text holds no empty or
/// whitespace-only block.
pub fn join(paragraphs: &[Paragraph]) -> String {
    let texts: Vec<String> = paragraphs.iter().map(Paragraph::text).collect();
    texts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{fonts, runs};

    /// Two paragraphs of two lines each: `a`, `b`, then `c`, `d` after a blank line.
    const TWO_PARAGRAPHS: &[u8] = b"BT /F1 12 Tf 72 700 Td (a) Tj 0 -14 Td (b) Tj \
                                    0 -40 Td (c) Tj 0 -14 Td (d) Tj ET";

    fn two_paragraphs() -> Vec<Paragraph> {
        group(&runs(TWO_PARAGRAPHS), &fonts(), &Thresholds::default())
    }

    #[test]
    fn join_separates_paragraphs_by_a_blank_line() {
        assert_eq!(join(&two_paragraphs()), "a\nb\n\nc\nd");
    }

    #[test]
    fn join_follows_the_order_given() {
        let mut paragraphs = two_paragraphs();
        paragraphs.reverse();
        assert_eq!(join(&paragraphs), "c\nd\n\na\nb");
    }

    #[test]
    fn join_leaves_out_a_stray_space() {
        let content = b"BT /F1 12 Tf 72 700 Td (a) Tj ET BT /F1 12 Tf 300 650 Td ( ) Tj ET \
                        BT /F1 12 Tf 72 600 Td (b) Tj ET";
        let paragraphs = group(&runs(content), &fonts(), &Thresholds::default());
        assert_eq!(join(&paragraphs), "a\n\nb");
    }

    /// A known miss: the space ends the line, and the two halves, level, are no paragraph.
    #[test]
    fn join_splits_a_line_at_a_space_drawn_elsewhere() {
        let content = b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 300 650 Td ( ) Tj ET \
                        BT /F1 12 Tf 110 700 Td (World) Tj ET";
        let paragraphs = group(&runs(content), &fonts(), &Thresholds::default());
        assert_eq!(join(&paragraphs), "Hello\n\nWorld");
    }

    #[test]
    fn join_of_no_paragraph_is_empty() {
        assert_eq!(join(&[]), "");
    }

    #[test]
    fn group_is_paragraphs_of_lines() {
        let runs = runs(TWO_PARAGRAPHS);
        let thresholds = Thresholds::default();
        let expected = paragraphs(lines(&runs, &fonts(), &thresholds), &thresholds);
        assert_eq!(expected.len(), 2);
        assert_eq!(group(&runs, &fonts(), &thresholds), expected);
    }
}
