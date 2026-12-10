from collections.abc import Callable, Sequence
from pathlib import Path

import pytest

import livre


@pytest.fixture
def text_page(resources: Path) -> livre.Page:
    (page,) = livre.Document((resources / "text.pdf").read_bytes()).pages
    return page


def test_text_pdf_page(text_page: livre.Page) -> None:
    assert text_page.index == 0
    assert text_page.media_box == livre.Rect(0, 0, 612, 792)
    assert text_page.crop_box is None
    assert text_page.rotate == 0
    assert text_page.user_unit == 1.0
    assert text_page.width == 612
    assert text_page.height == 792
    assert text_page.to_display == (1, 0, 0, -1, 0, 792)
    assert repr(text_page) == "<livre.Page 0: 612 × 792>"


def test_pages_is_one_tuple(resources: Path) -> None:
    document = livre.Document((resources / "text.pdf").read_bytes())
    assert isinstance(document.pages, tuple)
    assert document.pages is document.pages


def test_rect_equality_and_repr() -> None:
    rect = livre.Rect(1, 2, 3, 4.5)
    assert rect == livre.Rect(1, 2, 3, 4.5)
    assert rect != livre.Rect(1, 2, 3, 4)
    assert (rect.xmin, rect.ymin, rect.xmax, rect.ymax) == (1, 2, 3, 4.5)
    assert repr(rect) == "Rect(xmin=1.0, ymin=2.0, xmax=3.0, ymax=4.5)"


def test_transform_by_identity() -> None:
    rect = livre.Rect(10, 20, 30, 40)
    assert rect.transform((1, 0, 0, 1, 0, 0)) == rect


def test_transform_to_display_flips_y(text_page: livre.Page) -> None:
    rect = livre.Rect(72, 700, 200, 720)
    assert rect.transform(text_page.to_display) == livre.Rect(72, 72, 200, 92)


def test_transform_refuses_five_floats() -> None:
    with pytest.raises(TypeError):
        livre.Rect(0, 0, 1, 1).transform((1, 0, 0, 1, 0))  # ty: ignore[invalid-argument-type]


def test_page_without_media_box(
    make_pdf: Callable[[Sequence[bytes]], bytes],
) -> None:
    data = make_pdf(
        [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R >>",
        ]
    )
    (page,) = livre.Document(data).pages
    assert page.media_box is None
    assert repr(page) == "<livre.Page 0>"
    for attribute in ["width", "height", "to_display"]:
        with pytest.raises(livre.Error, match="MediaBox"):
            getattr(page, attribute)


def test_display_fixture(resources: Path) -> None:
    pages = livre.Document((resources / "text-display.pdf").read_bytes()).pages
    assert [page.rotate for page in pages] == [0, 90, 180, 270]
    assert all(page.crop_box == livre.Rect(36, 54, 560, 760) for page in pages)
    assert [(page.width, page.height) for page in pages] == [
        (524, 706),
        (706, 524),
        (524, 706),
        (706, 524),
    ]
