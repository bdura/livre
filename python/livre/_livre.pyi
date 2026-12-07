from typing import Literal, TypeAlias, final

# `collections.abc.Buffer` is new in 3.12. A stub costs no runtime dependency.
from typing_extensions import Buffer

__all__ = ["Document", "EncryptedError", "Error", "Page", "Rect"]

_Matrix: TypeAlias = tuple[float, float, float, float, float, float]
"""An affine map `(a, b, c, d, e, f)`, in PDF order: `(x, y)` goes to
`(a·x + c·y + e, b·x + d·y + f)`."""

class Error(Exception):
    """Livre could not read the document."""

class EncryptedError(Error):
    """The document is encrypted in a way livre cannot undo.

    For instance, it needs a user password.
    """

@final
class Document:
    """A PDF document, opened from its bytes."""

    def __new__(cls, data: Buffer) -> Document:
        """Opens the document from `data`, any bytes-like object. The bytes are copied.

        Raises `TypeError` on a `str` or on an object without the buffer protocol,
        `livre.EncryptedError` if the document is encrypted in a way livre cannot undo,
        and `livre.Error` if it cannot be read.
        """

    @property
    def pages(self) -> tuple[Page, ...]:
        """The pages, in order: the same tuple on each read."""

@final
class Rect:
    """A rectangle, `xmin ≤ xmax` and `ymin ≤ ymax` unless the PDF wrote its corners in
    another order."""

    def __new__(cls, xmin: float, ymin: float, xmax: float, ymax: float) -> Rect: ...
    @property
    def xmin(self) -> float: ...
    @property
    def ymin(self) -> float: ...
    @property
    def xmax(self) -> float: ...
    @property
    def ymax(self) -> float: ...
    def transform(self, matrix: _Matrix) -> Rect:
        """The upright rectangle around the four corners transformed by `matrix`.

        Raises `TypeError` unless `matrix` is a tuple of six numbers.
        """

    def __eq__(self, value: object, /) -> bool: ...

@final
class Page:
    """A page of a document, with what the PDF states about it.

    Positions, `media_box` and `crop_box` included, are in default user space: the
    PDF's own, in units of `user_unit / 72` inch, origin bottom left and `y` up.

    `width`, `height` and `to_display` describe the page as displayed: the crop box
    clipped to the media box, rotated by `rotate`, in points, origin top left and `y`
    down.
    """

    @property
    def index(self) -> int:
        """The page's position in the document, from 0."""

    @property
    def media_box(self) -> Rect | None:
        """The `/MediaBox`, its own or inherited, as written: neither normalised nor
        clipped."""

    @property
    def crop_box(self) -> Rect | None:
        """The `/CropBox`, its own or inherited, as written: neither normalised nor
        clipped to the media box."""

    @property
    def rotate(self) -> Literal[0, 90, 180, 270]:
        """The clockwise rotation when displayed, in degrees."""

    @property
    def user_unit(self) -> float:
        """The size of a default user space unit, in multiples of 1/72 inch."""

    @property
    def width(self) -> float:
        """The displayed width, in points.

        Raises `livre.Error` when the page has no `/MediaBox`.
        """

    @property
    def height(self) -> float:
        """The displayed height, in points.

        Raises `livre.Error` when the page has no `/MediaBox`.
        """

    @property
    def to_display(self) -> _Matrix:
        """The matrix from default user space to the displayed page: a point `(x, y)`
        is displayed at `X = a·x + c·y + e`, `Y = b·x + d·y + f`.

        Raises `livre.Error` when the page has no `/MediaBox`.
        """
