"""The edspdf-shaped extractor of `extractor.py`, against golden files.

To regenerate a golden file after a deliberate change, run this module from
`python/tests`, format with `nix fmt`, then check the diff by hand:

    python test_extractor.py
"""

import copy
import dataclasses
import json
import math
import pickle
from pathlib import Path
from typing import Any

import pytest
from extractor import ExtractedDoc, extract

import livre

GOLDEN = Path(__file__).parent / "golden"
TOLERANCE = 1e-4


def assert_matches(actual: Any, expected: Any, path: str = "") -> None:
    """Asserts that two JSON-like values are equal, floats to `TOLERANCE`.

    Raises `AssertionError` naming the first path where they differ.
    """
    if isinstance(expected, float) or isinstance(actual, float):
        assert isinstance(actual, int | float), path
        assert math.isclose(actual, expected, rel_tol=0, abs_tol=TOLERANCE), (
            f"{path}: {actual} != {expected}"
        )
    elif isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert actual.keys() == expected.keys(), path
        for key in expected:
            assert_matches(actual[key], expected[key], f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), f"{path}: {len(actual)} != {len(expected)}"
        for index, (a, e) in enumerate(zip(actual, expected, strict=True)):
            assert_matches(a, e, f"{path}[{index}]")
    else:
        assert actual == expected, f"{path}: {actual!r} != {expected!r}"


def as_json(doc: ExtractedDoc) -> Any:
    """`doc` as the golden files hold it: nested dicts and lists, each span held as
    `[fontname, begin, end]` so that it takes one line."""
    value = dataclasses.asdict(doc)
    for box in value["boxes"]:
        box["spans"] = [[s["fontname"], s["begin"], s["end"]] for s in box["spans"]]
    return value


def load_golden(name: str) -> Any:
    return json.loads((GOLDEN / f"{name}.json").read_text())


def extract_resource(resources: Path, name: str) -> ExtractedDoc:
    return extract((resources / f"{name}.pdf").read_bytes())


@pytest.mark.parametrize("name", ["text-display", "text"])
def test_matches_golden(resources: Path, name: str) -> None:
    assert_matches(as_json(extract_resource(resources, name)), load_golden(name))


def test_comparison_can_fail(resources: Path) -> None:
    actual = as_json(extract_resource(resources, "text-display"))
    golden = copy.deepcopy(load_golden("text-display"))
    golden["boxes"][3]["y0"] += 0.01
    with pytest.raises(AssertionError):
        assert_matches(actual, golden)


def test_display_boxes_inside_the_page(resources: Path) -> None:
    doc = extract_resource(resources, "text-display")
    assert doc.boxes
    for box in doc.boxes:
        assert 0 <= box.x0 <= box.x1 <= 1
        assert 0 <= box.y0 <= box.y1 <= 1


def test_display_pages_agree(resources: Path) -> None:
    doc = extract_resource(resources, "text-display")
    assert not doc.error
    texts = [[box.text for box in doc.boxes if box.page_num == n] for n in range(4)]
    assert texts[0]
    assert texts[1] == texts[0]
    assert texts[2] == texts[0]
    assert texts[3] == texts[0]
    w, h = 524, 706
    sizes = [(page.width, page.height) for page in doc.pages]
    assert sizes == [(w, h), (h, w), (w, h), (h, w)]


def test_quarter_turn_runs_down(resources: Path) -> None:
    doc = extract_resource(resources, "text-display")
    page = doc.pages[1]
    first = next(box for box in doc.boxes if box.page_num == 1)
    width = (first.x1 - first.x0) * page.width
    height = (first.y1 - first.y0) * page.height
    assert height > width


@pytest.mark.parametrize("name", ["text-display", "text", "kerned", "letter"])
def test_spans_cover_the_runs(resources: Path, name: str) -> None:
    data = (resources / f"{name}.pdf").read_bytes()
    lines = [
        line
        for page in livre.Document(data).pages
        for line in page.lines()
        if not line.is_blank
    ]
    doc = extract(data)
    # Nothing in these fixtures falls off the page, so boxes and lines pair up.
    assert len(doc.boxes) == len(lines)
    for box, line in zip(doc.boxes, lines, strict=True):
        assert box.text == line.text
        assert len(box.spans) == len(line.runs)
        end = 0
        for span, run in zip(box.spans, line.runs, strict=True):
            assert end <= span.begin <= span.end
            assert box.text[span.begin : span.end] == run.text
            assert span.fontname == run.font.name
            end = span.end


def test_not_a_pdf() -> None:
    doc = extract(b"not a pdf")
    assert doc.error
    assert doc.pages == []
    assert doc.boxes == []
    with pytest.raises(livre.Error):
        extract(b"not a pdf", raise_on_error=True)


def test_user_password(resources: Path) -> None:
    data = (resources / "text-aes-128-user.pdf").read_bytes()
    doc = extract(data)
    assert doc.error
    assert doc.pages == []
    with pytest.raises(livre.EncryptedError):
        extract(data, raise_on_error=True)


def test_a_failing_page_costs_only_itself(failing_page_pdf: bytes) -> None:
    good, bad = livre.Document(failing_page_pdf).pages
    expected = good.text()
    assert expected == "Hello world"
    for read in (bad.runs, bad.lines, bad.paragraphs, bad.text):
        with pytest.raises(livre.Error):
            read()
    assert good.text() == expected

    doc = extract(failing_page_pdf)
    assert doc.error
    assert [page.page_num for page in doc.pages] == [0]
    assert [box.text for box in doc.boxes] == ["Hello world"]
    with pytest.raises(livre.Error):
        extract(failing_page_pdf, raise_on_error=True)


def test_holds_no_state(resources: Path) -> None:
    pickle.dumps(livre.Thresholds())
    with pytest.raises(TypeError):
        pickle.dumps(livre.Document((resources / "text.pdf").read_bytes()))


def write_golden(name: str, doc: ExtractedDoc) -> None:
    """Writes `doc` to the golden file `name`, floats rounded to four decimals."""

    def rounded(value: Any) -> Any:
        if isinstance(value, float):
            return round(value, 4)
        if isinstance(value, dict):
            return {key: rounded(item) for key, item in value.items()}
        if isinstance(value, list):
            return [rounded(item) for item in value]
        return value

    text = json.dumps(rounded(as_json(doc)), indent=2, ensure_ascii=False)
    (GOLDEN / f"{name}.json").write_text(text + "\n")


if __name__ == "__main__":
    resources = Path(__file__).parents[2] / "crates" / "livre" / "tests" / "resources"
    for name in ["text-display", "text"]:
        write_golden(name, extract_resource(resources, name))
