from collections.abc import Callable, Sequence
from pathlib import Path

import pytest

import livre


def page_of(path: Path) -> livre.Page:
    return livre.Document(path.read_bytes()).pages[0]


@pytest.fixture
def text_page(resources: Path) -> livre.Page:
    return page_of(resources / "text.pdf")


def test_text_pdf_paragraphs(text_page: livre.Page) -> None:
    paragraphs = text_page.paragraphs()
    assert isinstance(paragraphs, tuple)
    assert paragraphs
    for paragraph in paragraphs:
        assert isinstance(paragraph, livre.Paragraph)
        assert isinstance(paragraph.lines, tuple)
        assert paragraph.lines


def test_lines_is_one_tuple(text_page: livre.Page) -> None:
    paragraph = text_page.paragraphs()[0]
    assert paragraph.lines is paragraph.lines


@pytest.mark.parametrize("name", ["text.pdf", "letter.pdf"])
def test_paragraphs_hold_the_non_blank_lines(resources: Path, name: str) -> None:
    page = page_of(resources / name)
    lines = tuple(line for line in page.lines() if not line.is_blank)
    assert tuple(line for p in page.paragraphs() for line in p.lines) == lines


def test_bounds_contain_the_lines(text_page: livre.Page) -> None:
    for paragraph in text_page.paragraphs():
        outer = paragraph.bounds
        for line in paragraph.lines:
            inner = line.bounds
            assert outer.xmin - 1e-3 <= inner.xmin
            assert outer.ymin - 1e-3 <= inner.ymin
            assert inner.xmax <= outer.xmax + 1e-3
            assert inner.ymax <= outer.ymax + 1e-3


def test_text(text_page: livre.Page) -> None:
    text = text_page.text()
    assert "Longtemps, je me suis couché de bonne heure." in text
    assert text == text_page.text(thresholds=livre.Thresholds())


@pytest.mark.parametrize("name", ["text.pdf", "letter.pdf"])
def test_text_joins_the_paragraphs(resources: Path, name: str) -> None:
    page = page_of(resources / name)
    paragraphs = page.paragraphs()
    for paragraph in paragraphs:
        assert paragraph.text == "\n".join(line.text for line in paragraph.lines)
    assert page.text() == "\n\n".join(p.text for p in paragraphs)


def test_thresholds_reach_the_grouping(text_page: livre.Page) -> None:
    tight = livre.Thresholds(max_leading=1e-3)
    assert len(text_page.paragraphs(thresholds=tight)) > len(text_page.paragraphs())


def test_repr(text_page: livre.Page) -> None:
    first = text_page.paragraphs()[0]
    assert repr(first).startswith(
        "<livre.Paragraph 'Longtemps, je me suis co…' at (72.0, "
    )


def test_equality(text_page: livre.Page) -> None:
    paragraphs = text_page.paragraphs()
    assert paragraphs == text_page.paragraphs()
    if len(paragraphs) > 1:
        assert paragraphs[0] != paragraphs[1]


def test_not_constructible() -> None:
    with pytest.raises(TypeError):
        livre.Paragraph()


def test_page_without_text(
    make_pdf: Callable[[Sequence[bytes]], bytes],
) -> None:
    data = make_pdf(
        [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        ]
    )
    (page,) = livre.Document(data).pages
    assert page.runs() == ()
    assert page.lines() == ()
    assert page.paragraphs() == ()
    assert page.text() == ""
