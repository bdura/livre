import math
from pathlib import Path

import pytest

import livre


def page_of(path: Path) -> livre.Page:
    return livre.Document(path.read_bytes()).pages[0]


def test_text_pdf_lines(resources: Path) -> None:
    lines = page_of(resources / "text.pdf").lines()
    assert isinstance(lines, tuple)
    assert lines
    assert all(isinstance(line, livre.Line) for line in lines)
    first = next(line for line in lines if not line.is_blank)
    assert first.text.startswith("Longtemps, je me suis couché de bonne heure.")


def test_default_thresholds(resources: Path) -> None:
    page = page_of(resources / "text.pdf")
    lines = page.lines()
    assert lines == page.lines(thresholds=None)
    assert lines == page.lines(thresholds=livre.Thresholds())


def test_runs_is_one_tuple(resources: Path) -> None:
    line = page_of(resources / "text.pdf").lines()[0]
    assert isinstance(line.runs, tuple)
    assert line.runs is line.runs


@pytest.mark.parametrize("name", ["text.pdf", "kerned.pdf", "letter.pdf"])
def test_lines_hold_the_runs(resources: Path, name: str) -> None:
    page = page_of(resources / name)
    runs = page.runs()
    lines = page.lines()
    for line in lines:
        assert isinstance(line.runs, tuple)
        assert all(run in runs for run in line.runs)
    assert tuple(run for line in lines for run in line.runs) == runs


def test_bounds(resources: Path) -> None:
    lines = page_of(resources / "text.pdf").lines()
    for line in lines:
        bounds = line.bounds
        x, y = line.start
        assert bounds.xmin - 1e-3 <= x <= bounds.xmax + 1e-3
        assert bounds.ymin - 1e-3 <= y <= bounds.ymax + 1e-3
        if line.runs and line.up[0] == pytest.approx(0):
            height = bounds.ymax - bounds.ymin
            assert height == pytest.approx(line.runs[0].size, rel=1e-3)


def test_thresholds_reach_the_grouping(resources: Path) -> None:
    page = page_of(resources / "text.pdf")
    first = next(line for line in page.lines() if not line.is_blank)
    assert " " in first.text
    # No gap reaches that far without a gutter first: no space is inferred.
    wide = livre.Thresholds(space_gap=math.inf, column_gap=math.inf)
    first = next(line for line in page.lines(thresholds=wide) if not line.is_blank)
    assert " " not in first.text
    assert first.text.startswith("Longtemps,jemesuis")


def test_thresholds_of_another_type(resources: Path) -> None:
    page = page_of(resources / "text.pdf")
    with pytest.raises(TypeError):
        page.lines(thresholds=0.5)  # ty: ignore[invalid-argument-type]


def test_repr(resources: Path) -> None:
    first = page_of(resources / "text.pdf").lines()[0]
    assert repr(first).startswith("<livre.Line 'Longtemps, je me suis co…' at (72.0, ")


def test_not_constructible() -> None:
    with pytest.raises(TypeError):
        livre.Line()


def test_blank_lines_are_returned(resources: Path) -> None:
    # This letter draws a lone space on a line of its own.
    lines = page_of(resources / "letter.pdf").lines()
    blank = [line for line in lines if line.is_blank]
    assert blank
    assert all(not line.text.strip() for line in blank)
    assert any(not line.is_blank for line in lines)
