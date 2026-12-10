"""A draft of an edspdf extractor built on `livre`, kept as test code.

`extract` does what an edspdf extractor does, through livre's public API only: one
record per page, one box per non-blank line, in coordinates relative to the page as
displayed, with a style span per run. It imports nothing from edspdf, which would
pull in torch; its output is plain dataclasses, compared with golden files.
"""

from dataclasses import dataclass, field

import livre


@dataclass(frozen=True)
class Span:
    """A run's place in its box's text: `text[begin:end]` is the run's text."""

    fontname: str | None
    begin: int
    end: int


@dataclass(frozen=True)
class TextBox:
    """A line, as a fraction of the displayed page: x right, y down, origin top
    left, every coordinate in `[0, 1]`."""

    page_num: int
    x0: float
    x1: float
    y0: float
    y1: float
    text: str
    spans: list[Span] = field(default_factory=list)


@dataclass(frozen=True)
class PageInfo:
    """A page, `page_num` from 0, `width` and `height` in points as displayed."""

    page_num: int
    width: float
    height: float


@dataclass(frozen=True)
class ExtractedDoc:
    """The pages and boxes read; `error` if the document or any page failed."""

    pages: list[PageInfo] = field(default_factory=list)
    boxes: list[TextBox] = field(default_factory=list)
    error: bool = False


def spans_of(line: livre.Line) -> list[Span]:
    """One span per run of `line`, located by walking the line's text.

    The line's text is its runs' texts with at most one inferred space between two
    of them, which no run holds: the walk steps over it.
    """
    text = line.text
    spans = []
    position = 0
    for run in line.runs:
        if not text.startswith(run.text, position):
            # The inferred word space.
            position += 1
        assert text.startswith(run.text, position), (text, run.text, position)
        end = position + len(run.text)
        spans.append(Span(fontname=run.font.name, begin=position, end=end))
        position = end
    return spans


def extract_page(
    page: livre.Page, thresholds: livre.Thresholds | None
) -> tuple[PageInfo, list[TextBox]]:
    """The record and the boxes of one page. Raises `livre.Error` if it cannot be
    read."""
    width, height = page.width, page.height
    boxes = []
    for line in page.lines(thresholds):
        if line.is_blank:
            continue
        rect = line.bounds.transform(page.to_display)
        box = TextBox(
            page_num=page.index,
            x0=rect.xmin / width,
            x1=rect.xmax / width,
            y0=rect.ymin / height,
            y1=rect.ymax / height,
            text=line.text,
            spans=spans_of(line),
        )
        # edspdf drops a box that sticks out of the page, rather than clip it.
        if all(0 <= v <= 1 for v in (box.x0, box.x1, box.y0, box.y1)):
            boxes.append(box)
    return PageInfo(page_num=page.index, width=width, height=height), boxes


def extract(
    data: bytes,
    thresholds: livre.Thresholds | None = None,
    raise_on_error: bool = False,
) -> ExtractedDoc:
    """The pages and line boxes of the PDF in `data`.

    A document that cannot be opened gives no pages and `error=True`. A page that
    cannot be read is skipped and sets `error`; the other pages are kept. With
    `raise_on_error`, either raises `livre.Error` instead.
    """
    try:
        document = livre.Document(data)
    except livre.Error:
        if raise_on_error:
            raise
        return ExtractedDoc(error=True)

    pages: list[PageInfo] = []
    boxes: list[TextBox] = []
    error = False
    for page in document.pages:
        try:
            info, page_boxes = extract_page(page, thresholds)
        except livre.Error:
            if raise_on_error:
                raise
            error = True
            continue
        pages.append(info)
        boxes.extend(page_boxes)
    return ExtractedDoc(pages=pages, boxes=boxes, error=error)
