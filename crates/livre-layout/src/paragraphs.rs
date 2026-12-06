//! Paragraphs: consecutive lines that are stacked and left-aligned form a paragraph.

use livre::{content::Displacement, extraction::Rectangle};

use crate::{
    geometry::{difference, dot, Frame},
    Boundary, Line, Thresholds,
};

/// Consecutive lines stacked one under the other and aligned on their start.
///
/// A guess from the lines' geometry only: see [`paragraphs`] for the rule.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Paragraph {
    /// The paragraph's lines, in the order given to [`paragraphs`]; never empty.
    pub lines: Vec<Line>,
    /// What precedes the paragraph: [`Boundary::First`] for the first paragraph,
    /// [`Boundary::Unmeasurable`] when the previous line or this paragraph's first line has
    /// no drawn size, and otherwise the step that broke the paragraph, whose
    /// [`failed`](LineStep::failed) is not empty under the thresholds given to
    /// [`paragraphs`].
    pub before: Boundary<LineStep>,
    /// The steps between consecutive lines of the paragraph, one per line after the first,
    /// in order: `joints[i]` lies between `lines[i]` and `lines[i + 1]`, and failed no
    /// condition.
    pub joints: Vec<LineStep>,
}

/// The step from one line to the next, measured in the frame of the earlier line.
///
/// Measured between the two lines' starts, along and across the earlier line's advance
/// direction, as fractions of its drawn size, the length of its `up` vector. Signs are kept.
/// Like the grouping, the measures are inferred from where the PDF draws the lines, not read
/// from it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct LineStep {
    /// Whether the two lines' advance directions point the same way, within about a degree.
    pub parallel: bool,
    /// How far the line starts after the earlier line's start, along the advance direction;
    /// negative when it starts before it. Its absolute value is compared to
    /// [`alignment_tolerance`](Thresholds::alignment_tolerance).
    pub along: f32,
    /// How far the line starts below the earlier line's start, against its `up`; negative
    /// when it starts above it. Must be above zero and at most
    /// [`max_leading`](Thresholds::max_leading).
    pub below: f32,
    /// How much the two lines' drawn sizes differ, as a fraction of the earlier line's; never
    /// negative. Compared to [`size_tolerance`](Thresholds::size_tolerance).
    pub size: f32,
    /// How many [blank](Line::is_blank) lines [`paragraphs`] skipped between the two lines.
    /// Compared to nothing: the step is measured across them, and this says that it was.
    pub blank: usize,
}

impl LineStep {
    /// The step from `a`, of frame `p`, to `b`, of frame `q`, across `blank` skipped lines.
    fn new(a: &Line, p: &Frame, b: &Line, q: &Frame, blank: usize) -> Self {
        let offset = difference(a.start, b.start);
        Self {
            parallel: p.parallel(q),
            along: dot(offset, p.advance) / p.size,
            below: -dot(offset, p.normal) / p.size,
            size: (q.size - p.size).abs() / p.size,
            blank,
        }
    }

    /// The conditions of the paragraph rule this step fails under `thresholds`, in the order
    /// of [`ParagraphCondition`]'s variants; empty when the line joins the paragraph.
    ///
    /// Every failing condition is listed, not only the first.
    pub fn failed(&self, thresholds: &Thresholds) -> Vec<ParagraphCondition> {
        let mut failed = Vec::new();
        if !self.parallel {
            failed.push(ParagraphCondition::Parallel);
        }
        if self.along.abs() > thresholds.alignment_tolerance {
            failed.push(ParagraphCondition::Alignment);
        }
        if self.below <= 0.0 {
            failed.push(ParagraphCondition::Above);
        }
        if self.below > thresholds.max_leading {
            failed.push(ParagraphCondition::Leading);
        }
        if self.size > thresholds.size_tolerance {
            failed.push(ParagraphCondition::Size);
        }
        failed
    }
}

/// A condition of the paragraph rule, one a [`LineStep`] may fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParagraphCondition {
    /// The two lines' advance directions differ by more than about a degree.
    Parallel,
    /// The line starts farther from the earlier line's start, along the advance direction,
    /// than [`alignment_tolerance`](Thresholds::alignment_tolerance).
    Alignment,
    /// The line does not start below the earlier one: it is level with it or above.
    Above,
    /// The line starts farther below the earlier one than
    /// [`max_leading`](Thresholds::max_leading).
    Leading,
    /// The two lines' drawn sizes differ by more than
    /// [`size_tolerance`](Thresholds::size_tolerance).
    Size,
}

impl Paragraph {
    /// The texts of the lines, joined by a line feed.
    pub fn text(&self) -> String {
        let texts: Vec<&str> = self.lines.iter().map(|l| l.text.as_str()).collect();
        texts.join("\n")
    }

    /// The smallest upright rectangle of default user space containing every line's
    /// [`bounds`](Line::bounds).
    pub fn bounds(&self) -> Rectangle {
        let mut bounds = Rectangle {
            xmin: f32::INFINITY,
            ymin: f32::INFINITY,
            xmax: f32::NEG_INFINITY,
            ymax: f32::NEG_INFINITY,
        };
        for line in self.lines.iter().map(Line::bounds) {
            bounds.xmin = bounds.xmin.min(line.xmin);
            bounds.ymin = bounds.ymin.min(line.ymin);
            bounds.xmax = bounds.xmax.max(line.xmax);
            bounds.ymax = bounds.ymax.max(line.ymax);
        }
        bounds
    }
}

/// Groups consecutive `lines` into paragraphs, in order.
///
/// Each line either joins the current paragraph or starts a new one. With `a` the
/// paragraph's last line and `b` the next, measured in the frame of `a` (the direction from
/// its start to its end, the unit vector of its `up`, and the length of `up` as its drawn
/// size), `b` joins when all of these hold:
///
/// - **parallel**: the advance directions of `a` and `b` point the same way, within about a
///   degree;
/// - **aligned**: `b` starts within [`alignment_tolerance`](Thresholds::alignment_tolerance)
///   of `a`'s start, along the advance direction;
/// - **below**: `b` starts below `a`'s start, against the normal, by more than zero and at
///   most [`max_leading`](Thresholds::max_leading);
/// - **same size**: the drawn sizes of `a` and `b` differ by at most
///   [`size_tolerance`](Thresholds::size_tolerance) of `a`'s.
///
/// Distances are fractions of `a`'s drawn size. Only the lines' geometry is read, never
/// their runs. A line whose start and end coincide takes the direction at a right angle to
/// its `up`, clockwise; a line with no drawn size cannot be measured against and is a
/// paragraph of its own.
///
/// A [blank](Line::is_blank) line, empty or whitespace only, is skipped: it is in no
/// paragraph, and the next line is measured against the last line with text, in a step whose
/// [`blank`](LineStep::blank) counts the lines skipped. Such a line is most often an empty
/// paragraph, which a word processor draws as a lone space under the line before: the step
/// across it is twice the leading, and breaks on that. A space drawn elsewhere on the page
/// splits nothing.
///
/// The grouping decides with the measures it returns: a line joins when its
/// [`LineStep::failed`] is empty, and the step is kept on the paragraph, in
/// [`Paragraph::joints`] for a join and [`Paragraph::before`] for a break.
///
/// Every line that is not blank comes out in exactly one paragraph, in the order given. No
/// paragraph is empty, and no paragraph's [text](Paragraph::text) is blank.
///
/// What this rule knowingly gets wrong, since it only sees left alignment:
///
/// - a first-line indent splits a paragraph after its first line;
/// - centred and right-aligned text give one paragraph per line;
/// - an empty paragraph breaks its neighbours apart through the leading only: lines set
///   solid, twice their size apart across it, stay one paragraph.
pub fn paragraphs(lines: Vec<Line>, thresholds: &Thresholds) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    // The frame of the current paragraph's last line, `None` when there is no paragraph yet
    // or that line cannot be measured against.
    let mut last: Option<Frame> = None;
    // The blank lines skipped since the current paragraph's last line.
    let mut blank = 0;

    for line in lines {
        if line.is_blank() {
            blank += 1;
            continue;
        }
        let frame = frame(&line);
        let previous = paragraphs.last().and_then(|p| p.lines.last());
        let before = match (previous, last, frame) {
            (None, _, _) => Boundary::First,
            (Some(a), Some(p), Some(q)) => {
                Boundary::Measured(LineStep::new(a, &p, &line, &q, blank))
            }
            _ => Boundary::Unmeasurable,
        };
        match (paragraphs.last_mut(), before) {
            (Some(paragraph), Boundary::Measured(step)) if step.failed(thresholds).is_empty() => {
                paragraph.lines.push(line);
                paragraph.joints.push(step);
            }
            _ => paragraphs.push(Paragraph {
                lines: vec![line],
                before,
                joints: Vec::new(),
            }),
        }
        last = frame;
        blank = 0;
    }
    paragraphs
}

/// The frame of `line`, along the direction at a right angle to its `up` when its start and
/// end coincide, as for a line drawn with no width.
fn frame(line: &Line) -> Option<Frame> {
    // Clockwise from `up`: the advance direction of upright text is to the right of its `up`.
    let fallback = Displacement::new(line.up.dy, -line.up.dx);
    Frame::new(line.start, line.end, line.up, fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        lines,
        testing::{fonts, runs},
    };

    /// The lines of `content`, with the default thresholds.
    fn lines_of(content: &[u8]) -> Vec<Line> {
        lines(&runs(content), &fonts(), &Thresholds::default())
    }

    /// The paragraphs of `content`, with the default thresholds, checked as
    /// [`checked_paragraphs`] checks them.
    fn paragraphs_of(content: &[u8]) -> Vec<Paragraph> {
        checked_paragraphs(lines_of(content))
    }

    /// The paragraphs of `lines`, with the default thresholds, checked to hold every line
    /// that is not blank exactly once, in order, and to be non-empty, with a step that failed
    /// nothing between consecutive lines and a measured break that failed something before
    /// each paragraph.
    fn checked_paragraphs(lines: Vec<Line>) -> Vec<Paragraph> {
        let thresholds = Thresholds::default();
        let paragraphs = paragraphs(lines.clone(), &thresholds);
        for paragraph in &paragraphs {
            assert!(!paragraph.lines.is_empty());
            assert_eq!(
                paragraph.joints.len() + 1,
                paragraph.lines.len(),
                "{paragraph:?}"
            );
            for joint in &paragraph.joints {
                assert!(joint.failed(&thresholds).is_empty(), "{paragraph:?}");
            }
            if let Boundary::Measured(step) = paragraph.before {
                assert!(!step.failed(&thresholds).is_empty(), "{paragraph:?}");
            }
        }
        let out: Vec<Line> = paragraphs.iter().flat_map(|p| p.lines.clone()).collect();
        let expected: Vec<Line> = lines.into_iter().filter(|l| !l.is_blank()).collect();
        assert_eq!(out, expected);
        paragraphs
    }

    /// The measured step before `paragraph`.
    ///
    /// # Panics
    ///
    /// When `paragraph.before` is not [`Boundary::Measured`].
    fn measured(paragraph: &Paragraph) -> LineStep {
        match paragraph.before {
            Boundary::Measured(step) => step,
            ref before => panic!("not measured: {before:?}"),
        }
    }

    fn failed(step: &LineStep) -> Vec<ParagraphCondition> {
        step.failed(&Thresholds::default())
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn texts(paragraphs: &[Paragraph]) -> Vec<String> {
        paragraphs.iter().map(Paragraph::text).collect()
    }

    fn contains(outer: &Rectangle, inner: &Rectangle) -> bool {
        const EPSILON: f32 = 1e-3;
        outer.xmin <= inner.xmin + EPSILON
            && outer.ymin <= inner.ymin + EPSILON
            && outer.xmax >= inner.xmax - EPSILON
            && outer.ymax >= inner.ymax - EPSILON
    }

    #[test]
    fn no_line_gives_no_paragraph() {
        assert!(paragraphs(Vec::new(), &Thresholds::default()).is_empty());
    }

    #[test]
    fn stacked_lines_form_one_paragraph() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td (Two) Tj 0 -14 Td (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One\nTwo\nThree"]);
        assert_eq!(paragraphs[0].lines.len(), 3);
    }

    #[test]
    fn first_paragraph_of_the_page_has_nothing_before() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td (Two) Tj ET");
        assert_eq!(paragraphs[0].before, Boundary::First);
    }

    #[test]
    fn lines_a_leading_apart_are_joined_by_their_measured_step() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td (Two) Tj ET");
        let [step] = paragraphs[0].joints.as_slice() else {
            panic!("{:?}", paragraphs[0].joints);
        };
        assert!(step.parallel);
        assert!(close(step.below, 14.0 / 12.0));
        assert!(close(step.along, 0.0));
        assert!(close(step.size, 0.0));
        assert_eq!(step.blank, 0);
        assert!(failed(step).is_empty());
    }

    #[test]
    fn blank_line_of_leading_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td (Two) Tj 0 -40 Td (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One\nTwo", "Three"]);
        let step = measured(&paragraphs[1]);
        assert!(close(step.below, 40.0 / 12.0));
        assert_eq!(failed(&step), [ParagraphCondition::Leading]);
    }

    #[test]
    fn indent_beyond_tolerance_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 10 -14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
        let step = measured(&paragraphs[1]);
        assert!(close(step.along, 10.0 / 12.0));
        assert_eq!(failed(&step), [ParagraphCondition::Alignment]);
    }

    #[test]
    fn indent_within_tolerance_stays_in_the_paragraph() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 3 -14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One\nTwo"]);
    }

    #[test]
    fn heading_over_body_text_is_its_own_paragraph() {
        let paragraphs = paragraphs_of(
            b"BT /F1 18 Tf 72 700 Td (Title) Tj /F1 12 Tf 0 -20 Td (Body) Tj 0 -14 Td (Text) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["Title", "Body\nText"]);
        let step = measured(&paragraphs[1]);
        assert!(close(step.size, 6.0 / 18.0));
        // Stacked and aligned: 20 below an 18 size, within the leading.
        assert!(close(step.below, 20.0 / 18.0));
        assert_eq!(failed(&step), [ParagraphCondition::Size]);
    }

    #[test]
    fn line_above_the_previous_one_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
        let step = measured(&paragraphs[1]);
        assert!(close(step.below, -14.0 / 12.0));
        assert_eq!(failed(&step), [ParagraphCondition::Above]);
    }

    #[test]
    fn line_at_the_same_height_starts_a_new_paragraph() {
        let lines =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 72 700 Td (World) Tj ET");
        // A backwards jump breaks the line; the two lines start at the same point.
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start, lines[1].start);
        let paragraphs = checked_paragraphs(lines);
        assert_eq!(texts(&paragraphs), ["Hello", "World"]);
    }

    #[test]
    fn rotated_lines_stacked_along_their_normal_form_one_paragraph() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 0 1 -1 0 150 40 Tm (One) Tj 0 -14 Td (Two) Tj 0 -14 Td (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One\nTwo\nThree"]);
        let bounds = paragraphs[0].bounds();
        for line in &paragraphs[0].lines {
            assert!(contains(&bounds, &line.bounds()));
        }
        // Upright: the lines advance up the page and stack to the right of the first.
        assert!(bounds.xmin < bounds.xmax && bounds.ymin < bounds.ymax);
        assert!((bounds.xmin - 138.0).abs() < 1e-3);
        assert!((bounds.xmax - 178.0).abs() < 1e-3);
        assert!((bounds.ymin - 40.0).abs() < 1e-3);
    }

    #[test]
    fn lines_at_different_angles_are_separate_paragraphs() {
        // The second line is rotated by about ten degrees, otherwise stacked and aligned.
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0.985 0.174 -0.174 0.985 72 686 Tm (Two) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
    }

    #[test]
    fn upright_paragraph_bounds_contain_every_line() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (Short) Tj 0 -14 Td (A longer line) Tj 0 -14 Td (End) Tj ET",
        );
        let paragraph = &paragraphs[0];
        let bounds = paragraph.bounds();
        assert!((bounds.xmin - 72.0).abs() < 1e-3);
        assert!((bounds.ymin - 672.0).abs() < 1e-3);
        assert!((bounds.ymax - 712.0).abs() < 1e-3);
        assert!((bounds.xmax - paragraph.lines[1].end.x).abs() < 1e-3);
    }

    #[test]
    fn lines_come_out_in_order_each_once() {
        let lines = lines_of(
            b"BT /F1 18 Tf 72 700 Td (Title) Tj /F1 12 Tf 0 -20 Td (One) Tj 0 -14 Td (Two) Tj \
              0 -40 Td (Three) Tj 10 -14 Td (Four) Tj 0 14 Td (Five) Tj ET",
        );
        assert_eq!(lines.len(), 6);
        let paragraphs = checked_paragraphs(lines);
        assert_eq!(paragraphs.len(), 5);
    }

    #[test]
    fn line_with_no_width_advances_at_a_right_angle_to_up() {
        let lines = lines_of(b"BT /F1 12 Tf 72 700 Td 0 Tz (One) Tj 100 Tz 0 -14 Td (Two) Tj ET");
        assert_eq!(lines[0].start, lines[0].end);
        let paragraphs = checked_paragraphs(lines);
        assert_eq!(texts(&paragraphs), ["One\nTwo"]);
    }

    #[test]
    fn blank_lines_are_in_no_paragraph() {
        let lines = lines_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj ET BT /F1 12 Tf 300 650 Td ( ) Tj ET \
              BT /F1 12 Tf 300 620 Td () Tj ET BT /F1 12 Tf 72 600 Td (Two) Tj ET",
        );
        assert_eq!(lines.len(), 4);
        let paragraphs = checked_paragraphs(lines);
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
        assert_eq!(measured(&paragraphs[1]).blank, 2);
    }

    #[test]
    fn blank_line_inside_a_paragraph_does_not_split_it() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj ET BT /F1 12 Tf 300 693 Td ( ) Tj ET \
              BT /F1 12 Tf 72 686 Td (Two) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One\nTwo"]);
        let [step] = paragraphs[0].joints.as_slice() else {
            panic!("{:?}", paragraphs[0].joints);
        };
        assert!(close(step.below, 14.0 / 12.0));
        assert_eq!(step.blank, 1);
    }

    #[test]
    fn empty_paragraph_between_two_lines_breaks_on_twice_the_leading() {
        let paragraphs =
            paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td ( ) Tj 0 -14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
        let step = measured(&paragraphs[1]);
        assert!(close(step.below, 28.0 / 12.0));
        assert_eq!(step.blank, 1);
        assert_eq!(failed(&step), [ParagraphCondition::Leading]);
    }

    /// A known miss: the blank line is no condition, and twice the size is within the leading.
    #[test]
    fn empty_paragraph_between_lines_set_solid_does_not_break() {
        let paragraphs =
            paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -12 Td ( ) Tj 0 -12 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One\nTwo"]);
        let [step] = paragraphs[0].joints.as_slice() else {
            panic!("{:?}", paragraphs[0].joints);
        };
        assert!(close(step.below, 2.0));
        assert_eq!(step.blank, 1);
    }

    #[test]
    fn first_paragraph_after_blank_lines_has_nothing_before() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 720 Td (  ) Tj 0 -20 Td (One) Tj ET");
        assert_eq!(texts(&paragraphs), ["One"]);
        assert_eq!(paragraphs[0].before, Boundary::First);
    }

    #[test]
    fn only_blank_lines_give_no_paragraph() {
        assert!(paragraphs_of(b"BT /F1 12 Tf 72 700 Td ( ) Tj 0 -14 Td () Tj ET").is_empty());
    }

    #[test]
    fn line_with_no_drawn_size_is_a_paragraph_of_its_own() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0 0 0 0 72 686 Tm (Two) Tj \
              1 0 0 1 72 672 Tm (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One", "Two", "Three"]);
        assert_eq!(paragraphs[1].before, Boundary::Unmeasurable);
        assert_eq!(paragraphs[2].before, Boundary::Unmeasurable);
    }
}
