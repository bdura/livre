"""The `python` blocks of the package's README, run as written."""

import re
from pathlib import Path

import pytest

README = Path(__file__).parents[1] / "README.md"
BLOCK = re.compile(r"^```python\n(.*?)^```$", re.DOTALL | re.MULTILINE)


def python_blocks() -> list[str]:
    """The code of each fenced `python` block of the README, in order."""
    return BLOCK.findall(README.read_text(encoding="utf-8"))


def test_the_readme_has_examples() -> None:
    assert python_blocks()


@pytest.mark.parametrize(
    "code",
    [
        pytest.param(code, id=f"block-{number}")
        for number, code in enumerate(python_blocks(), 1)
    ],
)
def test_an_example_runs(code: str, resources: Path) -> None:
    # Each block is run alone, with a PDF's bytes bound to `data`.
    exec(code, {"data": (resources / "text.pdf").read_bytes()})
