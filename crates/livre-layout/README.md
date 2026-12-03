# livre-layout

`livre-layout` extracts lines and paragraphs from the facts reported by
[Livre](https://github.com/bdura/livre)'s core parser. Since a PDF does not encode
that structure, the extraction is heuristic: it is steered by tunable thresholds and
can be wrong on unusual layouts.

Livre yields a page's text as the PDF shows it: one run per shown string, with its
position, its font and no space or line break added. This crate groups those runs
into lines, synthesises the spaces between them, and groups lines into paragraphs.
