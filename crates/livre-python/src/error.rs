use pyo3::{create_exception, exceptions::PyException, PyErr};

create_exception!(
    livre,
    Error,
    PyException,
    "Livre could not read the document."
);
create_exception!(
    livre,
    EncryptedError,
    Error,
    "The document is encrypted in a way livre cannot undo, such as with a user password."
);

/// The Python exception for `error`, with its `Display` as the message.
pub(crate) fn to_py_err(error: livre::Error) -> PyErr {
    let message = error.to_string();
    match error {
        livre::Error::Encrypted(_) => EncryptedError::new_err(message),
        _ => Error::new_err(message),
    }
}
