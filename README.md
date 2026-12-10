<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/bdura/livre/main/assets/banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/bdura/livre/main/assets/banner-light.svg">
    <img src="https://raw.githubusercontent.com/bdura/livre/main/assets/banner.svg" alt="Livre" width="320">
  </picture>
</h1>

Livre, pronounced [[livʁ]](https://en.wiktionary.org/wiki/file:fr-un_livre-fr-ouest.ogg)
(the french word for book) aims to be a type-safe utility for parsing PDF documents.

It opens a document, lists its pages and extracts their text: every shown string
with its decoded text, where it starts and ends on the page, and the position of
each of its characters. Simple and composite (`Type0`) fonts are read, vertical
writing included. Encrypted documents open when they need no password to read,
the common "protected" PDF: the Standard security handler with RC4 or AES-128
and an empty user password. Their permissions are reported, not enforced.

**[Try it in your browser](https://bdura.github.io/livre/)**: the demo runs livre
on a PDF of your choosing and draws what it extracted over the page.

Livre is still young, and its API changes between minor versions. What it does
not do yet:

- order text for reading: across columns or right to left, the text comes out in
  the order the PDF draws it;
- read text drawn through a form XObject;
- decode streams compressed with anything other than `FlateDecode`;
- open documents encrypted with AES-256, by another security handler, or with a
  user password: they are refused with an error naming the reason.

## Usage

```toml
[dependencies]
livre = "0.7"
```

The [`text`](https://github.com/bdura/livre/blob/main/crates/livre/examples/text.rs)
example is the place to start: it opens a document and prints each page's runs through
`PageText::runs`, a line per text object. Run it with `cargo run --example text`.
[`text_objects`](https://github.com/bdura/livre/blob/main/crates/livre/examples/text_objects.rs)
walks the text objects instead, for the text state between runs; the other
[examples](https://github.com/bdura/livre/tree/main/crates/livre/examples) stop
at earlier stages, and the API is documented on [docs.rs](https://docs.rs/livre).

Positions are in PDF points, in the page's default user space: the origin is at
the bottom left and `y` grows upwards. Each string also lists its characters,
each with its own start, end and text.

That space ignores the page's crop box, rotation and user unit. `Page::display`
gives the page as a viewer shows it: its size, and the matrix into a space whose
origin is the top left corner of the displayed page, with `y` growing downwards.

### Plain text

Livre gives the strings as the PDF shows them, with no space or line break added.
The [`livre-layout`](https://github.com/bdura/livre/tree/main/crates/livre-layout)
crate groups them into lines and paragraphs and joins those as plain text.
It is a crate of its own because its output is a guess, steered by thresholds,
while livre only reports what the PDF says.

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

### Python

The `livre` Python package mirrors livre and livre-layout:
a page's runs, lines, paragraphs and plain text, and its display.
It lives in [`python/`](https://github.com/bdura/livre/tree/main/python);
see [its README](https://github.com/bdura/livre/blob/main/python/README.md).

## Demo

The [browser demo](https://bdura.github.io/livre/) runs livre, compiled to
WebAssembly, on a PDF of your choosing and draws what it extracted over a pdf.js
render of the page, next to pdf.js's own text layer. Files stay in your browser:
nothing is uploaded. The overlay draws each string from where it starts to
where it ends, as livre reads them from the fonts' widths, with a tick at
each character's start. Composite fonts (`Type0`, common in Word exports)
are read too, and a vertical font's strings are drawn down the page.
It also shows how `livre-layout` groups the page into lines and paragraphs,
with sliders on its thresholds and, for every break, the measures and the
conditions that made it; its first sample is typeset to exercise that grouping.
See [`demo/README.md`](https://github.com/bdura/livre/blob/main/demo/README.md)
to run it locally.

## Obtaining the PDF specification

Thankfully, the ISO standards defining the PDF specification can be downloaded free of
charge. Visit the [PDF Association's website](https://pdfa.org/resource/iso-32000-pdf/)
to get your version.

## License

Livre is released under the
[MIT license](https://github.com/bdura/livre/blob/main/LICENSE). The `livre-font-data`
crate also ships data files from Adobe under their own terms, listed in
[its own license file](https://github.com/bdura/livre/blob/main/crates/livre-font-data/LICENSE).
