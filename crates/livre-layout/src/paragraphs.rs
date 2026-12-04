//! Paragraphs: consecutive lines that are stacked and left-aligned form a paragraph.

use livre::{content::Displacement, extraction::Rectangle};

use crate::{
    geometry::{difference, dot, Frame},
    Line, Thresholds,
};

/// Consecutive lines stacked one under the other and aligned on their start.
///
/// A guess from the lines' geometry only: see [`paragraphs`] for the rule.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Paragraph {
    /// The paragraph's lines, in the order given to [`paragraphs`]; never empty.
    pub lines: Vec<Line>,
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
/// Every line comes out in exactly one paragraph, in the order given. No paragraph is
/// empty.
///
/// What this rule knowingly gets wrong, since it only sees left alignment:
///
/// - a first-line indent splits a paragraph after its first line;
/// - centred and right-aligned text give one paragraph per line.
pub fn paragraphs(lines: Vec<Line>, thresholds: &Thresholds) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    // The frame of the current paragraph's last line, `None` when there is no paragraph yet
    // or that line cannot be measured against.
    let mut last: Option<Frame> = None;

    for line in lines {
        let frame = frame(&line);
        let joins = match (last, frame, paragraphs.last()) {
            (Some(a_frame), Some(b_frame), Some(paragraph)) => paragraph
                .lines
                .last()
                .is_some_and(|a| joins(a, &a_frame, &line, &b_frame, thresholds)),
            _ => false,
        };
        match paragraphs.last_mut() {
            Some(paragraph) if joins => paragraph.lines.push(line),
            _ => paragraphs.push(Paragraph { lines: vec![line] }),
        }
        last = frame;
    }
    paragraphs
}

/// The frame of `line`, along the direction at a right angle to its `up` when its start and
/// end coincide, as for a line of one empty run.
fn frame(line: &Line) -> Option<Frame> {
    // Clockwise from `up`: the advance direction of upright text is to the right of its `up`.
    let fallback = Displacement::new(line.up.dy, -line.up.dx);
    Frame::new(line.start, line.end, line.up, fallback)
}

/// Whether `b`, of frame `b_frame`, continues the paragraph whose last line is `a`, of frame
/// `a_frame`.
fn joins(a: &Line, a_frame: &Frame, b: &Line, b_frame: &Frame, thresholds: &Thresholds) -> bool {
    let offset = difference(a.start, b.start);
    let along = dot(offset, a_frame.advance) / a_frame.size;
    let below = -dot(offset, a_frame.normal) / a_frame.size;
    let size = (b_frame.size - a_frame.size).abs() / a_frame.size;
    a_frame.parallel(b_frame)
        && along.abs() <= thresholds.alignment_tolerance
        && below > 0.0
        && below <= thresholds.max_leading
        && size <= thresholds.size_tolerance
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

    /// The paragraphs of `content`, with the default thresholds, checked to hold every line
    /// exactly once, in order, and to be non-empty.
    fn paragraphs_of(content: &[u8]) -> Vec<Paragraph> {
        let lines = lines_of(content);
        let paragraphs = paragraphs(lines.clone(), &Thresholds::default());
        assert!(paragraphs.iter().all(|p| !p.lines.is_empty()));
        let out: Vec<Line> = paragraphs.iter().flat_map(|p| p.lines.clone()).collect();
        assert_eq!(out, lines);
        paragraphs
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
    fn blank_line_of_leading_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0 -14 Td (Two) Tj 0 -40 Td (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One\nTwo", "Three"]);
    }

    #[test]
    fn indent_beyond_tolerance_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 10 -14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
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
    }

    #[test]
    fn line_above_the_previous_one_starts_a_new_paragraph() {
        let paragraphs = paragraphs_of(b"BT /F1 12 Tf 72 700 Td (One) Tj 0 14 Td (Two) Tj ET");
        assert_eq!(texts(&paragraphs), ["One", "Two"]);
    }

    #[test]
    fn line_at_the_same_height_starts_a_new_paragraph() {
        let lines =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 72 700 Td (World) Tj ET");
        // A backwards jump breaks the line; the two lines start at the same point.
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start, lines[1].start);
        let paragraphs = paragraphs(lines, &Thresholds::default());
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
        let paragraphs = paragraphs(lines.clone(), &Thresholds::default());
        assert!(paragraphs.iter().all(|p| !p.lines.is_empty()));
        let out: Vec<Line> = paragraphs.into_iter().flat_map(|p| p.lines).collect();
        assert_eq!(out, lines);
    }

    #[test]
    fn line_of_one_empty_run_advances_at_a_right_angle_to_up() {
        let lines = lines_of(b"BT /F1 12 Tf 72 700 Td () Tj 0 -14 Td (Two) Tj ET");
        assert_eq!(lines[0].start, lines[0].end);
        let paragraphs = paragraphs(lines, &Thresholds::default());
        assert_eq!(texts(&paragraphs), ["\nTwo"]);
    }

    #[test]
    fn line_with_no_drawn_size_is_a_paragraph_of_its_own() {
        let paragraphs = paragraphs_of(
            b"BT /F1 12 Tf 72 700 Td (One) Tj 0 0 0 0 72 686 Tm (Two) Tj \
              1 0 0 1 72 672 Tm (Three) Tj ET",
        );
        assert_eq!(texts(&paragraphs), ["One", "Two", "Three"]);
    }
}
