# Livre Architecture

Livre (pronounced [[livʁ]](https://en.wiktionary.org/wiki/File:Fr-un_livre-fr-ouest.ogg))
is a type-safe PDF parser written in Rust that optimises for **correct, type-safe
extraction of PDF document structure and content**. A reader who stops here should
know this is a library for parsing PDFs with strong type safety guarantees,
not a PDF renderer or generator.

## Glossary

- **PDF object** — A primitive data structure in PDF (boolean, integer, real,
  string, name, array, dictionary, stream, null).
- **Indirect object** — A PDF object with a unique identifier that can be
  referenced elsewhere in the document.
- **Reference** — A pointer to an indirect object, written as `N M R` where N is
  the object number and M is the generation number.
- **Cross-reference table (xref)** — A structure at the end of a PDF that maps
  indirect object identifiers to their byte offsets in the file.
- **Trailer** — A dictionary at the end of a PDF containing metadata including
  the root catalog reference and cross-reference table location.
- **Catalog** — The root object of a PDF document that points to the page tree
  and other document-level information.
- **Page tree** — A tree structure of page objects that defines the document's
  pages and their hierarchy.
- **Content stream** — A sequence of operators that define how to render content
  on a page (text, graphics, etc.).
- **Extract** — The trait defining how to parse a type from raw PDF bytes.
- **Build** — The trait defining how to resolve references and construct complete
  objects.
- **Builder** — A type that can follow references and resolve indirect objects
  into their concrete values.

## Bird's Eye View

Livre parses PDF documents by reading from the end of the file to locate
the cross-reference table, then following the chain of cross-reference
sections to build a complete mapping of object references to their locations.
Once the cross-reference table is assembled, it can resolve indirect references
to extract the document catalog, page tree, and page content.

The system is designed as a layered architecture:

1. **Extraction layer** (`extraction/`): Low-level parsing of primitive PDF
   types from byte streams. This layer knows nothing about PDF structure —
   it only understands how to read individual tokens and values.

2. **Structure layer** (`structure/`): Parsing of PDF document structure (catalog,
   pages, cross-reference tables, trails). This layer composes primitives to
   represent the document's skeleton.

3. **Reference-following layer** (`follow_refs/`): Mechanism to resolve indirect
   references and build complete objects. This is where the `Build` and `Builder`
   traits live, enabling lazy resolution of object graphs.

4. **Content layer** (`content/`): Parsing of page content streams into text runs.
   `TextObjects` walks a page's operators against its fonts, resolved beforehand
   by `Page::fonts`, and owns its graphics state: the CTM and the text state
   parameters (font, spacing, leading...), saved and restored together by `q`/`Q`,
   so a `Tf` outside `BT` or in an earlier text object still applies. Each text
   object it hands out yields `Run`s, one per shown string, whose fields are read
   through accessors: `start()` and `end()`, where `end` is `start` advanced past
   the shown glyphs, both in default user space; `up()` and `across()`, the font
   size as drawn, `(0, Tfs)` and `(Tfs × Th, 0)` through Tm × CTM, since producers
   often write `1 Tf` and put the real size in `Tm`; `font()`, the `FontId` of the
   selected font, and `font_size()`, the `Tf` operand rather than the drawn size;
   `text_object()`, the ordinal of its text object among the page's text objects
   that show text, so a flat list of runs still tells where text objects break;
   and `text()` (or `into_text()`) and `characters()`. The run owns its decoded
   text in one `String`, and each of its characters stores a code, a start, an end
   and a range into that text: `characters()` yields `Character` views over them,
   so a run allocates twice however many characters it has. Text state parameters
   are plain public fields, the horizontal scaling a ratio (`50 Tz` is 0.5).
   Simple and `Type3` fonts decode codes through `/ToUnicode`, then their encoding
   and the Adobe Glyph List; a symbolic simple font without a predefined encoding
   starts from the built-in encoding of its embedded Type 1 program (`/FontFile`).
   Composite (`Type0`) fonts split strings by their encoding CMap's codespace
   ranges, map each code to a CID for the descendant CIDFont's widths, and decode
   through `/ToUnicode` only. A font's `WritingMode`, horizontal or vertical,
   owns the advance arithmetic of 9.4.4: showing a string and `TJ` offsets go
   through it, so a vertical font's glyphs advance down the page. Matrices and
   points are typed by coordinate space (`Glyph`, `Text`, `User`, `DefaultUser`).
   This is the highest-level layer of `livre` itself: it reports what the PDF says,
   one run per shown string, and adds no space or line break.

Above it, in its own crate, `livre-layout` groups a page's runs into lines
and paragraphs and joins them as plain text. Every guess lives there: `livre`
holds the facts a PDF states, `livre-layout` the heuristics built from them,
through `livre`'s public API only.

The library deliberately does **not** render PDFs or edit PDFs. It focuses solely
on reading and extracting data from existing PDF files in a type-safe manner.
Encrypted documents are read when the `/Standard` security handler protects
them with an empty user password, in versions 1, 2 and 4 (RC4 and AES-128);
their permissions are exposed, not enforced. AES-256 (version 5), other handlers
and non-empty passwords are refused with a typed reason.

## Entry Point

Execution begins in `crates/livre/src/lib.rs` which exports the main
`InMemoryDocument` type. The primary entry point for users is:

```rust
use livre::InMemoryDocument;

let bytes = std::fs::read("document.pdf")?;
let doc = InMemoryDocument::from_bytes(&bytes)?;

for page in doc.pages()? {
    for run in page.text(&doc)?.runs() {
        let run = run?; /* run.start(), run.end(), run.text(), run.text_object() */
    }
}
```

`InMemoryDocument::from_bytes` and `InMemoryDocument::extract` share one reading
routine, which:

1. Finds the `startxref` marker at the end of the file
2. Locates and parses the cross-reference table and trailer, keeping the newest
   trailer's `/Encrypt` and `/ID`
3. Follows any previous cross-reference table links to build the complete xref
   mapping
4. Constructs an `InMemoryBuilder` with the cross-reference data and raw input
5. If the document is encrypted, opens it: resolves the encryption dictionary with
   that builder, which does not decrypt yet; `Encryption::open` checks the handler,
   version and crypt filters, derives the file key from the empty user password
   and `/ID` and authenticates it against `/U`, or fails with `Error::Encrypted`;
   the resulting state keeps the id of the dictionary's own object, so it is never
   decrypted later, and goes into the builder; the object stream cache filled
   while reading the dictionary is emptied
6. Builds the catalog (root) object, decrypted from here on
7. Returns an `InMemoryDocument` containing the catalog and builder

From there, `doc.pages()` flattens the page tree, and `Page::text` gathers what
reading a page's text takes into a `PageText`: the decoded content and the fonts.
`PageText::runs` lists the page's runs flat, across its text objects.
None of this needs `winnow` in the caller's manifest. The pieces stay public
for callers that want one stage only: `Page::build_content`, `Page::fonts`,
`Operators` and `TextObjects`.

## Code Map

The repository is a virtual Cargo workspace: every crate lives under `crates/`,
and the root manifest only lists the members and their shared package metadata.

```text
├── Cargo.toml                 # Virtual workspace: members, shared package metadata
├── assets/                    # The logo, its favicon crop and the banner, as SVG
├── crates/
│   ├── livre/                 # The library, with its examples, tests and changelog
│   ├── livre-derive/          # Proc-macro crate for the derive macros
│   ├── livre-font-data/       # Glyph names and standard-font widths, as committed lookup tables
│   ├── livre-layout/          # Lines and paragraphs from livre's runs, heuristic
│   └── livre-wasm/            # Unpublished wasm glue behind the browser demo
├── demo/                      # Static page of the browser demo (TypeScript, no bundler)
└── nix/                       # Flake checks (crane), toolchains, generated fixtures, demo site
    ├── source.nix             # The cargo source fileset shared by checks and the demo
    ├── checks.nix             # Every flake check: crane, `livre-wasm32`, formatting, fixtures, demo
    ├── formatter.nix          # `nix fmt`: treefmt over Nix, Rust, TOML, Markdown, web files, YAML
    ├── apps.nix               # `nix run .#demo`, `.#fixtures` and `.#release-plz`
    ├── corpus.toml            # The benchmark's real-world PDFs: URL and hash of each
    ├── corpus.nix             # `packages.bench-corpus`: fetches them, adds a qpdf object-stream rewrite
    ├── demo.nix               # `packages.demo`: wasm build, wasm-bindgen, page, Tailwind CSS, fixtures, banner and favicon
    ├── demo-test.nix          # Tests the built site under Node: the menu's samples, bindings, run and break geometry, levels, copied text, gap targets, thresholds, histogram, prefs, gestures, the address, the layout sample end to end
    ├── fixtures.nix           # Generated test fixtures, written by the app and compared by a check
    ├── layout-sample.typ      # The layout sample's source: a page of prose, then a page per case the grouping meets
    ├── layout-sample.nix      # Typesets it with Typst into `layout.pdf`, for the `livre-layout` tests and the demo
    ├── py-pdf-features.nix    # The py-pdf feature PDFs the `livre-layout` tests read, generated and never committed
    ├── toolchain.nix          # rust-overlay toolchains, with the wasm32 target
    └── tools/
        └── reflow.nix         # The Markdown rewrapper, built from source (not in nixpkgs)
```

### `crates/livre/`

```text
├── src/
│   ├── lib.rs                 # Main exports: InMemoryDocument, Error, EncryptionError, Permissions, module re-exports
│   ├── document.rs            # InMemoryDocument, InMemoryBuilder and its per-object scope - the main document types
│   ├── error.rs               # Error: winnow's parsing error, ContentError, an unparsable operator and EncryptionError in one type
│   ├── encryption/            # The Standard security handler, revisions 2 to 4
│   │   ├── mod.rs             # Module docs and exports
│   │   ├── dictionary.rs      # EncryptionDictionary (/Encrypt as written), CryptFilterDictionary (/CF entries), CryptFilterMethod (/CFM, unknown names kept); public as livre::structure::*
│   │   ├── state.rs           # Encryption: the open checks, file key, per-stream and per-string Method, the dictionary's own object id; a test-only AES encryptor
│   │   ├── key.rs             # Revision (R2 to R4), file key (Algorithm 2), /U check (Algorithm 6, through 4 and 5), object key (Algorithm 1); uses md-5
│   │   ├── decrypt.rs         # RC4 and AES-128-CBC decryption, lenient on padding; uses rc4, aes and cbc
│   │   ├── permissions.rs     # Permissions: the /P flags, exposed and not enforced
│   │   └── testing.rs         # Test-only: the qpdf fixtures' /O, /U and /ID, hex helpers, a version 4 state opened from them
│   ├── filtering.rs           # Stream filters (FlateDecode, Crypt), each carrying its /DecodeParms
│   ├── filtering/
│   │   └── predictor.rs       # Predictor, validated from /DecodeParms; undoes PNG and TIFF after inflation
│   │
│   ├── extraction/            # Low-level primitive type extraction
│   │   ├── mod.rs             # Extract trait, FromRawDict trait, core types
│   │   ├── extract.rs         # Extract trait implementation
│   │   ├── from_raw_dict.rs   # FromRawDict trait for dictionary extraction
│   │   ├── primitives/        # Primitive PDF types: boolean, integer, real, string, etc.
│   │   └── special/           # Special PDF types: Name, Date, Stream, Reference, etc.
│   │       └── refs/          # Reference-related types
│   │       └── strings/       # String variants (Literal, Hexadecimal)
│   │
│   ├── follow_refs/           # Reference resolution and object building
│   │   ├── mod.rs             # Build trait, Builder trait, LivreBuilder
│   │   ├── build.rs           # Build trait for resolving references
│   │   ├── builder.rs         # Builder trait and implementations, StreamCrypt for the decrypt_stream hook
│   │   ├── from_raw_dict.rs   # BuildFromRawDict for building from dictionaries
│   │   └── testing.rs         # Test-only XorBuilder: XORs strings and streams, recording each stream it sees
│   │
│   ├── structure/             # PDF document structure parsing
│   │   ├── mod.rs             # Module exports and documentation
│   │   ├── catalog.rs         # Catalog (root) object
│   │   ├── content.rs         # Content stream types
│   │   ├── object_stream.rs   # Object stream (compressed objects)
│   │   ├── pages.rs           # Page tree and page objects
│   │   └── trailer_block/     # Trailer and cross-reference table parsing
│   │       ├── mod.rs         # XRefTrailerBlock, RefLocation
│   │       ├── block.rs       # Cross-reference table entries
│   │       ├── plain.rs       # Plain (non-compressed) reference locations
│   │       ├── ref_location.rs
│   │       ├── startxref.rs   # startxref marker parsing
│   │       ├── stream.rs      # Compressed cross-reference streams (xref streams)
│   │       └── trailer.rs     # Trailer dictionary
│   │
│   └── content/               # Page content parsing
│       ├── mod.rs             # Module exports
│       ├── error.rs           # Content parsing errors
│       ├── font/              # Font dictionaries, as far as positioning and decoding text needs
│       │   ├── mod.rs         # Font, dispatching on /Subtype, FontId and Fonts
│       │   ├── code.rs        # Splitting a shown string into character codes, by codespace ranges
│       │   ├── widths.rs      # Glyph widths
│       │   ├── cid.rs         # CidFont: a Type0 descendant, /W, /DW, /W2, /DW2
│       │   ├── cmap/          # CMap<D>: codespace, bfchar, bfrange, cidchar, cidrange, lookup
│       │   │   ├── mod.rs     # CMap, CodespaceRange, lookup; WritingMode and its advance arithmetic
│       │   │   ├── cid.rs     # Cid, EncodingCMap: Identity-H/V or an embedded CMap, usecmap of an identity
│       │   │   ├── parse.rs   # PostScript tokens and the begin/end sections
│       │   │   └── unicode.rs # UnicodeText, ToUnicode = CMap<UnicodeText>
│       │   ├── encoding/      # Code to glyph name, for simple and Type3 fonts
│       │   │   ├── mod.rs     # Encoding, Flags, Base, the base table rule
│       │   │   ├── tables.rs  # The Annex D tables: Standard, WinAnsi, MacRoman, MacExpert, Symbol, ZapfDingbats
│       │   │   ├── glyph_name.rs # GlyphName and the AGL rules (uniXXXX, uXXXX, suffixes, ligatures)
│       │   │   ├── differences.rs # /Encoding as a name or a dictionary, /Differences
│       │   │   └── type1.rs   # Built-in encoding from a Type 1 program's clear text, before eexec
│       │   ├── decoder.rs     # Decoder: /ToUnicode first, then the encoding
│       │   ├── simple.rs      # Type1, MMType1, TrueType; standard 14 widths when /Widths is absent
│       │   ├── type3.rs       # Type3
│       │   └── composite.rs   # Type0: encoding CMap, descendant CIDFont, /ToUnicode
│       ├── page.rs            # PageText: a page's content and fonts; PageRuns, PageTextObjects
│       ├── operators/         # Content stream operators
│       │   ├── mod.rs         # Operator enum and parsing; Operators, the iterator over a content stream; OperatorName
│       │   ├── graphics.rs    # Special graphics state operators (q, Q, cm)
│       │   └── text/          # Text-specific operators
│       │       ├── mod.rs     # Text operator categories
│       │       ├── delimiters.rs
│       │       ├── positioning.rs
│       │       ├── showing.rs # Text showing operators (Tj, TJ, etc.)
│       │       └── state.rs   # Text state operators
│       └── state/             # Content stream state management
│           ├── mod.rs
│           ├── matrix.rs      # Matrix<From, To>: transformation matrices between spaces
│           ├── space.rs       # Coordinate space markers, Point<Space> and Displacement<Space>
│           ├── graphics.rs    # GraphicsState: CTM, text state and their q/Q stack
│           └── text.rs        # TextObjects, TextObject, TextObjectStream, Run, Character, text state
│
├── examples/                  # Runnable examples
│   ├── content.rs            # Extract raw content streams
│   ├── doc.rs               # Parse document and extract page content
│   ├── text.rs              # Print each page's text through `PageText::runs`, a line per text object
│   └── text_objects.rs       # Work with text objects
│
├── benches/                   # Extraction benchmark over the corpus of `LIVRE_BENCH_CORPUS`
│   ├── common/mod.rs          # The corpus, its expected-outcome table and check, the pipeline steps
│   ├── extraction.rs          # criterion: times open, fonts, content, text, end_to_end per document
│   └── allocations.rs         # Counting global allocator: allocations and bytes per document and step
│
└── tests/                    # Integration tests
    ├── content.rs           # Content parsing tests
    ├── text_objects.rs       # Text object tests, golden runs of the fixtures
    ├── typst.rs             # A document written by Typst opens, and its runs read
    ├── xref_stream.rs       # Golden test: a predicted xref stream reads like the original
    ├── incremental_update.rs # Cross-reference sections chained through /Prev
    ├── derive.rs            # Behavioural tests for the derives, as a downstream crate
    ├── compile_fail.rs      # trybuild runner for tests/ui
    ├── ui/                  # Compile-fail cases with their expected .stderr
    └── resources/            # Test PDF files
```

Most fixtures in `tests/resources/` are hand-picked PDFs. Generated ones are
rewrites of `text.pdf` by qpdf: `text-xref-stream.pdf`, with object streams
and a cross-reference stream using `/Predictor 12`, and six encrypted with
the `/Standard` handler, all with an empty user password except the last:
`text-rc4-40.pdf` (V1/R2), `text-rc4-128.pdf` (V2/R3), `text-aes-128.pdf`
(V4/R4, AES-128), `text-aes-128-objstm.pdf` (the same, with object streams),
`text-aes-128-cleartext.pdf` (`/EncryptMetadata false`) and `text-aes-128-user.pdf`
(user password `user`). They come from `nix/fixtures.nix`: `nix run .#fixtures`
regenerates them in place, and the `fixtures` flake check fails when the committed
files drift from what it produces. `typst-minimal.pdf` is Typst's output for
`typst-minimal.typ` beside it, committed as is: one line of text, enough to hold
the literal strings Typst writes in the trailer `/ID` and in its `TJ` arrays.

### `crates/livre-derive/`

```text
├── src/
│   ├── lib.rs            # Entry points and crate docs (shapes, attributes)
│   ├── attrs.rs          # Syntactic parse of #[livre(...)], duplicates rejected
│   ├── plan.rs           # FieldPlan / ContainerPlan: modes, keys, validation
│   ├── dict.rs           # Generator for FromRawDict and BuildFromRawDict
│   ├── extract.rs        # Generator for Extract
│   └── generics.rs       # Trait bounds on type parameters
├── README.md
└── Cargo.toml
```

### `crates/livre-font-data/`

```text
├── src/
│   ├── table.rs          # The blob format: read in place, written by the tests
│   ├── glyph_list.rs     # Glyph name to Unicode text
│   ├── standard_font.rs  # StandardFont: alias resolution and widths
│   └── generate.rs       # cfg(test): parses the sources, checks the blobs are fresh
├── data/                 # Vendored AGL and AFM files, unmodified
├── tables/               # The .bin blobs built from data/ by the tests
└── LICENSE               # MIT, plus Adobe's notices
```

`livre` depends on it for glyph name lookup when decoding and for the standard
14 widths of fonts without `/Widths`. The vendored files are compiled by the
crate's own tests into `.bin` blobs under `tables/`, which are committed
and embedded with `include_bytes!`, so the crate needs no build script.
The tests fail when a committed blob no longer matches its source.

### `crates/livre-layout/`

```text
├── src/
│   ├── lib.rs            # Crate docs, the exports, Thresholds and its starting values
│   ├── boundary.rs       # Boundary<M>: what precedes a line or paragraph, first, unmeasurable or measured
│   ├── geometry.rs       # Vector arithmetic livre leaves to its users; Frame: advance, normal, drawn size
│   ├── lines.rs          # Rule 1 and 2: Line, `lines`, RunGap, Joint, LineCondition, the synthesised spaces
│   ├── paragraphs.rs     # Rule 3: Paragraph, `paragraphs`, LineStep, ParagraphCondition, text and bounds
│   ├── group.rs          # `group` (lines, then paragraphs) and `join`
│   └── testing.rs        # Test-only: a content stream turned into runs over a Helvetica /F1
├── tests/
│   ├── features.rs       # The py-pdf text features through group and join; the invariants on every fixture
│   ├── sample.rs         # The layout sample: the invariants on every page, its prose, its known misses
│   └── testing/mod.rs    # Shared by both: reading a PDF's pages, the invariants of `group`
├── README.md
└── CHANGELOG.md
```

**The boundary.** `livre` reports what a PDF states: each run's position, font,
text and text object. A PDF does not say which words, lines or paragraphs its
glyphs form, so anything built from runs is a guess, and every guess lives in
this crate. It depends on `livre` alone and reads it through its public API only;
when a rule needs a fact `livre` does not expose, the accessor is added to `livre`,
not computed here from private state.

**Two steps.** `lines(runs, fonts, thresholds)` takes a page's runs in content stream
order, as `PageText::runs` gives them, and groups consecutive runs into `Line`s;
`paragraphs(lines, thresholds)` takes those lines and groups consecutive ones into
`Paragraph`s. `group` chains the two, and `join` turns paragraphs into plain text:
lines joined by a line feed, paragraphs by a blank line. `fonts` is not read yet;
it is in the signature for later rules on font metrics. Every measure is taken in
the frame of the previous run or line (its advance direction, the unit vector of
its `up`, the length of `up` as its drawn size) and divided by that drawn size,
so the rules hold whatever the page's units and orientation:

1. A run joins the current line when its advance direction is parallel to the
   previous run's within about a degree, it starts within `baseline_tolerance`
   of the previous run's end across the baseline, and no more than `space_gap`
   behind it along the baseline. Kerning steps back a little; a longer jump back,
   as in overprinted bold, starts a new line.
2. Between two runs of a line further apart than `space_gap`, the line's text
   gets one U+0020, unless either side is empty or already whitespace there.
3. A line joins the current paragraph when it is parallel to the previous line,
   starts within `alignment_tolerance` of its start along the baseline,
   lies below it by more than zero and at most `max_leading`, and their drawn
   sizes differ by at most `size_tolerance`.

The two grouping rules, 1 and 3, decide with the measure they return:
at each boundary the step measures a `RunGap` (rule 1) or a `LineStep` (rule 3),
and joins exactly when its `failed(thresholds)` is empty. There is one code path,
so what a caller reads on the output is what the grouping saw.

`Thresholds` holds the five knobs, `#[non_exhaustive]` with public fields;
the defaults (0.5, 0.2, 0.5, 2.0 and 0.05) are starting values, not tuned ones.

**What the output points at.** A `Line` holds the indices of its runs into the slice
given to `lines`, its own `text` (the runs' texts with the synthesised spaces,
which no index points at), the start of its first run, the end of its last and the
`up` of its largest run. A `Paragraph` owns its lines. Neither borrows the runs:
the caller keeps the slice to look a run up. Every run index appears in exactly
one line, increasing within and across lines.

Both also carry the measures behind them. A `Line`'s `before` is a `Boundary<RunGap>`:
`First` for the page's first line, `Unmeasurable` when either run has no drawn size
or direction (a forced break), or `Measured` with the gap that broke the line.
Its `joints` hold a `Joint` per run after the first: the `RunGap` there and
whether a space was added. A `RunGap` is `parallel`, `across` and `along`, from
the line's end to the next run's start in the previous run's frame; `failed` lists
its `LineCondition`s (`Parallel`, `Baseline`, `Behind`). A `Paragraph`'s `before`
is a `Boundary<LineStep>` and its `joints` a `LineStep` per line after the first:
`parallel`, `along` and `below` from the previous line's start to the line's start,
and `size`, the relative difference of their drawn sizes; `failed` lists its
`ParagraphCondition`s (`Parallel`, `Alignment`, `Above`, `Leading`, `Size`).
A measured `before` always fails something under the thresholds it was grouped with;
a joint never does. Values are signed, so a caller can tell a near miss from a
far one, and inferred like the grouping itself.

**The order is the stream's.** Lines and paragraphs come in the order of
their first run, which is the order the PDF draws them in, not reading order:
two columns written row by row interleave, right-to-left text comes out as it is
shown. Text object boundaries are ignored, since producers break them anywhere.
`join` sorts nothing; a caller wanting another order sorts the paragraphs,
by `Paragraph::bounds` for instance, first.

**Known misses**: reading order across columns, right-to-left text and overprinted
copies (both kept), each asserted as failing on its fixture so that a fix shows;
and, since rule 3 only sees left alignment, a first-line indent, which splits
a paragraph after its first line (a unit test of `paragraphs.rs`), and centred
or right-aligned text, a paragraph per line.

**The fixtures** are nine text features of the py-pdf benchmark, each isolating
one feature of extraction, written by its `pdf_benchmark/features.py` at a
pinned commit through `nix/py-pdf-features.nix`. They are never committed:
the tests read them from `LIVRE_PY_PDF_FEATURES` (see **Test documents**).
Six give the benchmark's expected text through `group` and `join`; "Two columns",
"Right to left" and "Fake bold" are asserted as failing. Eight of them write
their font inline in `/Resources /Font`, which `Page::fonts` leaves out,
so `tests/features.rs` supplies that Helvetica when a page has no font. The
invariants are checked on every one of them and on `livre`'s multi-run fixtures.

**The layout sample** is a document written for this crate: `nix/layout-sample.typ`,
a page of prose, then a page per case the rules meet (indented paragraphs,
centred and right-aligned lines, two columns, a superscript, a footnote and a
list), each under a heading. `nix/layout-sample.nix` typesets it with Typst,
and `tests/sample.rs` reads it from `LIVRE_LAYOUT_SAMPLE`: the invariants on
every page, then what the defaults make of its pages: the first page's seven
spaced paragraphs read as one, since their blank lines stay under `max_leading`,
and the indents and centred lines are known misses asserted as such.
The demo offers the same file first among its samples.

### `crates/livre-wasm/`

```text
├── src/
│   ├── lib.rs            # `PdfDocument`, `default_thresholds` and `version`, the wasm-bindgen exports (wasm32 only)
│   ├── analyze.rs        # `Document` (open once, analyse or lay out one page on request), `analyze`, the default thresholds
│   └── dto.rs            # Serialisable mirror of what livre and livre-layout give, with TS interfaces (tsify)
└── tests/
    ├── fixtures.rs       # Native tests of `Document` and `analyze` on the livre fixtures
    ├── layout.rs         # Native tests of `Document::layout`, on hand-written pages and the layout sample
    └── testing/mod.rs    # Shared by both: a one-page PDF around a content stream
```

`Document` gives a page two ways. `page(index)` reads it and returns what livre
extracted, its runs listed flat in content stream order, so that a run's index in
`Page::runs` is the one `livre-layout` names it by; it never fails, an error being
recorded on the page with the runs read before it. `layout(index, thresholds)`
groups the same runs with `livre-layout` and returns a `Layout`: lines naming their
runs by index, paragraphs naming their lines, each with its `before` and `joints`
and every measure's `failed` list, computed by `livre-layout` under the thresholds
of the call. The document keeps the runs and fonts of the last page laid out,
so a call on the same page with other thresholds regroups without reading the
content again. `default_thresholds()` hands the page `livre-layout`'s defaults,
which the page never writes itself. `livre-layout`'s types are mirrored rather
than serialised, so neither published crate takes on serde: `Boundary` becomes a
union tagged by `kind`, the condition enums kebab-case strings.

### `demo/`

```text
├── index.html            # The page: the bar (logo, document control and its menu, GitHub; on phones the "⋯" menu and the view tabs), error strips, the page strip, the empty state, canvas and overlay svg, the separator, the panel (thresholds, text, dock, footer)
├── app.ts                # The entry: loads the wasm and pdf.js, opens samples, files and links, renders, zooms (buttons, wheel, pinch, double tap), navigates, regroups, keeps the address, switches the phone tabs
├── inspector.ts          # The panel's text and dock: level switch, text cut by level and its copy, tally, the fixed-height dock, grouped hover and pin from the text, the runs and the gaps
├── levels.ts             # DOM-free: outlines, gap targets and text cuts per level, the text copied by level, measure tables, break labels and tally, the level's address parameter, tested under Node
├── thresholds.ts         # The thresholds section (closed to a summary, open onto a histogram track per field; reset all, copy as Rust); its table, summary, address parameters and snippet DOM-free
├── histogram.ts          # DOM-free: a threshold's measure over a page's boundaries, binned, and the boundaries a change flips
├── break-geometry.ts     # DOM-free: a boundary's measured offset as two legs over the PDF, in the earlier side's frame
├── gestures.ts           # DOM-free: the zoom a pinch or a double tap asks for
├── address.ts            # DOM-free: the document the address names, a link or a sample
├── dom.ts                # The page's element lookup by id
├── document-menu.ts      # The document control's menu and the phone bar's "⋯" menu: opening, closing, keyboard moves between entries
├── panel-resizer.ts      # The separator between page and panel: drag, arrow keys, double-click reset, the width stored
├── prefs.ts              # Display preferences in `localStorage` (the panel width); parsing and clamping DOM-free
├── overlay-livre.ts      # livre's layer: run boxes and ticks, line and paragraph outlines, the gaps between groups as targets, text object hulls, a boundary's legs
├── run-geometry.ts       # DOM-free run box and tick shapes from `up`/`across`, tested under Node
├── overlay-pdfjs.ts      # Ground truth: pdf.js text items as boxes
├── svg.ts                # The overlays' SVG element helper
├── pdfjs.d.ts            # Hand-written types for the slice of pdf.js the page uses
├── tsconfig.json         # Strict, emits each `.ts` as the `.js` beside it
├── tailwind.css          # Stylesheet source, compiled to `style.css` by the Tailwind CLI
├── test/
│   └── site.test.mjs     # Node tests of the built site: wasm on every sample, the DOM-free modules, the sample end to end
└── README.md             # Local development and deployment
```

`demo/pkg/`, `demo/fixtures/`, `demo/style.css`, `demo/version.json` and
`demo/*.js` are generated and git-ignored.

### Key Components

Paths are relative to `crates/livre/src/`.

**`InMemoryDocument`** (document.rs): The main document type. Holds the catalog
and a builder that can resolve references. Provides the `pages()` method to access
the page tree.

**`InMemoryBuilder`** (document.rs): Implements the `Builder` trait to resolve
references by looking up byte offsets in the cross-reference table and parsing the
referenced objects from the raw input. An object compressed in an object stream is
read from that stream, decoded once and kept in the builder's `ObjectStreamCache`
for the other objects it holds. A stream whose dictionary refers to one of
its own objects is an error: the cache records the streams being decoded,
per thread, and refuses to start one twice. In an encrypted document, it parses
each object read at a file offset through a scoped builder, `ObjectBuilder`,
which carries that object's id: its references go back to the document's builder,
and its `decrypt_stream` and `decrypt_string` decrypt with the object key derived
from that id. The `InMemoryBuilder` itself keeps the default, identity hooks,
since outside an indirect object there is no id to key on.

**`Extract` trait** (extraction/mod.rs): Defines how to parse a type from a byte
stream. Implemented for all primitive PDF types and can be derived for custom types.

**`Build` trait** (follow_refs/build.rs): Defines how to resolve a type that may
contain references. Works with a `Builder` to follow references and construct
complete objects.

**`Builder` trait** (follow_refs/builder.rs): Defines how to follow a reference and
extract the referenced object. The `InMemoryBuilder` is the primary implementation.
Two defaulted hooks let a builder decrypt: `decrypt_stream`, called by `Stream`
on exactly the `/Length` raw bytes before any filter, with a `StreamCrypt` saying
which `/Crypt` filter the stream names and whether it is `/Type /Metadata`;
and `decrypt_string`, called by `Build` for `LiteralString`, `HexadecimalString`
and `PDFString` after unescaping. Both return their input by default. `Object`
has a real `Build` too, so a generic object built through a builder is decrypted.

**`Catalog`** (structure/catalog.rs): The root object of a PDF document,
containing references to the page tree and other document-level information.

**`Page`** (structure/pages.rs): Represents a page in the PDF, containing content
streams and resources. Its fonts are resolved eagerly, so the content layer needs
no document.

**`Font`** (content/font/mod.rs): A font dictionary, reduced to what positioning
and decoding text needs: splitting strings into codes, glyph widths,
and `Font::decode`, the text a code stands for. Simple and `Type3` fonts carry a
`Decoder`, which owns the precedence of ISO 32000-2 9.10.2: `/ToUnicode`, then the
glyph name their `Encoding` gives the code, through `livre-font-data`'s glyph list.
A symbolic simple font with no predefined `/Encoding` takes its base names from
its `/FontFile` program, which the descriptor keeps as an unresolved `FontFile`
reference: only such a font inflates its program, while every other font leaves
it unread. A composite font maps each code to a CID through its `EncodingCMap`
and reads its widths from the descendant `CidFont`; `Font::writing_mode` and
`Font::glyph_displacement` give the axis and size-1 displacement the advance uses.

**`FontId`** and **`Fonts`** (content/font/mod.rs): A `FontId` is the indirect
reference of a font's dictionary, so it holds across a document's pages, where a
resource name such as `/F1` is local to one page's resources. The guarantee is
one-way: equal identifiers are the same font object, while different identifiers
may still be one typeface written as several objects (merged documents,
a subset per page). `Fonts`, a page's `/Resources /Font` resolved, maps resource
names to identifiers (`id`) and identifiers to fonts (`font`); `get` goes through
both and `names` goes back. A font under two names is built and stored once.
Outside a document, `Fonts` is collected from `(Name, FontId, Font)` entries.

**`TextObjects`** (content/state/text.rs): The entry point for text extraction.
It wraps a page's operator iterator and owns the graphics state for the whole
content stream: text state operators and `q`/`Q`/`cm` met outside `BT` update it,
and `next_object()` hands out a `TextObjectStream` borrowing it mutably, which yields
`Run`s. A dropped stream is skipped to its `ET`, text state operators still applied;
a missing `ET` is reported by the next `next_object()` as `IncompleteTextObject`.
Showing text with no font selected is `NoFontSelected`.

**`PageText`** (content/page.rs): What `Page::text` returns. It owns the page's
decoded content and its `Fonts`, which `TextObjects` only borrows, and starts
a new pass on each call: `operators()` gives an `Operators`, `text_objects()`
a `PageTextObjects`, a `TextObjects` over that iterator. `Operators` stops at
the first operator it cannot parse and keeps the error with its byte offset;
`PageTextObjects::next_object()` returns it as `Error::Operators` once the text
objects before it have been yielded, in place of the `IncompleteTextObject` it
causes. `runs()` gives a `PageRuns`, an `Iterator` of `Result<Run>` over the same
text objects, flattened, with the same errors: a page failing partway yields its
earlier runs, then the error, then nothing. The text state in force between runs
is only read through the loop over `text_objects()`.

## Common tasks

- **Add support for a new PDF primitive type**: Implement `Extract` for your type
  in the `extraction/primitives/` or `extraction/special/` modules.
- **Add support for a new PDF structure type**: Define a struct and implement
  `Extract` and `Build` as needed, typically in the `structure/` module.
  Two crate-private macros, invoked beside the type, cover the trivial cases:
  `build_via_extract!` gives `Build` to a type holding no reference, string or
  stream (a string or stream inside it would be extracted, skipping the builder's
  decryption hooks), and `name_enum!` gives `Extract` to a fieldless enum written
  as a PDF name.
- **Add a new content operator**: Add a variant to `content::operators::Operator`
  and implement its parsing in the appropriate text or graphics submodule.
  Until then, the operator parses as `Operator::NotImplemented`, which holds its
  bytes inline in an `OperatorName` (an operator token is one to three bytes).
  A text operator also implements `TextStateOperation`, `TextPositioningOperation`
  or `TextShowingOperation`, depending on whether it mutates the text state
  parameters, the text matrix or the text object's buffered strings.
- **Add a new font subtype**: Add a variant to `content::font::Font`, backed by
  its own module in `content/font/`, and handle it in each of `Font`'s matches.
  The text advance only goes through `Font`, so it needs no change.
- **Add a predefined encoding**: Add its 256-entry glyph name table to
  `content/font/encoding/tables.rs`, extend the table test there that resolves
  every name, and map its `/Encoding` name (or the `/BaseFont` that implies it)
  in the base table rule of `content/font/encoding/mod.rs`.
- **Add a predefined CMap**: Vendor its file under `crates/livre-font-data/data/`
  and compile it to a blob there, as the glyph list and AFM files are (see the
  crate's README), then map its name in `EncodingCMap`'s predefined-name match in
  `content/font/cmap/cid.rs`, which today knows only `Identity-H` and `Identity-V`
  and warns on every other name.
- **Add a new stream filter**: In `filtering.rs`, add a variant to `Filter`,
  backed by a type implementing `Filtering::decode(&self, bytes)`. The filter is
  extracted from its `/Filter` name; if it takes parameters, add their keys to
  `DecodeParms`, the one dictionary type every `/DecodeParms` entry is read as,
  and have the filter's arm of `Filter::with_params` validate the keys it reads
  and store them in the filter, where `decode` reads them.
- **Add a security handler version**: In `encryption/state.rs`, add a variant
  to `Method` with its decryption, map the `/V`–`/R` pair to a `Revision` in
  `Encryption::open`'s version match (and, for a new crypt filter method,
  map its `CryptFilterMethod` variant, adding one in `encryption/dictionary.rs`
  if Table 25 lacks it, in `methods`), and add the `Revision` variant,
  with the key derivation and password check it needs, to `encryption/key.rs`:
  the matches on `Revision` then point at what is left to decide. The builder
  hooks and the scoped builder need no change.
- **Create a custom builder**: Implement the `Builder` trait for your type to
  provide a custom reference resolution strategy.
- **Change a grouping rule or threshold**: in `crates/livre-layout/`, the rule's
  module (`lines.rs` or `paragraphs.rs`) and its tests, then `tests/features.rs`
  and `tests/sample.rs`, where a known miss that starts passing has its assertion
  flipped. A rule decides only through its measure's `failed`, so a new condition
  is a variant of `LineCondition` or `ParagraphCondition` pushed there,
  measured on `RunGap` or `LineStep` if it needs a new value. For the demo,
  the condition is mirrored in the DTO's enum (`crates/livre-wasm/src/dto.rs`)
  and in the match of `analyze.rs`, whose wildcard would otherwise drop it;
  the page's type-check then points at `TALLY_NAMES` in `demo/levels.ts`.
  A new threshold is a field of `Thresholds` with its default in `lib.rs`; for the
  demo, it is also a field of the `Thresholds` DTO and its `From` in `analyze.rs`,
  a row of `THRESHOLDS` in `demo/thresholds.ts` (label, description, address
  parameter, slider range), the values it is compared with in `measureValues` of
  `demo/histogram.ts`, and its row in `measureRows` of `demo/levels.ts`.
- **Add a sample to the demo**: In `demo/index.html`, add a
  `<button role="menuitemradio" data-sample="<name>.pdf">` under the
  document menu's "Parser fixtures" heading, with a one-line description in
  a `data-description` span. Then ship the PDF in the site's `fixtures/`:
  add its name to the `for pdf in …` loop of `nix/demo.nix` for a file of
  `crates/livre/tests/resources/`, or a `cp` line for a PDF from elsewhere.
  The demo test reads the menu's samples, so the shipped wasm must then read
  every page of the new sample without a stage error. A document whose licence
  the project cannot carry is built or fetched by Nix rather than committed (see
  **Test documents**), as `nix/layout-sample.nix` builds the layout sample.
- **Update the font data**: Replace the file under `crates/livre-font-data/data/`,
  then follow the crate's README to rebuild the blobs.
- **Run the benchmark**: Inside the dev shell (`nix develop`), which sets
  `LIVRE_BENCH_CORPUS`, run `cargo bench -p livre --bench extraction`
  for the timings (filter steps with a trailing `-- text`) and
  `cargo bench -p livre --bench allocations` for the allocation table, which is
  deterministic and compares between runs with `diff`. To compare two states of the
  code, run `cargo bench -p livre --bench extraction -- --save-baseline before` on
  the first, then `cargo bench -p livre --bench extraction -- --baseline before`
  on the second. Trust only the `fonts`, `text` and `end_to_end` changes:
  the sub-millisecond `open` and `content` benches settle on a different level
  in each run, up to 13% apart on unchanged code.
- **Add a document to the benchmark**: Add a `[[document]]` entry with `bench = true`
  to `nix/corpus.toml` (a URL that names a fixed version, and its sha256), then a
  row for it in `EXPECTED` in `crates/livre/benches/common/mod.rs` with its pages,
  failing pages and characters. Both bench targets check every document against
  its row before measuring anything.

## Cross-cutting concerns

**Error handling**: Uses `winnow`'s `ModalResult` type for parsing errors,
with `ContextError` providing contextual error messages. The `thiserror` crate
is used for custom error types like `ContentError`. `livre::Error` (error.rs)
gathers both, and an unparsable operator, into one type that implements
`std::error::Error`: winnow's `ErrMode` does not, and converts into it through `?`.
The entry points a caller starts from (`InMemoryDocument::from_bytes`, `Page::text`,
`PageTextObjects::next_object`) return it. A document livre cannot decrypt fails
to open with `Error::Encrypted(EncryptionError)`, whose variant names what is not
supported: `UnsupportedHandler`, `UnsupportedVersion`, `UnsupportedCryptFilter`
or `PasswordRequired`. A malformed encryption dictionary is an `Error::Parse`.

**Encryption**: Every string and stream of an indirect object read at a file offset
is decrypted with that object's key (`encryption/`, through the scoped builder
of `InMemoryBuilder`); a stream before its filters, a string after its escapes.
The file key is derived once, at open, from the encryption dictionary and the
first `/ID` string. Most of what the specification leaves unencrypted needs no
special case, because it never reaches a scoped builder: the trailer and its
`/ID` are read with `Extract`; cross-reference streams are read with `Extract`
at open, and `Stream` skips the hook for `/Type /XRef` should one be built;
objects of an object stream are parsed with the document's builder, since the
stream was decrypted whole; content-stream strings are read with `Extract`.
The one guard is the encryption dictionary's own object: `Encryption` keeps its
id, and `InMemoryBuilder` asks `Encryption::decrypts` before scoping an object,
so that one is parsed without decrypting. Two exceptions of ISO 32000-2, 7.6.2,
are not handled, as livre reads neither: a signature dictionary's `/Contents`
and a stream stored in an external file would be decrypted. A metadata stream is
left as is when `/EncryptMetadata` is false. `InMemoryDocument::permissions()`
reports `/P` as `Permissions`, which livre does not enforce.

**Type safety**: Every PDF primitive has a dedicated Rust type. References are
strongly typed via the `Reference<T>` type, ensuring type safety when following
object graphs.

**Derive macros**: The `livre-derive` crate provides derive macros for `Extract`
(tuple structs, unit structs, enums of single-field variants), `FromRawDict`
and `BuildFromRawDict` (structs with named fields). Each dictionary field reads
the `PascalCase` form of its name as key, tunable with `#[livre(...)]` attributes:
`rename = "Key"`, `from = Type` (extract, then `Into`), `default` (bare,
literal, closure or expression; applied after `from`) and `flatten`.
Generated code uses absolute `::livre::` and `::winnow::` paths; `livre` itself
declares `extern crate self as livre` so those paths resolve inside the crate too.
Misuse is a spanned compile error, checked by the trybuild cases in `tests/ui`.
Every `BuildFromRawDict` field builds through `Built<T>`, as do the items of `Option`,
`Vec`, arrays and `MaybeArray`, so any value may be written as a reference and is
followed. A type that holds a reference itself sets `Build::FOLLOW` to `false` and is
never followed: `Reference<T>`, `OptRef<T>` and `Object`. `Option<T>` sets it too,
leaving the reference to its item. A field keeps a reference unresolved by being
typed as one, as `FontDescriptor::font_file` and `ObjectStreamDict::extends` are.
The generic `BuildFromRawDict for Map<T>` (extraction/special/map.rs) is the
exception: each value builds as `T`, not through `Built<T>`, so a value written
as a reference is not followed, and an entry that fails to build is left out.
A dictionary value must be read whole (`RawValue::extract` and `RawValue::build`),
so `10 0 R` is never taken for the integer `10`.

**Memory model**: `InMemoryDocument` loads the entire PDF into memory.
The `InMemoryBuilder` holds the raw bytes and cross-reference table,
allowing lazy resolution of objects without reparsing. It also caches decoded
object streams by stream number, so a stream holding many objects is inflated
and its header parsed once per builder rather than once per object. The cache
is a `Mutex<HashMap<usize, Arc<ObjectStream>>>`, which keeps the builder `Send`
and `Sync`. No lock is held while a stream is built, since building re-enters
`build_reference`: two threads may each build the same stream, and the first
one stored is kept. Failed builds are not cached, and nothing is evicted.
The cache is derived from the input rather than part of the builder's value:
a clone starts with an empty cache, and two builders compare equal whatever their
caches hold.

**Stream decoding**: The `Filtering` trait abstracts over different compression
algorithms. Currently `FlateDecode` (zlib) and `Crypt` are implemented; others
return unsupported errors. When the stream dictionary is read, `StreamConfig`
pairs each `/Filter` entry with its `/DecodeParms` entry (a single dictionary or
an array parallel to it, `null` for no parameters) and validates the parameters,
so invalid ones fail there, before the content is read. Each entry is read
as one `DecodeParms` type, from which each filter keeps only its own keys:
the predictor for `FlateDecode`, `/Name` for `Crypt`. A `/DecodeParms` of
another length than `/Filter` is warned and tolerated. FlateDecode carries a
`Predictor` and undoes PNG (10 to 15) and TIFF (2) predictors after inflating.
`Crypt` passes bytes through, since a stream is decrypted before its filters run;
its `/Name` reaches `Builder::decrypt_stream` as `StreamCrypt::filter`,
and a `/Crypt` filter that is `/Identity` or unnamed skips the hook altogether.
`Extract` and `Build` share one stream routine: extracting is building with the
unit builder `()`, whose hooks are the identity.

**Browser demo**: `crates/livre-wasm` (unpublished) exposes `PdfDocument`,
which opens a PDF (cross-reference chain, catalog, page tree) and analyses one
page on request, so a page's content and fonts are read only when it is shown;
the page caches each page analysed. It returns plain DTOs (`dto.rs`), so serde
stays out of livre. The DTOs derive `tsify::Tsify`: the page's TypeScript is
type-checked against the generated declarations, so a DTO change that breaks
it fails the build. `nix/demo.nix` assembles the site (wasm, `tsc`, Tailwind,
fixtures), which is a flake check, deployed to GitHub Pages and served locally
by `nix run .#demo`. The page overlays livre's runs on pdf.js's text layer,
the visual harness for the font work.

The page holds to one rule: **hover may repaint, but only a click, a focus
or a drag may change the layout**. Whatever a hover shows (a tint, a rule's
label, a boundary's legs, the dock's content) goes into room reserved for it,
and anything shown on hover is shown on keyboard focus too. Desktop and phone
split at Tailwind's `lg` (1024px).

- **The bar** holds the logo, one document control and GitHub. The control names
  the open document and what the sample shows; its "Open…" segment opens the file
  picker. Its menu, over the page so opening it moves nothing, lists the samples
  (`layout.pdf` first, then the parser fixtures, each with a description),
  the files and links opened (tagged "file" or "link"), "Choose a file…",
  a link field and the drop hint. A file can also be dropped anywhere on the page.
  The browser fetches links itself, so only hosts that send CORS headers work;
  github.com file pages are rewritten to `raw.githubusercontent.com`. Opened files
  and links join the menu without their bytes: picking one reads the `File`
  or fetches the link again.
- **The page strip**, over the viewer: zoom on the left, the pager centred over
  the page, the level switch and the layer toggles on the right. When the page
  area is too narrow for one row (a wide panel), a container query wraps the
  zones onto two centred rows. The viewer zooms from 50% to 400% of fit-to-width:
  `fitSheet()` stretches the canvas and overlay by CSS at once (window resize,
  separator, zoom) and `scheduleRender()` draws the page again once the change
  stops. The zoom shows for two seconds over the viewer's corner after any change.
  ⌘/Ctrl and the wheel or a trackpad pinch zoom about the pointer; on touch,
  the viewer handles a two-finger pinch itself (`touch-action: pan-x pan-y`
  on the viewer only, so the rest of the site keeps the browser's zoom),
  and a double tap toggles fit-to-width and 2×.
- **The separator** between page and panel resizes the panel: drag, arrow keys,
  double-click to reset, clamped between 260px and 65% of the window.
  A drag stretches the page by CSS and renders once on release.
- **The panel** stacks the thresholds, the text and the dock, over a footer line
  with the counts (runs, text objects, items) and the version and commit.

The panel shows what `livre-layout` makes of a page. The level (runs, lines,
paragraphs) picks which outlines livre's layer draws on the PDF and how the panel
cuts the page's text, a span per run, the spaces `livre-layout` guessed marked
as such. Hovering a run on either side tints its group at that level on both
and marks the run; a click pins it, Escape releases. Each break or join between
two groups has a rule in the text, and the gap between them on the page is a
target for the same boundary: hovered or focused, the rule is labelled with the
conditions the break failed, the page draws the offset it measured as its two legs,
and the dock shows its measures against their thresholds. A tally counts the page's
breaks by failed condition. **The dock** is a box of fixed height under the text:
empty, a run and a boundary fill the same box, a long table scrolls inside it,
and its header names what it shows and, for a pinned group, carries a copy button.
**Copying** gives what the level means: one run per line; one line per line
with a blank line between paragraphs; or one paragraph per line (`levelText` in
`levels.ts`), from the button in the text's corner for the page, or the dock's for
the pinned group. **The thresholds** close to one line naming the changed values,
or "defaults"; open, each field of `Thresholds` has a row with its counts and
value over the histogram of the measure it bounds on the page, the slider's handle
at the cut and a tick at the default (the space gap with two mirrored handles).
Moving one calls `layout` again, so the page regroups without being read again;
during a drag the counts give how many boundaries flip. "Reset all" restores
the defaults and "Copy as Rust" gives the changed values for `Thresholds`.
The page compares nothing itself: every pass and fail comes from the `failed` lists
`livre-layout` returned, the histograms' colours alone being drawn from the cut.

**On a phone** the bar holds the logo, the document's name (which opens the
document menu) and a "⋯" menu with the layer toggles, "Copy page text", GitHub
and the version. Under it, Page / Text / Thresholds tabs show one view at a time,
with a compact level switch at the end of the row (the script sets the body's
`data-tab`, which the stylesheet reads); the dock stays under every tab, so a
boundary pinned on the page keeps its measures in view while a threshold moves.
There are no zoom buttons and no separator. The tab is a view of the moment,
kept nowhere.

What the page keeps follows one rule: documents are never stored; what would
travel with a shared link lives in the address only: the link (`?url=`) or the
sample (`?sample=`, checked against the menu), the page past the first (`?page=`),
the level other than paragraphs (`?level=runs` or `?level=lines`; an unknown value
opens at paragraphs) and the thresholds that differ from the defaults (`baseline`,
`space`, `alignment`, `leading`, `size`), kept in step so the view can be shared.
The pin (a run index, meaningless once the page or the thresholds change),
the layers and the tab are not in the address and reset on reload. Display
preferences (the panel's width) live in `localStorage` under the single key
`livre-demo:prefs` (`demo/prefs.ts`), a JSON object read leniently and clamped
on restore, a throwing storage reading as empty. The page opens on no document,
an empty state offering the samples, at the paragraphs level; it is built by Nix,
never committed.

**Benchmark**: Two bench targets in `crates/livre/benches/` measure text extraction
in steps (open, fonts, content, text, and end to end): `extraction` times them with
criterion, `allocations` counts the allocations and bytes each step allocates.
The documents are real-world PDFs that Nix fetches by hash from `nix/corpus.toml`
(`nix/corpus.nix`), plus two fixtures of `tests/resources/`; none of the fetched
ones is in the repository. The flake's test check runs each target once, which
checks every document's expected outcome, but no timing or count is asserted:
the benchmark informs optimisation work, it is not a regression guard.
The expected character counts include U+FFFD, one per code without text,
so they do not detect a decoding regression.

**Test documents**: A crate commits the PDFs its tests read under `tests/resources/`
only when the project may ship them without carrying someone else's licence. The
others are built or fetched by Nix and reach the code through an environment variable
that the dev shell and the `test` check set: `LIVRE_BENCH_CORPUS` for the benchmark,
`LIVRE_PY_PDF_FEATURES` for the `livre-layout` tests (`nix/py-pdf-features.nix`),
`LIVRE_LAYOUT_SAMPLE` for the `livre-layout` and `livre-wasm` tests on the
layout sample (`nix/layout-sample.nix`), which the demo site also copies in.
Code that needs one panics with a message naming the variable when it is unset,
so those tests run only under Nix. A crate whose tests depend on such a variable
excludes `tests/` from its package, as `livre-layout` does.

**Nix**: The flake builds everything for x86_64-linux, aarch64-linux and
aarch64-darwin with `nixpkgs.lib.genAttrs`. `perSystem` in `flake.nix` builds what
the outputs share once per system (pkgs with rust-overlay, toolchains, crane,
sources, fixtures, feature PDFs, corpus, demo, formatter); `nix/checks.nix` and
`nix/apps.nix` take that set whole. `nix flake check` is the single quality gate:
CI runs it, and so does a prek `pre-push` hook, which takes about a minute after a
Rust edit and a few seconds otherwise, since Nix reuses every check whose inputs
did not change. `nix fmt` formats every source file type; the changelogs (written
by release-plz) and data files (PDFs, AFM, glyph list, tables, `.stderr` snapshots,
`Cargo.lock`) are left alone. Prettier reads `.prettierrc.toml` (100 columns,
as rustfmt). Markdown goes through rumdl's fixes, then reflow, which rewraps prose
to a soft 80-column limit and leaves code, tables and headings alone. reflow is
not in nixpkgs: `nix/tools/reflow.nix` builds it from a pinned Codeberg revision.

**Releases**: [release-plz](https://release-plz.dev) releases `livre`,
`livre-derive`, `livre-font-data` and `livre-layout`; `livre-wasm` is excluded in
`release-plz.toml`. On every push to `main`, `.github/workflows/release-plz.yml`
runs `nix run .#release-plz` twice: `release-pr` keeps a `chore: release` pull
request current (version bumps, and a changelog section written from the subjects
of the `feat`, `fix` and `perf` commits since the last release), and `release`
publishes every crate whose manifest version is not on crates.io, then tags it
`<crate>-v<version>` and creates the GitHub release. Merging the pull request is
the only manual step. A commit that breaks the API marks its subject with `!`;
its migration notes are written by hand under `[Unreleased]`, as `### Changed`
or `### Removed`, and end up under the next version's heading. Publishing uses the
`CARGO_REGISTRY_TOKEN` repository secret, a crates.io token with the `publish-new`
and `publish-update` scopes. The app wraps nixpkgs' release-plz with the checks'
toolchain, which is the one `cargo publish` verifies the crates with.

**Invariants**:

- References must always resolve to valid objects (enforced by `Builder`
  implementations returning errors for invalid references)
- Cross-reference tables must form a valid linked list (enforced by the parsing
  logic in `document.rs`)
- Page trees must be valid (enforced at parse time by the page tree parsing logic)

**Conventions**:

- Module documentation (`mod.rs` files) contain detailed explanations of the
  module's purpose and design
- Type names match PDF specification terminology where possible
- Parsing is always done from byte streams using `winnow` combinators
- References are resolved lazily — only when the referenced object is actually
  needed
