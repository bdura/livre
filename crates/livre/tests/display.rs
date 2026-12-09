//! `Page::display` against poppler, on `text-display.pdf`: one page per `/Rotate` value
//! under an inherited `/CropBox`. The expected values are in `text-display.txt`, with the
//! command that produced them.

use livre::{
    content::{DefaultUser, Displayed, Matrix, Point, Run},
    structure::{Page, PageDisplay},
    InMemoryDocument,
};

const FIXTURE: &str = "tests/resources/text-display.pdf";
const GOLDEN: &str = "tests/resources/text-display.txt";

/// A word box from poppler, in displayed space.
#[derive(Debug)]
struct WordBox {
    xmin: f32,
    ymin: f32,
    xmax: f32,
    ymax: f32,
}

/// A line of `text-display.txt`.
#[derive(Debug)]
struct Golden {
    rotate: u16,
    width: f32,
    height: f32,
    first: WordBox,
    last: WordBox,
}

/// Parses `rotate width height` and two word boxes of four numbers each, one page per
/// line, skipping blank and `#` lines.
fn read_golden() -> Vec<Golden> {
    std::fs::read_to_string(GOLDEN)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(fields.len(), 11, "{line:?}");
            let number = |i: usize| -> f32 { fields[i].parse().unwrap() };
            let word = |i: usize| WordBox {
                xmin: number(i),
                ymin: number(i + 1),
                xmax: number(i + 2),
                ymax: number(i + 3),
            };
            Golden {
                rotate: fields[0].parse().unwrap(),
                width: number(1),
                height: number(2),
                first: word(3),
                last: word(7),
            }
        })
        .collect()
}

fn read_document(path: &str) -> InMemoryDocument {
    let bytes = std::fs::read(path).unwrap();
    InMemoryDocument::from_bytes(&bytes).unwrap()
}

fn runs(doc: &InMemoryDocument, page: &Page) -> Vec<Run> {
    page.text(doc)
        .unwrap()
        .runs()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The runs on the baseline of the first run. `text.pdf` is set horizontally in default
/// user space, so they share its `y`.
fn first_line(runs: &[Run]) -> &[Run] {
    let y = runs[0].start().y;
    let count = runs
        .iter()
        .take_while(|run| (run.start().y - y).abs() < 1e-2)
        .count();
    &runs[..count]
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

/// Checks `point` against poppler's `word` box. Along the baseline, `x` if `along_x` and `y`
/// otherwise, the coordinate is the box's lower edge if `at_min` and its upper edge if not.
/// Across it, the coordinate falls inside the box: poppler's box spans ascent to descent,
/// so only the baseline's position within it is compared, not a height.
fn assert_on_box(point: Point<Displayed>, word: &WordBox, along_x: bool, at_min: bool, what: &str) {
    let (along, across, lo, hi, across_lo, across_hi) = if along_x {
        (point.x, point.y, word.xmin, word.xmax, word.ymin, word.ymax)
    } else {
        (point.y, point.x, word.ymin, word.ymax, word.xmin, word.xmax)
    };
    let edge = if at_min { lo } else { hi };
    assert!(
        close(along, edge),
        "{what}: along the baseline, expected {edge}, got {along} ({point:?}, {word:?})"
    );
    assert!(
        across_lo <= across && across <= across_hi,
        "{what}: across the baseline, {across} is outside [{across_lo}, {across_hi}] \
         ({point:?}, {word:?})"
    );
}

#[test]
fn the_golden_file_lists_the_four_rotations() {
    let rotations: Vec<u16> = read_golden().iter().map(|golden| golden.rotate).collect();
    assert_eq!(rotations, [0, 90, 180, 270]);
}

#[test]
fn each_page_has_the_displayed_size_of_the_golden_file() {
    let doc = read_document(FIXTURE);
    let pages = doc.pages().unwrap();
    let golden = read_golden();
    assert_eq!(pages.len(), golden.len());

    for (page, golden) in pages.iter().zip(&golden) {
        let PageDisplay { width, height, .. } = page.display().unwrap();
        assert_eq!(
            (width, height),
            (golden.width, golden.height),
            "/Rotate {}",
            golden.rotate
        );
    }
}

/// The first run starts, and the first line's last run ends, where poppler puts the first and
/// the last word of the line once the page is cropped and turned.
#[test]
fn the_first_line_lands_on_poppler_word_boxes() {
    let doc = read_document(FIXTURE);
    let pages = doc.pages().unwrap();
    let golden = read_golden();
    assert_eq!(pages.len(), golden.len());

    for (page, golden) in pages.iter().zip(&golden) {
        let matrix = page.display().unwrap().matrix;
        let runs = runs(&doc, page);
        let line = first_line(&runs);
        let start = matrix.apply(line[0].start());
        let end = matrix.apply(line[line.len() - 1].end());

        // `/Rotate` turns the page clockwise, so the baseline, rightwards on the upright
        // page, runs right, down, left then up on the display, whose `y` points down.
        let (along_x, forward) = match golden.rotate {
            0 => (true, true),
            90 => (false, true),
            180 => (true, false),
            270 => (false, false),
            other => panic!("unexpected /Rotate {other}"),
        };
        let rotate = golden.rotate;
        assert_on_box(
            start,
            &golden.first,
            along_x,
            forward,
            &format!("/Rotate {rotate}, start of the first run"),
        );
        assert_on_box(
            end,
            &golden.last,
            along_x,
            !forward,
            &format!("/Rotate {rotate}, end of the first line"),
        );
    }
}

#[test]
fn rotation_changes_the_display_not_the_runs() {
    let doc = read_document(FIXTURE);
    let summary = |page: &Page| -> Vec<_> {
        runs(&doc, page)
            .into_iter()
            .map(|run| (run.start(), run.end(), run.up(), run.into_text()))
            .collect()
    };

    let pages = doc.pages().unwrap();
    let expected = summary(&pages[0]);
    assert!(!expected.is_empty());
    for (i, page) in pages.iter().enumerate().skip(1) {
        assert_eq!(summary(page), expected, "page {i}");
    }
}

/// `text.pdf` has neither `/CropBox` nor `/Rotate`: the display flips `y` over the height
/// of its `/MediaBox [0 0 612 792]`.
#[test]
fn an_upright_uncropped_page_is_flipped_over_its_height() {
    let doc = read_document("tests/resources/text.pdf");
    let pages = doc.pages().unwrap();
    let display = pages[0].display().unwrap();

    let flip: Matrix<DefaultUser, Displayed> = Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, 792.0);
    assert_eq!(
        (display.width, display.height, display.matrix),
        (612.0, 792.0, flip)
    );
}
