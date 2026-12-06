use std::cell::RefCell;

use livre::{
    content::{Code, DefaultUser, Displacement, Font, Fonts, PageText, Run as LivreRun},
    structure::Page as LivrePage,
    Error, InMemoryDocument,
};

use crate::dto::{
    Analysis, Boundary, Character, FontKind, Joint, Layout, Line, LineCondition, LineStep, Page,
    Paragraph, ParagraphCondition, Point, Rect, Run, RunGap, Stage, StageError, Thresholds,
};

/// US Letter, the fallback for a page tree without the (required) `MediaBox`.
const LETTER: Rect = Rect {
    xmin: 0.0,
    ymin: 0.0,
    xmax: 612.0,
    ymax: 792.0,
};

/// How much of an unparsed content stream tail goes into an `Operators` error.
const LEFTOVER_PREVIEW: usize = 200;

fn stage_error(stage: Stage, error: impl std::fmt::Debug) -> StageError {
    // winnow's `Display` is nearly empty; `Debug` at least names the failing context.
    StageError {
        stage,
        message: format!("{error:?}"),
    }
}

/// A PDF opened for the demo: its cross-reference chain, catalog and page tree are read,
/// the content of its pages is not until [`page`](Self::page) or [`layout`](Self::layout)
/// asks for one.
pub struct Document {
    doc: InMemoryDocument,
    pages: Vec<LivrePage>,
    /// The page [`layout`](Self::layout) read last, with its index.
    // A `RefCell` keeps `layout` on `&self`, as the bindings call it; wasm is single-threaded.
    laid_out: RefCell<Option<(usize, PageContent)>>,
}

/// What livre read of a page's content: its runs, the fonts they select, and the error that
/// stopped the reading, the runs before it kept.
struct PageContent {
    runs: Vec<LivreRun>,
    fonts: Fonts,
    error: Option<StageError>,
}

impl Document {
    /// Read what showing any page takes: the cross-reference chain, the catalog and the
    /// page tree.
    ///
    /// # Errors
    ///
    /// A [`Stage::Document`] error if the document cannot be read, a [`Stage::Pages`] one
    /// if its page tree cannot be flattened.
    pub fn open(bytes: &[u8]) -> Result<Self, StageError> {
        // livre's `Error` displays its own message, and winnow's `Debug` within it.
        let doc = InMemoryDocument::from_bytes(bytes).map_err(|e| StageError {
            stage: Stage::Document,
            message: e.to_string(),
        })?;
        let pages = doc.pages().map_err(|e| stage_error(Stage::Pages, e))?;
        Ok(Self {
            doc,
            pages,
            laid_out: RefCell::new(None),
        })
    }

    /// The number of pages in the flattened page tree.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Extract the text runs of the page at zero-based `index`, `None` past the last page.
    ///
    /// Never fails and never panics: a failure is recorded as the page's [`StageError`],
    /// keeping whatever was extracted before it.
    pub fn page(&self, index: usize) -> Option<Page> {
        let page = self.pages.get(index)?;
        Some(analyze_page(&self.doc, index, page))
    }

    /// Group the runs of the page at zero-based `index` into lines and paragraphs under
    /// `thresholds`, `None` past the last page.
    ///
    /// Never fails: a page whose reading stopped on an error is grouped over the runs read
    /// before it, the runs [`page`](Self::page) lists, so that the indices of both agree.
    ///
    /// The page's runs are kept until another page is laid out: a call on the same `index`,
    /// with other thresholds, does not read its content again.
    pub fn layout(&self, index: usize, thresholds: &livre_layout::Thresholds) -> Option<Layout> {
        let page = self.pages.get(index)?;
        let mut laid_out = self.laid_out.borrow_mut();
        let content = match laid_out.take() {
            Some((kept, content)) if kept == index => content,
            _ => read_page(&self.doc, page),
        };
        let layout = layout(&content.runs, &content.fonts, thresholds);
        *laid_out = Some((index, content));
        Some(layout)
    }
}

/// `livre-layout`'s default thresholds: the page starts from them.
pub fn default_thresholds() -> Thresholds {
    let defaults = livre_layout::Thresholds::default();
    Thresholds {
        baseline_tolerance: defaults.baseline_tolerance,
        space_gap: defaults.space_gap,
        column_gap: defaults.column_gap,
        alignment_tolerance: defaults.alignment_tolerance,
        max_leading: defaults.max_leading,
        size_tolerance: defaults.size_tolerance,
    }
}

impl From<Thresholds> for livre_layout::Thresholds {
    fn from(thresholds: Thresholds) -> Self {
        // `livre_layout::Thresholds` is `#[non_exhaustive]`: no struct expression outside it.
        let mut out = Self::default();
        out.baseline_tolerance = thresholds.baseline_tolerance;
        out.space_gap = thresholds.space_gap;
        out.column_gap = thresholds.column_gap;
        out.alignment_tolerance = thresholds.alignment_tolerance;
        out.max_leading = thresholds.max_leading;
        out.size_tolerance = thresholds.size_tolerance;
        out
    }
}

/// Extract the text runs of every page of a PDF at once, as [`Document`] would one by one.
///
/// Never fails and never panics on its input: each failure is recorded as a [`StageError`]
/// on the document or on the page it stopped, keeping whatever was extracted before it.
pub fn analyze(bytes: &[u8]) -> Analysis {
    let mut analysis = Analysis {
        version: livre::VERSION.to_string(),
        document: None,
        pages: Vec::new(),
    };

    match Document::open(bytes) {
        Ok(document) => {
            analysis.pages = (0..document.page_count())
                .filter_map(|index| document.page(index))
                .collect();
        }
        Err(error) => analysis.document = Some(error),
    }

    analysis
}

fn analyze_page(doc: &InMemoryDocument, index: usize, page: &LivrePage) -> Page {
    let (media_box, media_box_defaulted) = match page.inheritable_props.media_box {
        Some(r) => (
            Rect {
                xmin: r.xmin,
                ymin: r.ymin,
                xmax: r.xmax,
                ymax: r.ymax,
            },
            false,
        ),
        None => (LETTER, true),
    };

    let content = read_page(doc, page);

    Page {
        index,
        media_box,
        media_box_defaulted,
        user_unit: page.user_unit,
        runs: content
            .runs
            .iter()
            .map(|run| dto_run(run, &content.fonts))
            .collect(),
        error: content.error,
    }
}

/// Read the runs of `page`, up to the first error.
fn read_page(doc: &InMemoryDocument, page: &LivrePage) -> PageContent {
    let text = match page.text(doc) {
        Ok(text) => text,
        Err(e) => {
            return PageContent {
                runs: Vec::new(),
                fonts: Fonts::empty(),
                error: Some(stage_error(Stage::Content, e)),
            }
        }
    };
    let mut runs = Vec::new();
    let error = extract_runs(&text, &mut runs);
    PageContent {
        runs,
        fonts: text.fonts().clone(),
        error,
    }
}

/// Push the runs of `text` onto `runs`, returning the error that stopped the parse, if any.
fn extract_runs(text: &PageText, runs: &mut Vec<LivreRun>) -> Option<StageError> {
    for run in text.runs() {
        match run {
            Ok(run) => runs.push(run),
            // An operator livre cannot parse: whatever starts there is shown.
            Err(Error::Operators { offset, .. }) => {
                let leftover = &text.content()[offset..];
                let preview = &leftover[..LEFTOVER_PREVIEW.min(leftover.len())];
                return Some(StageError {
                    stage: Stage::Operators,
                    message: format!(
                        "unparsed content from: {}",
                        String::from_utf8_lossy(preview)
                    ),
                });
            }
            Err(e) => return Some(stage_error(Stage::TextObject, e)),
        }
    }

    None
}

/// `run` as the page shows it, its font looked up in `fonts`.
fn dto_run(run: &LivreRun, fonts: &Fonts) -> Run {
    // Two resource names may select one font; the demo shows the first in byte order.
    let font = fonts
        .names(run.font())
        .first()
        .map(|name| String::from_utf8_lossy(&name.0).into_owned())
        .unwrap_or_default();
    let (font_kind, base_font) = match fonts.font(run.font()) {
        Some(Font::Simple(font)) => (Some(FontKind::Simple), Some(&font.base_font)),
        Some(Font::Type3(_)) => (Some(FontKind::Type3), None),
        Some(Font::Composite(font)) => (Some(FontKind::Composite), Some(&font.base_font)),
        None => (None, None),
    };
    Run {
        start: point(run.start()),
        end: point(run.end()),
        font,
        font_kind,
        base_font: base_font.map(|name| String::from_utf8_lossy(&name.0).into_owned()),
        size: run.font_size().0,
        up: vector(run.up()),
        across: vector(run.across()),
        text: run.text().to_string(),
        bytes: run.characters().map(|c| hex(c.code())).collect(),
        characters: run
            .characters()
            .map(|c| Character {
                code: c.code().value(),
                start: point(c.start()),
                end: point(c.end()),
                text: c.text().map(String::from),
            })
            .collect(),
        text_object: run.text_object() as usize,
    }
}

/// `runs` grouped by `livre-layout`: every line, blank ones included, and the paragraphs
/// naming their lines by index.
fn layout(runs: &[LivreRun], fonts: &Fonts, thresholds: &livre_layout::Thresholds) -> Layout {
    let lines = livre_layout::lines(runs, fonts, thresholds);
    // `paragraphs` gives lines back, not their indices: a line is found again by its runs,
    // each of which lies in one line only.
    let mut line_of = vec![0; runs.len()];
    for (index, line) in lines.iter().enumerate() {
        for &run in &line.runs {
            line_of[run] = index;
        }
    }
    let paragraphs = livre_layout::paragraphs(lines.clone(), thresholds);

    let mut out = Layout {
        lines: lines
            .into_iter()
            .map(|line| dto_line(line, thresholds))
            .collect(),
        paragraphs: Vec::with_capacity(paragraphs.len()),
    };
    for paragraph in paragraphs {
        out.paragraphs.push(Paragraph {
            lines: paragraph
                .lines
                .iter()
                .flat_map(|line| line.runs.first())
                .map(|&run| line_of[run])
                .collect(),
            before: boundary(paragraph.before, |step| line_step(step, thresholds)),
            joints: paragraph
                .joints
                .iter()
                .map(|step| line_step(step, thresholds))
                .collect(),
        });
    }
    out
}

fn dto_line(line: livre_layout::Line, thresholds: &livre_layout::Thresholds) -> Line {
    Line {
        blank: line.is_blank(),
        start: point(line.start),
        end: point(line.end),
        up: vector(line.up),
        before: boundary(line.before, |gap| run_gap(gap, thresholds)),
        joints: line
            .joints
            .iter()
            .map(|joint| Joint {
                gap: run_gap(&joint.gap, thresholds),
                space: joint.space,
            })
            .collect(),
        runs: line.runs,
        text: line.text,
    }
}

fn boundary<M, N>(
    boundary: livre_layout::Boundary<M>,
    measure: impl FnOnce(&M) -> N,
) -> Boundary<N> {
    match boundary {
        livre_layout::Boundary::First => Boundary::First,
        livre_layout::Boundary::Measured(m) => Boundary::Measured(measure(&m)),
        // `Unmeasurable`, or a kind added to the non-exhaustive enum later: a forced break.
        _ => Boundary::Unmeasurable,
    }
}

fn run_gap(gap: &livre_layout::RunGap, thresholds: &livre_layout::Thresholds) -> RunGap {
    use livre_layout::LineCondition as C;
    RunGap {
        parallel: gap.parallel,
        across: gap.across,
        along: gap.along,
        failed: gap
            .failed(thresholds)
            .into_iter()
            .filter_map(|condition| match condition {
                C::Parallel => Some(LineCondition::Parallel),
                C::Baseline => Some(LineCondition::Baseline),
                C::Behind => Some(LineCondition::Behind),
                C::Ahead => Some(LineCondition::Ahead),
                // A condition added to the non-exhaustive enum later, which the page cannot
                // name yet.
                _ => None,
            })
            .collect(),
    }
}

fn line_step(step: &livre_layout::LineStep, thresholds: &livre_layout::Thresholds) -> LineStep {
    use livre_layout::ParagraphCondition as C;
    LineStep {
        parallel: step.parallel,
        along: step.along,
        below: step.below,
        size: step.size,
        blank: step.blank,
        failed: step
            .failed(thresholds)
            .into_iter()
            .filter_map(|condition| match condition {
                C::Parallel => Some(ParagraphCondition::Parallel),
                C::Alignment => Some(ParagraphCondition::Alignment),
                C::Above => Some(ParagraphCondition::Above),
                C::Leading => Some(ParagraphCondition::Leading),
                C::Size => Some(ParagraphCondition::Size),
                // A condition added to the non-exhaustive enum later, which the page cannot
                // name yet.
                _ => None,
            })
            .collect(),
    }
}

fn point(point: livre::content::Point<DefaultUser>) -> Point {
    Point {
        x: point.x,
        y: point.y,
    }
}

fn vector(displacement: Displacement<DefaultUser>) -> Point {
    Point {
        x: displacement.dx,
        y: displacement.dy,
    }
}

/// `code` as lowercase hex, two digits per byte it was read from.
fn hex(code: Code) -> String {
    format!(
        "{:0width$x}",
        code.value(),
        width = 2 * code.byte_count() as usize
    )
}
