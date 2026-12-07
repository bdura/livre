use pyo3::{
    prelude::*,
    types::{PyString, PyTuple},
};

use crate::{geometry::Rect, line::Line, run::Run};

/// How many characters of its text a paragraph's `repr` shows.
const REPR_TEXT: usize = 24;

/// Consecutive lines that `livre-layout` infers to be stacked one under the other and
/// aligned on their start. Inferred, not stated by the PDF.
///
/// Positions are in default user space.
#[pyclass(frozen, eq, module = "livre")]
pub struct Paragraph {
    lines: Vec<Py<Line>>,
    text: String,
    bounds: Rect,
}

impl Paragraph {
    /// The paragraph `paragraph`, whose lines' run indices point into `runs`.
    ///
    /// Raises `livre.Error` on an index out of `runs`, which `livre-layout` does not give.
    pub(crate) fn new(
        py: Python<'_>,
        paragraph: &livre_layout::Paragraph,
        runs: &[Py<Run>],
    ) -> PyResult<Self> {
        let lines = paragraph
            .lines
            .iter()
            .map(|line| Py::new(py, Line::new(py, line, runs)?))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            lines,
            text: paragraph.text(),
            bounds: Rect(paragraph.bounds()),
        })
    }
}

impl PartialEq for Paragraph {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
            && self.bounds == other.bounds
            && self.lines.len() == other.lines.len()
            && (self.lines.iter().zip(&other.lines)).all(|(a, b)| a.get() == b.get())
    }
}

#[pymethods]
impl Paragraph {
    /// The paragraph's lines, in content stream order; never empty, and none blank.
    #[getter]
    fn lines<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.lines.iter().map(|line| line.clone_ref(py)))
    }

    /// The texts of the lines, joined by a line feed.
    #[getter]
    fn text(&self) -> &str {
        &self.text
    }

    /// The smallest upright rectangle containing every line's `bounds`.
    ///
    /// The glyphs are not measured: descenders hang below it and its top sits above the
    /// capitals. A box from pdfminer includes the descent and sits lower.
    #[getter]
    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let mut text: String = self.text.chars().take(REPR_TEXT).collect();
        if self.text.chars().nth(REPR_TEXT).is_some() {
            text.push('…');
        }
        let text = PyString::new(py, &text).repr()?;
        let Rect(bounds) = self.bounds;
        Ok(format!(
            "<livre.Paragraph {text} at ({:.1}, {:.1})>",
            bounds.xmin, bounds.ymax
        ))
    }
}
