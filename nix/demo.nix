# The browser demo as a static site: the page from `demo/` with its stylesheet
# compiled by the Tailwind CLI and its scripts by `tsc`, livre compiled to
# wasm32 with its wasm-bindgen glue in `pkg/`, the test PDFs and the layout
# sample in `fixtures/`, the banner and the favicon from `assets/`, and a
# `version.json` the inspector footer reads.
{
  pkgs,
  craneLib,
  # The cargo sources, from `source.nix`.
  src,
  # The layout sample, from `layout-sample.nix`.
  layoutSample,
  # The commit the site is built from, shown in the footer.
  rev,
}: let
  inherit (pkgs) lib;
  fs = lib.fileset;
  root = ../.;

  inherit (craneLib.crateNameFromCargoToml {cargoToml = root + "/crates/livre/Cargo.toml";}) version;

  wasmArgs = {
    inherit src version;
    pname = "livre-wasm";
    strictDeps = true;
    CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
    cargoExtraArgs = "--locked -p livre-wasm";
    doCheck = false;
  };

  # Its own `cargoArtifacts`: the `livre-wasm32` check only type-checks, so its
  # dependency artifacts hold no code to link.
  wasm = craneLib.buildPackage (
    wasmArgs
    // {
      cargoArtifacts = craneLib.buildDepsOnly wasmArgs;
    }
  );
  # Kept apart from the cargo sources: editing the page rebuilds only the site.
  page = fs.toSource {
    root = root + "/demo";
    # `pkg/` and `style.css` hold local builds when the tree is used as a path; local
    # `.js` builds are left out by extension.
    fileset =
      fs.difference
      (fs.fileFilter (file: lib.any file.hasExt ["html" "ts" "css"] || file.name == "tsconfig.json") (root + "/demo"))
      (fs.unions [
        (fs.maybeMissing (root + "/demo/pkg"))
        (fs.maybeMissing (root + "/demo/style.css"))
      ]);
  };

  versionJson = builtins.toJSON {
    inherit version;
    commit = rev;
  };
in
  pkgs.runCommand "livre-demo" {
    nativeBuildInputs = [pkgs.wasm-bindgen-cli pkgs.tailwindcss_4 pkgs.typescript];
    passAsFile = ["versionJson"];
    inherit versionJson;
    # Pages serves the output as-is: a store path inside it would dangle.
    allowedReferences = [];
  } ''
    # The page is type-checked against the wasm bindings' declarations: put them beside it.
    cp -r ${page} page
    chmod -R u+w page
    wasm-bindgen --target web --out-dir page/pkg ${wasm}/lib/livre_wasm.wasm
    # A type error fails the build, and so `nix flake check`.
    tsc -p page

    mkdir -p $out/fixtures
    cp -r page/pkg page/*.html page/*.js $out/
    # Scans the page's markup and scripts, per the `@source` lines of `tailwind.css`.
    tailwindcss --minify -i page/tailwind.css -o $out/style.css
    for pdf in text.pdf text-xref-stream.pdf font-before-bt.pdf kerned.pdf encodings.pdf composite.pdf text-aes-128.pdf; do
      cp ${src}/crates/livre/tests/resources/$pdf $out/fixtures/
    done
    cp ${layoutSample}/layout.pdf $out/fixtures/layout.pdf
    cp $versionJsonPath $out/version.json
    # The banner follows the colour scheme, as the page does.
    cp ${root + "/assets/banner.svg"} $out/banner.svg
    cp ${root + "/assets/favicon.svg"} $out/favicon.svg

    # Smoke check: a broken site fails the build, and so `nix flake check`.
    test -s $out/pkg/livre_wasm_bg.wasm
    test -s $out/index.html
    test -s $out/app.js
    test -s $out/favicon.svg
    test -s $out/fixtures/layout.pdf
    grep -q 'layer-chip' $out/style.css
    grep -q '"version"' $out/version.json
  ''
