from typing import Literal, TypeAlias, final

# `collections.abc.Buffer` is new in 3.12. A stub costs no runtime dependency.
from typing_extensions import Buffer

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

_Point: TypeAlias = tuple[float, float]
"""A point `(x, y)`, or a vector `(dx, dy)`, in default user space."""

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

    def runs(self) -> tuple[Run, ...]:
        """The runs of the page: what the PDF states, in content stream order, which
        is not reading order. Each call reads the page again.

        Raises `livre.Error` if the page cannot be read, with no partial result.
        """

    def lines(self, thresholds: Thresholds | None = None) -> tuple[Line, ...]:
        """The lines `livre-layout` infers from the runs, in content stream order.

        Inferred, not stated by the PDF: `thresholds` steers the guess, `None`
        meaning `Thresholds()`. Blank lines are included; skip them with
        `is_blank`. Each call reads the page again.

        Raises `livre.Error` if the page cannot be read, with no partial result,
        and `TypeError` unless `thresholds` is a `livre.Thresholds` or `None`.
        """

    def paragraphs(self, thresholds: Thresholds | None = None) -> tuple[Paragraph, ...]:
        """The paragraphs `livre-layout` infers from the lines, in content stream
        order: the order of each paragraph's first run, which is not reading order.

        Inferred, not stated by the PDF: `thresholds` steers the guess, `None`
        meaning `Thresholds()`. Blank lines are left out: they are in no paragraph.
        Each call reads the page again.

        Raises `livre.Error` if the page cannot be read, with no partial result,
        and `TypeError` unless `thresholds` is a `livre.Thresholds` or `None`.
        """

    def text(self, thresholds: Thresholds | None = None) -> str:
        """The text of the page: the texts of `paragraphs(thresholds)`, in that
        order, separated by a blank line, `"\\n\\n"`; within a paragraph, lines are
        separated by a line feed, `"\\n"`. Nothing follows the last paragraph, and a
        page without text gives `""`. Inferred, like the paragraphs. Each call
        reads the page again.

        Raises `livre.Error` if the page cannot be read, with no partial result,
        and `TypeError` unless `thresholds` is a `livre.Thresholds` or `None`.
        """

@final
class Thresholds:
    """The values that steer how `livre-layout` infers lines and paragraphs.

    Each argument is keyword-only; `None`, the default, takes `livre-layout`'s
    value. Every attribute reads as a float, the value resolved. All but
    `size_tolerance` are fractions of the drawn font size.
    """

    def __new__(
        cls,
        *,
        baseline_tolerance: float | None = None,
        space_gap: float | None = None,
        column_gap: float | None = None,
        alignment_tolerance: float | None = None,
        max_leading: float | None = None,
        size_tolerance: float | None = None,
    ) -> Thresholds: ...
    @property
    def baseline_tolerance(self) -> float:
        """How far a run's start may lie from the line's baseline, across it, for
        the run to join the line."""

    @property
    def space_gap(self) -> float:
        """The gap along the baseline, from one run's end to the next one's start,
        above which a space is inserted; a smaller gap is kerning. A gap backwards
        by more than this starts a new line."""

    @property
    def column_gap(self) -> float:
        """The gap along the baseline above which the next run starts a new line:
        a gutter between cells or columns, not a word space. Above `space_gap`."""

    @property
    def alignment_tolerance(self) -> float:
        """How far a line's start may lie from the previous line's start, along the
        baseline, for the line to join its paragraph."""

    @property
    def max_leading(self) -> float:
        """How far below the previous line a line may lie, across the baseline, for
        the line to join its paragraph."""

    @property
    def size_tolerance(self) -> float:
        """How much two consecutive lines' drawn font sizes may differ, as a
        relative difference, for them to share a paragraph."""

    def __eq__(self, value: object, /) -> bool: ...

@final
class Line:
    """Consecutive runs that `livre-layout` infers to sit on one baseline, with no
    gutter between them. Inferred, not stated by the PDF.

    Positions and vectors are in default user space.
    """

    @property
    def text(self) -> str:
        """The texts of the runs, in order, with a space where two runs are a word
        gap apart. The spaces are inferred: no run holds them."""

    @property
    def runs(self) -> tuple[Run, ...]:
        """The line's runs, in content stream order: the same tuple on each read."""

    @property
    def start(self) -> _Point:
        """The start of the line's first run, `(x, y)`."""

    @property
    def end(self) -> _Point:
        """The end of the line's last run, `(x, y)`."""

    @property
    def up(self) -> _Point:
        """The `up` of the line's run with the largest drawn size, the first of
        them on a tie, `(dx, dy)`."""

    @property
    def bounds(self) -> Rect:
        """The upright rectangle around the line's baseline, from `start` to `end`,
        raised by `up`, the drawn font size.

        The glyphs are not measured: descenders hang below it and its top sits
        above the capitals. A box from pdfminer includes the descent and sits
        lower.
        """

    @property
    def is_blank(self) -> bool:
        """Whether the text is empty or whitespace only."""

    def __eq__(self, value: object, /) -> bool: ...

@final
class Paragraph:
    """Consecutive lines that `livre-layout` infers to be stacked one under the
    other and aligned on their start. Inferred, not stated by the PDF.

    Positions are in default user space.
    """

    @property
    def lines(self) -> tuple[Line, ...]:
        """The paragraph's lines, in content stream order; never empty, and none
        blank. The same tuple on each read."""

    @property
    def text(self) -> str:
        """The texts of the lines, joined by a line feed."""

    @property
    def bounds(self) -> Rect:
        """The smallest upright rectangle containing every line's `bounds`.

        The glyphs are not measured: descenders hang below it and its top sits
        above the capitals. A box from pdfminer includes the descent and sits
        lower.
        """

    def __eq__(self, value: object, /) -> bool: ...

@final
class Font:
    """A font of the document, as a run selects it.

    Equal fonts are the same font object of the PDF. Different ones may still be
    one typeface, written as several objects: a subset per page, or merged
    documents. A comparison across two documents means nothing.
    """

    @property
    def name(self) -> str | None:
        """The `/BaseFont` as written, subset tag included, such as
        `ABCDEF+Helvetica`. `None` for a `Type3` font, which has none."""

    @property
    def kind(self) -> Literal["simple", "type3", "composite"]:
        """`"simple"` for `Type1`, `MMType1` and `TrueType`, `"type3"` for `Type3`,
        `"composite"` for `Type0`."""

    def __eq__(self, value: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Run:
    """A string shown on the page, as the PDF states it.

    Positions and vectors are in default user space.
    """

    @property
    def text(self) -> str:
        """The text shown, as decoded through the font."""

    @property
    def start(self) -> _Point:
        """Where the string starts, `(x, y)`."""

    @property
    def end(self) -> _Point:
        """Where the string ends, after its last glyph, `(x, y)`."""

    @property
    def up(self) -> _Point:
        """The glyphs' vertical axis, `(dx, dy)`: its length is the drawn size, its
        direction follows rotated and skewed text."""

    @property
    def across(self) -> _Point:
        """The glyphs' horizontal axis, `(dx, dy)`, the size across scaled by the
        horizontal scaling. Not square with `up` under a skewed matrix."""

    @property
    def size(self) -> float:
        """The drawn size: the length of `up`, after the text matrix and the CTM.

        Not the operand of `Tf`, which producers often set to 1 and scale through
        the matrix.
        """

    @property
    def font(self) -> Font:
        """The font the string is shown in."""

    def __eq__(self, value: object, /) -> bool: ...
