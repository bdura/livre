# livre demo

A static page that runs livre, compiled to WebAssembly, on a PDF picked by the
visitor. pdf.js (loaded from jsdelivr at the version pinned in `app.ts`) renders
the current page under two overlays: livre's run boxes and pdf.js's own text items.
An amber strip names each stage that failed. Nothing is uploaded anywhere.

The page follows one rule: hovering may repaint, but only a click, a focus or a
drag changes the layout, so nothing moves under the pointer. Whatever a hover
shows goes into room kept for it, and a keyboard focus shows it too.

## Opening a document

The bar holds one document control: it names the open document and, for a sample,
what it shows. Its "Open…" segment opens the file picker; the control itself opens
a menu listing every way to open a document: the samples (`layout.pdf` first,
then the parser fixtures), the files and links opened this session, "Choose a
file…" and a link field. A PDF dropped anywhere on the page opens too.

The browser fetches a link itself, so it works only for hosts that allow cross-origin
requests (GitHub's raw files and arXiv do, many sites don't; a strip then says
so). github.com does not, so a link to a file page there (`/blob/` or `/raw/`)
is fetched from `raw.githubusercontent.com` instead. Only the shown document is
kept in memory: switching back to a file reads it from disk again (a strip asks
to open it again if it moved or changed), and to a link fetches it again.

## The page and the panel

A strip over the page holds the zoom, the pager and, beside the panel,
the level switch (runs, lines or paragraphs) and the two layer toggles.
The page zooms from 50% to 400% of its fit-to-width size (the strip's buttons,
⌘/Ctrl and the wheel, a trackpad pinch, or on a touch screen a two-finger pinch
and a double tap), rendered again once the zoom stops so that the markers keep
their size while the page grows; the zoom shows for two seconds after each change.
The separator between page and panel resizes the panel (drag, arrow keys,
double-click to reset).

The panel shows what `livre-layout` makes of the page, top to bottom:

- **The thresholds**: closed, one line naming the values changed from `livre-layout`'s
  defaults. Open, a row per field of its `Thresholds`: the counts of joins and
  breaks, the value, and the histogram of the measure it bounds over the page's
  boundaries, with the slider's handle at the cut and a tick at the default.
  Moving one regroups the page at once, without reading it again, and while dragging
  the counts give how many boundaries flip. "Reset all" restores the defaults;
  "Copy as Rust" gives the changed values as Rust.
- **The counts and the tally**: how many groups, and the page's breaks counted by
  the condition they failed. Hovering or focusing an entry marks what it counts.
- **The text**, cut at the level: a span per run, the spaces `livre-layout` guessed
  marked as such. Hovering a run here or on the PDF tints its group on both sides
  and marks the run; a click pins it, Escape releases it. A rule separates two
  groups, and on the PDF the gap between them is a target for the same boundary:
  hovered or focused, the rule is labelled with the conditions the break failed,
  and the PDF shows the offset that was measured, as two legs in the frame
  of the earlier side. Between two lines of one paragraph the rule is a join
  and shows the same; so does a guessed space, the join between two runs.
  The button in the text's corner copies the page's text as the level means it:
  a run per line; a line per line with a blank line between paragraphs;
  or a paragraph per line.
- **The dock**, a box of fixed height: the active break's or join's measures
  against their thresholds, with the margin left; or the active run, with its font,
  position, bytes and, at the runs level, the gap before it. Its header names what
  it shows and, for a pinned group, copies that group's text in the same format.
- **The footer**: the counts of runs, text objects and items, and the livre version
  and commit the site was built from.

A blank line, empty or whitespace only, is in no paragraph: `livre-layout`
skips it and measures the next line against the last one with text.
On the PDF it is outlined dashed and grey, at the lines and paragraphs levels;
the panel's text leaves it out but counts it, and at the runs level shows its runs
muted, named "blank". The dock says how many a step between two lines skipped.

Every pass and fail shown comes from `livre-layout`, in the `failed` list of each
measure: the page redoes no comparison, except to colour the histogram's bins.

Below 1024px the page takes a phone layout: the bar holds the document's name (which
opens the same menu) and a "⋯" menu with the layer toggles, "Copy page text",
GitHub and the version; Page, Text and Thresholds tabs show one view at a time,
with the level beside them; the dock stays under every tab.

## The address and the browser's storage

The link goes in the address as `?url=`, a sample as `?sample=`
(`?sample=layout.pdf`), and the page shown past the first as `?page=`,
so `…/livre/?url=https://…/file.pdf&page=3` opens that document at that page
and can be shared, in a bug report say. The address names one document at most,
a link winning over a sample; a local file goes without one. A sample the menu does
not offer opens nothing, and a strip says so. The grouping thresholds that differ
from `livre-layout`'s defaults go there too, as `baseline`, `space`, `alignment`,
`leading` and `size` (`&alignment=0.8&leading=2.6`), so the link groups the page
as it was on screen; a value out of its slider's range is clamped, one that is
not a number ignored. The level goes there as `?level=runs` or `?level=lines`,
and is left out at `paragraphs`, the default; an unknown value opens at paragraphs.
The pin (a run index, meaningless once the page or the thresholds change),
the layers and the phone tab are not in the address and reset on reload.
Documents are never stored. The one thing kept in the browser is the panel's width,
a display preference that would not travel with a link: `localStorage` holds a
single key, `livre-demo:prefs`, a JSON object read leniently and clamped to the
window on restore.

## The scripts

No framework and no bundler. The scripts are TypeScript: `tsc` compiles each `.ts`
file into the `.js` beside it, which `index.html` loads as an ES module as is.
`app.js` is the only entry: it loads, renders, zooms, navigates, regroups the page
when a threshold moves and keeps the address, and imports the rest:

- `inspector.ts` fills the panel's text and dock and drives the hover and pin;
- `thresholds.ts` builds the thresholds section and its copy button;
- `document-menu.ts` drives the document control's menu and the phone's "⋯" menu;
- `panel-resizer.ts` drives the separator, and `prefs.ts` reads and writes
  `livre-demo:prefs`;
- `overlay-livre.ts` and `overlay-pdfjs.ts` draw the two layers over the PDF,
  through `svg.ts`;
- `levels.ts`, `histogram.ts`, `break-geometry.ts`, `run-geometry.ts`, `gestures.ts`
  and `address.ts` hold what can be computed without a DOM: outlines, gap targets
  and text cuts per level, the copied text, measure tables, labels and tally;
  histogram bins and flips; the legs of a measured offset; run boxes and ticks;
  the zoom a pinch or double tap asks for; the document the address names.
  So do the table of `thresholds.ts`, with its summary, address parameters and Rust
  snippet, and the parsing and clamping of `prefs.ts`. Keep new arithmetic there,
  free of the DOM, so that the Node test can import it from the built site.

The defaults are never written in the page: it asks the wasm's `default_thresholds()`,
so they follow `livre-layout`. The wasm bindings' declarations (`pkg/livre_wasm.d.ts`,
generated from the Rust DTOs by tsify) type what livre returns, and `pdfjs.d.ts`
types the slice of pdf.js the page uses, by hand since pdf.js is loaded from a CDN.
The stylesheet is compiled too: the Tailwind CLI compiles `tailwind.css` into
`style.css`, scanning the page's `.html` and `.ts` files, so a class written in
a script must appear there as a literal string.

## The layout sample

`layout.pdf` is the first of the samples. The page opens on none: it shows how to
open a document (drop a PDF, choose a file, or browse the samples) until one is open.
It is a document typeset for the demo: a page per case `livre-layout`'s grouping
meets (prose with blank lines between paragraphs, indented paragraphs, centred
and right-aligned lines, two columns, then a superscript, a footnote and a list),
each under a heading. Its source is `nix/layout-sample.typ`, prose by Victor
Hugo in the public domain; `nix/layout-sample.nix` typesets it with Typst's
bundled fonts and a fixed timestamp, so the same Typst gives the same bytes.
The PDF is never committed: `nix build .#demo` rebuilds it with the site, which
copies it into `fixtures/`, and the tests of `livre-layout` read the same file
from `LIVRE_LAYOUT_SAMPLE`. To change it, edit the `.typ` file and build again.

The other samples are the test PDFs of `crates/livre/tests/resources/`.

## Common changes

- **Add a sample**: in `index.html`, add a
  `<button role="menuitemradio" data-sample="<name>.pdf">` under the
  document menu's "Parser fixtures" heading, with a one-line description in
  a `data-description` span. Then ship the PDF in the site's `fixtures/`:
  add its name to the `for pdf in …` loop of `nix/demo.nix` for a file of
  `crates/livre/tests/resources/`, or a `cp` line for a PDF from elsewhere.
  The Node test reads the menu's samples, so the shipped wasm must read every
  page of the new sample without a stage error.
- **Follow a new grouping condition**: mirror the variant in the DTO's enum
  (`crates/livre-wasm/src/dto.rs`) and in the match of `analyze.rs`, whose wildcard
  would otherwise drop it; `tsc` then points at `TALLY_NAMES` in `levels.ts`,
  but not at the `order` of `breakTally` beside it, which leaves out of the tally
  any key it does not list.
- **Follow a new threshold**: add it to the `Thresholds` DTO and its `From` in
  `analyze.rs`, a row of `THRESHOLDS` in `thresholds.ts` (label, description,
  address parameter, slider range), the values it is compared with in
  `measureValues` of `histogram.ts`, and its row in `measureRows` of `levels.ts`.
  A threshold of the line rule also goes into `LINE_FIELDS` of `histogram.ts`,
  or its flip counts are taken between lines rather than between runs.

## Local development

Run `nix run .#demo` from the repository root, and again after each change:
it rebuilds whatever changed (the wasm, the scripts or the stylesheet)
and serves the site, as described below. A type error in the page fails the build.

The page's tests are `test/site.test.mjs`, run under Node against the built site
by the `demo-test` check: `nix build .#checks.aarch64-darwin.demo-test` runs them
alone (name your system), and `nix flake check` with the rest. A change to a
DOM-free module gets its test there, importing the module's `.js` from the site.
A change to the wasm's DTOs reaches the page through `pkg/livre_wasm.d.ts`:
`tsc` then flags every use the change breaks.

The DOM is checked in a browser: at a desktop width (the page strip, the separator),
just above and below 1024px, and at a phone's size, in both colour schemes.
A browser's device emulation covers the phone layout, and its touch emulation
the pinch and the double tap. `nix run .#demo` listens on `127.0.0.1` only;
to open the page on a phone on the same network, serve the built site on every
interface instead:

```sh
nix build .#demo
nix run nixpkgs#static-web-server -- --root result --host 0.0.0.0 --port 8000
```

then open `http://<this machine's address>:8000` on the phone. A file opened
there stays on the phone, as anywhere else.

## The built site

`nix build .#demo` assembles the deployable site (page, compiled stylesheet,
wasm bindings, fixtures, `version.json`, and the banner and favicon from `assets/`)
into `result/`. `nix run .#demo` builds it and serves it with `static-web-server`
on <http://localhost:8000>; set `PORT` to use another port, and any extra
arguments are passed to `static-web-server`. `nix flake check` builds it too,
so a broken demo fails CI, and its `demo-test` check runs `test/site.test.mjs`
under Node against the built site: the shipped wasm must analyse every sample the
page offers without a stage error, and every asset the page loads must be there.
On the layout sample it walks the page's whole path through the built modules
(grouping, outlines, the panel's text, the tally, the histograms, the address)
and checks that each page groups as it was written to. The inspector's footer
shows the livre version and the commit it was built from, linked on GitHub
(suffixed `-dirty` for an uncommitted tree).

## Deployment

`.github/workflows/pages.yml` builds `.#demo` on every push to `main` and deploys
it to <https://bdura.github.io/livre/>. All asset paths in the page are relative
so that it works under that subpath. The repository's Pages source must be set
to "GitHub Actions" (Settings, Pages, Build and deployment): this is a one-time
manual step the workflow cannot do.
