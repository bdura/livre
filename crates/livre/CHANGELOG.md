# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
