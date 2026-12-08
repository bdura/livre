# Livre Architecture

Livre (pronounced [[livʁ]](https://en.wiktionary.org/wiki/File:Fr-un_livre-fr-ouest.ogg))
is a type-safe PDF parser written in Rust that optimises for **correct,
type-safe extraction of PDF document structure and content**. It reads PDFs;
it does not render, edit or generate them.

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
- **Run** — What `livre` yields for one shown string: its decoded text, where it
  starts and ends, its font and its characters. The unit every layer above reads.
- **Extract** — The trait defining how to parse a type from raw PDF bytes.
- **Build** — The trait defining how to resolve references and construct complete
  objects.
- **Builder** — A type that can follow references and resolve indirect objects
  into their concrete values.

## Bird's Eye View

Livre reads a PDF from its end: `startxref` locates the cross-reference table,
whose `/Prev` chain gives the location of every object. From there, references are
resolved lazily, on demand, down to the catalog, the page tree and each page's
content.

`crates/livre` is layered, each layer knowing nothing of the ones above it:

1. **Extraction** (`extraction/`): primitive PDF values from bytes.
2. **Structure** (`structure/`): the document's skeleton (xref, trailer, catalog,
   pages), composed from primitives.
3. **Reference following** (`follow_refs/`): `Build` and `Builder`, which resolve
   indirect objects; decryption hooks in here (see [Encryption](#encryption)).
4. **Content** (`content/`): a page's operators and fonts, turned into runs.

Around it, `crates/livre-layout` infers lines and paragraphs from runs (see
[Facts and guesses](#facts-and-guesses)), `crates/livre-font-data` holds the font
tables `livre` decodes with, and `crates/livre-derive` the derive macros.

**Deliberately absent**: rendering and editing; encryption beyond the `/Standard`
handler with an empty user password (versions 1, 2 and 4); permissions are reported,
not enforced. Unsupported documents fail with a typed reason.

A browser demo, `crates/livre-wasm` and `demo/`, runs the crates compiled to
WebAssembly. It is a harness built on their public APIs, not part of the library;
see `demo/README.md`. The Python package, `crates/livre-python` and `python/`,
is the second such binding, built with PyO3 and maturin into a wheel; see
`python/README.md`. A binding mirrors the public APIs of `livre` and `livre-layout`
and adds neither facts nor guesses: what it lacks is added to the crates first.

## Design

### Facts and guesses

`livre` reports what a PDF states, one run per shown string, and adds no space
or line break. Everything inferred from runs (lines, paragraphs, plain text)
lives in `crates/livre-layout`, which reads `livre` through its public API only:
when a rule needs a fact `livre` does not expose, the accessor is added to `livre`,
not computed from private state.

### Extract and Build

Every PDF primitive has its own Rust type, and references are typed
(`Reference<T>`), so following one yields the expected type. `Extract` parses a
value as written; `Build` parses it through a `Builder`, which follows references.
Any field may be written as a reference and is followed through `Built<T>`;
a type that holds a reference itself opts out with `Build::FOLLOW = false`.

Most types derive these traits through `livre-derive`, whose crate docs list the
shapes and `#[livre(...)]` attributes. Generated code uses absolute `::livre::`
paths, which resolve inside `livre` through `extern crate self as livre`. Misuse is
a spanned compile error, checked by the trybuild cases in `crates/livre/tests/ui`.

### Encryption

Every string and stream of an indirect object read at a file offset is
decrypted with that object's key, through a builder scoped to the object
(`ObjectBuilder` in `document.rs`). What the specification leaves unencrypted
needs no special case because it never reaches a scoped builder: the trailer,
cross-reference streams and content-stream strings are read with `Extract`,
and objects of an object stream are parsed after the stream was decrypted whole.
The one explicit guard is the encryption dictionary's own object.

### Stream decoding

`/Filter` and `/DecodeParms` are paired and validated when the stream dictionary
is read, so bad parameters fail before the content is touched. Decryption runs
before any filter, which is why the `Crypt` filter passes bytes through.
Extracting a stream is building it with the unit builder `()`, so both paths
share one routine.

### Memory model

`InMemoryDocument` holds the whole file. The builder resolves objects lazily
and caches decoded object streams; the cache is derived from the input, so it is
not part of the builder's value, and keeps the builder `Send + Sync`.

## Entry Point

`crates/livre/src/lib.rs` exports `InMemoryDocument`:

```rust
use livre::InMemoryDocument;

let bytes = std::fs::read("document.pdf")?;
let doc = InMemoryDocument::from_bytes(&bytes)?;

for page in doc.pages()? {
    for run in page.text(&doc)?.runs() {
        let run = run?; /* run.start(), run.end(), run.text() */
    }
}
```

Opening (`document.rs`) finds `startxref`, follows the cross-reference chain,
builds an `InMemoryBuilder` over the bytes and the table, opens the encryption
if the newest trailer has any, and builds the catalog. `Page::text` then gathers
a page's decoded content and fonts into a `PageText`, whose `runs()` walks them.
The intermediate stages (`Page::build_content`, `Page::fonts`, `Operators`,
`TextObjects`) stay public for callers that want one stage only.

Positions are reported in the page's default user space, which ignores its crop
box, rotation and user unit. `Page::display` gives the page as a viewer shows it,
the `Displayed` space, and the matrix into it; spaces are type markers on points
and matrices (`content/state/space.rs`), so a position cannot be read in the
wrong one.

## Code Map

The repository is a virtual Cargo workspace: every crate lives under `crates/`.

```text
├── crates/
│   ├── livre/              # The library: facts a PDF states, nothing inferred
│   ├── livre-derive/       # Derives for Extract, FromRawDict, BuildFromRawDict
│   ├── livre-font-data/    # Glyph list and standard-14 widths, as committed blobs
│   ├── livre-layout/       # Lines, paragraphs and plain text from runs: heuristic
│   ├── livre-python/       # Unpublished PyO3 glue for the Python package
│   └── livre-wasm/         # Unpublished wasm glue for the demo
├── demo/                   # The demo's static page (TypeScript, no bundler)
├── python/                 # The Python package: maturin project, stub, pytest suite
├── assets/                 # Logo, favicon and banner
└── nix/                    # Flake checks, apps, formatter, generated fixtures and corpus
```

### `crates/livre/`

```text
├── src/
│   ├── document.rs         # InMemoryDocument, InMemoryBuilder: opening and resolving
│   ├── error.rs            # livre::Error, the one error type callers see
│   ├── extraction/         # Layer 1: Extract, primitives, special types (Name, Stream, Reference…)
│   ├── structure/          # Layer 2: catalog, pages, object streams, xref and trailer
│   ├── follow_refs/        # Layer 3: Build, Builder and their decryption hooks
│   ├── content/            # Layer 4: operators, graphics and text state, fonts, runs
│   ├── encryption/         # The /Standard security handler; pure crypto below `state.rs`
│   └── filtering.rs        # Stream filters and their /DecodeParms
├── examples/               # Runnable examples; `text.rs` is the place to start
├── benches/                # Extraction benchmark over a Nix-fetched corpus
└── tests/                  # Integration tests; `resources/` holds the committed PDFs
```

### `crates/livre-layout/`

Two steps, `lines` then `paragraphs`, chained by `group`; `join` makes
plain text. Each rule decides through a measure (`RunGap`, `LineStep`)
whose `failed(thresholds)` is empty exactly when it joins, and every line
and paragraph keeps the measures at its boundaries: there is one code path,
so what a caller reads is what the grouping saw. Measures are taken in the
previous run's frame, relative to its drawn size, so the rules hold for any unit
or orientation. Output follows the content stream's order, not reading order.
The rules and their known misses are in the crate's README.

### `crates/livre-font-data/`

Vendored Adobe data (`data/`) is compiled by the crate's own tests into blobs
(`tables/`) that are committed and embedded with `include_bytes!`, so the crate
needs no build script. The tests fail when a blob no longer matches its source.

## Common tasks

Paths are relative to `crates/livre/src/` unless stated.

- **Add a primitive type**: implement `Extract` in `extraction/primitives/`
  or `extraction/special/`.
- **Add a structure type**: a struct with `Extract`/`Build`, usually derived (see
  [Extract and Build](#extract-and-build)), in `structure/`. `build_via_extract!`
  and `name_enum!` cover the trivial cases.
- **Add a content operator**: a variant of `content::operators::Operator`, parsed
  in its text or graphics submodule; unknown operators parse as `NotImplemented`.
- **Add a font subtype**: a variant of `content::font::Font` with its own module;
  the compiler points at every match to extend.
- **Add a predefined encoding or CMap**: tables in `content/font/encoding/tables.rs`;
  CMaps are vendored and compiled in `livre-font-data`, then named in
  `content/font/cmap/cid.rs`.
- **Add a stream filter**: a variant of `Filter` in `filtering.rs` (see
  [Stream decoding](#stream-decoding)).
- **Add a security handler version**: `encryption/state.rs` and `encryption/key.rs`;
  the matches on `Revision` point at what is left. The builder needs no change.
- **Change a grouping rule or threshold**: the rule's module in
  `crates/livre-layout/src/` and its tests; a new condition is a variant pushed
  by `failed`. Then follow it in the demo (`demo/README.md`).
- **Add a test document that cannot be committed**: see [Test documents](#test-documents).
- **Add a benchmark document**: `nix/corpus.toml`, then its row in `EXPECTED`
  (`crates/livre/benches/common/mod.rs`). How to run and compare is in
  `crates/livre/benches/extraction.rs`.

## Cross-cutting concerns

### Test documents

A crate commits only the PDFs it may ship without carrying another licence.
The others are built or fetched by Nix and reach the tests through an environment
variable (`LIVRE_BENCH_CORPUS`, `LIVRE_PY_PDF_FEATURES`, `LIVRE_LAYOUT_SAMPLE`)
that the dev shell and the `test` check set; unset, the code panics naming it.
Such a crate excludes `tests/` from its package. Generated fixtures that are
committed come from `nix/fixtures.nix`, and the `fixtures` check fails when they
drift.

### Error handling

Parsers return `winnow`'s `ModalResult`; content errors use `thiserror`. `livre::Error`
gathers both into one `std::error::Error`, and is what every entry point returns.
An undecryptable document fails with `Error::Encrypted(EncryptionError)`,
naming why.

### Benchmark

`crates/livre/benches/` times and counts allocations per extraction step.
The flake's test check runs it once to check each document's outcome; it asserts
no timing, so it informs optimisation and guards nothing.

### Nix

`nix flake check` is the single quality gate, run by CI and by a prek `pre-push`
hook. `nix fmt` formats every source file type (`nix/formatter.nix`).

### Releases

release-plz publishes every crate but the bindings' glue, `livre-wasm` and
`livre-python` (`release-plz.toml`). Merging its `chore: release` pull request
is the only manual step. A breaking commit marks its subject with `!` and gets
hand-written migration notes under `[Unreleased]`.

### Invariants

- References must resolve to valid objects (enforced by `Builder` implementations
  returning errors).
- Cross-reference sections must form a valid chain (enforced when opening,
  in `document.rs`).
- Page trees must be valid (enforced when the page tree is parsed).

### Conventions

- Module docs carry the explanation of a module's purpose and design.
- Type names follow the PDF specification's terminology.
- Parsing is always done from bytes with `winnow` combinators.
- References are resolved lazily, only when the object is needed.
