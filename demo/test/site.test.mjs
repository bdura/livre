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
// The document menu's sample entries, in order, each up to its closing tag.
const sampleEntries = [
  ...html.matchAll(/<[^>]*\bdata-sample="([^"]+\.pdf)"[^>]*>([\s\S]*?)<\/button>/g),
];
const samples = sampleEntries.map((match) => match[1]);

const open = (name) => new PdfDocument(readFileSync(join(site, "fixtures", name)));
const runs = (page) => page.runs;
const firstPage = (name) => open(name).page(0);

test("the page offers samples, the layout sample first, and opens on none", () => {
  assert.ok(samples.length > 0);
  assert.equal(samples[0], "layout.pdf");
  const current = sampleEntries
    .filter(([entry]) => /\baria-checked="true"/.test(entry))
    .map((match) => match[1]);
  assert.deepEqual(current, []);
});

test("every sample the page offers has a description", () => {
  for (const [, name, content] of sampleEntries) {
    const description = content.match(/\bdata-description\b[^>]*>([^<]*)</)?.[1].trim();
    assert.ok(description, name);
  }
});

test("the layout sample comes before the parser fixtures", () => {
  const label = html.indexOf("Parser fixtures");
  assert.ok(label > 0);
  assert.ok(html.indexOf('data-sample="layout.pdf"') < label);
  for (const name of samples.slice(1))
    assert.ok(html.indexOf(`data-sample="${name}"`) > label, name);
});

test("no sample the page offers is the letter", () => {
  assert.ok(!samples.includes("letter.pdf"), samples.join(", "));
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
  for (const module of [
    "break-geometry.js",
    "document-menu.js",
    "gestures.js",
    "histogram.js",
    "inspector.js",
    "levels.js",
    "overlay-livre.js",
    "panel-resizer.js",
    "prefs.js",
    "svg.js",
    "pkg/livre_wasm.js",
  ]) {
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

const { lineCorners, paragraphRect, layoutShapes } = await import(join(site, "levels.js"));

/** A line's geometry: its baseline from `start` to `end`, and its `up` vector. */
const line = (start, end, up) => ({
  start: { x: start[0], y: start[1] },
  end: { x: end[0], y: end[1] },
  up: { x: up[0], y: up[1] },
});

const identity = (x, y) => [x, y];

test("a horizontal line's shape is the rectangle from its start to its end, one up tall", () => {
  assert.deepEqual(lineCorners(line([70, 700], [300, 700], [0, 12])), [
    [70, 700],
    [300, 700],
    [300, 712],
    [70, 712],
  ]);
});

test("a rotated line's shape is the turned parallelogram", () => {
  // Turned a quarter: advancing along +y, `up` pointing to -x.
  assert.deepEqual(lineCorners(line([100, 100], [100, 300], [-10, 0])), [
    [100, 100],
    [100, 300],
    [90, 300],
    [90, 100],
  ]);
});

test("a paragraph's rectangle contains every corner of its lines' shapes", () => {
  const lines = [
    line([70, 700], [300, 700], [0, 12]),
    line([72, 685], [250, 690], [-2, 12]),
    line([70, 670], [310, 668], [1, 11]),
  ];
  // A mapping that flips y, as a viewport does.
  const toViewport = (x, y) => [2 * x, 1000 - 2 * y];
  const { x, y, width, height } = paragraphRect(lines, toViewport);
  for (const shape of lines) {
    for (const [cx, cy] of lineCorners(shape).map(([px, py]) => toViewport(px, py))) {
      assert.ok(cx >= x && cx <= x + width, `x ${cx} in [${x}, ${x + width}]`);
      assert.ok(cy >= y && cy <= y + height, `y ${cy} in [${y}, ${y + height}]`);
    }
  }
});

test("a sample's layout gives a shape per line and a rectangle per paragraph", () => {
  const layout = open("layout.pdf").layout(0, default_thresholds());
  const { lines, paragraphs } = layoutShapes(layout, identity);
  assert.equal(lines.length, layout.lines.length);
  assert.equal(paragraphs.length, layout.paragraphs.length);
});

const { lineSegments } = await import(join(site, "levels.js"));

test("a line's segments read as the line's text, on every page of every sample", () => {
  for (const name of samples) {
    const doc = open(name);
    for (let index = 0; index < doc.page_count; index++) {
      const { runs: pageRuns } = doc.page(index);
      for (const [number, line] of doc.layout(index, default_thresholds()).lines.entries()) {
        const text = lineSegments(line, pageRuns)
          .map((segment) => segment.text)
          .join("");
        assert.equal(text, line.text, `${name}, page ${index}, line ${number}`);
      }
    }
  }
});

test("a guessed space comes between the two runs of its joint", () => {
  const joint = (space) => ({ gap: {}, space });
  const line = { runs: [4, 5, 6], joints: [joint(true), joint(false)] };
  const pageRuns = [0, 1, 2, 3, 4, 5, 6].map((run) => ({ text: `r${run}` }));
  assert.deepEqual(lineSegments(line, pageRuns), [
    { kind: "run", run: 4, text: "r4" },
    { kind: "space", joint: 0, text: " " },
    { kind: "run", run: 5, text: "r5" },
    { kind: "run", run: 6, text: "r6" },
  ]);
});

const { runPlace, groupOf, groupRuns } = await import(join(site, "levels.js"));

test("every run of a sample lies in exactly one line, and in one paragraph unless blank", () => {
  const doc = open("layout.pdf");
  for (let index = 0; index < doc.page_count; index++) {
    const pageRuns = doc.page(index).runs;
    const layout = doc.layout(index, default_thresholds());
    for (let run = 0; run < pageRuns.length; run++) {
      const where = `page ${index}, run ${run}`;
      const holding = layout.lines.flatMap((line, number) =>
        line.runs.includes(run) ? [number] : [],
      );
      assert.equal(holding.length, 1, where);
      const place = runPlace(layout, run);
      assert.equal(place?.line, holding[0], where);
      const paragraphs = layout.paragraphs.filter((paragraph) =>
        paragraph.lines.includes(place.line),
      );
      const blank = layout.lines[place.line].blank;
      assert.equal(paragraphs.length, blank ? 0 : 1, where);
      if (!blank) assert.ok(groupRuns(layout, "paragraphs", place.paragraph).includes(run), where);
      assert.ok(groupRuns(layout, "lines", place.line).includes(run), where);
      assert.deepEqual(groupRuns(layout, "runs", run), [run], where);
      assert.equal(groupOf(layout, "paragraphs", run), place.paragraph, where);
      assert.equal(groupOf(layout, "runs", run), run, where);
    }
  }
});

test("a run index past the end lies in no group", () => {
  const doc = open("layout.pdf");
  const layout = doc.layout(0, default_thresholds());
  const past = doc.page(0).runs.length;
  assert.equal(runPlace(layout, past), null);
  for (const level of ["runs", "lines", "paragraphs"]) {
    assert.equal(groupOf(layout, level, past), null, level);
  }
  assert.deepEqual(groupRuns(layout, "runs", past), []);
  assert.deepEqual(groupRuns(layout, "paragraphs", layout.paragraphs.length), []);
});

const { readSource, writeSource } = await import(join(site, "address.js"));

test("the address names a link before a sample, and no document without either", () => {
  assert.deepEqual(readSource(new URLSearchParams("url=https%3A%2F%2Fexample.org%2Fa.pdf")), {
    link: "https://example.org/a.pdf",
  });
  assert.deepEqual(readSource(new URLSearchParams("sample=layout.pdf&page=2")), {
    sample: "layout.pdf",
  });
  assert.deepEqual(readSource(new URLSearchParams("sample=layout.pdf&url=https%3A%2F%2Fa.pdf")), {
    link: "https://a.pdf",
  });
  assert.equal(readSource(new URLSearchParams("page=2&sample=")), null);
});

test("the address carries one document at most, and keeps the other parameters", () => {
  const params = new URLSearchParams("url=https%3A%2F%2Fexample.org%2Fa.pdf&page=3&level=runs");
  writeSource(params, { sample: "layout.pdf" });
  assert.deepEqual(
    [...params],
    [
      ["page", "3"],
      ["level", "runs"],
      ["sample", "layout.pdf"],
    ],
  );
  writeSource(params, { link: "https://example.org/b.pdf" });
  assert.equal(params.get("sample"), null);
  assert.equal(params.get("url"), "https://example.org/b.pdf");
  writeSource(params, null);
  assert.deepEqual(readSource(params), null);
  assert.equal(params.get("page"), "3");
});

test("a sample read from the address round-trips through it", () => {
  for (const name of samples) {
    const params = new URLSearchParams();
    writeSource(params, { sample: name });
    assert.deepEqual(readSource(new URLSearchParams(params.toString())), { sample: name });
  }
});

const { readLevel, writeLevel } = await import(join(site, "levels.js"));

test("the address names the level, an absent or unknown one reads as the fallback", () => {
  assert.equal(readLevel(new URLSearchParams("level=lines"), "paragraphs"), "lines");
  assert.equal(readLevel(new URLSearchParams("page=2"), "paragraphs"), "paragraphs");
  assert.equal(readLevel(new URLSearchParams("level=words"), "paragraphs"), "paragraphs");
});

test("the address carries the level only when it is not the fallback", () => {
  const params = new URLSearchParams("url=https%3A%2F%2Fexample.org%2Fa.pdf&page=3&alignment=0.8");
  writeLevel(params, "runs", "paragraphs");
  assert.equal(params.get("level"), "runs");
  writeLevel(params, "paragraphs", "paragraphs");
  assert.equal(params.get("level"), null);
  assert.deepEqual(
    [...params],
    [
      ["url", "https://example.org/a.pdf"],
      ["page", "3"],
      ["alignment", "0.8"],
    ],
  );
});

const { levelText } = await import(join(site, "levels.js"));

/** The layout sample's first page under the default thresholds: its runs and layout. */
const copiedPage = () => {
  const doc = open("layout.pdf");
  return { pageRuns: doc.page(0).runs, layout: doc.layout(0, default_thresholds()) };
};

/** A line's text as its segments read, guessed spaces included. */
const segmentText = (line, pageRuns) =>
  lineSegments(line, pageRuns)
    .map((segment) => segment.text)
    .join("");

test("the runs level copies one line per run, in layout order", () => {
  const { pageRuns, layout } = copiedPage();
  const expected = layout.paragraphs.flatMap((paragraph) =>
    paragraph.lines.flatMap((line) => layout.lines[line].runs.map((run) => pageRuns[run].text)),
  );
  assert.ok(expected.length > 1);
  assert.deepEqual(levelText(layout, pageRuns, "runs").split("\n"), expected);
});

test("the lines level copies one block per paragraph, one line per line", () => {
  const { pageRuns, layout } = copiedPage();
  const blocks = levelText(layout, pageRuns, "lines").split("\n\n");
  assert.equal(blocks.length, layout.paragraphs.length);
  blocks.forEach((block, index) => {
    const expected = layout.paragraphs[index].lines.map((line) =>
      segmentText(layout.lines[line], pageRuns),
    );
    assert.deepEqual(block.split("\n"), expected, `paragraph ${index}`);
  });
});

test("the paragraphs level copies one line per paragraph, blank lines between", () => {
  const { pageRuns, layout } = copiedPage();
  const blocks = levelText(layout, pageRuns, "paragraphs").split("\n\n");
  const lines = blocks.flatMap((block) => block.split("\n")).filter((line) => line !== "");
  assert.equal(lines.length, layout.paragraphs.length);
  for (const block of blocks) assert.ok(!block.includes("\n"), block);
});

test("a group copies as the same block of the whole page's text", () => {
  const { pageRuns, layout } = copiedPage();
  const paragraphs = levelText(layout, pageRuns, "paragraphs").split("\n\n");
  paragraphs.forEach((block, index) => {
    assert.equal(levelText(layout, pageRuns, "paragraphs", index), block, `paragraph ${index}`);
  });
  const lines = levelText(layout, pageRuns, "lines")
    .split("\n")
    .filter((line) => line !== "");
  assert.equal(lines.length, layout.lines.length);
  lines.forEach((text, index) => {
    assert.equal(levelText(layout, pageRuns, "lines", index), text, `line ${index}`);
  });
  assert.equal(levelText(layout, pageRuns, "runs", 0), pageRuns[0].text);
});

// `boundaryBefore` is imported again further down, with the measure tables.
const {
  boundaryBefore: stepBefore,
  lineParagraphs,
  previousInParagraphs,
} = await import(join(site, "levels.js"));

test("a blank line lies in no paragraph and is skipped between the lines around it", () => {
  const step = { kind: "measured", parallel: true, along: 0, below: 1.2, size: 0, failed: [] };
  const line = (runs, blank = false) => ({
    runs,
    joints: [],
    blank,
    before: { kind: "first" },
  });
  // Lines 0 and 2 form one paragraph; line 1, a lone space, lies between them.
  const layout = {
    lines: [line([0]), line([1], true), line([2])],
    paragraphs: [{ lines: [0, 2], before: { kind: "first" }, joints: [step] }],
  };
  const pageRuns = [{ text: "One" }, { text: " " }, { text: "Two" }];
  assert.deepEqual(runPlace(layout, 1), { line: 1, paragraph: null });
  assert.deepEqual(runPlace(layout, 2), { line: 2, paragraph: 0 });
  assert.equal(groupOf(layout, "paragraphs", 1), null);
  assert.equal(groupOf(layout, "lines", 1), 1);
  assert.equal(previousInParagraphs(layout, 2), 0);
  assert.equal(previousInParagraphs(layout, 0), null);
  assert.deepEqual(lineParagraphs(layout), [0, null, 0]);
  assert.equal(stepBefore(layout, "lines", 1), null);
  assert.deepEqual(stepBefore(layout, "lines", 2)?.groups, [0, 2]);
  assert.equal(levelText(layout, pageRuns, "lines"), "One\nTwo");
  assert.equal(levelText(layout, pageRuns, "paragraphs"), "One Two");
  assert.equal(levelText(layout, pageRuns, "runs"), "One\n \nTwo");
});

test("a line ending in a space joins the next without a double space", () => {
  const line = (runs) => ({ runs, joints: [] });
  const layout = {
    lines: [line([0]), line([1]), line([2])],
    paragraphs: [{ lines: [0, 1, 2] }],
  };
  const pageRuns = [{ text: "ends in a space " }, { text: "exam-" }, { text: "ple" }];
  assert.equal(levelText(layout, pageRuns, "paragraphs"), "ends in a space exam- ple");
});

const {
  THRESHOLDS,
  changedThresholds,
  readThresholds,
  rustSnippet,
  thresholdSummary,
  writeThresholds,
} = await import(join(site, "thresholds.js"));

test("the page has a slider for every threshold of livre-layout, and no other", () => {
  const fields = THRESHOLDS.map(({ field }) => field).sort();
  assert.deepEqual(fields, Object.keys(default_thresholds()).sort());
});

test("every default lies inside its slider's range", () => {
  const defaults = default_thresholds();
  for (const { field, min, max } of THRESHOLDS) {
    assert.ok(defaults[field] >= min && defaults[field] <= max, `${field}: ${defaults[field]}`);
  }
});

test("the thresholds that differ from the defaults, at the step's precision", () => {
  const defaults = default_thresholds();
  assert.deepEqual(changedThresholds(defaults, defaults), []);
  assert.deepEqual(changedThresholds({ ...defaults }, defaults), []);
  // f32 defaults read back with noise below the step: still the default.
  const noisy = { ...defaults, space_gap: defaults.space_gap + 1e-7 };
  assert.deepEqual(changedThresholds(noisy, defaults), []);
  assert.deepEqual(
    changedThresholds({ ...defaults, max_leading: 2.6, alignment_tolerance: 0.8 }, defaults),
    ["alignment_tolerance", "max_leading"],
  );
});

test("the closed thresholds' summary names the changed fields, in order, at their step", () => {
  const defaults = default_thresholds();
  assert.equal(thresholdSummary(defaults, defaults), "defaults");
  // Noise below the step is no change.
  assert.equal(
    thresholdSummary({ ...defaults, space_gap: defaults.space_gap + 1e-7 }, defaults),
    "defaults",
  );
  // Given out of order, named in `THRESHOLDS`' order, each at its step's two decimals.
  assert.equal(
    thresholdSummary({ ...defaults, size_tolerance: 0.1, max_leading: 2.4 }, defaults),
    "max leading 2.40 · size 0.10",
  );
  assert.equal(
    thresholdSummary({ ...defaults, baseline_tolerance: 1.234 }, defaults),
    "baseline 1.23",
  );
  assert.equal(thresholdSummary({ ...defaults, column_gap: 2 }, defaults), "column gap 2.00");
});

test("the address carries only the thresholds that differ, and reads them back", () => {
  const defaults = default_thresholds();
  const none = new URLSearchParams();
  writeThresholds(none, defaults, defaults);
  assert.equal(none.toString(), "");

  const one = new URLSearchParams("url=https%3A%2F%2Fexample.org%2Fa.pdf&page=3");
  const changed = { ...defaults, alignment_tolerance: 0.8 };
  writeThresholds(one, changed, defaults);
  assert.deepEqual(
    [...one],
    [
      ["url", "https://example.org/a.pdf"],
      ["page", "3"],
      ["alignment", "0.8"],
    ],
  );
  assert.deepEqual(changedThresholds(readThresholds(one, defaults), changed), []);

  // Back to its default, the parameter leaves the address.
  writeThresholds(one, defaults, defaults);
  assert.equal(one.get("alignment"), null);
  assert.equal(one.get("page"), "3");
});

test("the column gap travels in the address as `column`", () => {
  const defaults = default_thresholds();
  const params = new URLSearchParams();
  writeThresholds(params, { ...defaults, column_gap: 2.5 }, defaults);
  assert.equal(params.toString(), "column=2.5");
  assert.equal(readThresholds(params, defaults).column_gap, 2.5);
});

test("unparsable thresholds in the address are ignored, out-of-range ones clamped", () => {
  const defaults = default_thresholds();
  const leading = THRESHOLDS.find(({ param }) => param === "leading");
  const read = (search) => readThresholds(new URLSearchParams(search), defaults).max_leading;
  assert.equal(read("leading=abc"), defaults.max_leading);
  assert.equal(read("leading="), defaults.max_leading);
  assert.equal(read("leading=99"), leading.max);

  const params = new URLSearchParams("page=2&leading=99&other=x");
  const thresholds = readThresholds(params, defaults);
  assert.deepEqual(changedThresholds(thresholds, defaults), ["max_leading"]);
  writeThresholds(params, thresholds, defaults);
  assert.equal(params.get("other"), "x");
  assert.equal(params.get("leading"), "5");
});

test("the Rust snippet assigns the changed fields of Thresholds::default()", () => {
  const defaults = default_thresholds();
  assert.equal(rustSnippet(defaults, defaults), "let thresholds = Thresholds::default();");
  const snippet = rustSnippet(
    { ...defaults, max_leading: 2.6, alignment_tolerance: 0.8 },
    defaults,
  );
  assert.equal(
    snippet,
    [
      "let mut thresholds = Thresholds::default();",
      "thresholds.alignment_tolerance = 0.8;",
      "thresholds.max_leading = 2.6;",
    ].join("\n"),
  );
  const fields = [...snippet.matchAll(/^thresholds\.(\w+) = /gm)].map((match) => match[1]);
  assert.deepEqual(fields, ["alignment_tolerance", "max_leading"]);
  for (const field of fields) assert.ok(Object.hasOwn(defaults, field), field);
  // A whole value is still an f32 literal.
  assert.match(rustSnippet({ ...defaults, max_leading: 3 }, defaults), /max_leading = 3\.0;$/);
});

/** The thresholds at their defaults but `field`, at its slider's maximum. */
const atMaximum = (field) => ({
  ...default_thresholds(),
  [field]: THRESHOLDS.find((threshold) => threshold.field === field).max,
});

const guessedSpaces = (layout) =>
  layout.lines.flatMap((line) => line.joints).filter((joint) => joint.space).length;

test("on the layout sample, a tighter leading splits paragraphs", () => {
  const doc = open("layout.pdf");
  // Page 1's lines are 1.31 sizes apart and its paragraphs 1.86: the default joins both.
  const tight = doc.layout(0, { ...default_thresholds(), max_leading: 1.5 });
  const normal = doc.layout(0, default_thresholds());
  assert.ok(
    tight.paragraphs.length > normal.paragraphs.length,
    `${tight.paragraphs.length} > ${normal.paragraphs.length}`,
  );
});

test("on the layout sample, a wider space gap guesses fewer spaces", () => {
  const doc = open("layout.pdf");
  // The spaces after the list's bullets, on page 5: Typst writes the others into the text.
  const wide = guessedSpaces(doc.layout(4, atMaximum("space_gap")));
  const normal = guessedSpaces(doc.layout(4, default_thresholds()));
  assert.ok(wide < normal, `${wide} < ${normal}`);
});

test("on the layout sample, a column gap of zero breaks a line at every gap ahead", () => {
  const doc = open("layout.pdf");
  const zero = doc.layout(0, { ...default_thresholds(), column_gap: 0 });
  const normal = doc.layout(0, default_thresholds());
  assert.ok(
    zero.lines.length > normal.lines.length,
    `${zero.lines.length} > ${normal.lines.length}`,
  );
  // No joint is left ahead of its line's end, and the breaks it added fail ahead.
  for (const line of zero.lines) {
    assert.ok(line.joints.every(({ gap }) => gap.along <= 0));
  }
  assert.ok(
    zero.lines.some(({ before }) => before.kind === "measured" && before.failed.includes("ahead")),
  );
});

const { measureValues, histogramAxis, binValues, splitByCut, flips, isLineField } = await import(
  join(site, "histogram.js")
);

/** A spec of `THRESHOLDS` by field. */
const specOf = (field) => THRESHOLDS.find((spec) => spec.field === field);

const gap = (across, along) => ({ parallel: true, across, along, failed: [] });
const step = (along, below, size) => ({ parallel: true, along, below, size, failed: [] });
const point = { x: 0, y: 0 };

/**
 * Two lines over three runs, in one paragraph: runs 0 and 1 join, run 2 starts the second
 * line. `lineBefore` and `paragraphBefore` replace what precedes the second line and the
 * second paragraph, splitting the paragraph in two when the latter is given.
 */
const handLayout = ({ lineBefore, paragraphBefore } = {}) => ({
  lines: [
    {
      runs: [0, 1],
      text: "ab",
      start: point,
      end: point,
      up: point,
      before: { kind: "first" },
      joints: [{ gap: gap(0.1, -0.3), space: false }],
    },
    {
      runs: [2],
      text: "c",
      start: point,
      end: point,
      up: point,
      before: lineBefore ?? { kind: "measured", ...gap(-1.2, -5) },
      joints: [],
    },
  ],
  paragraphs: paragraphBefore
    ? [
        { lines: [0], before: { kind: "first" }, joints: [] },
        { lines: [1], before: paragraphBefore, joints: [] },
      ]
    : [{ lines: [0, 1], before: { kind: "first" }, joints: [step(-0.4, 1.3, 0.02)] }],
});

test("each threshold's histogram takes its measure from every measured boundary", () => {
  const layout = handLayout();
  assert.deepEqual(measureValues(layout, "baseline_tolerance"), [0.1, 1.2]);
  assert.deepEqual(measureValues(layout, "space_gap"), [-0.3, -5]);
  assert.deepEqual(measureValues(layout, "alignment_tolerance"), [0.4]);
  assert.deepEqual(measureValues(layout, "max_leading"), [1.3]);
  assert.deepEqual(measureValues(layout, "size_tolerance"), [0.02]);

  const measuredStep = { kind: "measured", ...step(0.2, 2.5, 0) };
  assert.deepEqual(
    measureValues(handLayout({ paragraphBefore: measuredStep }), "max_leading"),
    [2.5],
  );
});

test("unmeasurable boundaries add nothing to a histogram", () => {
  const layout = handLayout({
    lineBefore: { kind: "unmeasurable" },
    paragraphBefore: { kind: "unmeasurable" },
  });
  assert.deepEqual(measureValues(layout, "baseline_tolerance"), [0.1]);
  assert.deepEqual(measureValues(layout, "space_gap"), [-0.3]);
  for (const field of ["alignment_tolerance", "max_leading", "size_tolerance"]) {
    assert.deepEqual(measureValues(layout, field), [], field);
  }
});

test("values at the axis' ends land in its end bins, beyond it in the last", () => {
  const axis = histogramAxis(specOf("max_leading"));
  assert.deepEqual(axis, { min: 0, max: 5 });
  const values = [0, 5, 7.5, 1.31, 1.86, -2];
  const bins = binValues(values, axis, 40);
  assert.equal(bins.counts.length, 40);
  assert.equal(bins.counts[0], 2);
  assert.equal(bins.counts[39], 2);
  assert.equal(bins.below, 1);
  assert.equal(bins.above, 1);
  assert.equal(
    bins.counts.reduce((sum, count) => sum + count, 0),
    values.length,
  );
  // 1.31 and 1.86 apart, each in the bin covering it.
  assert.equal(bins.counts[Math.floor(1.31 / 0.125)], 1);
  assert.equal(bins.counts[Math.floor(1.86 / 0.125)], 1);
});

test("the counts either side of a cut are those of a direct filter", () => {
  const values = measureValues(open("layout.pdf").layout(0, default_thresholds()), "max_leading");
  for (const cut of [0, 1.31, 1.5, 2, 5]) {
    assert.deepEqual(
      splitByCut(values, cut),
      {
        under: values.filter((value) => value <= cut).length,
        over: values.filter((value) => value > cut).length,
      },
      String(cut),
    );
  }
});

test("the space gap's axis is symmetric, a step backwards left of zero", () => {
  const spec = specOf("space_gap");
  const axis = histogramAxis(spec);
  assert.deepEqual(axis, { min: -spec.max, max: spec.max });
  const bins = binValues([-0.3], axis, 40);
  const index = bins.counts.findIndex((count) => count > 0);
  // Of 40 bins from -1 to 1, the first 20 lie left of zero.
  assert.ok(index >= 0 && index < 20, String(index));
  assert.ok(binValues([0.3], axis, 40).counts.findIndex((count) => count > 0) >= 20);
});

test("the column gap's histogram counts only the gaps ahead of the line's end", () => {
  // The hand layout's gaps all step backwards: none is the column gap's to decide.
  assert.deepEqual(measureValues(handLayout(), "column_gap"), []);
  const ahead = handLayout({ lineBefore: { kind: "measured", ...gap(0, 2.4) } });
  assert.deepEqual(measureValues(ahead, "column_gap"), [2.4]);
  assert.deepEqual(histogramAxis(specOf("column_gap")), { min: 0, max: 5 });
  assert.ok(isLineField("column_gap"));
});

test("a layout against itself flips nothing", () => {
  const layout = open("layout.pdf").layout(0, default_thresholds());
  const none = { joined: 0, broken: 0 };
  assert.deepEqual(flips(layout, layout), { runs: none, lines: none });
  assert.deepEqual(flips(handLayout(), handLayout()), { runs: none, lines: none });
});

test("a tighter leading on the layout sample turns as many joins into breaks as it adds paragraphs", () => {
  const doc = open("layout.pdf");
  const normal = doc.layout(0, default_thresholds());
  const tight = doc.layout(0, { ...default_thresholds(), max_leading: 1.5 });
  const added = tight.paragraphs.length - normal.paragraphs.length;
  assert.equal(added, 6);
  const { runs, lines } = flips(normal, tight);
  assert.deepEqual(lines, { joined: 0, broken: added });
  assert.deepEqual(runs, { joined: 0, broken: 0 });
  assert.deepEqual(flips(tight, normal).lines, { joined: added, broken: 0 });
});

test("lines regrouped differently still compare by the runs either side", () => {
  // Run 2 joins the first line: the run boundary 1|2 becomes a join, and the paragraph
  // boundary 1|2 is gone, so it counts at neither level as a line-level flip.
  const split = handLayout({ paragraphBefore: { kind: "measured", ...step(0, 3, 0) } });
  const joined = {
    lines: [{ ...split.lines[0], runs: [0, 1, 2] }],
    paragraphs: [{ lines: [0], before: { kind: "first" }, joints: [] }],
  };
  assert.deepEqual(flips(split, joined), {
    runs: { joined: 1, broken: 0 },
    lines: { joined: 0, broken: 0 },
  });
});

const { measureRows, boundaryRows, boundaryLabel, breakTally, boundaryBefore, TALLY_NAMES } =
  await import(join(site, "levels.js"));

const near = (actual, expected) =>
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} ≈ ${expected}`);

test("a line step failing the leading gives four rows, one failing, 0.30 over", () => {
  const rows = measureRows({ ...step(0, 2.3, 0), failed: ["leading"] }, default_thresholds());
  assert.deepEqual(
    rows.map((row) => row.name),
    ["parallel", "|along|", "below", "size"],
  );
  const failing = rows.filter((row) => row.failed);
  assert.equal(failing.length, 1);
  const [below] = failing;
  assert.equal(below.name, "below");
  assert.equal(below.comparison, "≤");
  near(below.threshold, default_thresholds().max_leading);
  near(below.margin, 0.3);
});

test("pass and fail come from the measure's failed list, not from a comparison", () => {
  // 2.3 sizes below, yet nothing failed: the table shows what livre-layout decided.
  const rows = measureRows(step(0, 2.3, 0), default_thresholds());
  assert.ok(rows.every((row) => !row.failed));
});

test("a step failing two conditions gives a label naming both", () => {
  const label = boundaryLabel(
    { kind: "measured", ...step(0, 2.3, 0.2), failed: ["leading", "size"] },
    default_thresholds(),
  );
  assert.match(label, /below 2\.30 > 2\.00/);
  assert.match(label, /size 0\.20 > 0\.05/);
});

test("a run gap failing ahead gives a second along row, failing, 0.90 over the column gap", () => {
  const thresholds = default_thresholds();
  const rows = measureRows({ ...gap(0, 2.4), failed: ["ahead"] }, thresholds);
  assert.deepEqual(
    rows.map((row) => row.name),
    ["parallel", "|across|", "along", "along"],
  );
  const failing = rows.filter((row) => row.failed);
  assert.equal(failing.length, 1);
  const [ahead] = failing;
  assert.equal(ahead, rows[3]);
  assert.equal(ahead.comparison, "≤");
  near(ahead.threshold, thresholds.column_gap);
  near(ahead.margin, 0.9);
  assert.equal(
    boundaryLabel({ kind: "measured", ...gap(0, 2.4), failed: ["ahead"] }, thresholds),
    "along 2.40 > 1.50",
  );
});

test("a break failing ahead is tallied under ahead, after behind", () => {
  const layout = handLayout({
    lineBefore: { kind: "measured", ...gap(0, 2.4), failed: ["ahead"] },
  });
  assert.deepEqual(breakTally(layout, "runs"), [{ key: "ahead", breaks: [1] }]);
  assert.equal(TALLY_NAMES.ahead, "ahead");
});

test("an unmeasurable boundary is labelled so and has no table rows", () => {
  const boundary = { kind: "unmeasurable" };
  assert.equal(boundaryLabel(boundary, default_thresholds()), "unmeasurable");
  assert.deepEqual(boundaryRows(boundary, default_thresholds()), []);
});

test("a joint's table has no failing row", () => {
  const layout = handLayout();
  const thresholds = default_thresholds();
  for (const { gap: joint } of layout.lines.flatMap((line) => line.joints)) {
    assert.ok(measureRows(joint, thresholds).every((row) => !row.failed));
  }
  for (const joint of layout.paragraphs.flatMap((paragraph) => paragraph.joints)) {
    assert.ok(measureRows(joint, thresholds).every((row) => !row.failed));
  }
  // And on the sample, every joint of every page at its defaults.
  const doc = open("layout.pdf");
  for (let index = 0; index < doc.page_count; index++) {
    const { lines, paragraphs } = doc.layout(index, thresholds);
    const joints = [
      ...lines.flatMap((line) => line.joints.map(({ gap }) => gap)),
      ...paragraphs.flatMap((paragraph) => paragraph.joints),
    ];
    for (const joint of joints) {
      const rows = measureRows(joint, thresholds);
      assert.ok(
        rows.every((row) => !row.failed),
        `page ${index + 1}`,
      );
      assert.equal(boundaryLabel({ kind: "measured", ...joint }, thresholds), "join");
    }
  }
});

test("the layout sample's page 1 tallies every measured break, leading as often as it fails", () => {
  const layout = open("layout.pdf").layout(0, default_thresholds());
  const tally = breakTally(layout, "paragraphs");
  const befores = layout.paragraphs.map((paragraph) => paragraph.before);
  const measured = befores.filter((before) => before.kind === "measured");
  const counted = tally.reduce((sum, entry) => sum + entry.breaks.length, 0);
  assert.ok(counted >= measured.length, `${counted} >= ${measured.length}`);
  const leading = befores.filter(
    (before) => before.kind === "measured" && before.failed.includes("leading"),
  ).length;
  assert.equal(tally.find((entry) => entry.key === "leading")?.breaks.length ?? 0, leading);
  // At a tighter leading the paragraph gaps fail it too.
  const tight = open("layout.pdf").layout(0, { ...default_thresholds(), max_leading: 1.5 });
  assert.ok(breakTally(tight, "lines").find((entry) => entry.key === "leading"));
});

test("the boundary before a group is its joint inside a group, else the group's before", () => {
  const split = handLayout({
    paragraphBefore: { kind: "measured", ...step(0, 3, 0), failed: ["leading"] },
  });
  // Runs: 0|1 is a joint, 1|2 the second line's before.
  assert.deepEqual(boundaryBefore(split, "runs", 1).broken, false);
  assert.deepEqual(boundaryBefore(split, "runs", 2).groups, [1, 2]);
  assert.equal(boundaryBefore(split, "runs", 0).boundary.kind, "first");
  // Lines and paragraphs: run 2 starts the second line and the second paragraph.
  assert.equal(boundaryBefore(split, "lines", 2).broken, true);
  assert.deepEqual(boundaryBefore(split, "paragraphs", 2).groups, [0, 1]);
  assert.equal(boundaryBefore(split, "lines", 1), null);
  // In one paragraph, the line step between the two lines is a join.
  const joined = boundaryBefore(handLayout(), "lines", 2);
  assert.equal(joined.broken, false);
  assert.equal(boundaryLabel(joined.boundary, default_thresholds()), "join");
  assert.equal(boundaryBefore(handLayout(), "paragraphs", 2), null);
});

const { lineStepGeometry, runGapGeometry, boundaryGeometry } = await import(
  join(site, "break-geometry.js")
);

const vector = ([x1, y1], [x2, y2]) => ({ x: x2 - x1, y: y2 - y1 });
const dot = (a, b) => a.x * b.x + a.y * b.y;
const length = (v) => Math.hypot(v.x, v.y);

/**
 * The values a boundary's legs give, recomputed from the drawn points as livre-layout
 * computes them: the across leg on the frame's normal, `below` against it, and the along
 * leg on its advance direction, each over the frame's size.
 */
const legValues = ({ across, along, frame }) => {
  const normal = dot(vector(across.from, across.to), frame.normal) / frame.size;
  return {
    across: across.name === "below" ? -normal : normal,
    along: dot(vector(along.from, along.to), frame.advance) / frame.size,
  };
};

const upright = (y, x = 72, size = 14) => ({
  start: { x, y },
  end: { x: x + 300, y },
  up: { x: 0, y: size },
});

test("two lines 28 below at size 14 give an across leg of 28 downwards and no along leg", () => {
  const geometry = lineStepGeometry(upright(700), upright(672), { along: 0, below: 2 });
  assert.deepEqual(geometry.across.from, [72, 700]);
  assert.deepEqual(geometry.across.to, [72, 672]);
  near(length(vector(geometry.along.from, geometry.along.to)), 0);
  const values = legValues(geometry);
  near(values.across, 2);
  near(values.along, 0);
  assert.equal(geometry.across.name, "below");
  assert.equal(geometry.across.value, 2);
});

test("an indented line gives an along leg equal to the indent", () => {
  const geometry = lineStepGeometry(upright(700), upright(672, 86), { along: 1, below: 2 });
  assert.deepEqual(geometry.along.from, [72, 672]);
  assert.deepEqual(geometry.along.to, [86, 672]);
  near(legValues(geometry).along, 1);
});

test("on a page turned a quarter, the legs follow the line's own directions", () => {
  // Advancing up the page, `up` towards the left: the next line lies to the right.
  const turned = (x, y) => ({ start: { x, y }, end: { x, y: y + 300 }, up: { x: -14, y: 0 } });
  const geometry = lineStepGeometry(turned(100, 700), turned(128, 707), {
    along: 0.5,
    below: 2,
  });
  assert.deepEqual(geometry.corner, [128, 700]);
  near(geometry.frame.advance.y, 1);
  const values = legValues(geometry);
  near(values.across, 2);
  near(values.along, 0.5);
});

test("a run gap goes from the earlier run's end, in its frame", () => {
  const earlier = { ...upright(700), across: { x: 7, y: 0 } };
  const geometry = runGapGeometry(
    earlier,
    { start: { x: 375.5, y: 701.4 } },
    {
      along: 0.25,
      across: 0.1,
    },
  );
  assert.deepEqual(geometry.from, [372, 700]);
  assert.equal(geometry.across.name, "across");
  const values = legValues(geometry);
  near(values.across, 0.1);
  near(values.along, 0.25);
});

test("a line whose start and end coincide advances at a right angle to up, clockwise", () => {
  const empty = { start: { x: 72, y: 700 }, end: { x: 72, y: 700 }, up: { x: 0, y: 14 } };
  const geometry = lineStepGeometry(empty, upright(672, 86), { along: 1, below: 2 });
  near(geometry.frame.advance.x, 1);
  near(geometry.frame.advance.y, 0);
  near(legValues(geometry).along, 1);
});

test("on the layout sample's page 1, the drawn legs measure what livre-layout measured", () => {
  const doc = open("layout.pdf");
  const { runs } = doc.page(0);
  const close = (actual, expected, what) =>
    assert.ok(Math.abs(actual - expected) < 1e-3, `${what}: ${actual} ≈ ${expected}`);
  let measured = 0;
  for (const thresholds of [default_thresholds(), { ...default_thresholds(), max_leading: 1.5 }]) {
    const layout = doc.layout(0, thresholds);
    for (const level of ["runs", "lines", "paragraphs"]) {
      runs.forEach((_, run) => {
        const view = boundaryBefore(layout, level, run);
        const geometry = boundaryGeometry(layout, runs, level, run);
        if (view?.boundary.kind !== "measured") return assert.equal(geometry, null);
        measured++;
        const values = legValues(geometry);
        const what = `${level} before run ${run}`;
        close(values.along, geometry.along.value, `${what}, along`);
        close(values.across, geometry.across.value, `${what}, ${geometry.across.name}`);
        close(geometry.along.value, view.boundary.along, `${what}, along shown`);
      });
    }
  }
  assert.ok(measured > 0);
});

// End to end on the layout sample, through the built wasm and the built page modules.

const { LEVELS } = await import(join(site, "levels.js"));

/** Each of `0..count` once, as `indices` flattened. */
const eachOnce = (indices, count, what) =>
  assert.deepEqual(
    indices.flat().sort((a, b) => a - b),
    Array.from({ length: count }, (_, index) => index),
    what,
  );

/** The breaks `breakTally` should count at `level`, by failed condition, from the befores. */
const failedCounts = (layout, level) => {
  const befores = (level === "runs" ? layout.lines : layout.paragraphs).map(
    (group) => group.before,
  );
  const counts = new Map();
  befores.forEach((before, index) => {
    if (before.kind === "first") return;
    const keys = before.kind === "unmeasurable" ? ["unmeasurable"] : before.failed;
    for (const key of keys) counts.set(key, [...(counts.get(key) ?? []), index]);
  });
  return counts;
};

test("the layout sample has five pages, none with an error", () => {
  const doc = open("layout.pdf");
  assert.equal(doc.error, undefined);
  assert.equal(doc.page_count, 5);
  for (let index = 0; index < doc.page_count; index++) {
    assert.equal(doc.page(index).error, null, `page ${index + 1}`);
  }
});

test("every page of the layout sample holds together at the default thresholds", () => {
  const doc = open("layout.pdf");
  const thresholds = default_thresholds();
  for (let index = 0; index < doc.page_count; index++) {
    const where = `page ${index + 1}`;
    const { runs: pageRuns } = doc.page(index);
    const layout = doc.layout(index, thresholds);

    eachOnce(
      layout.lines.map((line) => line.runs),
      pageRuns.length,
      `${where}: runs`,
    );
    eachOnce(
      layout.paragraphs.map((paragraph) => paragraph.lines),
      layout.lines.length,
      `${where}: lines`,
    );
    for (const line of layout.lines) {
      assert.equal(line.joints.length, line.runs.length - 1, `${where}: a line's joints`);
    }
    for (const paragraph of layout.paragraphs) {
      assert.equal(
        paragraph.joints.length,
        paragraph.lines.length - 1,
        `${where}: a paragraph's joints`,
      );
    }

    for (const [number, line] of layout.lines.entries()) {
      const text = lineSegments(line, pageRuns)
        .map((segment) => segment.text)
        .join("");
      assert.equal(text, line.text, `${where}, line ${number}`);
    }

    const shapes = layoutShapes(layout, identity);
    layout.paragraphs.forEach((paragraph, number) => {
      const { x, y, width, height } = shapes.paragraphs[number];
      for (const [cx, cy] of paragraph.lines.flatMap((line) => shapes.lines[line])) {
        assert.ok(cx >= x && cx <= x + width, `${where}, paragraph ${number}: x ${cx}`);
        assert.ok(cy >= y && cy <= y + height, `${where}, paragraph ${number}: y ${cy}`);
      }
    });

    for (const level of LEVELS) {
      const tally = breakTally(layout, level);
      assert.deepEqual(
        new Map(tally.map(({ key, breaks }) => [key, breaks])),
        failedCounts(layout, level),
        `${where}, ${level}`,
      );
    }
  }
});

test("on the layout sample's page 1, the heading breaks from the prose on size", () => {
  const { paragraphs } = open("layout.pdf").layout(0, default_thresholds());
  assert.equal(paragraphs.length, 2);
  assert.deepEqual(paragraphs[1].before.failed, ["size"]);
});

test("on the layout sample's page 2, the indented paragraphs break on alignment only", () => {
  const { paragraphs } = open("layout.pdf").layout(1, default_thresholds());
  // The first is the heading's and the second the heading's break: the prose's follow.
  const prose = paragraphs.slice(2).map((paragraph) => paragraph.before);
  assert.ok(prose.length > 0);
  for (const before of prose) assert.deepEqual(before.failed, ["alignment"]);
});

test("on the layout sample's page 3, each centred line is a paragraph of its own", () => {
  const { lines, paragraphs } = open("layout.pdf").layout(2, default_thresholds());
  const centred = ["Ceci tuera cela.", "Le livre tuera", "Elle fut d’abord alphabet."];
  for (const start of centred) {
    const line = lines.findIndex((candidate) => candidate.text.startsWith(start));
    assert.ok(line >= 0, start);
    const holding = paragraphs.filter((paragraph) => paragraph.lines.includes(line));
    assert.deepEqual(
      holding.map((paragraph) => paragraph.lines),
      [[line]],
      start,
    );
  }
});

test("thresholds through the address group the sample as the thresholds themselves", () => {
  const doc = open("layout.pdf");
  const defaults = default_thresholds();
  const changed = {
    ...defaults,
    space_gap: 0.35,
    alignment_tolerance: 0.8,
    max_leading: 1.5,
    size_tolerance: 0.1,
  };
  const params = new URLSearchParams("page=2");
  writeThresholds(params, changed, defaults);
  const read = readThresholds(new URLSearchParams(params.toString()), defaults);
  for (let index = 0; index < doc.page_count; index++) {
    assert.deepEqual(doc.layout(index, read), doc.layout(index, changed), `page ${index + 1}`);
  }
  // The change is seen: page 1 splits at the tighter leading.
  assert.ok(doc.layout(0, read).paragraphs.length > doc.layout(0, defaults).paragraphs.length);
});

const { PANEL_MIN, clampPanel, parsePrefs } = await import(join(site, "prefs.js"));

test("unreadable prefs read as none", () => {
  for (const raw of [null, "", "{", "3", '"wide"', "[360]", "null", '{"panelWidth":"360"}']) {
    assert.deepEqual(parsePrefs(raw), {}, String(raw));
  }
});

test("stored prefs read back as they were saved", () => {
  const prefs = { panelWidth: 420 };
  assert.deepEqual(parsePrefs(JSON.stringify(prefs)), prefs);
});

test("the panel is never narrower than its minimum", () => {
  assert.equal(PANEL_MIN, 260);
  assert.equal(clampPanel(100, 1360), 260);
});

test("the panel is never wider than 65% of the window", () => {
  assert.equal(clampPanel(1200, 1360), 1360 * 0.65);
  assert.equal(clampPanel(400, 1360), 400);
});

test("in a window too narrow for both bounds, the minimum wins", () => {
  assert.equal(clampPanel(300, 300), 260);
});

const { gapTargets, GAP_MIN } = await import(join(site, "levels.js"));

/** The layout sample's first page as drawn: user space flipped and scaled, as pdf.js maps it. */
const gapPage = () => {
  const doc = open("layout.pdf");
  return {
    pageRuns: doc.page(0).runs,
    layout: doc.layout(0, default_thresholds()),
    toViewport: (x, y) => [1.5 * x, 1.5 * (842 - y)],
  };
};

/** The lengths of a gap target's two sides: across the gap, then along it, or the reverse. */
const sides = ([a, b, , d]) => [
  Math.hypot(b[0] - a[0], b[1] - a[1]),
  Math.hypot(d[0] - a[0], d[1] - a[1]),
];

/** How deep two upright rectangles, given as corner lists, overlap: zero when they do not. */
const overlapDepth = (corners, { x, y, width, height }) => {
  const xs = corners.map(([px]) => px);
  const ys = corners.map(([, py]) => py);
  const across = Math.min(Math.max(...xs), x + width) - Math.max(Math.min(...xs), x);
  const down = Math.min(Math.max(...ys), y + height) - Math.max(Math.min(...ys), y);
  return across > 0 && down > 0 ? Math.min(across, down) : 0;
};

test("at the paragraphs level, a gap target stands for a paragraph's boundary and lies between", () => {
  const { pageRuns, layout, toViewport } = gapPage();
  const targets = gapTargets(layout, pageRuns, "paragraphs", toViewport);
  assert.ok(targets.length > 0);
  const starts = layout.paragraphs.map(({ lines }) => layout.lines[lines[0]]?.runs[0]);
  const { paragraphs } = layoutShapes(layout, toViewport);
  for (const { run, shape } of targets) {
    assert.ok(starts.includes(run), `run ${run}`);
    assert.ok(boundaryBefore(layout, "paragraphs", run)?.groups, `run ${run}`);
    for (const [index, rect] of paragraphs.entries()) {
      assert.ok(overlapDepth(shape, rect) <= GAP_MIN + 1e-9, `run ${run}, paragraph ${index}`);
    }
  }
});

test("at the lines level, consecutive lines of a paragraph have a gap target between them", () => {
  const { pageRuns, layout, toViewport } = gapPage();
  const runs = new Set(gapTargets(layout, pageRuns, "lines", toViewport).map(({ run }) => run));
  const inner = layout.paragraphs.flatMap(({ lines }) =>
    lines.slice(1).map((line) => layout.lines[line].runs[0]),
  );
  assert.ok(inner.length > 0);
  for (const run of inner) assert.ok(runs.has(run), `run ${run}`);
});

test("every gap target is at least the minimum thick, at every level", () => {
  const { pageRuns, layout, toViewport } = gapPage();
  for (const level of LEVELS) {
    const targets = gapTargets(layout, pageRuns, level, toViewport);
    assert.ok(targets.length > 0, level);
    for (const { run, shape } of targets) {
      assert.equal(shape.length, 4);
      for (const side of sides(shape)) assert.ok(side >= GAP_MIN - 1e-9, `${level} ${run}`);
    }
  }
});

const { pinchZoom, doubleTapZoom } = await import(join(site, "gestures.js"));

test("a pinch scales the zoom with the distance between the fingers", () => {
  assert.equal(pinchZoom(1.5, 100, 200), 3);
  assert.equal(pinchZoom(1.5, 100, 100), 1.5);
});

test("a pinch from two fingers on one point keeps the zoom", () => {
  assert.equal(pinchZoom(1.5, 0, 80), 1.5);
});

test("a double tap toggles fit-to-width and 2×", () => {
  assert.equal(doubleTapZoom(1), 2);
  assert.equal(doubleTapZoom(2), 1);
  assert.equal(doubleTapZoom(1.5), 1);
});
