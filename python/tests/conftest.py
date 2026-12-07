import os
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
