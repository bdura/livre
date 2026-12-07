use livre::InMemoryDocument;
use pyo3::{buffer::PyBuffer, exceptions::PyTypeError, prelude::*, types::PyString};

use crate::error::to_py_err;

// A frozen class is shared across threads: what it will hold must be `Send + Sync`.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<InMemoryDocument>();
};

/// A PDF document, opened from its bytes.
#[pyclass(frozen, module = "livre")]
pub struct Document {
    page_count: usize,
}

#[pymethods]
impl Document {
    /// Opens the document from `data`, any bytes-like object: `bytes`, `bytearray`,
    /// `memoryview`. The bytes are copied.
    ///
    /// Raises `TypeError` on a `str` or on an object without the buffer protocol,
    /// `livre.EncryptedError` if the document is encrypted in a way livre cannot undo, and
    /// `livre.Error` if it cannot be read.
    #[new]
    fn new(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Self> {
        // A path or the text of a file would otherwise fail the buffer protocol with a
        // message that does not say what to pass.
        if data.is_instance_of::<PyString>() {
            return Err(PyTypeError::new_err(
                "Document takes the file's bytes, not a str: pass Path(p).read_bytes()",
            ));
        }
        let bytes = PyBuffer::<u8>::get(data)?.to_vec(py)?;
        let page_count = py.detach(move || {
            let document = InMemoryDocument::from_bytes(&bytes)?;
            let pages = document.pages()?;
            Ok::<_, livre::Error>(pages.len())
        });
        Ok(Self {
            page_count: page_count.map_err(to_py_err)?,
        })
    }

    fn __repr__(&self) -> String {
        format!("<livre.Document: {} pages>", self.page_count)
    }
}
