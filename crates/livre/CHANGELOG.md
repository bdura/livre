# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.7.1](https://github.com/bdura/livre/compare/livre-v0.7.0...livre-v0.7.1) - 2026-12-10

### Added

- add Python bindings ([#116](https://github.com/bdura/livre/pull/116))
- add a display space and Page::display ([#115](https://github.com/bdura/livre/pull/115))

### Fixed

- bound the stack used by object parsing and the page tree walk ([#114](https://github.com/bdura/livre/pull/114))

## [0.7.0](https://github.com/bdura/livre/compare/livre-v0.6.0...livre-v0.7.0) - 2026-12-06

### Added

- open the demo on an empty state and carry the sample in the address ([#110](https://github.com/bdura/livre/pull/110))
- show livre-layout's grouping in the demo, with a stable layout ([#108](https://github.com/bdura/livre/pull/108))
- group lines into paragraphs and join them as text in livre-layout ([#105](https://github.com/bdura/livre/pull/105))
- [**breaking**] expose runs through accessors, with font, size and text object ([#103](https://github.com/bdura/livre/pull/103))
- [**breaking**] identify fonts by their object reference ([#102](https://github.com/bdura/livre/pull/102))
- decrypt documents protected by the Standard security handler ([#97](https://github.com/bdura/livre/pull/97))

### Fixed

- read the trailer /ID and literal string escapes as Typst writes them ([#106](https://github.com/bdura/livre/pull/106))
- size runs by the font size as drawn ([#96](https://github.com/bdura/livre/pull/96))
- report encrypted documents with Error::Encrypted ([#94](https://github.com/bdura/livre/pull/94))

### Refactor

- [**breaking**] type the text state lengths by their space ([#100](https://github.com/bdura/livre/pull/100))
- [**breaking**] tighten the text state, code and structure APIs ([#99](https://github.com/bdura/livre/pull/99))

### Added

- open documents encrypted by the Standard security handler, versions 1, 2 and 4
  with RC4 and AES-128, when the user password is empty
- `Error::Encrypted(EncryptionError)` for a document livre cannot decrypt, whose
  variant says why: an unsupported security handler, version and revision, or crypt
  filter method, or a password required
- `InMemoryDocument::permissions()`, which reports `/P` as `Permissions`, not enforced
- `structure::EncryptionDictionary` and `structure::CryptFilterDictionary`, read
  through `Trailer::encrypt`, an `Option<OptRef<EncryptionDictionary>>`; `/P` reads
  as `Permissions` and `/CFM` as `structure::CryptFilterMethod`
- `Object` builds through the builder, so the strings and streams it holds are
  decrypted

### Changed

- the minimum supported Rust version is 1.89
- `Run`'s fields are private, read through accessors: `start()`, `end()`, `up()`,
  `across()`, `text()` and `characters()`, plus `into_text()` to take the text without
  copying it. Each run also carries `font()`, the `FontId` of its font, `font_size()`,
  the size the `Tf` operator wrote (the size drawn on the page is the length of `up()`),
  and `text_object()`, the ordinal of its text object among the page's
- `Run::characters()` returns `Characters`, an iterator of `Character<'_>` views into
  the run, in place of a `Vec<Character>`. `Character`'s fields are accessors too:
  `code()`, `start()`, `end()`, and `text()`, now an `Option<&str>`
- `Fonts` is keyed by `FontId`, a font's indirect reference, as well as by resource
  name: `id(name)`, `font(id)` and `names(id)` sit beside `get(name)`, and it is
  collected from `(Name, FontId, Font)` entries instead of `(Name, Font)`. A
  `FontId` is built from a `ReferenceId`. `SelectedFont` has an `id` field
- `TextStateParameters::horizontal_scaling` is a ratio, 1 by default, no longer a
  percentage: `50 Tz` sets 0.5
- `TextStateParameters`' `character_spacing`, `word_spacing`, `leading` and `rise` are
  `Length<Text>`, a length of text space, no longer `f32`: build one with
  `Length::new`, read it through `value`
- `RotationAngle::Full`, the 180° rotation, is renamed `RotationAngle::Half`
- `RefLocation::Compressed` has no `index` field: the object is found in its object
  stream by number. Field 3 of a cross-reference stream's rows is skipped unread, so
  one whose value overflows a `usize` is accepted
- `Trailer` has an `encrypt` field and is `#[non_exhaustive]`: build it by extraction,
  not with a struct literal
- a literal string follows ISO 32000-2, 7.3.4.2, on the escapes beyond `\t`, `\b`
  and `\f`: a backslash before CR or CR LF continues the string, as one before LF
  did, and a backslash before a byte that starts no escape is dropped and the byte
  kept, where the string failed to parse

### Removed

- the `TextStateParameters` setters `set_font`, `set_character_spacing`,
  `set_word_spacing`, `set_horizontal_scaling`, `set_leading`, `set_rendering_mode`
  and `set_rise`: assign the public fields instead
- `TextObject::show` is no longer public: runs come from a `TextObjectStream`, or from
  `PageText::runs`
- `InMemoryBuilder.xrefs` is no longer public

## [0.6.0](https://github.com/bdura/livre/compare/livre-v0.5.0...livre-v0.6.0) - 2026-11-29

### Added

- read a page's text objects through `Page::text`, without winnow ([#89](https://github.com/bdura/livre/pull/89))
- composite fonts ([#70](https://github.com/bdura/livre/pull/70))
- simple font decoding ([#68](https://github.com/bdura/livre/pull/68))
- *(content)* advance runs through simple-font widths ([#66](https://github.com/bdura/livre/pull/66))
- *(content)* keep text state in the graphics state ([#65](https://github.com/bdura/livre/pull/65))
- WASM demo ([#61](https://github.com/bdura/livre/pull/61))

### Fixed

- *(follow_refs)* follow references in derived dictionary fields and read raw values whole ([#84](https://github.com/bdura/livre/pull/84))
- *(structure)* read an indirect /Font resource dictionary ([#81](https://github.com/bdura/livre/pull/81))
- *(extraction)* scan balanced delimiters lexically ([#80](https://github.com/bdura/livre/pull/80))
- *(follow_refs)* [**breaking**] keep reference-holding types unresolved inside containers ([#79](https://github.com/bdura/livre/pull/79))
- *(font)* read the built-in encoding of embedded Type 1 programs ([#78](https://github.com/bdura/livre/pull/78))
- return errors instead of panicking on malformed input ([#73](https://github.com/bdura/livre/pull/73))
- *(structure)* reject page tree cycles instead of overflowing the stack ([#72](https://github.com/bdura/livre/pull/72))
- *(structure)* separate page content streams with whitespace ([#71](https://github.com/bdura/livre/pull/71))
- comments handling ([#69](https://github.com/bdura/livre/pull/69))
- *(content)* track the CTM through cm, q and Q so run positions land in page space ([#62](https://github.com/bdura/livre/pull/62))
- flate predictors ([#60](https://github.com/bdura/livre/pull/60))
- *(document)* let newer xref sections take precedence and stop on /Prev cycles ([#59](https://github.com/bdura/livre/pull/59))

### Performance

- cache object streams and store unmodelled operator names inline ([#77](https://github.com/bdura/livre/pull/77))
- benchmark text extraction over a real-document corpus ([#76](https://github.com/bdura/livre/pull/76))

### Changed

- Raise the minimum supported Rust version to 1.85 (required by trybuild's
  dependencies)
- Replace the free function `parse_text_object` with `TextObjects`,
  which owns a content stream's operators and graphics state and
  lends out its text objects one at a time (it is not an `Iterator`):
  `while let Some(stream) = objects.next_object()? { … }`. `GraphicsState` is no
  longer public
- Text object streams yield `Run { start, end, characters, text }`: where the
  shown string starts and ends, each a `Point<DefaultUser>`, its `Character`s,
  and its decoded text as a `String`, U+FFFD for each code the font does not map.
  The raw `PDFString` is no longer part of the run; each `Character` carries its
  `Code`
- Type matrices and points by coordinate space: `Matrix<From, To>` and `Point<Space>`
  over the `Text`, `User` and `DefaultUser` markers, so composing mismatched
  matrices, or applying a matrix to a point of another space, does not compile
- `TextObject::move_to(x, y)` becomes `move_by(offset)`, taking a `Displacement<Text>`:
  the move is relative to the start of the current line, as `Td` is.
  The new `set_matrix` sets both the text and the line matrix, as `Tm` does
- `TextObject`'s text and line matrices are read through `matrix()` and
  `line_matrix()` and changed through `set_matrix` and `move_by`, no longer as
  public fields. The `buffer` field is no longer public
- `ContentError::NoFontSelected`, when text is shown with no font selected,
  replaces `UnexpectedTextShowingOperator`; a text operator outside `BT`/`ET` is
  skipped with a warning
- `TextObjects::new(ops, &fonts)` takes the page's `Fonts`, and `Tf` selects
  among them: the selected font is a `SelectedFont` borrowing the `Font`,
  with its size as a `FontSize`. A `Tf` naming a font absent from the resources
  is `ContentError::UnknownFont`
- `Operator::NotImplemented` holds an `OperatorName`, the operator's bytes,
  read with `as_bytes` or `Display`, instead of a `String`

### Removed

- `structure::IndividualPageProperties`, which was never attached to `Page`
- The `debug` feature and the `debug!` macro
- `ObjectStream::build_owned_object`
- The `content::operators::text::TextOperation` and `PreTextOperation` traits

## [0.5.0](https://github.com/bdura/livre/compare/livre-v0.4.0...livre-v0.5.0) - 2025-03-09

### Added

- Page content extraction ([#41](https://github.com/bdura/livre/pull/41))

  - efficient-ish extraction of PDF operators
  - iteration over text objects

### Other

- update readme ([#43](https://github.com/bdura/livre/pull/43))

## [0.4.0](https://github.com/bdura/livre/compare/livre-v0.3.0...livre-v0.4.0) - 2025-02-16

### Added

- Page extraction & iteration (#39)

## [0.3.0](https://github.com/bdura/livre/compare/livre-v0.2.0...livre-v0.3.0) - 2025-01-20

### Added

- owned builder (#35)
- object stream (#34)
- implement `Build` for `Stream`s (#33)
- implement Parser for Builders (#29)
- cleaner `builder` module (#28)

### Fixed

- build containers (#32)

### Other

- update changelog (#38)
- add `release-plz` (#36)
- reorganise Build traits (#31)
- fix changelog...
- move structures into `extraction/special` (#30)
- filtering (#27)
- create a dedicated `references` submodule (#24)

### Changed

- Move PDF-specific datastructures from a dedicated `structures` module to
  `extraction/special`.
- Refactor the `Build` trait (and friends):
  - rename module `follow_refs`
  - drop blanket implementation for `Extract` types, allowing more flexibility -
    in particular with `Indirect` and `OptRef`
  - drop `Build` support for types that reference into the input data, simplifying
    reference- following traits.
  - add a `BuildFromRawDict` trait, that implements `Build`.
- Modify `LiteralString` to own its data

## [0.2.0] - 2024-12-26

### Added

- Declaration of the `Trailer` type to represent PDF trailers.
- Extraction facilities for cross-reference tables & trailer (regrouped
  as a single block), with support for cross-reference tables & streams.
  Such a block is described by the new `XRefTrailerBlock` type.

## [0.1.0] - 2024-12-23

### Added

- Low-level extraction utilities able to parse any PDF object in a type-safe
  manner, using three main traits:
  - `Extract`, which defines how a type can extract itself from a stream of bytes
  - `Builder`, which declares how an object can follow PDF references to build
    more complex objects
  - `Build`, which defines how a complex type can leverage a `Builder` object to
    build itself despite the presence of PDF references
- Extractable types include Rust primitive types as well as usual containers:
  - the unit type, which maps with the `null` PDF object
  - booleans
  - all integer and floating-point numbers
  - tuples, arrays, and vectors of extractable types
  - optional types
- ... as well as PDF-specific types, including:
  - PDF strings (literal & hexadecimal)
  - dictionaries
  - references (cf `Builder` & `Build` traits)
  - names
  - streams

[0.2.0]: https://github.com/bdura/livre/releases/tag/livre-v0.2.0
[0.1.0]: https://github.com/bdura/livre/releases/tag/v0.1.0
