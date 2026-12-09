//! The Python bindings for livre, built into the `livre._livre` extension module.
//!
//! A mirror of `livre` and `livre-layout` through their public APIs, which adds no fact and no
//! guess: a fact Python lacks is added to `livre` first, a guess to `livre-layout`.

mod document;
mod error;
mod font;
mod geometry;
mod line;
mod page;
mod paragraph;
mod run;
mod thresholds;
mod tuple;

use pyo3::prelude::*;

pub use document::Document;
pub use error::{EncryptedError, Error};
pub use font::Font;
pub use geometry::Rect;
pub use line::Line;
pub use page::Page;
pub use paragraph::Paragraph;
pub use run::Run;
pub use thresholds::Thresholds;

#[pymodule]
mod _livre {
    #[pymodule_export]
    use super::{
        Document, EncryptedError, Error, Font, Line, Page, Paragraph, Rect, Run, Thresholds,
    };
}
