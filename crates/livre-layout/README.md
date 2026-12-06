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

1. **Lines.** A run continues the current line when it runs in the same direction
   as the previous run, starts on its baseline, does not jump back before
   its end, and does not start more than one and a half font sizes after it:
   a wider gap is a gutter between table cells or columns, and starts a new line.
2. **Spaces.** Within a line, a gap wider than a fifth of the font size between
   two runs becomes a space, unless one side already has whitespace there.
3. **Paragraphs.** A line continues the current paragraph when it starts under the
   previous line's start, at most two font sizes below it, in the same font size.
   A line of only whitespace is in no paragraph, and the next line is measured
   against the last line with text: an empty paragraph, which a word processor
   draws as a lone space, neither shows in the text nor glues its neighbours.
   `lines` still returns such lines, and `Line::is_blank` tells them apart.

Lines and paragraphs come in the order the PDF draws them, which is often,
but not always, the reading order. `join` does not reorder them.

## Measures

Each line and paragraph keeps what its rule measured, the very values the grouping
decided with: a run or line joins exactly when its measure fails no condition.

`Line::before` says what broke the line from the previous run: `Boundary::First`
for the page's first line, `Boundary::Unmeasurable` when either run has no drawn
size, or `Boundary::Measured` with the `RunGap` measured there. `Line::joints`
holds one `Joint` per run after the first, with its `RunGap` and whether a space
was added there. A `RunGap` gives `parallel`, and `across` and `along`, signed,
from the line's end to the run's start in fractions of the previous run's size;
`RunGap::failed` lists the `LineCondition`s it fails under given thresholds.

Paragraphs do the same with their lines. `Paragraph::before` holds a `LineStep`
when measured, and `Paragraph::joints` one `LineStep` per line after the first.
A `LineStep` gives `parallel`, `along` and `below`, signed, from the previous
line's start to the line's start in fractions of the previous line's size, `size`,
the relative difference of their sizes, and `blank`, how many blank lines were
skipped between the two; `LineStep::failed` lists the `ParagraphCondition`s it
fails.

`failed` is never empty on a measured `before` and always empty on a joint,
under the thresholds the grouping was given. Why each paragraph starts:

```rust
use livre::InMemoryDocument;
use livre_layout::{group, Boundary, ParagraphCondition, Thresholds};

/// Each paragraph of the PDF in `bytes` that a measured break starts: its first line,
/// and the conditions of the paragraph rule that break failed.
fn breaks(bytes: &[u8]) -> Result<Vec<(String, Vec<ParagraphCondition>)>, livre::Error> {
    let doc = InMemoryDocument::from_bytes(bytes)?;
    let thresholds = Thresholds::default();
    let mut breaks = Vec::new();
    for page in doc.pages()? {
        let text = page.text(&doc)?;
        let runs = text.runs().collect::<Result<Vec<_>, _>>()?;
        for paragraph in group(&runs, text.fonts(), &thresholds) {
            if let Boundary::Measured(step) = paragraph.before {
                let first = paragraph.lines[0].text.clone();
                breaks.push((first, step.failed(&thresholds)));
            }
        }
    }
    Ok(breaks)
}
```

The values themselves tell a near miss from a far one: a heading that broke on
`ParagraphCondition::Size` has the relative difference of the two sizes in `size`.

## Known misses

- **Columns**: text drawn row by row across two columns comes out row by row.
- **Right-to-left text**: comes out in the order it is drawn, often reversed.
- **Overprinted text**: "fake bold", the same word drawn twice slightly apart,
  comes out twice.
- **Indents and alignment**: a first-line indent starts a new paragraph after the
  first line, and centred or right-aligned text gives a paragraph per line.
- **Blank lines**: an empty paragraph separates its neighbours through the leading
  it adds only, so lines set solid, or a larger `max_leading`, join across it.
  A space drawn elsewhere between two runs of a line still ends that line.

## Licence

The crate is released under the
[MIT license](https://github.com/bdura/livre/blob/main/LICENSE).
