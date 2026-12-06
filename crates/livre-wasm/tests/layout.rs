//! `Document::layout`: a page's runs grouped by `livre-layout`, named by their indices in
//! `Page::runs`, on the layout sample typeset by Nix (`nix/layout-sample.nix`), whose path the
//! dev shell sets in `LIVRE_LAYOUT_SAMPLE`, and on the letter for its blank lines.

mod testing;

use livre::InMemoryDocument;
use livre_wasm::{
    default_thresholds, Boundary, Document, Layout, LineCondition, RunGap, Thresholds,
};
use testing::single_page;

/// The variable naming the sample's file.
const SAMPLE_VARIABLE: &str = "LIVRE_LAYOUT_SAMPLE";

/// The bytes of the layout sample.
///
/// # Panics
///
/// If `LIVRE_LAYOUT_SAMPLE` is unset or names no readable file.
fn sample() -> Vec<u8> {
    let Some(path) = std::env::var_os(SAMPLE_VARIABLE) else {
        panic!(
            "{SAMPLE_VARIABLE} is unset: it names the layout sample, `layout.pdf`. \
             The dev shell (`nix develop`) sets it."
        );
    };
    std::fs::read(path).expect("the layout sample is readable")
}

/// Every paragraph of the sample on one page, every line its own paragraph on the others:
/// thresholds that group the sample otherwise than the defaults.
fn no_leading() -> livre_layout::Thresholds {
    let mut thresholds = livre_layout::Thresholds::default();
    thresholds.max_leading = 0.0;
    thresholds
}

/// The layout's text as `livre_layout::join` writes it: lines by a line feed, paragraphs by a
/// blank line.
fn joined(layout: &Layout) -> String {
    let paragraphs: Vec<String> = layout
        .paragraphs
        .iter()
        .map(|paragraph| {
            let lines: Vec<&str> = paragraph
                .lines
                .iter()
                .map(|&line| layout.lines[line].text.as_str())
                .collect();
            lines.join("\n")
        })
        .collect();
    paragraphs.join("\n\n")
}

#[test]
fn every_run_and_every_line_is_grouped_once() {
    let bytes = sample();
    let document = Document::open(&bytes).unwrap();
    assert!(document.page_count() > 0);

    for index in 0..document.page_count() {
        let run_count = document.page(index).unwrap().runs.len();
        let layout = document
            .layout(index, &livre_layout::Thresholds::default())
            .unwrap();

        let runs: Vec<usize> = layout.lines.iter().flat_map(|l| l.runs.clone()).collect();
        assert_eq!(runs, (0..run_count).collect::<Vec<_>>(), "page {index}");
        let lines: Vec<usize> = layout
            .paragraphs
            .iter()
            .flat_map(|p| p.lines.clone())
            .collect();
        let not_blank: Vec<usize> = (0..layout.lines.len())
            .filter(|&line| !layout.lines[line].blank)
            .collect();
        assert_eq!(lines, not_blank, "page {index}");

        for line in &layout.lines {
            assert_eq!(line.blank, line.text.trim().is_empty(), "page {index}");
            assert_eq!(line.joints.len(), line.runs.len() - 1, "page {index}");
        }
        for paragraph in &layout.paragraphs {
            assert_eq!(
                paragraph.joints.len(),
                paragraph.lines.len() - 1,
                "page {index}"
            );
        }
    }
}

#[test]
fn lines_join_as_livre_layout_joins_the_page() {
    let bytes = sample();
    let document = Document::open(&bytes).unwrap();
    let doc = InMemoryDocument::from_bytes(&bytes).unwrap();
    let thresholds = livre_layout::Thresholds::default();

    for (index, page) in doc.pages().unwrap().iter().enumerate() {
        let text = page.text(&doc).unwrap();
        let runs = text.runs().collect::<Result<Vec<_>, _>>().unwrap();
        let expected = livre_layout::join(&livre_layout::group(&runs, text.fonts(), &thresholds));

        let layout = document.layout(index, &thresholds).unwrap();
        assert_eq!(joined(&layout), expected, "page {index}");
    }
}

#[test]
fn a_second_call_regroups_the_kept_runs_under_its_thresholds() {
    let bytes = sample();
    let document = Document::open(&bytes).unwrap();
    let defaults = livre_layout::Thresholds::default();

    let first = document.layout(1, &defaults).unwrap();
    let second = document.layout(1, &no_leading()).unwrap();

    assert_ne!(first.paragraphs.len(), second.paragraphs.len());
    let fresh = Document::open(&bytes).unwrap();
    assert_eq!(second, fresh.layout(1, &no_leading()).unwrap());
    assert_eq!(first, fresh.layout(1, &defaults).unwrap());
}

#[test]
fn a_call_on_another_page_then_back_reads_each_page() {
    let bytes = sample();
    let document = Document::open(&bytes).unwrap();
    let fresh = |index| {
        Document::open(&bytes)
            .unwrap()
            .layout(index, &no_leading())
            .unwrap()
    };

    document.layout(1, &no_leading()).unwrap();
    assert_eq!(document.layout(2, &no_leading()).unwrap(), fresh(2));
    assert_eq!(document.layout(1, &no_leading()).unwrap(), fresh(1));
    assert_ne!(fresh(1), fresh(2));
}

#[test]
fn layout_past_the_last_page_is_none() {
    let bytes = sample();
    let document = Document::open(&bytes).unwrap();
    let thresholds = livre_layout::Thresholds::default();
    assert_eq!(document.layout(document.page_count(), &thresholds), None);
}

#[test]
fn a_page_stopped_by_an_error_is_laid_out_over_the_runs_before_it() {
    let bytes = single_page(
        "BT /F1 12 Tf 72 700 Td (a) Tj (b) Tj 0 -14 Td (c) Tj ET \
         BT /F1 12 Tf 72 600 Td (d) Tj ) ET",
    );
    let document = Document::open(&bytes).unwrap();
    let page = document.page(0).unwrap();
    assert!(page.error.is_some());
    assert!(!page.runs.is_empty());

    let layout = document
        .layout(0, &livre_layout::Thresholds::default())
        .unwrap();

    let runs: Vec<usize> = layout.lines.iter().flat_map(|l| l.runs.clone()).collect();
    assert_eq!(runs, (0..page.runs.len()).collect::<Vec<_>>());
    let texts: Vec<&str> = layout.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts[..2], ["ab", "c"]);
}

#[test]
fn default_thresholds_are_the_crates() {
    let ours = default_thresholds();
    let crates = livre_layout::Thresholds::default();
    assert_eq!(ours.baseline_tolerance, crates.baseline_tolerance);
    assert_eq!(ours.space_gap, crates.space_gap);
    assert_eq!(ours.column_gap, crates.column_gap);
    assert_eq!(ours.alignment_tolerance, crates.alignment_tolerance);
    assert_eq!(ours.max_leading, crates.max_leading);
    assert_eq!(ours.size_tolerance, crates.size_tolerance);
}

#[test]
fn thresholds_convert_field_by_field() {
    let thresholds = Thresholds {
        baseline_tolerance: 1.0,
        space_gap: 2.0,
        column_gap: 6.0,
        alignment_tolerance: 3.0,
        max_leading: 4.0,
        size_tolerance: 5.0,
    };
    let converted = livre_layout::Thresholds::from(thresholds);
    assert_eq!(converted.baseline_tolerance, 1.0);
    assert_eq!(converted.space_gap, 2.0);
    assert_eq!(converted.column_gap, 6.0);
    assert_eq!(converted.alignment_tolerance, 3.0);
    assert_eq!(converted.max_leading, 4.0);
    assert_eq!(converted.size_tolerance, 5.0);
}

#[test]
fn a_boundary_serialises_tagged_by_kind() {
    let json = |boundary: &Boundary<RunGap>| serde_json::to_value(boundary).unwrap();

    assert_eq!(
        json(&Boundary::First),
        serde_json::json!({ "kind": "first" })
    );
    assert_eq!(
        json(&Boundary::Unmeasurable),
        serde_json::json!({ "kind": "unmeasurable" })
    );
    assert_eq!(
        json(&Boundary::Measured(RunGap {
            parallel: true,
            across: 1.5,
            along: -0.5,
            failed: vec![LineCondition::Baseline, LineCondition::Behind],
        })),
        serde_json::json!({
            "kind": "measured",
            "parallel": true,
            "across": 1.5,
            "along": -0.5,
            "failed": ["baseline", "behind"],
        })
    );
}

#[test]
fn a_break_past_the_column_gap_fails_ahead() {
    let bytes = single_page("BT /F1 12 Tf 72 700 Td [(Name) -3000 (Type)] TJ ET");
    let document = Document::open(&bytes).unwrap();
    let layout = document
        .layout(0, &livre_layout::Thresholds::default())
        .unwrap();

    let [_, second] = layout.lines.as_slice() else {
        panic!("{} lines, not two: {layout:?}", layout.lines.len());
    };
    let Boundary::Measured(gap) = &second.before else {
        panic!("not measured: {:?}", second.before);
    };
    assert_eq!(gap.failed, [LineCondition::Ahead]);
    assert_eq!(
        serde_json::to_value(&gap.failed).unwrap(),
        serde_json::json!(["ahead"])
    );
}

/// The letter, whose page draws an empty paragraph as a lone space, dozens of times.
const LETTER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/letter.pdf"
));

#[test]
fn paragraphs_name_the_lines_with_text_and_count_the_blank_ones_between() {
    let document = Document::open(LETTER).unwrap();
    let thresholds = livre_layout::Thresholds::default();
    let layout = document.layout(0, &thresholds).unwrap();
    assert!(layout.lines.iter().any(|line| line.blank));

    // Every line with text, once and in order: a blank line is in no paragraph.
    let named: Vec<usize> = layout
        .paragraphs
        .iter()
        .flat_map(|p| p.lines.clone())
        .collect();
    let with_text: Vec<usize> = (0..layout.lines.len())
        .filter(|&line| !layout.lines[line].blank)
        .collect();
    assert_eq!(named, with_text);

    // The count `livre-layout` gives each step is the gap in the indices named here.
    let mut skipped = 0;
    for paragraph in &layout.paragraphs {
        for (pair, step) in paragraph.lines.windows(2).zip(&paragraph.joints) {
            assert_eq!(step.blank, pair[1] - pair[0] - 1, "{pair:?}");
            skipped += step.blank;
        }
    }
    for pair in layout.paragraphs.windows(2) {
        if let Boundary::Measured(step) = &pair[1].before {
            let above = pair[0].lines.last().unwrap();
            assert_eq!(step.blank, pair[1].lines[0] - above - 1);
            skipped += step.blank;
        }
    }
    assert!(skipped > 0);

    let doc = InMemoryDocument::from_bytes(LETTER).unwrap();
    let text = doc.pages().unwrap()[0].text(&doc).unwrap();
    let runs = text.runs().collect::<Result<Vec<_>, _>>().unwrap();
    let expected = livre_layout::join(&livre_layout::group(&runs, text.fonts(), &thresholds));
    assert_eq!(joined(&layout), expected);
}
