use livre::{
    content::{DefaultUser, Displayed, Matrix},
    extraction::Rectangle,
};
use pyo3::{exceptions::PyTypeError, prelude::*, types::PyTuple};

/// A rectangle, `xmin ≤ xmax` and `ymin ≤ ymax` unless the PDF wrote its corners in
/// another order.
#[pyclass(frozen, eq, module = "livre")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect(pub(crate) Rectangle);

#[pymethods]
impl Rect {
    #[new]
    fn new(xmin: f32, ymin: f32, xmax: f32, ymax: f32) -> Self {
        Self(Rectangle::from((xmin, ymin, xmax, ymax)))
    }

    #[getter]
    fn xmin(&self) -> f32 {
        self.0.xmin
    }

    #[getter]
    fn ymin(&self) -> f32 {
        self.0.ymin
    }

    #[getter]
    fn xmax(&self) -> f32 {
        self.0.xmax
    }

    #[getter]
    fn ymax(&self) -> f32 {
        self.0.ymax
    }

    /// The upright rectangle around the four corners transformed by `matrix`, a tuple
    /// `(a, b, c, d, e, f)` in PDF order: a corner `(x, y)` goes to
    /// `(a·x + c·y + e, b·x + d·y + f)`.
    ///
    /// Raises `TypeError` unless `matrix` is a tuple of six numbers.
    fn transform(&self, matrix: &Bound<'_, PyTuple>) -> PyResult<Self> {
        // PyO3 refuses a tuple of the wrong length with a `ValueError`; this is a type.
        if matrix.len() != 6 {
            return Err(PyTypeError::new_err(format!(
                "matrix must be a tuple of six floats, not of {}",
                matrix.len()
            )));
        }
        let (a, b, c, d, e, f) = matrix.extract::<(f32, f32, f32, f32, f32, f32)>()?;
        // Python carries no space: these markers only satisfy the type.
        let matrix = Matrix::<DefaultUser, Displayed>::new(a, b, c, d, e, f);
        Ok(Self(matrix.bounding_box(self.0)))
    }

    fn __repr__(&self) -> String {
        let Rectangle {
            xmin,
            ymin,
            xmax,
            ymax,
        } = self.0;
        format!("Rect(xmin={xmin:?}, ymin={ymin:?}, xmax={xmax:?}, ymax={ymax:?})")
    }
}
