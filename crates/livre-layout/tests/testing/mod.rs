//! Helpers the integration tests share: reading a document's pages, and the invariants of
//! the grouping.

use std::path::Path;

use livre::extraction::Rectangle;
use livre::{
    content::{Fonts, Run},
    extraction::Extract,
    InMemoryDocument,
};
use livre_layout::{group, lines, Boundary, Line, Paragraph, Thresholds};

/// The runs and fonts of every page of the PDF at `path`, in page order.
///
/// # Panics
///
/// If the file cannot be read or does not parse, or a page's text or runs give an error.
pub fn pages(path: &Path) -> Vec<(Vec<Run>, Fonts)> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let path = path.display();
    let doc = InMemoryDocument::extract(&mut bytes.as_slice().as_ref())
        .unwrap_or_else(|e| panic!("{path} parses: {e:?}"));
    let pages = doc.pages().expect("the page tree resolves");
    pages
        .iter()
        .enumerate()
        .map(|(index, page)| {
            let number = index + 1;
            let text = page
                .text(&doc)
                .unwrap_or_else(|e| panic!("{path}, page {number}: the text resolves: {e:?}"));
            let runs = text
                .runs()
                .collect::<Result<Vec<_>, _>>()
                .unwrap_or_else(|e| panic!("{path}, page {number}: the runs give an error: {e:?}"));
            (runs, text.fonts().clone())
        })
        .collect()
}

/// Whether `outer` contains `inner`, up to rounding.
fn contains(outer: &Rectangle, inner: &Rectangle) -> bool {
    const EPSILON: f32 = 1e-3;
    outer.xmin <= inner.xmin + EPSILON
        && outer.ymin <= inner.ymin + EPSILON
        && outer.xmax >= inner.xmax - EPSILON
        && outer.ymax >= inner.ymax - EPSILON
}

/// Checks the invariants of [`group`] on `runs`, with the default thresholds, and returns
/// the paragraphs.
///
/// Every run index appears in exactly one line, every line that is not blank in exactly one
/// paragraph, the paragraphs come in the order of their first run, no line or paragraph is
/// empty, every line lies within its paragraph, and has
/// one joint per run after the first, none of which failed a condition. Likewise, every
/// paragraph has one step per line after the first, none of which failed a condition, and
/// every step counts the blank lines between its two lines.
///
/// # Panics
///
/// On the first invariant broken, with `context` in the message.
pub fn check_invariants(context: &str, runs: &[Run], fonts: &Fonts) -> Vec<Paragraph> {
    let thresholds = Thresholds::default();
    let paragraphs = group(runs, fonts, &thresholds);

    // In order as well as each once: lines keep the order of the runs, and paragraphs that
    // of the lines that are not blank.
    let lines = lines(runs, fonts, &thresholds);
    let indices: Vec<usize> = lines
        .iter()
        .flat_map(|line| line.runs.iter().copied())
        .collect();
    assert_eq!(indices, (0..runs.len()).collect::<Vec<_>>(), "{context}");
    let kept: Vec<&Line> = paragraphs.iter().flat_map(|p| &p.lines).collect();
    let expected: Vec<&Line> = lines.iter().filter(|line| !line.is_blank()).collect();
    assert_eq!(kept, expected, "{context}");

    // The blank lines before each line with text, since the one before it.
    let mut skipped = Vec::new();
    let mut blank = 0;
    for line in &lines {
        if line.is_blank() {
            blank += 1;
        } else {
            skipped.push(std::mem::take(&mut blank));
        }
    }
    let mut skipped = skipped.into_iter();
    for paragraph in &paragraphs {
        let before = skipped.next();
        if let Boundary::Measured(step) = paragraph.before {
            assert_eq!(Some(step.blank), before, "{context}: {paragraph:?}");
        }
        for step in &paragraph.joints {
            assert_eq!(Some(step.blank), skipped.next(), "{context}: {paragraph:?}");
        }
    }

    let firsts: Vec<usize> = paragraphs
        .iter()
        .map(|p| p.lines.first().and_then(|line| line.runs.first()).copied())
        .collect::<Option<_>>()
        .unwrap_or_else(|| panic!("{context}: an empty paragraph or line"));
    assert!(firsts.is_sorted_by(|a, b| a < b), "{context}: {firsts:?}");

    for paragraph in &paragraphs {
        assert!(!paragraph.lines.is_empty(), "{context}");
        assert_eq!(
            paragraph.joints.len() + 1,
            paragraph.lines.len(),
            "{context}: {paragraph:?}"
        );
        for step in &paragraph.joints {
            assert!(
                step.failed(&thresholds).is_empty(),
                "{context}: {paragraph:?}"
            );
        }
        let bounds = paragraph.bounds();
        for line in &paragraph.lines {
            assert!(!line.runs.is_empty(), "{context}");
            assert_eq!(
                line.joints.len() + 1,
                line.runs.len(),
                "{context}: {line:?}"
            );
            for joint in &line.joints {
                assert!(
                    joint.gap.failed(&thresholds).is_empty(),
                    "{context}: {line:?}"
                );
            }
            assert!(contains(&bounds, &line.bounds()), "{context}: {line:?}");
        }
    }
    paragraphs
}
