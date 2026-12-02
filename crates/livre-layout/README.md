# livre-layout

Lines and paragraphs for [Livre](https://github.com/bdura/livre), a type-safe PDF
parser.

Livre yields a page's text as the PDF shows it: one run per shown string, with its
position, its font and no space or line break added. This crate groups those runs
into lines, synthesises the spaces between them, and groups lines into paragraphs.

Livre reports what the PDF says. This crate guesses: a PDF records where glyphs are
drawn, not which words, lines or paragraphs they form, so its output is heuristic,
steered by thresholds you can tune, and can be wrong on unusual layouts.
