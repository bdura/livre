# livre

Read the text of PDF documents from Python: the Rust
crates [`livre`](https://crates.io/crates/livre) and
[`livre-layout`](https://crates.io/crates/livre-layout), compiled into one package.
It mirrors their public APIs and adds nothing of its own.

```python
import livre

# `data` holds the bytes of a PDF, read with `Path("document.pdf").read_bytes()`.
doc = livre.Document(data)
print(doc.pages[0].text())
```

## Four levels

A page is read at four levels, each built from the one before:

- `page.runs()`: the strings the PDF shows, one `Run` per shown string, with its
  text, font, size and where it starts and ends. This is what the PDF states.
- `page.lines()`: runs on one baseline, with a space where a word gap was seen.
- `page.paragraphs()`: lines stacked one under the other.
- `page.text()`: the paragraphs' texts, separated by a blank line.

Lines, paragraphs and text are inferred by `livre-layout`, not stated by the PDF:
they are a guess, steered by `Thresholds`.

```python
import livre

page = livre.Document(data).pages[0]
run = page.runs()[0]
print(run.text, run.start, run.end, run.size, run.font.name)
for line in page.lines():
    if not line.is_blank:
        print(line.text, line.bounds)
```

## Coordinates

Positions are in the page's default user space, as the PDF writes them:
origin at the bottom left, `y` up, in units of `page.user_unit / 72` inch.
That space ignores the crop box and the rotation. `page.width`, `page.height`
and `page.to_display` describe the page as a viewer shows it: in points,
origin at the top left, `y` down. A line's box, as displayed:

```python
import livre

page = livre.Document(data).pages[0]
line = page.lines()[0]
box = line.bounds.transform(page.to_display)
assert 0 <= box.xmin <= box.xmax <= page.width
```

## Thresholds

Every argument of `Thresholds` is keyword-only and optional; the others keep
`livre-layout`'s defaults. Most are fractions of the drawn font size.

```python
import livre

page = livre.Document(data).pages[0]
print(page.text(livre.Thresholds(space_gap=0.3, max_leading=1.5)))
```

## Errors

`livre.Error` is raised when a document or a page cannot be read, and
`livre.EncryptedError`, a subclass, when the document is encrypted in a way livre
cannot undo. Pages fail independently: a page that cannot be read raises on its
own calls, and the others still read.

```python
import livre

try:
    livre.Document(b"not a PDF")
except livre.Error as error:
    print("unreadable:", error)

for page in livre.Document(data).pages:
    try:
        print(page.index, page.text())
    except livre.Error as error:
        print(page.index, "failed:", error)
```

## Limits

- No reading order: everything comes in the order the PDF draws it.
- No bold or italic: a font has a name and a kind, nothing about its style.
- A line's box has no descent: it spans the baseline raised by the font size.
- No password: a document that needs a user password raises `EncryptedError`.
- A `Document` is not pickled: open it from its bytes in each process.
- No file paths: `Document` takes bytes, any bytes-like object.

## Development

From the repository's Nix dev shell:

```sh
cd python
python -m venv --system-site-packages .venv
source .venv/bin/activate
maturin develop
python -m pytest
```

A bare `pytest` is the dev shell's, whose interpreter does not see the venv.
`nix flake check` is the gate: it builds the wheel, runs pytest on two Python
versions, ruff, ty and stubtest.
