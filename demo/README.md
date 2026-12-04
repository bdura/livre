# livre demo

A static page that runs livre, compiled to WebAssembly, on a PDF picked by the
visitor. pdf.js (loaded from jsdelivr at the version pinned in `app.ts`) renders
the current page under two overlays: livre's run boxes and pdf.js's own text items.
The page zooms from 50% to 400% of its fit-to-width size (the top bar's buttons,
or ⌘/Ctrl and the wheel or a pinch), rendered again at each scale so that the
markers keep their size while the page grows. An inspector beside the page shows
the hovered or pinned run, the page's text objects (each expands into its runs,
and hovering one fades the others on the page) and livre's JSON for the page,
and an amber strip names each stage that failed. Nothing is uploaded anywhere.

The top bar also takes a link to a PDF, which the browser fetches itself, so it
works only for hosts that allow cross-origin requests (GitHub's raw files and arXiv
do, many sites don't; a strip then says so). github.com does not, so a link to a
file page there (`/blob/` or `/raw/`) is fetched from `raw.githubusercontent.com`
instead. The link goes in the address as `?url=`, and the page shown past the
first as `?page=`, so `…/livre/?url=https://…/file.pdf&page=3` opens that document
at that page and can be shared, in a bug report say. The grouping thresholds
that differ from `livre-layout`'s defaults go there too, as `baseline`, `space`,
`alignment`, `leading` and `size` (`&alignment=0.8&leading=2.6`), so the link
groups the page as it was on screen; a value out of its slider's range is clamped,
one that is not a number ignored. Nothing is stored in the browser: the address
is the only memory. The strip's "copy" button gives the changed values as Rust,
ready for `livre-layout`'s `Thresholds`. The files and links opened join the
samples in the document menu. Only the shown document is kept in memory:
switching back to a file reads it from disk again (a strip asks to open it again
if it moved or changed), and to a link fetches it again.

No framework and no bundler. The scripts are TypeScript: `tsc` compiles each `.ts`
file into the `.js` beside it, which `index.html` loads as an ES module as is.
`app.js` is the only entry: it loads, renders and navigates, and imports the rest,
such as `inspector.ts`, which fills the panel beside the page and drives its
hover and pin. The wasm bindings' declarations (`pkg/livre_wasm.d.ts`, generated
from the Rust DTOs by tsify) type what livre returns, and `pdfjs.d.ts` types
the slice of pdf.js the page uses, by hand since pdf.js is loaded from a CDN.
The stylesheet is compiled too: the Tailwind CLI compiles `tailwind.css` into
`style.css`, scanning the page's `.html` and `.ts` files, so a class written in
a script must appear there as a literal string.

## The layout sample

The page opens on `layout.pdf`, the first of the samples, at the paragraphs level.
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

## Local development

Run `nix run .#demo` from the repository root, and again after each change:
it rebuilds whatever changed (the wasm, the scripts or the stylesheet)
and serves the site, as described below. A type error in the page fails the build.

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
