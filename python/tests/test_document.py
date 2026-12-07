from collections.abc import Callable
from pathlib import Path

import pytest

import livre


@pytest.mark.parametrize("wrap", [bytes, bytearray, memoryview])
def test_opens_any_bytes_like(
    resources: Path, wrap: Callable[[bytes], bytes | bytearray | memoryview]
) -> None:
    data = (resources / "text.pdf").read_bytes()
    document = livre.Document(wrap(data))
    assert repr(document).startswith("<livre.Document: ")


def test_refuses_a_str() -> None:
    with pytest.raises(TypeError, match="bytes"):
        livre.Document("text.pdf")  # ty: ignore[invalid-argument-type]


def test_refuses_an_int() -> None:
    with pytest.raises(TypeError):
        livre.Document(42)  # ty: ignore[invalid-argument-type]


def test_not_a_pdf_raises() -> None:
    with pytest.raises(livre.Error):
        livre.Document(b"not a pdf")


def test_user_password_raises_encrypted_error(resources: Path) -> None:
    data = (resources / "text-aes-128-user.pdf").read_bytes()
    with pytest.raises(livre.EncryptedError):
        livre.Document(data)
    assert issubclass(livre.EncryptedError, livre.Error)
    assert issubclass(livre.Error, Exception)


def test_empty_user_password_opens(resources: Path) -> None:
    livre.Document((resources / "text-aes-128.pdf").read_bytes())


def test_module_is_livre() -> None:
    assert livre.Document.__module__ == "livre"
