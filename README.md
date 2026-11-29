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
writing included.

**[Try it in your browser](https://bdura.github.io/livre/)**: the demo runs livre on a
PDF of your choosing and draws what it extracted over the page.

Livre is still young, and its API changes between minor versions. What it does
not do yet:

- group strings into words, lines or paragraphs: the text comes out as the PDF
  shows it, one string at a time, with no space or line break added;
- read text drawn through a form XObject;
- decode streams compressed with anything other than `FlateDecode`.

## Usage

```toml
[dependencies]
livre = "0.6"
```

The
[`text_objects`](https://github.com/bdura/livre/blob/main/crates/livre/examples/text_objects.rs)
example is the place to start: it opens a document and prints every string of
every page with its position. Run it with
`cargo run --example text_objects`; the other
[examples](https://github.com/bdura/livre/tree/main/crates/livre/examples) stop
at earlier stages, and the API is documented on [docs.rs](https://docs.rs/livre).

Positions are in PDF points, in the page's default user space: the origin is at
the bottom left and `y` grows upwards. Each string also lists its characters,
each with its own start, end and text.

## Demo

The [browser demo](https://bdura.github.io/livre/) runs livre, compiled to
WebAssembly, on a PDF of your choosing and draws what it extracted over a pdf.js
render of the page, next to pdf.js's own text layer. Files stay in your browser:
nothing is uploaded. The overlay draws each string from where it starts to
where it ends, as livre reads them from the fonts' widths, with a tick at each
character's start, and the inspector lists the decoded text. Composite fonts
(`Type0`, common in Word exports) are read too, and a vertical font's strings
are drawn down the page. See [`demo/README.md`](https://github.com/bdura/livre/blob/main/demo/README.md) to run it
locally.

## Obtaining the PDF specification

Thankfully, the ISO standards defining the PDF specification can be downloaded free of
charge. Visit the [PDF Association's website](https://pdfa.org/resource/iso-32000-pdf/)
to get your version.

## Tentative roadmap

- [x] (`v0.1.0`) Low-level extraction utilities for primitive PDF types
- [x] (`v0.2.0`) Parser for cross-reference dictionary
- [x] (`v0.3.0`) Eager, owned instance of the `Builder` trait
- [x] (`v0.4.0`) Parser for the general PDF structure, allowing to iterate over
  pages and their content
- [x] (`v0.5.0`) Parser for pages' content operators & text content
- [x] (`v0.6.0`) Parser for fonts definition - starting with "simple fonts".
  This step will allow iterating over characters and their actual position.
  - [x] Glyph widths of simple fonts, so each shown string has a start and an end
  - [x] Decoding character codes of simple fonts to text, with each character's
    position
  - [x] Composite (`Type0`) fonts, with vertical writing

## License

Livre is released under the [MIT license](https://github.com/bdura/livre/blob/main/LICENSE).
The `livre-font-data` crate also ships data files from Adobe under their own
terms, listed in
[its own license file](https://github.com/bdura/livre/blob/main/crates/livre-font-data/LICENSE).
