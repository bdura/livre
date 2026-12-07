//! The Python bindings for livre, built into the `livre._livre` extension module.
//!
//! A mirror of `livre` and `livre-layout` through their public APIs, which adds no fact and no
//! guess: a fact Python lacks is added to `livre` first, a guess to `livre-layout`.

mod document;
mod error;
mod geometry;
mod page;

use pyo3::prelude::*;

pub use document::Document;
pub use error::{EncryptedError, Error};
pub use geometry::Rect;
pub use page::Page;

#[pymodule]
mod _livre {
    #[pymodule_export]
    use super::{Document, EncryptedError, Error, Page, Rect};
}
