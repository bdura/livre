use std::hash::{Hash, Hasher};

use livre::content::{Font as LivreFont, FontId};
use pyo3::prelude::*;

/// A font of the document, as a run selects it.
///
/// Equal fonts are the same font object of the PDF. Different ones may still be one
/// typeface, written as several objects: a subset per page, or merged documents. A
/// comparison across two documents means nothing.
#[pyclass(frozen, eq, hash, module = "livre")]
#[derive(Debug, Clone)]
pub struct Font {
    id: FontId,
    name: Option<String>,
    kind: &'static str,
}

impl Font {
    pub(crate) fn new(id: FontId, font: &LivreFont) -> Self {
        let (kind, name) = match font {
            LivreFont::Simple(font) => ("simple", Some(&font.base_font)),
            LivreFont::Type3(_) => ("type3", None),
            LivreFont::Composite(font) => ("composite", Some(&font.base_font)),
        };
        Self {
            id,
            name: name.map(|name| String::from_utf8_lossy(&name.0).into_owned()),
            kind,
        }
    }
}

// The identity is the font object's: name and kind follow from it.
impl PartialEq for Font {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Hash for Font {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

#[pymethods]
impl Font {
    /// The `/BaseFont` as written, subset tag included, such as `ABCDEF+Helvetica`.
    /// `None` for a `Type3` font, which has none.
    #[getter]
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// `"simple"` for `Type1`, `MMType1` and `TrueType`, `"type3"` for `Type3`,
    /// `"composite"` for `Type0`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn __repr__(&self) -> String {
        match &self.name {
            Some(name) => format!("<livre.Font {name} ({})>", self.kind),
            None => format!("<livre.Font ({})>", self.kind),
        }
    }
}
