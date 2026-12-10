# The flake's checks, as crane derivations over one shared `cargoArtifacts`.
#
# `clippy`, `test` and `doctest` inherit `cargoArtifacts` and pass the same
# `cargoExtraArgs`: a check selecting other packages or features would
# recompile, inside itself, every dependency whose features change. The Python
# wheel inherits it too and selects only the binding: it recompiles PyO3, and
# what else changes features. `livre-wasm32` builds its own `cargoArtifacts`:
# dependencies compiled for the host are useless to another target.
{
  pkgs,
  # The arguments every cargo derivation shares, from `flake.nix`.
  commonArgs,
  # The workspace's dependencies, compiled once from `commonArgs`.
  cargoArtifacts,
  # The Python wheel and its test environments, from `python.nix`.
  python,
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
    formatted = ["nix" "rs" "toml" "md" "ts" "mjs" "json" "html" "css" "yml" "typ" "py" "pyi"];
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

  # The Python wheel builds, and pytest passes against it, installed, on the
  # `abi3` floor and on the newest Python.
  python-wheel = python.wheel;
  python-test-floor = python.test pkgs.python311;
  python-test-latest = python.test pkgs.python3;

  # ruff reads its rules from `python/pyproject.toml`; the store copy is read-only.
  python-lint = pkgs.runCommand "livre-python-lint" {} ''
    cd ${python.source}
    ${pkgs.lib.getExe pkgs.ruff} check --no-cache
    touch $out
  '';

  # `ty` over the stub and the tests. It reads the stub from the source tree and
  # needs no compiled module; pytest is there for the tests' imports. A warning
  # fails the check, so that a stale `ty: ignore` does.
  python-types = let
    env = pkgs.python3.withPackages (ps: [ps.pytest]);
  in
    pkgs.runCommand "livre-python-types" {} ''
      cd ${python.source}
      ${pkgs.lib.getExe pkgs.ty} check --python ${env} --no-progress --error-on-warning
      touch $out
    '';

  # The hand-written stub against the module the wheel compiled. stubtest ships
  # inside mypy, which is here for it alone: `ty` does the type checking.
  python-stubs = let
    env = pkgs.python3.withPackages (ps: [ps.mypy]);
  in
    pkgs.runCommand "livre-python-stubs" {} ''
      ${env.interpreter} -m zipfile -e ${python.wheel}/*.whl site
      export PYTHONPATH="$NIX_BUILD_TOP/site"
      ${env.interpreter} -m mypy.stubtest livre
      touch $out
    '';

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
