# The flake's checks, as crane derivations over one shared `cargoArtifacts`.
#
# Every check that inherits `cargoArtifacts` passes the same `cargoExtraArgs`:
# a check selecting other packages or features would recompile, inside itself,
# every dependency whose features change. `livre-wasm32` builds its own
# `cargoArtifacts`: dependencies compiled for the host are useless to another
# target.
{
  pkgs,
  fixtures,
  # The extraction benchmark's documents, from `corpus.nix`.
  corpus,
  # The py-pdf feature PDFs, from `py-pdf-features.nix`.
  pyPdfFeatures,
  # The layout sample, from `layout-sample.nix`.
  layoutSample,
  craneLib,
  craneLibMsrv,
  # The cargo sources, from `source.nix`.
  src,
  # The flake's formatter, from `formatter.nix`.
  formatter,
  # `packages.demo`, from `demo.nix`.
  demo,
  ...
}: let
  root = ../.;

  # The root manifest is a virtual workspace: the derivations take their name
  # from the main crate.
  commonArgs = {
    inherit src;
    inherit (craneLib.crateNameFromCargoToml {cargoToml = root + "/crates/livre/Cargo.toml";}) pname version;
    strictDeps = true;
    cargoExtraArgs = "--locked --workspace --all-features";
    # The build script of `pyo3-ffi`, pulled in by the Python bindings, fails
    # without an interpreter of at least their `abi3` floor, 3.11. Every
    # derivation sharing these arguments, the MSRV ones included, builds the
    # whole workspace.
    nativeBuildInputs = [pkgs.python3];
  };

  cargoArtifacts = craneLib.buildDepsOnly commonArgs;

  # The MSRV covers the libraries, not the dev-dependencies, so neither
  # derivation compiles test targets.
  msrvArgs =
    commonArgs
    // {
      doCheck = false;
    };

  # Only the library: the dev-dependencies need not compile for the browser.
  wasm32Args =
    commonArgs
    // {
      pname = "${commonArgs.pname}-wasm32";
      CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
      cargoExtraArgs = "--locked -p livre -p livre-layout -p livre-wasm";
      doCheck = false;
    };
in {
  # The files `formatter.nix` covers are as `nix fmt` leaves them. treefmt walks
  # the file system: the copy has no `.git`.
  formatting = let
    fs = pkgs.lib.fileset;
    formatted = ["nix" "rs" "toml" "md" "ts" "mjs" "json" "html" "css" "yml" "typ"];
    source = fs.toSource {
      inherit root;
      fileset = fs.unions [
        (fs.fileFilter (file: pkgs.lib.any file.hasExt formatted) root)
        (root + "/.prettierrc.toml")
      ];
    };
  in
    pkgs.runCommand "livre-formatting" {} ''
      cp -r ${source} source
      chmod -R u+w source
      cd source
      ${pkgs.lib.getExe formatter} --ci --walk filesystem
      touch $out
    '';

  clippy = craneLib.cargoClippy (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoClippyExtraArgs = "--all-targets -- --deny warnings";
    }
  );

  test = craneLib.cargoTest (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "--all-targets -- --include-ignored";
      # The bench targets read the corpus: each checks every document once.
      LIVRE_BENCH_CORPUS = "${corpus}";
      # The fixtures of the `livre-layout` tests.
      LIVRE_PY_PDF_FEATURES = "${pyPdfFeatures}";
      LIVRE_LAYOUT_SAMPLE = "${layoutSample}/layout.pdf";
    }
  );

  # `--all-targets` leaves doctests out: rust-lang/cargo#6669.
  doctest = craneLib.cargoDocTest (commonArgs // {inherit cargoArtifacts;});

  # The committed generated fixtures are what `nix/fixtures.nix` produces.
  fixtures = pkgs.runCommand "livre-fixtures-check" {} ''
    status=0
    for dir in ${fixtures}/*/; do
      crate=$(basename "$dir")
      for pdf in "$dir"*.pdf; do
        name=$(basename "$pdf")
        if ! cmp "$pdf" "${src}/crates/$crate/tests/resources/$name"; then
          echo "$crate/$name is out of date: run \`nix run .#fixtures\`" >&2
          status=1
        fi
      done
    done
    [ "$status" -eq 0 ]
    touch $out
  '';

  msrv = craneLibMsrv.cargoBuild (
    msrvArgs
    // {
      cargoArtifacts = craneLibMsrv.buildDepsOnly msrvArgs;
    }
  );

  # The demo site builds, and its wasm bindings run under Node.
  inherit demo;
  demo-test = import ./demo-test.nix {inherit pkgs demo;};

  # livre, livre-layout and the wasm glue compile for the browser.
  livre-wasm32 = craneLib.mkCargoDerivation (
    wasm32Args
    // {
      cargoArtifacts = craneLib.buildDepsOnly (
        wasm32Args // {cargoCheckCommand = "cargo check --release";}
      );
      buildPhaseCargoCommand = "cargo check --release $cargoExtraArgs";
    }
  );
}
