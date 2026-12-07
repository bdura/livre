from collections.abc import Buffer
from typing import final

class Error(Exception):
    """Livre could not read the document."""

class EncryptedError(Error):
    """The document is encrypted in a way livre cannot undo, such as with a user password."""

@final
class Document:
    """A PDF document, opened from its bytes."""

    def __new__(cls, data: Buffer) -> Document:
        """Opens the document from `data`, any bytes-like object. The bytes are copied.

        Raises `TypeError` on a `str` or on an object without the buffer protocol,
        `livre.EncryptedError` if the document is encrypted in a way livre cannot undo,
        and `livre.Error` if it cannot be read.
        """
