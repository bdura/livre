use pyo3::{
    prelude::*,
    types::{PyString, PyTuple},
};

use crate::{
    geometry::Rect,
    run::{point, vector, Run},
};

/// How many characters of its text a line's `repr` shows.
const REPR_TEXT: usize = 24;

/// Consecutive runs that `livre-layout` infers to sit on one baseline, with no gutter
/// between them. Inferred, not stated by the PDF.
///
/// Positions and vectors are in default user space.
#[pyclass(frozen, eq, module = "livre")]
pub struct Line {
    text: String,
    runs: Vec<Py<Run>>,
    start: (f32, f32),
    end: (f32, f32),
    up: (f32, f32),
    bounds: Rect,
    is_blank: bool,
}

impl Line {
    /// The line `line`, whose run indices point into `runs`.
    ///
    /// Raises `livre.Error` on an index out of `runs`, which `livre-layout` does not give.
    pub(crate) fn new(
        py: Python<'_>,
        line: &livre_layout::Line,
        runs: &[Py<Run>],
    ) -> PyResult<Self> {
        let own = line
            .runs
            .iter()
            .map(|&index| {
                runs.get(index).map(|run| run.clone_ref(py)).ok_or_else(|| {
                    crate::error::Error::new_err("a line points at a run that does not exist")
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            text: line.text.clone(),
            runs: own,
            start: point(line.start),
            end: point(line.end),
            up: vector(line.up),
            bounds: Rect(line.bounds()),
            is_blank: line.is_blank(),
        })
    }
}

impl PartialEq for Line {
    fn eq(&self, other: &Self) -> bool {
        (self.text == other.text)
            && (self.start, self.end, self.up) == (other.start, other.end, other.up)
            && self.bounds == other.bounds
            && self.is_blank == other.is_blank
            && self.runs.len() == other.runs.len()
            && (self.runs.iter().zip(&other.runs)).all(|(a, b)| a.get() == b.get())
    }
}

#[pymethods]
impl Line {
    /// The texts of the runs, in order, with a space where two runs are a word gap apart.
    /// The spaces are inferred: no run holds them.
    #[getter]
    fn text(&self) -> &str {
        &self.text
    }

    /// The line's runs, in content stream order.
    #[getter]
    fn runs<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.runs.iter().map(|run| run.clone_ref(py)))
    }

    /// The start of the line's first run, `(x, y)`.
    #[getter]
    fn start(&self) -> (f32, f32) {
        self.start
    }

    /// The end of the line's last run, `(x, y)`.
    #[getter]
    fn end(&self) -> (f32, f32) {
        self.end
    }

    /// The `up` of the line's run with the largest drawn size, the first of them on a tie,
    /// `(dx, dy)`.
    #[getter]
    fn up(&self) -> (f32, f32) {
        self.up
    }

    /// The upright rectangle around the line's baseline, from `start` to `end`, raised by
    /// `up`, the drawn font size.
    ///
    /// The glyphs are not measured: descenders hang below it and its top sits above the
    /// capitals. A box from pdfminer includes the descent and sits lower.
    #[getter]
    fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether the text is empty or whitespace only.
    #[getter]
    fn is_blank(&self) -> bool {
        self.is_blank
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let mut text: String = self.text.chars().take(REPR_TEXT).collect();
        if self.text.chars().nth(REPR_TEXT).is_some() {
            text.push('…');
        }
        let text = PyString::new(py, &text).repr()?;
        let (x, y) = self.start;
        Ok(format!("<livre.Line {text} at ({x:.1}, {y:.1})>"))
    }
}
