//! The text features of the py-pdf benchmark, through `group` and `join`, and the invariants
//! of the grouping.
//!
//! Each fixture isolates one feature of text extraction. The expected texts and the checks
//! are the benchmark's, from `pdf_benchmark/features.py`: the text of a page is its runs
//! grouped into paragraphs and joined.
//!
//! The fixtures are not in the repository: Nix generates them (`nix/py-pdf-features.nix`)
//! and the dev shell names their directory in `LIVRE_PY_PDF_FEATURES`.

use livre::extraction::Rectangle;
use livre::{
    content::{Font, FontId, Fonts, PageText, Run},
    extraction::{extract, Extract, Name, ReferenceId},
    InMemoryDocument,
};
use livre_layout::{group, join, Paragraph, Thresholds};

/// The variable naming the directory of the fixtures.
const FEATURES_VARIABLE: &str = "LIVRE_PY_PDF_FEATURES";

/// Every fixture of the directory `LIVRE_PY_PDF_FEATURES` names.
const FIXTURES: [&str; 9] = [
    "simple-text",
    "line-break",
    "space-from-a-tj-offset",
    "space-from-the-position",
    "rotated-text",
    "superscript",
    "two-columns",
    "right-to-left",
    "fake-bold",
];

/// The columns of "Two columns", left then right, as `features.py` writes them.
const COLUMNS: [[&str; 4]; 2] = [
    [
        "The left column starts",
        "here and continues in",
        "two more short lines",
        "until it ends here.",
    ],
    [
        "The right column comes",
        "after the left one and",
        "has to be read after",
        "the whole left column.",
    ],
];

/// The font the benchmark writes inline as `/F1`, in `features.py`'s `HELVETICA`.
const HELVETICA: &[u8] =
    b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

/// The text of the only page of the fixture `<name>.pdf`, as [`Page::text`] gives it.
///
/// [`Page::text`]: livre::structure::Page::text
///
/// # Panics
///
/// If `LIVRE_PY_PDF_FEATURES` is unset, or the file does not parse or has another number
/// of pages.
fn page_text(name: &str) -> PageText {
    let Some(directory) = std::env::var_os(FEATURES_VARIABLE) else {
        panic!(
            "{FEATURES_VARIABLE} is unset: it names the directory of the py-pdf feature PDFs. \
             The dev shell (`nix develop`) sets it."
        );
    };
    let path = std::path::Path::new(&directory).join(format!("{name}.pdf"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let path = path.display();
    let doc = InMemoryDocument::extract(&mut bytes.as_slice().as_ref())
        .unwrap_or_else(|e| panic!("{path} parses: {e:?}"));
    let pages = doc.pages().expect("the page tree resolves");
    let [page] = pages.as_slice() else {
        panic!("{path} has {} pages, not one", pages.len());
    };
    page.text(&doc).expect("the page's text resolves")
}

/// The runs and fonts of the only page of the fixture `<name>.pdf`.
///
/// livre reads the `/Font` map's values as references only and leaves out a font written
/// inline, as the benchmark writes `/F1`. When the page is left with no font at all, the
/// benchmark's Helvetica is supplied as `/F1`, over the same content.
///
/// # Panics
///
/// If the file does not parse, has another number of pages, or its runs give an error.
fn page(name: &str) -> (Vec<Run>, Fonts) {
    let mut text = page_text(name);
    // `Fonts` cannot be extended, so the fallback replaces them: only when there are none,
    // which keeps the `/C1` of "Right to left", the one fixture whose font is a reference.
    if *text.fonts() == Fonts::empty() {
        let dict: &[u8] = HELVETICA;
        let font: Font = extract(&mut dict.as_ref()).expect("the Helvetica dictionary parses");
        let fonts = [(Name::from("F1"), FontId::from(ReferenceId::first(1)), font)]
            .into_iter()
            .collect();
        text = PageText::new(text.content().to_vec(), fonts);
    }
    let runs = text
        .runs()
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|e| panic!("{name}: the runs give an error: {e:?}"));
    (runs, text.fonts().clone())
}

/// The text of the fixture `name`: its runs grouped and joined, with the default thresholds.
fn text(name: &str) -> String {
    let (runs, fonts) = page(name);
    join(&group(&runs, &fonts, &Thresholds::default()))
}

/// The runs and fonts of every page of `livre`'s fixture `../livre/tests/resources/<name>.pdf`,
/// whose fonts are references.
///
/// # Panics
///
/// If the file does not parse, or a page's text or runs give an error.
fn livre_pages(name: &str) -> Vec<(Vec<Run>, Fonts)> {
    let path = format!("../livre/tests/resources/{name}.pdf");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let doc = InMemoryDocument::extract(&mut bytes.as_slice().as_ref())
        .unwrap_or_else(|e| panic!("{path} parses: {e:?}"));
    let pages = doc.pages().expect("the page tree resolves");
    pages
        .iter()
        .map(|page| {
            let text = page.text(&doc).expect("the page's text resolves");
            let runs = text
                .runs()
                .collect::<Result<Vec<_>, _>>()
                .unwrap_or_else(|e| panic!("{path}: the runs give an error: {e:?}"));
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

/// Checks the invariants of [`group`] on `runs`, and returns the paragraphs.
///
/// Every run index appears in exactly one line, the paragraphs come in the order of their
/// first run, no line or paragraph is empty, and every line lies within its paragraph.
fn check_invariants(context: &str, runs: &[Run], fonts: &Fonts) -> Vec<Paragraph> {
    let paragraphs = group(runs, fonts, &Thresholds::default());

    // In order as well as each once: lines and paragraphs keep the order of the runs.
    let indices: Vec<usize> = paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|line| line.runs.iter().copied())
        .collect();
    assert_eq!(indices, (0..runs.len()).collect::<Vec<_>>(), "{context}");

    let firsts: Vec<usize> = paragraphs
        .iter()
        .map(|p| p.lines.first().and_then(|line| line.runs.first()).copied())
        .collect::<Option<_>>()
        .unwrap_or_else(|| panic!("{context}: an empty paragraph or line"));
    assert!(firsts.is_sorted_by(|a, b| a < b), "{context}: {firsts:?}");

    for paragraph in &paragraphs {
        assert!(!paragraph.lines.is_empty(), "{context}");
        let bounds = paragraph.bounds();
        for line in &paragraph.lines {
            assert!(!line.runs.is_empty(), "{context}");
            assert!(contains(&bounds, &line.bounds()), "{context}: {line:?}");
        }
    }
    paragraphs
}

/// The benchmark's `normalize`: drops the invisible marks of text direction, then joins
/// the words, split on whitespace, with single spaces.
fn normalize(text: &str) -> String {
    let marks = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.replace(marks, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The benchmark's `has_two_lines`, the check of "Line break".
fn has_two_lines(text: &str) -> bool {
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(normalize)
        .collect();
    lines == ["First line", "Second line"]
}

/// The benchmark's `is_column_order`, the check of "Two columns": every line of both
/// columns is found, the left column's before the right one's.
fn is_column_order(text: &str) -> bool {
    let normalized = normalize(text);
    let positions: Option<Vec<usize>> = COLUMNS
        .iter()
        .flatten()
        .map(|line| normalized.find(line))
        .collect();
    positions.is_some_and(|positions| positions.is_sorted())
}

#[test]
fn simple_text() {
    assert_eq!(normalize(&text("simple-text")), "Hello World");
}

#[test]
fn space_from_a_tj_offset() {
    assert_eq!(normalize(&text("space-from-a-tj-offset")), "Hello World");
}

#[test]
fn space_from_the_position() {
    assert_eq!(normalize(&text("space-from-the-position")), "Hello World");
}

#[test]
fn rotated_text() {
    assert_eq!(normalize(&text("rotated-text")), "Rotated text");
}

#[test]
fn superscript() {
    assert_eq!(normalize(&text("superscript")), "E = mc2");
}

#[test]
fn line_break() {
    let text = text("line-break");
    assert!(has_two_lines(&text), "{text:?}");

    let (runs, fonts) = page("line-break");
    let paragraphs = group(&runs, &fonts, &Thresholds::default());
    let [paragraph] = paragraphs.as_slice() else {
        panic!("{} paragraphs, not one: {text:?}", paragraphs.len());
    };
    assert_eq!(paragraph.lines.len(), 2, "{text:?}");
}

// Fails: the rows are written left, right, left, right, and lines keep the content
// stream's order, so each row is one line holding both columns. Reading order is a later
// layer's job.
#[test]
fn two_columns_is_not_in_column_order() {
    let text = text("two-columns");
    assert!(!is_column_order(&text), "{text:?}");
}

// Fails: the Hebrew letters are shown left to right, last letter first, and lines keep
// the order they are shown in. Reordering them is the job of a later layer for
// bidirectional text.
#[test]
fn right_to_left_is_in_shown_order() {
    let text = text("right-to-left");
    assert_ne!(normalize(&text), "שלום", "{text:?}");
}

// Fails: the word is drawn twice, 0.4 points apart, and both copies are kept. Removing
// overprinted copies is the job of a later deduplication layer.
#[test]
fn fake_bold_is_not_deduplicated() {
    let text = text("fake-bold");
    assert_ne!(normalize(&text), "Bold", "{text:?}");
}

#[test]
fn every_fixture_keeps_the_invariants() {
    for name in FIXTURES {
        let (runs, fonts) = page(name);
        check_invariants(name, &runs, &fonts);
    }
}

/// `livre`'s fixtures with several runs a page. Their grouped text has not been judged by
/// eye, so it is printed, under `--nocapture`, rather than compared.
#[test]
fn livre_fixtures_keep_the_invariants() {
    for name in ["letter", "kerned", "composite", "encodings"] {
        for (number, (runs, fonts)) in livre_pages(name).iter().enumerate() {
            let context = format!("{name}, page {}", number + 1);
            let paragraphs = check_invariants(&context, runs, fonts);
            println!("--- {context} ---\n{}", join(&paragraphs));
        }
    }
}

#[test]
fn no_fixture_gives_a_run_error() {
    for name in FIXTURES {
        // `page` panics on the first error the runs give.
        let (runs, _) = page(name);
        assert!(!runs.is_empty(), "{name} has no runs");
    }
}

// livre does not read font dictionaries written inline in `/Resources /Font`: the eight
// Helvetica fixtures lose their `/F1`, and `page` supplies it. When livre reads them, this
// test fails and the fallback of `page` goes.
#[test]
fn inline_fonts_are_left_out() {
    for name in FIXTURES {
        let fonts = page_text(name).fonts().clone();
        if name == "right-to-left" {
            assert!(fonts.id(&Name::from("C1")).is_some(), "{name}");
        } else {
            assert!(fonts.id(&Name::from("F1")).is_none(), "{name}");
        }
    }
}
