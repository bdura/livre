//! Lines: consecutive runs on one baseline, close enough along it, form a line, with spaces
//! synthesised where the gap between two runs is wide enough.

use livre::{
    content::{DefaultUser, Displacement, Fonts, Point, Run},
    extraction::Rectangle,
};

use crate::{
    geometry::{difference, dot, length, Frame},
    Boundary, Thresholds,
};

/// Consecutive runs that sit on one baseline, with no gutter between them.
///
/// Runs sharing a baseline may still form several lines, one per table cell or column.
/// Inferred heuristically from the runs' positions only: see [`lines`] for the rule.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Line {
    /// Indices of the line's runs into the slice given to [`lines`], increasing.
    pub runs: Vec<usize>,
    /// The texts of the runs, in order, with a space between two runs that are a word gap
    /// apart.
    ///
    /// The spaces are inferred, not text from the PDF: a single U+0020 is added where the
    /// gap from one run's end to the next one's start, along the baseline, exceeds
    /// [`space_gap`](Thresholds::space_gap) of the earlier run's drawn size, unless the text
    /// on either side of the gap is empty or already has whitespace there. The runs
    /// themselves are left as the PDF shows them, and no index points at an added space.
    pub text: String,
    /// The start of the line's first run.
    pub start: Point<DefaultUser>,
    /// The end of the line's last run.
    pub end: Point<DefaultUser>,
    /// The `up` vector of the line's run with the largest drawn size, the first of them on a
    /// tie.
    pub up: Displacement<DefaultUser>,
    /// What precedes the line: [`Boundary::First`] for the page's first line,
    /// [`Boundary::Unmeasurable`] when the previous run or this line's first run has no drawn
    /// size or no advance direction, and otherwise the gap that broke the line, whose
    /// [`failed`](RunGap::failed) is not empty under the thresholds given to [`lines`].
    pub before: Boundary<RunGap>,
    /// The joints between consecutive runs of the line, one per run after the first, in
    /// order: `joints[i]` lies between the runs `runs[i]` and `runs[i + 1]`.
    pub joints: Vec<Joint>,
}

/// The gap from a line's end to the start of the next run, measured in the frame of the
/// line's last run.
///
/// Measured from the end of the line so far, its last run's end, to the next run's start,
/// along and across the last run's advance direction, as fractions of its drawn size, the
/// length of its `up` vector. Signs are kept. Like the grouping, the measures are inferred
/// from where the PDF draws the runs, not read from it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RunGap {
    /// Whether the two runs' advance directions point the same way, within about a degree.
    pub parallel: bool,
    /// How far the run starts from the line's baseline, towards the last run's `up` when
    /// positive. Its absolute value is compared to
    /// [`baseline_tolerance`](Thresholds::baseline_tolerance).
    pub across: f32,
    /// How far the run starts after the line's end, along the advance direction; negative
    /// when it starts before it. Compared to [`space_gap`](Thresholds::space_gap) on both
    /// sides: forwards for a space, backwards for a new line. Compared forwards to
    /// [`column_gap`](Thresholds::column_gap) too, for a new line.
    pub along: f32,
}

impl RunGap {
    /// The gap from `end`, where a line whose last run has frame `p` ends, to the start of
    /// `run`, of frame `r`.
    fn new(p: &Frame, end: Point<DefaultUser>, run: &Run, r: &Frame) -> Self {
        let offset = difference(end, run.start());
        Self {
            parallel: p.parallel(r),
            across: dot(offset, p.normal) / p.size,
            along: dot(offset, p.advance) / p.size,
        }
    }

    /// The conditions of the line rule this gap fails under `thresholds`, in the order of
    /// [`LineCondition`]'s variants; empty when the run joins the line.
    ///
    /// Every failing condition is listed, not only the first.
    pub fn failed(&self, thresholds: &Thresholds) -> Vec<LineCondition> {
        let mut failed = Vec::new();
        if !self.parallel {
            failed.push(LineCondition::Parallel);
        }
        if self.across.abs() > thresholds.baseline_tolerance {
            failed.push(LineCondition::Baseline);
        }
        if self.along < -thresholds.space_gap {
            failed.push(LineCondition::Behind);
        }
        if self.along > thresholds.column_gap {
            failed.push(LineCondition::Ahead);
        }
        failed
    }

    /// Whether the gap is wide enough, under `thresholds`, for a space: `along` exceeds
    /// [`space_gap`](Thresholds::space_gap).
    ///
    /// Whether a space is actually added also depends on the texts on both sides: see
    /// [`Joint::space`].
    pub fn wants_space(&self, thresholds: &Thresholds) -> bool {
        self.along > thresholds.space_gap
    }
}

/// A condition of the line rule, one a [`RunGap`] may fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineCondition {
    /// The two runs' advance directions differ by more than about a degree.
    Parallel,
    /// The run starts farther from the line's baseline than
    /// [`baseline_tolerance`](Thresholds::baseline_tolerance).
    Baseline,
    /// The run starts farther back than [`space_gap`](Thresholds::space_gap) before the
    /// line's end.
    Behind,
    /// The run starts farther ahead than [`column_gap`](Thresholds::column_gap) after the
    /// line's end.
    Ahead,
}

/// Where two consecutive runs of a line meet.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Joint {
    /// The gap between the two runs, which failed no condition.
    pub gap: RunGap,
    /// Whether a space was added to [`Line::text`] at this joint: the gap
    /// [wants one](RunGap::wants_space), and neither side's text is empty or already has
    /// whitespace there.
    pub space: bool,
}

impl Line {
    /// Whether the line's [`text`](Self::text) is empty or whitespace only.
    ///
    /// [`paragraphs`](crate::paragraphs) skips such lines: they are in no paragraph.
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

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
///   backwards; a longer jump back, as in overprinted "fake bold", starts a new line;
/// - **not too far ahead**: `r` starts no more than
///   [`column_gap`](Thresholds::column_gap) after `p`'s end, along the advance direction. A
///   wider gap is a gutter between table cells, columns, or a label and its value, so runs
///   on one baseline may still form several lines.
///
/// When `r` starts more than [`space_gap`](Thresholds::space_gap) after `p`'s end, its text
/// is preceded by a space in [`Line::text`]; see there for the exceptions. A run with empty
/// text joins all the same, and the next gap is measured from its end.
///
/// A run of whitespace only is a run like any other. Away from the line, it starts a line of
/// its own, [blank](Line::is_blank) unless a run with text joins it, and the next run is
/// measured against it: a space drawn elsewhere between two runs of a line ends that line.
///
/// Distances are fractions of `p`'s drawn size. A run with no drawn size or no advance
/// direction cannot be measured against: it is alone in its line.
///
/// The grouping decides with the measures it returns: a run joins when its
/// [`RunGap::failed`] is empty, and the gap is kept on the line, in [`Line::joints`] for a
/// join and [`Line::before`] for a break.
///
/// Every index of `runs` appears in exactly one line, in increasing order within and across
/// lines. Text object boundaries are ignored: they are not structure.
///
/// `fonts` is unused: the rules read the runs' geometry only. It is kept so that a rule on
/// font metrics can be added without breaking the signature.
pub fn lines(runs: &[Run], fonts: &Fonts, thresholds: &Thresholds) -> Vec<Line> {
    let _ = fonts;
    let mut lines: Vec<Line> = Vec::new();
    // The frame of the current line's last run, `None` when there is no line yet or that run
    // cannot be measured against.
    let mut last: Option<Frame> = None;

    for (index, run) in runs.iter().enumerate() {
        let frame = Frame::of(run);
        let before = match (lines.last(), last, frame) {
            (None, _, _) => Boundary::First,
            (Some(line), Some(p), Some(r)) => {
                Boundary::Measured(RunGap::new(&p, line.end, run, &r))
            }
            _ => Boundary::Unmeasurable,
        };
        match (lines.last_mut(), before) {
            (Some(line), Boundary::Measured(gap)) if gap.failed(thresholds).is_empty() => {
                line.runs.push(index);
                let space = gap.wants_space(thresholds) && needs_space(&line.text, run.text());
                if space {
                    line.text.push(' ');
                }
                line.joints.push(Joint { gap, space });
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
                before,
                joints: Vec::new(),
            }),
        }
        last = frame;
    }
    lines
}

/// Whether a wide gap between a line's text so far, `before`, and the text of the run joining
/// it, `after`, becomes a space: not when either side is empty or already has whitespace at
/// the gap.
fn needs_space(before: &str, after: &str) -> bool {
    let ends_open = before
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace());
    let starts_open = after.chars().next().is_some_and(|c| !c.is_whitespace());
    ends_open && starts_open
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{fonts, runs};

    /// The lines of `content`, with the default thresholds, checked to cover every run index
    /// exactly once, in order, with a joint that failed nothing between consecutive runs and
    /// a measured break that failed something before each line.
    fn lines_of(content: &[u8]) -> (Vec<Run>, Vec<Line>) {
        let runs = runs(content);
        let thresholds = Thresholds::default();
        let lines = lines(&runs, &fonts(), &thresholds);
        let indices: Vec<usize> = lines.iter().flat_map(|l| l.runs.iter().copied()).collect();
        assert_eq!(indices, (0..runs.len()).collect::<Vec<_>>());
        for line in &lines {
            assert!(!line.runs.is_empty());
            assert_eq!(line.joints.len() + 1, line.runs.len(), "{line:?}");
            for joint in &line.joints {
                assert!(joint.gap.failed(&thresholds).is_empty(), "{line:?}");
            }
            if let Boundary::Measured(gap) = line.before {
                assert!(!gap.failed(&thresholds).is_empty(), "{line:?}");
            }
        }
        (runs, lines)
    }

    /// The measured gap before `line`.
    ///
    /// # Panics
    ///
    /// When `line.before` is not [`Boundary::Measured`].
    fn measured(line: &Line) -> RunGap {
        match line.before {
            Boundary::Measured(gap) => gap,
            ref before => panic!("not measured: {before:?}"),
        }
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
    fn text_objects_a_word_gap_apart_form_one_line_with_a_space() {
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 110 700 Td (World) Tj ET");
        assert_eq!(texts(&lines), ["Hello World"]);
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

    #[test]
    fn tj_offset_of_a_word_gap_gives_a_space() {
        let (runs, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(Hello) -500 (World)] TJ ET");
        assert_eq!(texts(&lines), ["Hello World"]);
        let run_texts: Vec<&str> = runs.iter().map(Run::text).collect();
        assert_eq!(run_texts, ["Hello", "World"]);
        assert_eq!(lines[0].runs, [0, 1]);
    }

    #[test]
    fn kerning_in_a_tj_array_gives_no_space() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(W) 80 (orld)] TJ ET");
        assert_eq!(texts(&lines), ["World"]);
    }

    #[test]
    fn trailing_space_in_the_pdf_is_the_only_space() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(Hello ) -500 (World)] TJ ET");
        assert_eq!(texts(&lines), ["Hello World"]);
    }

    #[test]
    fn leading_space_in_the_pdf_is_the_only_space() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(Hello) -500 ( World)] TJ ET");
        assert_eq!(texts(&lines), ["Hello World"]);
    }

    #[test]
    fn wide_gaps_around_an_empty_run_give_one_space() {
        let (runs, lines) = lines_of(
            b"BT /F1 12 Tf 72 700 Td (Hello) Tj 1 0 0 1 110 700 Tm () Tj \
              1 0 0 1 120 700 Tm (World) Tj ET",
        );
        let run_texts: Vec<&str> = runs.iter().map(Run::text).collect();
        assert_eq!(run_texts, ["Hello", "", "World"]);
        assert_eq!(texts(&lines), ["Hello World"]);
        assert_eq!(lines[0].runs, [0, 1, 2]);
    }

    #[test]
    fn space_gap_threshold_decides_the_space() {
        let thresholds = Thresholds {
            space_gap: 0.3,
            ..Thresholds::default()
        };
        let texts_with = |content: &[u8]| -> Vec<String> {
            lines(&runs(content), &fonts(), &thresholds)
                .into_iter()
                .map(|l| l.text)
                .collect()
        };
        assert_eq!(
            texts_with(b"BT /F1 12 Tf 72 700 Td [(A) -290 (B)] TJ ET"),
            ["AB"]
        );
        assert_eq!(
            texts_with(b"BT /F1 12 Tf 72 700 Td [(A) -310 (B)] TJ ET"),
            ["A B"]
        );
    }

    #[test]
    fn rotated_tj_gap_gives_a_space_along_the_rotated_direction() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 0 1 -1 0 150 40 Tm [(Hello) -500 (World)] TJ ET");
        assert_eq!(texts(&lines), ["Hello World"]);
    }

    #[test]
    fn line_of_one_run_has_the_run_text() {
        let (runs, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET");
        assert_eq!(texts(&lines), [runs[0].text()]);
    }

    #[test]
    fn first_line_of_the_page_has_nothing_before() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -14 Td (World) Tj ET");
        assert_eq!(lines[0].before, Boundary::First);
    }

    #[test]
    fn word_gap_joint_measures_the_gap_and_adds_a_space() {
        let (runs, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 110 700 Td (World) Tj ET");
        let [joint] = lines[0].joints.as_slice() else {
            panic!("{:?}", lines[0].joints);
        };
        assert!(joint.gap.parallel);
        assert!(close(joint.gap.across, 0.0));
        assert!(close(joint.gap.along, (110.0 - runs[0].end().x) / 12.0));
        assert!(joint.space);
    }

    #[test]
    fn kerned_joint_adds_no_space() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(W) 80 (orld)] TJ ET");
        let [joint] = lines[0].joints.as_slice() else {
            panic!("{:?}", lines[0].joints);
        };
        assert!(close(joint.gap.along, -0.08));
        assert!(!joint.space);
    }

    #[test]
    fn wide_gap_before_a_leading_space_wants_one_but_adds_none() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(Hello) -500 ( World)] TJ ET");
        let [joint] = lines[0].joints.as_slice() else {
            panic!("{:?}", lines[0].joints);
        };
        assert!(joint.gap.wants_space(&Thresholds::default()));
        assert!(!joint.space);
    }

    #[test]
    fn line_break_reports_every_failed_condition() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -14 Td (World) Tj ET");
        let gap = measured(&lines[1]);
        assert!(close(gap.across, -14.0 / 12.0));
        assert_eq!(
            gap.failed(&Thresholds::default()),
            [LineCondition::Baseline, LineCondition::Behind]
        );
    }

    #[test]
    fn rotated_run_after_an_upright_one_fails_parallel() {
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td (AB) Tj 0 1 -1 0 88.008 700 Tm (CD) Tj ET");
        let gap = measured(&lines[1]);
        assert!(!gap.parallel);
        assert!(gap
            .failed(&Thresholds::default())
            .contains(&LineCondition::Parallel));
    }

    #[test]
    fn run_with_no_drawn_size_is_unmeasurable_on_both_sides() {
        let (_, lines) = lines_of(
            b"BT /F1 12 Tf 72 700 Td (a) Tj 0 0 0 0 80 700 Tm (b) Tj 1 0 0 1 80 700 Tm (c) Tj ET",
        );
        assert_eq!(texts(&lines), ["a", "b", "c"]);
        assert_eq!(lines[1].before, Boundary::Unmeasurable);
        assert_eq!(lines[2].before, Boundary::Unmeasurable);
    }

    #[test]
    fn failed_follows_the_thresholds() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td (x) Tj 5 Ts (2) Tj ET");
        let gap = lines[0].joints[0].gap;
        assert!(close(gap.across, 5.0 / 12.0));
        let with = |baseline_tolerance| Thresholds {
            baseline_tolerance,
            ..Thresholds::default()
        };
        assert_eq!(gap.failed(&with(0.4)), [LineCondition::Baseline]);
        assert!(gap.failed(&with(0.45)).is_empty());
    }

    #[test]
    fn cells_a_column_gap_apart_on_one_baseline_are_a_line_each() {
        // Offsets of 3000 thousandths: gaps of 3 sizes, past the default column gap of 1.5.
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td [(Name) -3000 (Type) -3000 (Value)] TJ ET");
        assert_eq!(texts(&lines), ["Name", "Type", "Value"]);
        for line in &lines[1..] {
            let gap = measured(line);
            assert!(close(gap.along, 3.0), "{gap:?}");
            assert_eq!(gap.failed(&Thresholds::default()), [LineCondition::Ahead]);
        }
    }

    #[test]
    fn gap_short_of_the_column_gap_joins_with_a_space() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(Name) -1400 (Type)] TJ ET");
        assert_eq!(texts(&lines), ["Name Type"]);
        assert!(lines[0].joints[0].space);
    }

    #[test]
    fn failed_lists_ahead_past_the_column_gap() {
        let (_, lines) = lines_of(b"BT /F1 12 Tf 72 700 Td [(a) -1400 (b)] TJ ET");
        let gap = lines[0].joints[0].gap;
        assert!(close(gap.along, 1.4));
        let with = |column_gap| Thresholds {
            column_gap,
            ..Thresholds::default()
        };
        assert_eq!(gap.failed(&with(1.3)), [LineCondition::Ahead]);
        assert!(gap.failed(&with(1.5)).is_empty());
    }

    #[test]
    fn line_of_empty_or_whitespace_runs_is_blank() {
        let (_, lines) =
            lines_of(b"BT /F1 12 Tf 72 700 Td () Tj 0 -14 Td ( ) Tj (  ) Tj 0 -14 Td ( a) Tj ET");
        let blank: Vec<bool> = lines.iter().map(Line::is_blank).collect();
        assert_eq!(blank, [true, true, false]);
    }

    /// A known miss: the run after the space is measured against the space.
    #[test]
    fn space_drawn_elsewhere_ends_the_line_it_interrupts() {
        let (_, lines) = lines_of(
            b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F1 12 Tf 300 650 Td ( ) Tj ET \
              BT /F1 12 Tf 110 700 Td (World) Tj ET",
        );
        assert_eq!(texts(&lines), ["Hello", " ", "World"]);
    }

    #[test]
    fn replacement_character_is_ordinary_text() {
        assert!(needs_space("a\u{FFFD}", "b"));
        assert!(needs_space("a", "\u{FFFD}b"));
        assert!(!needs_space("", "b"));
        assert!(!needs_space("a", ""));
        assert!(!needs_space("a\t", "b"));
        assert!(!needs_space("a", "\nb"));
    }
}
