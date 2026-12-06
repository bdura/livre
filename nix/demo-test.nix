# Tests the built demo under Node: the samples its menu offers and their descriptions, its
# wasm bindings on each, the run geometry, levels, the copied text, gap targets,
# thresholds, histograms, break tables and geometry, prefs, gestures, and the layout
# sample grouped end to end. `demo.nix` only checks that the site builds and type-checks.
{
  pkgs,
  # `packages.demo`.
  demo,
}:
pkgs.runCommand "livre-demo-test" {
  nativeBuildInputs = [pkgs.nodejs];
  DEMO_SITE = demo;
} ''
  node --test ${../demo/test/site.test.mjs}
  touch $out
''
