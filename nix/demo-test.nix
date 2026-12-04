# Tests the built demo under Node: its wasm bindings on the samples its page offers, the
# run geometry, levels, thresholds, histograms and break geometry, and the layout sample
# grouped end to end. `demo.nix` only checks that the site builds and type-checks.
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
