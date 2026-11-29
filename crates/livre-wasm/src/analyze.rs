use livre::{
    content::{Code, DefaultUser, Displacement, Font, PageText},
    structure::Page as LivrePage,
    Error, InMemoryDocument,
};

use crate::dto::{
    Analysis, Character, FontKind, Page, Point, Rect, Run, Stage, StageError, TextObject,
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

/// Extract the text runs of every page of a PDF.
///
/// Never fails and never panics on its input: each failure is recorded as a [`StageError`]
/// on the document or on the page it stopped, keeping whatever was extracted before it.
pub fn analyze(bytes: &[u8]) -> Analysis {
    let mut analysis = Analysis {
        version: livre::VERSION.to_string(),
        document: None,
        pages: Vec::new(),
    };

    let doc = match InMemoryDocument::from_bytes(bytes) {
        Ok(doc) => doc,
        // livre's `Error` displays its own message, and winnow's `Debug` within it.
        Err(e) => {
            analysis.document = Some(StageError {
                stage: Stage::Document,
                message: e.to_string(),
            });
            return analysis;
        }
    };

    let pages = match doc.pages() {
        Ok(pages) => pages,
        Err(e) => {
            analysis.document = Some(stage_error(Stage::Pages, e));
            return analysis;
        }
    };

    analysis.pages = pages
        .iter()
        .enumerate()
        .map(|(index, page)| analyze_page(&doc, index, page))
        .collect();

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

    let mut out = Page {
        index,
        media_box,
        media_box_defaulted,
        user_unit: page.user_unit,
        text_objects: Vec::new(),
        error: None,
    };

    match page.text(doc) {
        Ok(text) => out.error = extract_text_objects(&text, &mut out.text_objects),
        Err(e) => out.error = Some(stage_error(Stage::Content, e)),
    }

    out
}

/// Push the text objects of `text` onto `text_objects`, returning the error that
/// stopped the parse, if any.
fn extract_text_objects(text: &PageText, text_objects: &mut Vec<TextObject>) -> Option<StageError> {
    let mut objects = text.text_objects();

    loop {
        let mut stream = match objects.next_object() {
            Ok(Some(stream)) => stream,
            Ok(None) => return None,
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
        };

        let mut runs = Vec::new();
        while let Some(run) = stream.next() {
            // The font in effect is the one of the run just yielded.
            let (font, font_kind, base_font, size) = match &stream.text_object().parameters.font {
                Some(selected) => {
                    let (kind, base_font) = match selected.font {
                        Font::Simple(font) => (FontKind::Simple, Some(&font.base_font)),
                        Font::Type3(_) => (FontKind::Type3, None),
                        Font::Composite(font) => (FontKind::Composite, Some(&font.base_font)),
                    };
                    (
                        String::from_utf8_lossy(&selected.name.0).into_owned(),
                        Some(kind),
                        base_font.map(|name| String::from_utf8_lossy(&name.0).into_owned()),
                        selected.size.0,
                    )
                }
                None => (String::new(), None, None, 0.0),
            };
            runs.push(Run {
                start: point(run.start),
                end: point(run.end),
                font,
                font_kind,
                base_font,
                size,
                up: vector(run.up),
                across: vector(run.across),
                bytes: run.characters.iter().map(|c| hex(c.code)).collect(),
                characters: run
                    .characters
                    .iter()
                    .map(|c| Character {
                        code: c.code.value(),
                        start: point(c.start),
                        end: point(c.end),
                        text: c.text.as_deref().map(String::from),
                    })
                    .collect(),
                text: run.text,
            });
        }
        text_objects.push(TextObject { runs });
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
