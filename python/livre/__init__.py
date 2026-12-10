"""Read the text of PDF documents.

A mirror of the Rust crates ``livre``, which reads what a PDF states, and
``livre-layout``, which infers lines and paragraphs from it.
"""

from livre._livre import (
    Document,
    EncryptedError,
    Error,
    Font,
    Line,
    Page,
    Paragraph,
    Rect,
    Run,
    Thresholds,
)

__all__ = [
    "Document",
    "EncryptedError",
    "Error",
    "Font",
    "Line",
    "Page",
    "Paragraph",
    "Rect",
    "Run",
    "Thresholds",
]
