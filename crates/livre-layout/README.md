# livre-layout

`livre-layout` extracts lines and paragraphs from the facts reported by
[Livre](https://github.com/bdura/livre)'s core parser. Since a PDF does not encode
that structure, the extraction is heuristic: it is steered by tunable thresholds
and can be wrong on unusual layouts.

Livre yields a page's text as the PDF shows it: one run per shown string, with its
position, its font and no space or line break added. This crate groups those runs
into lines, synthesises the spaces between them, and groups lines into paragraphs.

## Usage

```toml
[dependencies]
livre = "0.7"
livre-layout = "0.1"
```

A page's plain text is three calls: collect its runs, `group` them into paragraphs,
`join` the paragraphs.

```rust
use livre::InMemoryDocument;
use livre_layout::{group, join, Thresholds};

/// The plain text of each page of the PDF in `bytes`.
fn page_texts(bytes: &[u8]) -> Result<Vec<String>, livre::Error> {
    let doc = InMemoryDocument::from_bytes(bytes)?;
    let mut texts = Vec::new();
    for page in doc.pages()? {
        let text = page.text(&doc)?;
        let runs = text.runs().collect::<Result<Vec<_>, _>>()?;
        let paragraphs = group(&runs, text.fonts(), &Thresholds::default());
        texts.push(join(&paragraphs));
    }
    Ok(texts)
}
```

`join` puts a line feed between the lines of a paragraph and a blank line between
paragraphs. For more than text, `group` returns the paragraphs themselves:
each `Line` lists the indices of its runs in the slice it was given, its text,
and where it starts and ends; `Line::bounds` and `Paragraph::bounds` give the
rectangles they cover on the page. `lines` and `paragraphs` run the two steps one
at a time.

## The rules

Every distance is measured along and across the previous run or line, as a fraction
of its font size as drawn, so the rules hold for rotated text and any unit.
The thresholds are the fields of `Thresholds`; the defaults are starting values.

1. **Lines.** A run continues the current line when it runs in the same direction as
   the previous run, starts on its baseline, and does not jump back before its end.
2. **Spaces.** Within a line, a gap wider than a fifth of the font size between
   two runs becomes a space, unless one side already has whitespace there.
3. **Paragraphs.** A line continues the current paragraph when it starts under the
   previous line's start, at most two font sizes below it, in the same font size.

Each line keeps the measures behind the rule. `Line::before` says what
broke it from the previous run: nothing for the page's first line, nothing
measurable when either run has no drawn size, or the `RunGap` measured there.
`Line::joints` holds one `Joint` per run after the first, with its `RunGap` and
whether a space was added there. A `RunGap` gives `across` and `along`, signed,
from the line's end to the run's start in fractions of the previous run's size;
`RunGap::failed` lists the conditions it fails under given thresholds, and is
empty exactly where runs joined.

Each paragraph does the same with its lines. `Paragraph::before` is nothing for
the page's first paragraph, nothing measurable when either line has no drawn size,
or the `LineStep` measured there; `Paragraph::joints` holds one `LineStep` per
line after the first. A `LineStep` gives `along` and `below`, signed, from the
previous line's start to the line's start in fractions of the previous line's size,
and `size`, the relative difference of their sizes; `LineStep::failed` lists the
`ParagraphCondition`s it fails, and is empty exactly where lines joined.

Lines and paragraphs come in the order the PDF draws them, which is often,
but not always, the reading order. `join` does not reorder them.

## Known misses

- **Columns**: text drawn row by row across two columns comes out row by row.
- **Right-to-left text**: comes out in the order it is drawn, often reversed.
- **Overprinted text**: "fake bold", the same word drawn twice slightly apart,
  comes out twice.
- **Indents and alignment**: a first-line indent starts a new paragraph after the
  first line, and centred or right-aligned text gives a paragraph per line.

## Licence

The crate is released under the
[MIT license](https://github.com/bdura/livre/blob/main/LICENSE).
