// Runs the built site's wasm bindings under Node, on the samples its page offers.
// `nix/demo-test.nix` runs it against `packages.demo`, passed as `DEMO_SITE`.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join, posix } from "node:path";
import { before, test } from "node:test";

const site = process.env.DEMO_SITE;
assert.ok(site, "DEMO_SITE must point at the built site");

const { PdfDocument, default_thresholds, initSync, version } = await import(
  join(site, "pkg/livre_wasm.js")
);

before(() => {
  initSync({ module: readFileSync(join(site, "pkg/livre_wasm_bg.wasm")) });
});

const html = readFileSync(join(site, "index.html"), "utf8");
const samples = [...html.matchAll(/<option value="([^"]+\.pdf)"/g)].map((match) => match[1]);

const open = (name) => new PdfDocument(readFileSync(join(site, "fixtures", name)));
const runs = (page) => page.runs;
const firstPage = (name) => open(name).page(0);

test("the page offers samples", () => {
  assert.ok(samples.length > 0);
});

/**
 * The site's scripts reachable from `entries` through their static relative imports, as
 * paths from the site's root, entries included. A missing script is listed but not read.
 */
const scriptsFrom = (entries) => {
  const seen = new Set();
  const pending = [...entries];
  while (pending.length > 0) {
    const path = pending.pop();
    if (seen.has(path)) continue;
    seen.add(path);
    const file = join(site, path);
    if (!existsSync(file)) continue;
    const source = readFileSync(file, "utf8");
    for (const [, specifier] of source.matchAll(/\bfrom\s*"(\.{1,2}\/[^"]+)"/g)) {
      pending.push(posix.normalize(posix.join(posix.dirname(path), specifier)));
    }
  }
  return [...seen];
};

test("every relative asset the page loads is in the site", () => {
  const assets = [...html.matchAll(/(?:src|href)="([^":]+)"/g)].map((match) => match[1]);
  const scripts = scriptsFrom(assets.filter((asset) => asset.endsWith(".js")));
  const fetched = ["version.json", ...samples.map((name) => `fixtures/${name}`)];
  for (const asset of [...assets, ...scripts, ...fetched]) {
    assert.ok(existsSync(join(site, asset)), asset);
  }
});

test("the page's scripts include its modules", () => {
  const scripts = scriptsFrom(["app.js"]);
  for (const module of ["inspector.js", "overlay-livre.js", "svg.js", "pkg/livre_wasm.js"]) {
    assert.ok(scripts.includes(module), module);
  }
});

for (const name of samples) {
  test(`${name} analyses without errors`, () => {
    const doc = open(name);

    assert.equal(doc.error, undefined);
    assert.ok(doc.page_count > 0);
    for (let index = 0; index < doc.page_count; index++) {
      const page = doc.page(index);
      // The page tests absent options against `null`, not `undefined`.
      assert.equal(page.error, null, `page ${index}`);
      assert.equal(page.index, index);
      assert.equal(page.media_box_defaulted, false);
    }
    assert.equal(doc.page(doc.page_count), undefined);

    const [run] = runs(doc.page(0));
    assert.ok(run, "the first page shows some text");
    assert.equal(typeof run.start.x, "number");
    assert.equal(typeof run.end.x, "number");
    assert.match(run.bytes, /^(?:[0-9a-f]{2})+$/);
  });
}

test("a page's lines name its runs by their index in the page", () => {
  const doc = open("layout.pdf");
  const { lines, paragraphs } = doc.layout(0, default_thresholds());
  const runCount = doc.page(0).runs.length;

  assert.ok(lines.length > 0);
  assert.ok(paragraphs.length > 0);
  for (const line of lines) {
    for (const run of line.runs) assert.ok(run < runCount, `run ${run} of ${runCount}`);
  }
  assert.equal(doc.layout(doc.page_count, default_thresholds()), undefined);
});

test("the xref stream sample reads like the plain one", () => {
  assert.deepEqual(runs(firstPage("text-xref-stream.pdf")), runs(firstPage("text.pdf")));
});

test("the AES-128 sample decrypts to the plain one", () => {
  assert.deepEqual(runs(firstPage("text-aes-128.pdf")), runs(firstPage("text.pdf")));
});

test("garbage is a document-stage error, not a throw", () => {
  const doc = new PdfDocument(new TextEncoder().encode("not a pdf"));
  assert.equal(doc.error?.stage, "document");
  assert.equal(doc.page_count, 0);
  assert.equal(doc.page(0), undefined);
});

test("the version file names the crate version", () => {
  const { version: file } = JSON.parse(readFileSync(join(site, "version.json"), "utf8"));
  assert.equal(file, version());
});

const { drawnSize, runCorners, runTicks } = await import(join(site, "run-geometry.js"));

/** A run's geometry: its baseline from `start` to `end`, and its size vectors. */
const geometry = (start, end, up, across, characters = []) => ({
  start: { x: start[0], y: start[1] },
  end: { x: end[0], y: end[1] },
  up: { x: up[0], y: up[1] },
  across: { x: across[0], y: across[1] },
  characters: characters.map(([x, y]) => ({ start: { x, y } })),
});

test("a horizontal run's box is as tall as the font size drawn, not the Tf operand", () => {
  // `1 Tf` scaled to 26 by `Tm`: the box rises 26 from its baseline.
  const run = geometry([70, 740], [190, 740], [0, 26], [26, 0]);
  assert.deepEqual(runCorners(run), [
    [70, 740],
    [190, 740],
    [190, 766],
    [70, 766],
  ]);
});

test("a skewed run's box is a parallelogram along its up vector", () => {
  const run = geometry([0, 0], [100, 0], [13, 26], [26, 0]);
  assert.deepEqual(runCorners(run), [
    [0, 0],
    [100, 0],
    [113, 26],
    [13, 26],
  ]);
});

test("a horizontal run turned a quarter is still boxed up from its baseline", () => {
  // Advancing along +y, along `across`: horizontal writing, rotated.
  const run = geometry([100, 700], [100, 800], [-26, 0], [0, 26]);
  assert.deepEqual(runCorners(run), [
    [100, 700],
    [100, 800],
    [74, 800],
    [74, 700],
  ]);
});

test("a vertical run's box is one size across, centred on its line", () => {
  // Advancing down, along `up`: vertical writing. The box spans `across` around the line.
  const run = geometry([100, 700], [100, 600], [0, 10], [8, 0]);
  assert.deepEqual(runCorners(run), [
    [96, 700],
    [96, 600],
    [104, 600],
    [104, 700],
  ]);
});

test("character ticks are a quarter of the size drawn, across the advance", () => {
  const horizontal = geometry(
    [0, 0],
    [20, 0],
    [0, 24],
    [24, 0],
    [
      [0, 0],
      [10, 0],
    ],
  );
  assert.deepEqual(runTicks(horizontal), [
    [
      [0, 0],
      [0, 6],
    ],
    [
      [10, 0],
      [10, 6],
    ],
  ]);
  const vertical = geometry([0, 0], [0, -20], [0, 24], [8, 0], [[0, 0]]);
  assert.deepEqual(runTicks(vertical), [
    [
      [0, 0],
      [2, 0],
    ],
  ]);
});

test("the size drawn is the length of the up vector", () => {
  assert.equal(drawnSize({ up: { x: 0, y: 26 } }), 26);
  assert.equal(drawnSize({ up: { x: -6, y: 8 } }), 10);
});
