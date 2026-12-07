import os
from collections.abc import Callable, Sequence
from pathlib import Path

import pytest


@pytest.fixture
def resources() -> Path:
    """The directory of test PDFs.

    `$LIVRE_TEST_RESOURCES` when set, the Rust crate's otherwise.
    """
    if directory := os.environ.get("LIVRE_TEST_RESOURCES"):
        return Path(directory)
    return Path(__file__).parents[2] / "crates" / "livre" / "tests" / "resources"


def build_pdf(objects: Sequence[bytes]) -> bytes:
    """A PDF whose object `n` is `objects[n - 1]`, with object 1 as the catalog.

    Each item is the body of an object, without `obj` and `endobj`. The
    cross-reference table and the trailer are computed.
    """
    out = bytearray(b"%PDF-1.7\n")
    offsets = []
    for number, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out += b"%d 0 obj\n%s\nendobj\n" % (number, body)
    xref = len(out)
    out += b"xref\n0 %d\n" % (len(objects) + 1)
    # Each entry is exactly 20 bytes, its end of line included.
    out += b"0000000000 65535 f \n"
    for offset in offsets:
        out += b"%010d 00000 n \n" % offset
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\n" % (len(objects) + 1)
    out += b"startxref\n%d\n%%%%EOF\n" % xref
    return bytes(out)


@pytest.fixture
def make_pdf() -> Callable[[Sequence[bytes]], bytes]:
    """`build_pdf`, which writes a PDF from the bodies of its objects."""
    return build_pdf
