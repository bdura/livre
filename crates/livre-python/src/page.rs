use std::sync::Arc;

use livre::{
    structure::{Page as LivrePage, PageDisplay, RotationAngle},
    InMemoryDocument,
};
use pyo3::prelude::*;

use crate::{error::Error, geometry::Rect};

// A frozen class is shared across threads: what it holds must be `Send + Sync`.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LivrePage>();
};

/// A page of a document, with what the PDF states about it.
///
/// Positions, `media_box` and `crop_box` included, are in default user space: the PDF's
/// own, in units of `user_unit / 72` inch, origin bottom left and `y` up.
///
/// `width`, `height` and `to_display` describe the page as displayed: the crop box clipped
/// to the media box, rotated by `rotate`, in points, origin top left and `y` down.
#[pyclass(frozen, module = "livre")]
pub struct Page {
    #[expect(dead_code, reason = "the page's content is read from it")]
    document: Arc<InMemoryDocument>,
    page: LivrePage,
    index: usize,
}

impl Page {
    pub(crate) fn new(document: Arc<InMemoryDocument>, page: LivrePage, index: usize) -> Self {
        Self {
            document,
            page,
            index,
        }
    }

    fn display(&self) -> PyResult<PageDisplay> {
        self.page.display().ok_or_else(|| {
            Error::new_err(format!(
                "page {} has no MediaBox, so no displayed size",
                self.index
            ))
        })
    }
}

#[pymethods]
impl Page {
    /// The page's position in the document, from 0.
    #[getter]
    fn index(&self) -> usize {
        self.index
    }

    /// The `/MediaBox`, its own or inherited, as written: neither normalised nor clipped.
    #[getter]
    fn media_box(&self) -> Option<Rect> {
        self.page.inheritable_props.media_box.map(Rect)
    }

    /// The `/CropBox`, its own or inherited, as written: neither normalised nor clipped to
    /// the media box.
    #[getter]
    fn crop_box(&self) -> Option<Rect> {
        self.page.inheritable_props.crop_box.map(Rect)
    }

    /// The clockwise rotation when displayed, in degrees: 0, 90, 180 or 270.
    #[getter]
    fn rotate(&self) -> u16 {
        match self.page.inheritable_props.rotate.unwrap_or_default() {
            RotationAngle::Zero => 0,
            RotationAngle::Quarter => 90,
            RotationAngle::Half => 180,
            RotationAngle::ThreeQuarters => 270,
        }
    }

    /// The size of a default user space unit, in multiples of 1/72 inch.
    #[getter]
    fn user_unit(&self) -> f32 {
        self.page.user_unit
    }

    /// The displayed width, in points.
    ///
    /// Raises `livre.Error` when the page has no `/MediaBox`.
    #[getter]
    fn width(&self) -> PyResult<f32> {
        Ok(self.display()?.width)
    }

    /// The displayed height, in points.
    ///
    /// Raises `livre.Error` when the page has no `/MediaBox`.
    #[getter]
    fn height(&self) -> PyResult<f32> {
        Ok(self.display()?.height)
    }

    /// The matrix `(a, b, c, d, e, f)` from default user space to the displayed page: a
    /// point `(x, y)` is displayed at `X = a·x + c·y + e`, `Y = b·x + d·y + f`. The
    /// displayed region maps onto `[0, width] × [0, height]`.
    ///
    /// Raises `livre.Error` when the page has no `/MediaBox`.
    #[getter]
    fn to_display(&self) -> PyResult<(f32, f32, f32, f32, f32, f32)> {
        let m = self.display()?.matrix;
        Ok((m.a, m.b, m.c, m.d, m.e, m.f))
    }

    fn __repr__(&self) -> String {
        match self.page.display() {
            Some(PageDisplay { width, height, .. }) => {
                format!("<livre.Page {}: {width} × {height}>", self.index)
            }
            None => format!("<livre.Page {}>", self.index),
        }
    }
}
