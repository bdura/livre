import math
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest

import livre

KINDS = {"simple", "type3", "composite"}


def runs_of(path: Path, page: int = 0) -> tuple[livre.Run, ...]:
    return livre.Document(path.read_bytes()).pages[page].runs()


def test_text_pdf_runs(resources: Path) -> None:
    runs = runs_of(resources / "text.pdf")
    assert isinstance(runs, tuple)
    assert runs
    # This producer shows one glyph per string.
    assert "".join(run.text for run in runs[:9]) == "Longtemps"
    x, y = runs[0].start
    assert x == pytest.approx(72.0)
    assert y == pytest.approx(709.68, abs=1e-2)
    assert repr(runs[0]) == "<livre.Run 'L' at (72.0, 709.7)>"


@pytest.mark.parametrize(
    ("index", "start", "end", "text"),
    [
        (0, (72.000, 700), (74.664, 700), "l"),
        (5, (97.272, 700), (107.280, 700), "at"),
        (7, (72.000, 680), (93.680, 680), "a b"),
        (10, (79.502, 640), (84.004, 640), "B"),
    ],
)
def test_kerned_golden_runs(
    resources: Path,
    index: int,
    start: tuple[float, float],
    end: tuple[float, float],
    text: str,
) -> None:
    runs = runs_of(resources / "kerned.pdf")
    assert len(runs) == 12
    run = runs[index]
    assert run.text == text
    assert run.start == pytest.approx(start, abs=1e-2)
    assert run.end == pytest.approx(end, abs=1e-2)


def test_size_is_the_length_of_up(resources: Path) -> None:
    for run in runs_of(resources / "kerned.pdf"):
        assert run.size == pytest.approx(math.hypot(*run.up))
        assert run.size == pytest.approx(12)
        (ux, uy), (ax, ay) = run.up, run.across
        assert ux * ax + uy * ay == pytest.approx(0)


def test_every_run_has_a_font(resources: Path) -> None:
    for run in runs_of(resources / "letter.pdf"):
        assert isinstance(run.font, livre.Font)
        assert run.font.kind in KINDS


def test_runs_of_one_font_share_it(resources: Path) -> None:
    first, second, *_ = runs_of(resources / "kerned.pdf")
    assert first.font == second.font
    assert hash(first.font) == hash(second.font)
    assert first.font is second.font
    assert first.font.name == "Helvetica"
    assert repr(first.font) == "<livre.Font Helvetica (simple)>"


def test_two_fonts_differ(resources: Path) -> None:
    fonts = {run.font for run in runs_of(resources / "encodings.pdf")}
    assert len(fonts) > 1
    assert {font.name for font in fonts} == {"Helvetica", "Symbol"}


def test_composite_font(resources: Path) -> None:
    kinds = {run.font.kind for run in runs_of(resources / "composite.pdf")}
    assert kinds == {"composite"}


def test_each_call_reads_again(resources: Path) -> None:
    (page,) = livre.Document((resources / "kerned.pdf").read_bytes()).pages
    first, second = page.runs(), page.runs()
    assert first == second
    assert first is not second
    assert first[0] is not second[0]


@pytest.mark.parametrize("cls", [livre.Run, livre.Font])
def test_not_constructible(cls: type) -> None:
    with pytest.raises(TypeError):
        cls()


@pytest.mark.parametrize("name", ["text-aes-128.pdf", "text-rc4-40.pdf"])
def test_encrypted_with_an_empty_password(resources: Path, name: str) -> None:
    clear = [run.text for run in runs_of(resources / "text.pdf")]
    assert [run.text for run in runs_of(resources / name)] == clear


def test_long_text_is_cut_in_repr(
    make_pdf: Callable[[Sequence[bytes]], bytes],
) -> None:
    content = b"BT /F1 12 Tf 72 700 Td (Longtemps, je me suis couche) Tj ET"
    data = make_pdf(
        [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792]"
            b" /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            b"<< /Length %d >>\nstream\n%s\nendstream" % (len(content), content),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        ]
    )
    (run,) = livre.Document(data).pages[0].runs()
    assert repr(run) == "<livre.Run 'Longtemps, je me…' at (72.0, 700.0)>"


def test_runs_on_eight_threads(resources: Path) -> None:
    (page,) = livre.Document((resources / "text.pdf").read_bytes()).pages
    expected = page.runs()
    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(lambda _: page.runs(), range(8)))
    assert all(result == expected for result in results)
