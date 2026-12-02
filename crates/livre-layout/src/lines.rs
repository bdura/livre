//! Rule 1: consecutive runs on one baseline form a line.

use livre::{
    content::{DefaultUser, Displacement, Fonts, Point, Run},
    extraction::Rectangle,
};

use crate::{
    geometry::{difference, dot, length, Frame},
    Thresholds,
};

/// The largest angle, in degrees, between two runs' advance directions for them to count as
/// parallel. Rounding in the text matrix leaves runs of one line a hair apart, never more.
const MAX_ANGLE_DEGREES: f32 = 1.0;

/// Consecutive runs that sit on one baseline.
///
/// A guess from the runs' positions only: see [`lines`] for the rule.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Line {
    /// Indices of the line's runs into the slice given to [`lines`], increasing.
    pub runs: Vec<usize>,
    /// The texts of the runs, concatenated as they are.
    pub text: String,
    /// The start of the line's first run.
    pub start: Point<DefaultUser>,
    /// The end of the line's last run.
    pub end: Point<DefaultUser>,
    /// The `up` vector of the line's run with the largest drawn size, the first of them on a
    /// tie.
    pub up: Displacement<DefaultUser>,
}

impl Line {
    /// The smallest upright rectangle of default user space containing the parallelogram
    /// with corners `start`, `end`, `end + up` and `start + up`.
    ///
    /// The runs' extents are not read: a glyph's descender or a superscript may stick out.
    pub fn bounds(&self) -> Rectangle {
        let corners = [
            self.start,
            self.end,
            self.end + self.up,
            self.start + self.up,
        ];
        let (mut xmin, mut ymin) = (f32::INFINITY, f32::INFINITY);
        let (mut xmax, mut ymax) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for corner in corners {
            xmin = xmin.min(corner.x);
            ymin = ymin.min(corner.y);
            xmax = xmax.max(corner.x);
            ymax = ymax.max(corner.y);
        }
        Rectangle {
            xmin,
            ymin,
            xmax,
            ymax,
        }
    }
}

/// Groups consecutive `runs` into lines, in order.
///
/// Each run either joins the current line or starts a new one. With `p` the line's last run
/// and `r` the next, measured in the frame of `p` (its advance direction, the unit vector of
/// its `up`, and the length of `up` as its drawn size), `r` joins when all of these hold:
///
/// - **parallel**: the advance directions of `p` and `r` point the same way, within about a
///   degree;
/// - **on the baseline**: `r` starts within
///   [`baseline_tolerance`](Thresholds::baseline_tolerance) of `p`'s end, across the
///   advance direction;
/// - **not behind**: `r` starts no more than [`space_gap`](Thresholds::space_gap) before
///   `p`'s end, along the advance direction. Kerning moves the next string slightly
///   backwards; a longer jump back, as in overprinted "fake bold", starts a new line.
///
/// Distances are fractions of `p`'s drawn size. A run with no drawn size or no advance
/// direction cannot be measured against: it is alone in its line.
///
/// Every index of `runs` appears in exactly one line, in increasing order within and across
/// lines. Text object boundaries are ignored: they are not structure.
///
/// `fonts` is not read by this version: the rules work from the runs' geometry alone. The
/// parameter is there for later layers that will read the fonts' metrics.
pub fn lines(runs: &[Run], fonts: &Fonts, thresholds: &Thresholds) -> Vec<Line> {
    let _ = fonts;
    let mut lines: Vec<Line> = Vec::new();
    // The frame of the current line's last run, `None` when there is no line yet or that run
    // cannot be measured against.
    let mut last: Option<Frame> = None;

    for (index, run) in runs.iter().enumerate() {
        let frame = Frame::of(run);
        let joins = match (last, frame, lines.last()) {
            (Some(p), Some(r), Some(line)) => joins(&p, line.end, run, &r, thresholds),
            _ => false,
        };
        match lines.last_mut() {
            Some(line) if joins => {
                line.runs.push(index);
                line.text.push_str(run.text());
                line.end = run.end();
                if length(run.up()) > length(line.up) {
                    line.up = run.up();
                }
            }
            _ => lines.push(Line {
                runs: vec![index],
                text: run.text().to_owned(),
                start: run.start(),
                end: run.end(),
                up: run.up(),
            }),
        }
        last = frame;
    }
    lines
}

/// Whether `run`, of frame `r`, continues a line whose last run has frame `p` and ends at
/// `end`.
fn joins(
    p: &Frame,
    end: Point<DefaultUser>,
    run: &Run,
    r: &Frame,
    thresholds: &Thresholds,
) -> bool {
    let parallel = dot(p.advance, r.advance) >= MAX_ANGLE_DEGREES.to_radians().cos();
    let offset = difference(end, run.start());
    let across = dot(offset, p.normal) / p.size;
    let along = dot(offset, p.advance) / p.size;
    parallel && across.abs() <= thresholds.baseline_tolerance && along >= -thresholds.space_gap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{fonts, runs};

    /// The lines of `content`, with the default thresholds, checked to cover every run index
    /// exactly once, in order.
    fn lines_of(content: &[u8]) -> (Vec<Run>, Vec<Line>) {
        let runs = runs(content);
        let lines = lines(&runs, &fonts(), &Thresholds::default());
        let indices: Vec<usize> = lines.iter().flat_map(|l| l.runs.iter().copied()).collect();
        assert_eq!(indices, (0..runs.len()).collect::<Vec<_>>());
        assert!(lines.iter().all(|l| !l.runs.is_empty()));
        (runs, lines)
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn empty_slice_gives_no_line() {
        assert!(lines(&[], &fonts(), &Thresholds::default()).is_empty());
    }

    #[test]
    fn strings_shown_one_after_the_other_form_one_line() {
        let (runs, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj (World) Tj ET");
        assert_eq!(texts(&lines), ["HelloWorld"]);
        assert_eq!(lines[0].start, runs[0].start());
        assert_eq!(lines[0].end, runs[1].end());
    }

    #[test]
    fn td_to_the_next_line_starts_a_new_line() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -14 Td (World) Tj ET");
        assert_eq!(texts(&lines), ["Hello", "World"]);
    }

    #[test]
    fn kerned_tj_array_stays_on_one_line() {
        let (runs, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(A) 80 (V) -20 (A)] TJ ET");
        assert_eq!(texts(&lines), ["AVA"]);
        assert_eq!(lines[0].runs.len(), runs.len());
    }

    #[test]
    fn jump_backwards_on_the_baseline_starts_a_new_line() {
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Bold) Tj ET BT /F1 12 Tf 72.5 700 Td (Bold) Tj ET");
        assert_eq!(texts(&lines), ["Bold", "Bold"]);
    }

    #[test]
    fn rise_within_tolerance_stays_on_the_line() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (x) Tj 5 Ts (2) Tj ET");
        assert_eq!(texts(&lines), ["x2"]);
    }

    #[test]
    fn rise_beyond_tolerance_starts_a_new_line() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (x) Tj 9 Ts (2) Tj ET");
        assert_eq!(texts(&lines), ["x", "2"]);
    }

    #[test]
    fn text_objects_at_one_height_form_one_line() {
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 110 700 Td (World) Tj ET");
        assert_eq!(texts(&lines), ["HelloWorld"]);
    }

    #[test]
    fn rotated_strings_form_one_rotated_line_with_upright_bounds() {
        let (runs, lines) = lines_of(b"BT /F1 12 Tf 0 1 -1 0 150 40 Tm (Hello) Tj (World) Tj ET");
        assert_eq!(texts(&lines), ["HelloWorld"]);
        let line = &lines[0];

        assert!(close(line.start.x, 150.0) && close(line.start.y, 40.0));
        assert!(close(line.end.x, 150.0) && line.end.y > 40.0);
        assert_eq!(line.end, runs[1].end());
        assert!(close(line.up.dx, -12.0) && close(line.up.dy, 0.0));

        let bounds = line.bounds();
        assert!(close(bounds.xmin, 138.0) && close(bounds.xmax, 150.0));
        assert!(close(bounds.ymin, 40.0) && close(bounds.ymax, line.end.y));
    }

    #[test]
    fn upright_line_bounds_span_start_to_end_and_up() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET");
        let bounds = lines[0].bounds();
        assert!(close(bounds.xmin, 72.0) && close(bounds.xmax, lines[0].end.x));
        assert!(close(bounds.ymin, 700.0) && close(bounds.ymax, 712.0));
    }

    #[test]
    fn run_at_a_right_angle_starts_a_new_line() {
        let (runs, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (AB) Tj 0 1 -1 0 88.008 700 Tm (CD) Tj ET");
        // The second run starts where the first ends: only the direction tells them apart.
        assert!(close(runs[1].start().x, runs[0].end().x));
        assert!(close(runs[1].start().y, runs[0].end().y));
        assert_eq!(texts(&lines), ["AB", "CD"]);
    }

    #[test]
    fn mixed_sizes_take_up_from_the_larger_run() {
        let (runs, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (a) Tj /F1 24 Tf (B) Tj /F1 12 Tf (c) Tj ET");
        assert_eq!(texts(&lines), ["aBc"]);
        assert_eq!(lines[0].up, runs[1].up());
        assert!(close(length(lines[0].up), 24.0));
    }

    #[test]
    fn text_matrix_scaling_to_zero_isolates_the_run() {
        let (_, lines) = lines_of(
            b"BT /F1 12 Tf 72 700 Td (a) Tj 0 0 0 0 80 700 Tm (b) Tj 1 0 0 1 80 700 Tm (c) Tj ET",
        );
        assert_eq!(texts(&lines), ["a", "b", "c"]);
    }
}
