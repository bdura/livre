//! The layout sample, typeset by Typst, through `group`: the invariants on every page, what
//! the default thresholds make of the prose, and the cases they are known to miss.
//!
//! The sample is not in the repository: Nix typesets it from `nix/layout-sample.typ`
//! (`nix/layout-sample.nix`) and the dev shell names the file in `LIVRE_LAYOUT_SAMPLE`.
//! Each page sits under a heading naming its case, so every page's first paragraph is that
//! heading, set larger than the text.

mod testing;

use livre::content::{Fonts, Run};
use livre_layout::{group, Boundary, Paragraph, ParagraphCondition, Thresholds};
use testing::check_invariants;

/// The variable naming the sample's file.
const SAMPLE_VARIABLE: &str = "LIVRE_LAYOUT_SAMPLE";

/// The runs and fonts of every page of the sample.
///
/// # Panics
///
/// If `LIVRE_LAYOUT_SAMPLE` is unset, or the file does not parse, or a page's runs give an
/// error.
fn sample() -> Vec<(Vec<Run>, Fonts)> {
    let Some(path) = std::env::var_os(SAMPLE_VARIABLE) else {
        panic!(
            "{SAMPLE_VARIABLE} is unset: it names the layout sample, `layout.pdf`. \
             The dev shell (`nix develop`) sets it."
        );
    };
    testing::pages(std::path::Path::new(&path))
}

/// The paragraphs of page `number`, counted from 1, with the default thresholds.
fn paragraphs(number: usize) -> Vec<Paragraph> {
    let pages = sample();
    let (runs, fonts) = &pages[number - 1];
    group(runs, fonts, &Thresholds::default())
}

/// The number of lines of each paragraph.
fn line_counts(paragraphs: &[Paragraph]) -> Vec<usize> {
    paragraphs.iter().map(|p| p.lines.len()).collect()
}

#[test]
fn the_sample_has_five_pages_of_text() {
    let pages = sample();
    assert_eq!(pages.len(), 5);
    for (number, (runs, _)) in pages.iter().enumerate() {
        assert!(!runs.is_empty(), "page {} has no runs", number + 1);
    }
}

#[test]
fn every_page_keeps_the_invariants() {
    for (number, (runs, fonts)) in sample().iter().enumerate() {
        check_invariants(&format!("layout sample, page {}", number + 1), runs, fonts);
    }
}

// The source has seven paragraphs under the heading, but the defaults give one: with the
// 1.2em Typst puts between paragraphs, their baselines are between 1.8 and 1.9 sizes apart,
// under `max_leading` (two sizes), so the blank reads as ordinary leading.
#[test]
fn spaced_prose_is_one_paragraph() {
    let paragraphs = paragraphs(1);
    let [heading, prose] = paragraphs.as_slice() else {
        panic!("{} paragraphs, not two", paragraphs.len());
    };
    assert_eq!(heading.text(), "Prose, paragraphes espacés");
    assert!(
        prose.text().starts_with("Nos lectrices nous pardonneront"),
        "{}",
        prose.text()
    );
}

// Fails: the rule only sees left alignment, so each indented first line stands apart from
// the rest of its paragraph. The four paragraphs give eight.
#[test]
fn indented_paragraphs_split_after_their_first_line() {
    let paragraphs = paragraphs(2);
    assert_eq!(paragraphs.len(), 9);

    // After the heading, a first line alone, then the rest of its paragraph.
    let firsts: Vec<&Paragraph> = paragraphs[1..].iter().step_by(2).collect();
    assert!(
        firsts.iter().all(|p| p.lines.len() == 1),
        "{:?}",
        line_counts(&paragraphs)
    );
    let firsts: Vec<String> = firsts.into_iter().map(Paragraph::text).collect();
    let openings = [
        "Enfin on fit",
        "L’idée-mère",
        "Et non-seulement",
        "Ainsi, durant",
    ];
    for (first, opening) in firsts.iter().zip(openings) {
        assert!(first.starts_with(opening), "{first:?}");
    }

    // The rest of each paragraph starts back at the margin, out of line with its indented
    // first line.
    for rest in paragraphs[2..].iter().step_by(2) {
        let Boundary::Measured(step) = rest.before else {
            panic!("not measured: {:?}", rest.before);
        };
        assert_eq!(
            step.failed(&Thresholds::default()),
            [ParagraphCondition::Alignment],
            "{step:?}"
        );
    }
}

// Fails: the rule only sees left alignment, and the lines of the centred and right-aligned
// blocks all start at different places, so each is a paragraph.
#[test]
fn centred_and_right_aligned_lines_are_a_paragraph_each() {
    let paragraphs = paragraphs(3);
    assert_eq!(line_counts(&paragraphs), [1; 7]);
}
