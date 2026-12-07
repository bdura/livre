//! The Python bindings for livre, built into the `livre._livre` extension module.
//!
//! A mirror of `livre` and `livre-layout` through their public APIs, which adds no fact and no
//! guess: a fact Python lacks is added to `livre` first, a guess to `livre-layout`.

mod document;
mod error;
mod font;
mod geometry;
mod page;
mod run;

use pyo3::prelude::*;

pub use document::Document;
pub use error::{EncryptedError, Error};
pub use font::Font;
pub use geometry::Rect;
pub use page::Page;
pub use run::Run;

#[pymodule]
mod _livre {
    #[pymodule_export]
    use super::{Document, EncryptedError, Error, Font, Page, Rect, Run};
}
