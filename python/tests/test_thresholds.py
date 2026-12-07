import pickle

import pytest

import livre

FIELDS = (
    "baseline_tolerance",
    "space_gap",
    "column_gap",
    "alignment_tolerance",
    "max_leading",
    "size_tolerance",
)


def changed(field: str) -> livre.Thresholds:
    """`Thresholds()` with `field` set to a value no default takes."""
    value = getattr(livre.Thresholds(), field) + 1
    return livre.Thresholds(**{field: value})


def test_six_float_attributes() -> None:
    thresholds = livre.Thresholds()
    for field in FIELDS:
        assert isinstance(getattr(thresholds, field), float)


def test_equal_by_value() -> None:
    assert livre.Thresholds() == livre.Thresholds()


@pytest.mark.parametrize("field", FIELDS)
def test_one_field_changed_is_unequal(field: str) -> None:
    thresholds = changed(field)
    assert thresholds != livre.Thresholds()
    for other in FIELDS:
        if other != field:
            assert getattr(thresholds, other) == getattr(livre.Thresholds(), other)


def test_rebuilt_from_its_attributes() -> None:
    first = livre.Thresholds()
    second = livre.Thresholds(**{field: getattr(first, field) for field in FIELDS})
    assert second == first


@pytest.mark.parametrize("field", [None, *FIELDS])
def test_repr_evaluates_back(field: str | None) -> None:
    thresholds = livre.Thresholds() if field is None else changed(field)
    text = repr(thresholds)
    assert text.startswith("Thresholds(")
    assert eval(text, {"Thresholds": livre.Thresholds}) == thresholds


@pytest.mark.parametrize("protocol", range(pickle.HIGHEST_PROTOCOL + 1))
def test_pickle_round_trip(protocol: int) -> None:
    defaults = livre.Thresholds()
    everything = livre.Thresholds(
        **{field: getattr(defaults, field) + 1 for field in FIELDS}
    )
    for thresholds in (defaults, everything):
        restored = pickle.loads(pickle.dumps(thresholds, protocol=protocol))
        assert restored == thresholds


def test_positional_argument_is_refused() -> None:
    with pytest.raises(TypeError):
        livre.Thresholds(0.5)  # ty: ignore[too-many-positional-arguments]


def test_unknown_keyword_is_refused() -> None:
    with pytest.raises(TypeError):
        livre.Thresholds(word_gap=0.5)  # ty: ignore[unknown-argument]


def test_string_value_is_refused() -> None:
    with pytest.raises(TypeError):
        livre.Thresholds(space_gap="0.5")  # ty: ignore[invalid-argument-type]


@pytest.mark.parametrize("field", FIELDS)
def test_attributes_are_read_only(field: str) -> None:
    with pytest.raises(AttributeError):
        setattr(livre.Thresholds(), field, 1.0)
