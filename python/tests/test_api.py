import subprocess
import sys

import livre


def test_all_is_the_spec() -> None:
    assert sorted(livre.__all__) == sorted(
        [
            "Document",
            "Page",
            "Run",
            "Line",
            "Paragraph",
            "Font",
            "Rect",
            "Thresholds",
            "Error",
            "EncryptedError",
        ]
    )
    assert len(livre.__all__) == len(set(livre.__all__))


def test_import_leaves_the_process_alone() -> None:
    # A fresh interpreter: this one already imported `livre`.
    script = """
import logging, multiprocessing
method = multiprocessing.get_start_method(allow_none=True)
handlers = list(logging.getLogger().handlers)
import livre
assert multiprocessing.get_start_method(allow_none=True) == method
assert logging.getLogger().handlers == handlers
"""
    subprocess.run([sys.executable, "-c", script], check=True)
