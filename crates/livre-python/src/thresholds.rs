use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

/// The values that steer how `livre-layout` infers lines and paragraphs.
///
/// Each argument is keyword-only; `None`, the default, takes `livre-layout`'s value. Every
/// attribute reads as a float, the value resolved.
///
/// - `baseline_tolerance`: how far a run's start may lie from the line's baseline, across
///   it, for the run to join the line. A fraction of the drawn font size.
/// - `space_gap`: the gap along the baseline, from one run's end to the next one's start,
///   above which a space is inserted; a smaller gap is kerning. A gap backwards by more
///   than this starts a new line. A fraction of the drawn font size.
/// - `column_gap`: the gap along the baseline above which the next run starts a new line:
///   a gutter between cells or columns, not a word space. A fraction of the drawn font
///   size, above `space_gap`.
/// - `alignment_tolerance`: how far a line's start may lie from the previous line's
///   start, along the baseline, for the line to join its paragraph. A fraction of the
///   drawn font size.
/// - `max_leading`: how far below the previous line a line may lie, across the baseline,
///   for the line to join its paragraph. A fraction of the drawn font size.
/// - `size_tolerance`: how much two consecutive lines' drawn font sizes may differ, as a
///   relative difference, for them to share a paragraph.
#[pyclass(frozen, eq, module = "livre")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds(pub(crate) livre_layout::Thresholds);

/// `livre-layout`'s thresholds, with each `None` left at its default.
fn resolve(
    baseline_tolerance: Option<f32>,
    space_gap: Option<f32>,
    column_gap: Option<f32>,
    alignment_tolerance: Option<f32>,
    max_leading: Option<f32>,
    size_tolerance: Option<f32>,
) -> livre_layout::Thresholds {
    // `#[non_exhaustive]`: built from the default, field by field.
    let mut thresholds = livre_layout::Thresholds::default();
    let fields = [
        (&mut thresholds.baseline_tolerance, baseline_tolerance),
        (&mut thresholds.space_gap, space_gap),
        (&mut thresholds.column_gap, column_gap),
        (&mut thresholds.alignment_tolerance, alignment_tolerance),
        (&mut thresholds.max_leading, max_leading),
        (&mut thresholds.size_tolerance, size_tolerance),
    ];
    for (field, value) in fields {
        if let Some(value) = value {
            *field = value;
        }
    }
    thresholds
}

impl Thresholds {
    /// The six fields, by name, in declaration order.
    fn fields(&self) -> [(&'static str, f32); 6] {
        let t = &self.0;
        [
            ("baseline_tolerance", t.baseline_tolerance),
            ("space_gap", t.space_gap),
            ("column_gap", t.column_gap),
            ("alignment_tolerance", t.alignment_tolerance),
            ("max_leading", t.max_leading),
            ("size_tolerance", t.size_tolerance),
        ]
    }
}

#[pymethods]
impl Thresholds {
    #[new]
    #[pyo3(signature = (
        *,
        baseline_tolerance=None,
        space_gap=None,
        column_gap=None,
        alignment_tolerance=None,
        max_leading=None,
        size_tolerance=None,
    ))]
    fn new(
        baseline_tolerance: Option<f32>,
        space_gap: Option<f32>,
        column_gap: Option<f32>,
        alignment_tolerance: Option<f32>,
        max_leading: Option<f32>,
        size_tolerance: Option<f32>,
    ) -> Self {
        Self(resolve(
            baseline_tolerance,
            space_gap,
            column_gap,
            alignment_tolerance,
            max_leading,
            size_tolerance,
        ))
    }

    #[getter]
    fn baseline_tolerance(&self) -> f32 {
        self.0.baseline_tolerance
    }

    #[getter]
    fn space_gap(&self) -> f32 {
        self.0.space_gap
    }

    #[getter]
    fn column_gap(&self) -> f32 {
        self.0.column_gap
    }

    #[getter]
    fn alignment_tolerance(&self) -> f32 {
        self.0.alignment_tolerance
    }

    #[getter]
    fn max_leading(&self) -> f32 {
        self.0.max_leading
    }

    #[getter]
    fn size_tolerance(&self) -> f32 {
        self.0.size_tolerance
    }

    /// `copyreg.__newobj_ex__`, the class and the six values as keywords: the
    /// constructor takes no positional argument, and this needs no helper of the module's.
    fn __reduce__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let py = slf.py();
        let kwargs = PyDict::new(py);
        for (name, value) in slf.get().fields() {
            kwargs.set_item(name, value)?;
        }
        let newobj = py.import("copyreg")?.getattr("__newobj_ex__")?;
        let args = (slf.get_type(), PyTuple::empty(py), kwargs).into_pyobject(py)?;
        Ok((newobj, args))
    }

    fn __repr__(&self) -> String {
        let fields: Vec<_> = self
            .fields()
            .into_iter()
            // `Debug` is the shortest text that reads back to the same `f32`, with its `.0`.
            .map(|(name, value)| format!("{name}={value:?}"))
            .collect();
        format!("Thresholds({})", fields.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[test]
    fn none_resolves_to_the_default() {
        assert_eq!(
            resolve(None, None, None, None, None, None),
            livre_layout::Thresholds::default()
        );
    }

    #[rstest]
    #[case::baseline_tolerance(0)]
    #[case::space_gap(1)]
    #[case::column_gap(2)]
    #[case::alignment_tolerance(3)]
    #[case::max_leading(4)]
    #[case::size_tolerance(5)]
    fn one_value_changes_one_field(#[case] index: usize) {
        const VALUE: f32 = 42.0;
        let mut given = [None; 6];
        given[index] = Some(VALUE);
        let [a, b, c, d, e, f] = given;
        let resolved = Thresholds(resolve(a, b, c, d, e, f)).fields();
        let default = Thresholds(livre_layout::Thresholds::default()).fields();
        for (i, ((name, got), (_, expected))) in resolved.into_iter().zip(default).enumerate() {
            if i == index {
                assert_eq!(got, VALUE, "{name}");
            } else {
                assert_eq!(got, expected, "{name}");
            }
        }
    }
}
