use std::{convert::Infallible, ops::Deref};

use pyo3::{prelude::*, pyclass::boolean_struct::True, types::PyTuple, BoundObject, PyClass};

/// A Python tuple whose items are all `T`, built once and handed to Python as is.
///
/// The items are kept beside the tuple, so Rust reads them as a slice, with no token.
pub struct TupleOf<T> {
    items: Vec<Py<T>>,
    tuple: Py<PyTuple>,
}

impl<T: PyClass> TupleOf<T> {
    /// The only way in: every item converts to a `T`.
    pub fn new<'py, I>(py: Python<'py>, items: I) -> PyResult<Self>
    where
        I: IntoIterator,
        I::Item: IntoPyObject<'py, Target = T>,
    {
        let items = items
            .into_iter()
            .map(|item| {
                let item = item.into_pyobject(py).map_err(Into::into)?;
                Ok(item.into_bound().unbind())
            })
            .collect::<PyResult<Vec<_>>>()?;
        let tuple = PyTuple::new(py, &items)?.unbind();
        Ok(Self { items, tuple })
    }
}

impl<T> Deref for TupleOf<T> {
    type Target = [Py<T>];

    fn deref(&self) -> &Self::Target {
        &self.items
    }
}

impl<T> PartialEq for TupleOf<T>
where
    T: PyClass<Frozen = True> + Sync + PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self
                .iter()
                .zip(other.iter())
                .all(|(a, b)| a.get() == b.get())
    }
}

impl<'a, 'py, T> IntoPyObject<'py> for &'a TupleOf<T> {
    type Target = PyTuple;
    type Output = Borrowed<'a, 'py, PyTuple>;
    type Error = Infallible;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.tuple.bind_borrowed(py))
    }
}

impl<'py, T> IntoPyObject<'py> for TupleOf<T> {
    type Target = PyTuple;
    type Output = Bound<'py, PyTuple>;
    type Error = Infallible;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.tuple.into_bound(py))
    }
}
