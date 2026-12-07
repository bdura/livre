use livre::content::{DefaultUser, Displacement, Point, Run as LivreRun};
use pyo3::{prelude::*, types::PyString};

use crate::font::Font;

/// How many characters of its text a run's `repr` shows.
const REPR_TEXT: usize = 16;

/// A string shown on the page, as the PDF states it.
///
/// Positions and vectors are in default user space.
#[pyclass(frozen, eq, module = "livre")]
pub struct Run {
    text: String,
    start: (f32, f32),
    end: (f32, f32),
    up: (f32, f32),
    across: (f32, f32),
    font: Py<Font>,
}

impl Run {
    /// The run `run`, drawn in `font`, the font its `FontId` names.
    pub(crate) fn new(run: &LivreRun, font: Py<Font>) -> Self {
        Self {
            text: run.text().to_owned(),
            start: point(run.start()),
            end: point(run.end()),
            up: vector(run.up()),
            across: vector(run.across()),
            font,
        }
    }
}

impl PartialEq for Run {
    fn eq(&self, other: &Self) -> bool {
        (self.text == other.text)
            && (self.start, self.end, self.up, self.across)
                == (other.start, other.end, other.up, other.across)
            && self.font.get() == other.font.get()
    }
}

pub(crate) fn point(point: Point<DefaultUser>) -> (f32, f32) {
    (point.x, point.y)
}

pub(crate) fn vector(vector: Displacement<DefaultUser>) -> (f32, f32) {
    (vector.dx, vector.dy)
}

#[pymethods]
impl Run {
    /// The text shown, as decoded through the font.
    #[getter]
    fn text(&self) -> &str {
        &self.text
    }

    /// Where the string starts, `(x, y)`.
    #[getter]
    fn start(&self) -> (f32, f32) {
        self.start
    }

    /// Where the string ends, after its last glyph, `(x, y)`.
    #[getter]
    fn end(&self) -> (f32, f32) {
        self.end
    }

    /// The glyphs' vertical axis, `(dx, dy)`: its length is the drawn size, its direction
    /// follows rotated and skewed text.
    #[getter]
    fn up(&self) -> (f32, f32) {
        self.up
    }

    /// The glyphs' horizontal axis, `(dx, dy)`, the size across scaled by the horizontal
    /// scaling. Not square with `up` under a skewed matrix.
    #[getter]
    fn across(&self) -> (f32, f32) {
        self.across
    }

    /// The drawn size: the length of `up`, after the text matrix and the CTM. Not the
    /// operand of `Tf`, which producers often set to 1 and scale through the matrix.
    #[getter]
    fn size(&self) -> f32 {
        self.up.0.hypot(self.up.1)
    }

    /// The font the string is shown in.
    #[getter]
    fn font(&self, py: Python<'_>) -> Py<Font> {
        self.font.clone_ref(py)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let mut text: String = self.text.chars().take(REPR_TEXT).collect();
        if self.text.chars().nth(REPR_TEXT).is_some() {
            text.push('…');
        }
        let text = PyString::new(py, &text).repr()?;
        let (x, y) = self.start;
        Ok(format!("<livre.Run {text} at ({x:.1}, {y:.1})>"))
    }
}
