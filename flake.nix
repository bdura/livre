{
  description = "Livre's reproducible development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs = {
    self,
    nixpkgs,
    rust-overlay,
    crane,
  }: let
    systems = [
      "x86_64-linux"
      "aarch64-linux"
      "aarch64-darwin"
    ];

    # What the outputs share on one system.
    perSystem = system: let
      pkgs = import nixpkgs {
        inherit system;
        overlays = [(import rust-overlay)];
      };

      toolchain = import ./nix/toolchain.nix {inherit pkgs;};

      craneLib = (crane.mkLib pkgs).overrideToolchain (_: toolchain.stable);

      src = import ./nix/source.nix {
        inherit (pkgs) lib;
        inherit craneLib;
      };

      # The root manifest is a virtual workspace: the derivations take their
      # name from the main crate.
      commonArgs = {
        inherit src;
        inherit (craneLib.crateNameFromCargoToml {cargoToml = ./crates/livre/Cargo.toml;}) pname version;
        strictDeps = true;
        cargoExtraArgs = "--locked --workspace --all-features";
        # The build script of `pyo3-ffi`, pulled in by the Python bindings, fails
        # without an interpreter of at least their `abi3` floor, 3.11. Every
        # derivation sharing these arguments, the MSRV ones included, builds the
        # whole workspace.
        nativeBuildInputs = [pkgs.python3];
      };

      # Shared by the cargo checks and the Python wheel.
      cargoArtifacts = craneLib.buildDepsOnly commonArgs;

      # The demo offers it, the tests read it: built once for both.
      layoutSample = import ./nix/layout-sample.nix {inherit pkgs;};
    in {
      inherit pkgs toolchain craneLib src commonArgs cargoArtifacts layoutSample;

      python = import ./nix/python.nix {
        inherit pkgs craneLib commonArgs cargoArtifacts;
      };

      craneLibMsrv = (crane.mkLib pkgs).overrideToolchain (_: toolchain.msrv);

      fixtures = import ./nix/fixtures.nix {inherit pkgs;};

      corpus = import ./nix/corpus.nix {inherit pkgs;};

      pyPdfFeatures = import ./nix/py-pdf-features.nix {inherit pkgs;};

      formatter = import ./nix/formatter.nix {
        inherit pkgs;
        toolchain = toolchain.stable;
      };

      demo = import ./nix/demo.nix {
        inherit pkgs craneLib src layoutSample;
        rev = self.rev or self.dirtyRev or "unknown";
      };
    };

    # Built once, so every output of a system shares one evaluation.
    bySystem = nixpkgs.lib.genAttrs systems perSystem;

    forAllSystems = f: builtins.mapAttrs (_: f) bySystem;
  in {
    # `nix flake check` runs these; so does CI.
    checks = forAllSystems (import ./nix/checks.nix);

    packages = forAllSystems ({
      demo,
      corpus,
      python,
      ...
    }: {
      # The browser demo, deployed to GitHub Pages.
      inherit demo;

      # The Python package, as an `abi3` wheel for this system.
      python-wheel = python.wheel;

      # The extraction benchmark's documents, fetched by hash from `nix/corpus.toml`.
      bench-corpus = corpus;
    });

    apps = forAllSystems (import ./nix/apps.nix);

    formatter = forAllSystems ({formatter, ...}: formatter);

    devShells = forAllSystems ({
      pkgs,
      toolchain,
      corpus,
      pyPdfFeatures,
      layoutSample,
      ...
    }: {
      default = pkgs.mkShell {
        packages = [
          toolchain.stable
          pkgs.prek
          # The browser demo's crate pins `wasm-bindgen` to this version.
          pkgs.wasm-bindgen-cli
          # Compiles the demo page's `tailwind.css` into `style.css`.
          pkgs.tailwindcss_4
          # Compiles the demo page's `.ts` files, run as `tsc -p demo`.
          pkgs.typescript
          pkgs.alejandra
          pkgs.nixd
          pkgs.gh
          # The Python bindings' `abi3` floor, 3.11, is above the macOS system
          # Python; pytest runs their tests, and mypy is there for its
          # `stubtest`, run as `python -m mypy.stubtest livre`.
          (pkgs.python3.withPackages (ps: [ps.pytest ps.mypy]))
          # Formats and lints the Python package.
          pkgs.ruff
          # Type-checks the stub and the tests, run as `ty check` from `python/`.
          pkgs.ty
          # Builds the Python bindings, run as `maturin develop` from `python/`.
          pkgs.maturin
        ];

        RUST_BACKTRACE = "1";
        # The directory of PDFs the extraction benchmark (`crates/livre/benches/`) reads.
        LIVRE_BENCH_CORPUS = "${corpus}";
        # The directory of py-pdf feature PDFs the `livre-layout` tests read.
        LIVRE_PY_PDF_FEATURES = "${pyPdfFeatures}";
        # The layout sample the `livre-layout` tests read.
        LIVRE_LAYOUT_SAMPLE = "${layoutSample}/layout.pdf";
      };
    });
  };
}
