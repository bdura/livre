//! The wasm glue behind livre's browser demo: a PDF is opened once, then each page the
//! page shows is turned into the [`Page`] it draws.
//!
//! [`Document`], [`analyze()`] and [`default_thresholds()`] are plain Rust and run natively;
//! only their JS bindings (`PdfDocument`, `default_thresholds` and `version`), built for
//! wasm32 alone, need a JS runtime.

mod analyze;
pub mod dto;

pub use analyze::{analyze, default_thresholds, Document};
pub use dto::{
    Analysis, Boundary, Character, FontKind, Joint, Layout, Line, LineCondition, LineStep, Page,
    Paragraph, ParagraphCondition, Point, Rect, Run, RunGap, Stage, StageError, Thresholds,
};

#[cfg(target_arch = "wasm32")]
use {tsify::Ts, wasm_bindgen::prelude::*};

/// A [`Document`] for the page, which never throws on a PDF: a document livre cannot open has
/// no pages and an [`error`](Self::error).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct PdfDocument(Result<Document, StageError>);

// `Page`, `Layout` and `StageError` hold only strings, numbers, booleans, options and
// vectors: serialising them cannot fail.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl PdfDocument {
    /// Read the cross-reference chain, the catalog and the page tree of `bytes`, which
    /// are copied: the page keeps its own.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> PdfDocument {
        PdfDocument(Document::open(bytes))
    }

    /// Why the document or its page tree could not be read.
    #[wasm_bindgen(getter)]
    pub fn error(&self) -> Option<Ts<StageError>> {
        self.0.as_ref().err().map(|e| Ts::from_rust(e).unwrap())
    }

    /// The number of pages livre found, 0 with an [`error`](Self::error).
    #[wasm_bindgen(getter)]
    pub fn page_count(&self) -> usize {
        self.0.as_ref().map_or(0, Document::page_count)
    }

    /// [`Document::page`]: the page at zero-based `index`, extracted on each call.
    pub fn page(&self, index: usize) -> Option<Ts<Page>> {
        let page = self.0.as_ref().ok()?.page(index)?;
        Some(Ts::from_rust(&page).unwrap())
    }

    /// [`Document::layout`]: the page at zero-based `index` grouped under `thresholds`,
    /// `None` past the last page. Its runs are read once and kept until another page is
    /// laid out.
    ///
    /// Throws only when `thresholds` is not a [`Thresholds`].
    pub fn layout(
        &self,
        index: usize,
        thresholds: Ts<Thresholds>,
    ) -> Result<Option<Ts<Layout>>, JsError> {
        let thresholds: livre_layout::Thresholds = thresholds.to_rust()?.into();
        let Some(layout) = self
            .0
            .as_ref()
            .ok()
            .and_then(|doc| doc.layout(index, &thresholds))
        else {
            return Ok(None);
        };
        Ok(Some(Ts::from_rust(&layout).unwrap()))
    }
}

/// [`default_thresholds()`]: `livre-layout`'s defaults, the page's starting values.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = default_thresholds)]
pub fn default_thresholds_js() -> Ts<Thresholds> {
    // Five numbers: serialising them cannot fail.
    Ts::from_rust(&default_thresholds()).unwrap()
}

/// The version of the livre crate the demo runs.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn version() -> String {
    livre::VERSION.to_string()
}
