//! The data handed to the demo page: a plain mirror of what livre extracted, shaped for
//! serialisation so that livre's own types never commit to a wire format.
//!
//! Field names serialise as written (snake_case). Coordinates are in default user space
//! units, with the origin at the bottom left of the page.
//!
//! Each type derives [`Tsify`], so wasm-bindgen declares a TypeScript interface of the
//! same name for the page to type-check against. An absent `Option` is `null` on both
//! sides.

use serde::{Deserialize, Serialize};
use tsify::Tsify;

/// Everything livre extracted from one PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[tsify(missing_as_null)]
pub struct Analysis {
    /// Version of the livre crate that ran the analysis.
    pub version: String,
    /// Set when the document or its page tree could not be read, in which case `pages`
    /// is empty.
    pub document: Option<StageError>,
    /// The pages in page tree order.
    pub pages: Vec<Page>,
}

/// One page of the document, with what livre extracted from its content.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[tsify(missing_as_null)]
pub struct Page {
    /// Zero-based position in the flattened page tree.
    pub index: usize,
    /// The `MediaBox`, inherited from the page tree if the page has none.
    pub media_box: Rect,
    /// `true` when the page tree carries no `MediaBox` and `media_box` is US Letter.
    pub media_box_defaulted: bool,
    /// Size of a user space unit, in multiples of 1/72 inch.
    pub user_unit: f32,
    /// Every shown string of the page, in content stream order across its text objects,
    /// including those read before `error`. A run's position here is its index, the one
    /// `livre-layout` names it by.
    pub runs: Vec<Run>,
    /// The failure that stopped this page's extraction, if any.
    pub error: Option<StageError>,
}

/// A point in default user space units, or a vector between two such points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Tsify)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// A rectangle by its corners, in default user space units.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct Rect {
    pub xmin: f32,
    pub ymin: f32,
    pub xmax: f32,
    pub ymax: f32,
}

/// One shown string.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[tsify(missing_as_null)]
pub struct Run {
    /// Where the string starts, on its baseline: the point `(0, rise)` of text space through
    /// the text matrix and the CTM in force at `BT`.
    pub start: Point,
    /// Where the string ends: the same point once the text matrix has advanced past every
    /// glyph. Its `y` differs from `start`'s only under a rotated or skewed matrix.
    pub end: Point,
    /// Font resource name, lossily decoded as UTF-8.
    pub font: String,
    /// How the font is read, by its `/Subtype`; `None` when no font is selected.
    pub font_kind: Option<FontKind>,
    /// The font's `/BaseFont`, lossily decoded as UTF-8; `None` for a `Type3` font, which
    /// has none, or when no font is selected.
    pub base_font: Option<String>,
    /// The `Tf` operand, in text space units: the text matrix and the CTM are not applied,
    /// so a size of 1 may be drawn 26 tall. See [`up`](Self::up) for the size as drawn.
    pub size: f32,
    /// The font size as drawn, along the glyphs' vertical axis: the vector `(0, size)` of
    /// text space in default user space. Its length is the effective font size.
    pub up: Point,
    /// The font size as drawn, along the glyphs' horizontal axis: the vector
    /// `(size × Th, 0)` of text space in default user space, `Th` the horizontal scaling.
    /// Not square with `up` under a skewed matrix.
    pub across: Point,
    /// The decoded text, through the font's `/ToUnicode` or encoding: the characters'
    /// texts concatenated, U+FFFD in place of each code with no text.
    pub text: String,
    /// The string's codes as lowercase hex, each written at its byte length: two digits for
    /// a one-byte code, four for a two-byte one.
    pub bytes: String,
    /// One per character code, in string order.
    pub characters: Vec<Character>,
    /// The ordinal of the run's `BT` ... `ET` block among the page's text objects that
    /// show text, from 0: shared by the runs of one block, never decreasing along
    /// [`Page::runs`].
    pub text_object: usize,
}

/// One character code of a shown string, and the glyph it places.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[tsify(missing_as_null)]
pub struct Character {
    /// The code's numeric value.
    pub code: u32,
    /// Where the glyph starts, on the baseline, in default user space.
    pub start: Point,
    /// Where the glyph ends: its start advanced by its width and the spacing after it.
    pub end: Point,
    /// What the code stands for; `None` when neither `/ToUnicode` nor the encoding maps it.
    pub text: Option<String>,
}

/// The kind of font a run is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "kebab-case")]
pub enum FontKind {
    /// `Type1`, `MMType1` or `TrueType`.
    Simple,
    /// `Type3`.
    Type3,
    /// `Type0`: a composite font, its codes mapped to CIDs by a CMap.
    Composite,
}

/// Where and why extraction stopped.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct StageError {
    /// The step that failed.
    pub stage: Stage,
    /// The underlying error, `Debug`-formatted.
    pub message: String,
}

/// The step of the extraction that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    /// Reading the cross-reference chain and the catalog.
    Document,
    /// Flattening the page tree.
    Pages,
    /// Decoding and concatenating a page's content streams, and resolving its fonts.
    Content,
    /// Parsing a page's content stream into operators.
    Operators,
    /// Assembling a text object from its operators.
    TextObject,
}

/// The knobs of `livre-layout`'s grouping rules, field for field: see
/// `livre_layout::Thresholds` for what each one bounds. Every distance is a fraction of the
/// previous run's or line's drawn size; `size_tolerance` is a relative difference.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Tsify)]
pub struct Thresholds {
    /// How far a run's start may lie from the line's baseline, across it, for the run to join
    /// the line. A fraction of the previous run's drawn size.
    pub baseline_tolerance: f32,
    /// The gap along the baseline above which a space separates two runs; a gap backwards by
    /// more than this starts a new line. A fraction of the previous run's drawn size.
    pub space_gap: f32,
    /// The gap along the baseline above which the next run starts a new line: a gutter
    /// between cells or columns, not a word space. A fraction of the previous run's drawn size.
    pub column_gap: f32,
    /// How far a line's start may lie from the previous line's start, along the baseline, for
    /// the line to join its paragraph. A fraction of the previous line's drawn size.
    pub alignment_tolerance: f32,
    /// How far below the previous line a line may lie, across the baseline, for the line to
    /// join its paragraph. A fraction of the previous line's drawn size.
    pub max_leading: f32,
    /// How much two consecutive lines' drawn sizes may differ for them to share a paragraph.
    /// A relative difference between the two sizes.
    pub size_tolerance: f32,
}

/// A page grouped by `livre-layout` under given [`Thresholds`]: its lines, and its
/// paragraphs as runs of those lines.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct Layout {
    /// Every line of the page, in content stream order: each run of [`Page::runs`] lies in
    /// exactly one.
    pub lines: Vec<Line>,
    /// Every paragraph of the page, in content stream order: each line of
    /// [`lines`](Self::lines) that is not [`blank`](Line::blank) lies in exactly one, and a
    /// blank line in none.
    pub paragraphs: Vec<Paragraph>,
}

/// Consecutive runs on one baseline, with no gutter between them.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct Line {
    /// Indices into [`Page::runs`], increasing.
    pub runs: Vec<usize>,
    /// The runs' texts, with a space added at each joint whose [`space`](Joint::space) is
    /// set.
    pub text: String,
    /// Whether `text` is empty or whitespace only. A blank line is in no paragraph, and the
    /// line after it is measured against the last line with text.
    pub blank: bool,
    /// The start of the line's first run.
    pub start: Point,
    /// The end of the line's last run.
    pub end: Point,
    /// The `up` vector of the line's run with the largest drawn size.
    pub up: Point,
    /// What precedes the line: `first` for the page's first line, `unmeasurable` when the
    /// previous run or this line's first run has no drawn size or no direction, and otherwise
    /// the gap that broke the line.
    pub before: Boundary<RunGap>,
    /// One per run after the first: `joints[i]` lies between `runs[i]` and `runs[i + 1]`.
    pub joints: Vec<Joint>,
}

/// Consecutive lines stacked and aligned on their start.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct Paragraph {
    /// Indices into [`Layout::lines`], increasing; consecutive but for the blank lines
    /// between them.
    pub lines: Vec<usize>,
    /// What precedes the paragraph: `first` for the page's first paragraph, `unmeasurable`
    /// when the previous line or this paragraph's first line has no drawn size, and otherwise
    /// the step that broke the paragraph.
    pub before: Boundary<LineStep>,
    /// One per line after the first: `joints[i]` lies between `lines[i]` and `lines[i + 1]`.
    pub joints: Vec<LineStep>,
}

/// What precedes a line or a paragraph, tagged by `kind` so that TypeScript can narrow it.
/// A measured boundary carries the measure's fields beside its `kind`.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Boundary<M> {
    /// The first of the page.
    First,
    /// The previous run or line, or this one, has no drawn size or no direction: the break
    /// is forced, nothing was measured.
    Unmeasurable,
    /// A break, with what was measured; its `failed` is not empty.
    Measured(M),
}

/// The gap from a line's end to the next run's start, in fractions of the line's last
/// run's drawn size, measured in that run's frame.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct RunGap {
    /// Whether the two runs advance the same way, within about a degree.
    pub parallel: bool,
    /// Signed distance from the baseline, towards `up` when positive.
    pub across: f32,
    /// Signed distance after the line's end, along the advance direction.
    pub along: f32,
    /// The line rule's conditions this gap fails under the thresholds of the call; empty
    /// when the run joins the line.
    pub failed: Vec<LineCondition>,
}

/// Where two consecutive runs of a line meet.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct Joint {
    /// The gap between the two runs; its `failed` is empty.
    pub gap: RunGap,
    /// Whether a space was added to [`Line::text`] here: a guess, not text from the PDF.
    pub space: bool,
}

/// The step from one line's start to the next one's, in fractions of the earlier line's
/// drawn size, measured in its frame.
#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
pub struct LineStep {
    /// Whether the two lines advance the same way, within about a degree.
    pub parallel: bool,
    /// Signed distance after the earlier line's start, along the advance direction.
    pub along: f32,
    /// Signed distance below the earlier line's start, against its `up`.
    pub below: f32,
    /// Relative difference of the two lines' drawn sizes, never negative.
    pub size: f32,
    /// How many [`blank`](Line::blank) lines were skipped between the two lines.
    pub blank: usize,
    /// The paragraph rule's conditions this step fails under the thresholds of the call;
    /// empty when the line joins the paragraph.
    pub failed: Vec<ParagraphCondition>,
}

/// A condition of the line rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "kebab-case")]
pub enum LineCondition {
    /// The two runs do not advance the same way.
    Parallel,
    /// The run starts farther from the baseline than `baseline_tolerance`.
    Baseline,
    /// The run starts farther back than `space_gap` before the line's end.
    Behind,
    /// The run starts farther ahead than `column_gap` after the line's end.
    Ahead,
}

/// A condition of the paragraph rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "kebab-case")]
pub enum ParagraphCondition {
    /// The two lines do not advance the same way.
    Parallel,
    /// The line starts farther along than `alignment_tolerance` from the earlier one.
    Alignment,
    /// The line does not start below the earlier one.
    Above,
    /// The line starts farther below the earlier one than `max_leading`.
    Leading,
    /// The two lines' drawn sizes differ by more than `size_tolerance`.
    Size,
}
