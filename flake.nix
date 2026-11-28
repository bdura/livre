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

      toolchain = import ./nix/toolchain.nix pkgs;

      craneLib = (crane.mkLib pkgs).overrideToolchain (_: toolchain.stable);

      src = import ./nix/source.nix {
        inherit (pkgs) lib;
        inherit craneLib;
      };
    in {
      inherit pkgs toolchain craneLib src;

      craneLibMsrv = (crane.mkLib pkgs).overrideToolchain (_: toolchain.msrv);

      fixtures = import ./nix/fixtures.nix pkgs;

      corpus = import ./nix/corpus.nix pkgs;

      formatter = import ./nix/formatter.nix {
        inherit pkgs;
        toolchain = toolchain.stable;
      };

      demo = import ./nix/demo.nix {
        inherit pkgs craneLib src;
        rev = self.rev or self.dirtyRev or "unknown";
      };
    };

    # Built once, so every output of a system shares one evaluation.
    bySystem = nixpkgs.lib.genAttrs systems perSystem;

    forAllSystems = f: builtins.mapAttrs (_: f) bySystem;
  in {
    # `nix flake check` runs these; so does CI.
    checks = forAllSystems ({
      pkgs,
      fixtures,
      corpus,
      craneLib,
      craneLibMsrv,
      src,
      demo,
      formatter,
      ...
    }:
      import ./nix/checks.nix {
        inherit pkgs fixtures corpus craneLib craneLibMsrv src formatter;
      }
      // {
        inherit demo;
        demo-test = import ./nix/demo-test.nix {inherit pkgs demo;};
      });

    packages = forAllSystems ({
      demo,
      corpus,
      ...
    }: {
      # The browser demo, deployed to GitHub Pages.
      inherit demo;

      # The extraction benchmark's documents, fetched by hash from `nix/corpus.toml`.
      bench-corpus = corpus;
    });

    apps = forAllSystems ({
      pkgs,
      demo,
      fixtures,
      ...
    }: {
      # Serves the built demo locally; extra arguments go to static-web-server.
      demo = {
        type = "app";
        program = pkgs.lib.getExe (pkgs.writeShellApplication {
          name = "demo";
          runtimeInputs = [pkgs.static-web-server];
          text = ''
            port=''${PORT:-8000}
            echo "Serving the livre demo on http://localhost:$port"
            # Without `--cache-control-headers false`, the browser keeps `app.js` and the
            # wasm bindings for up to a year: their names do not change between builds.
            exec static-web-server --root ${demo} --host 127.0.0.1 --port "$port" \
              --cache-control-headers false "$@"
          '';
        });
      };

      # Writes the generated fixtures into the tree; run from the repository root.
      fixtures = {
        type = "app";
        program = pkgs.lib.getExe (pkgs.writeShellApplication {
          name = "fixtures";
          text = ''
            dest=crates/livre/tests/resources
            if [ ! -d "$dest" ]; then
              echo "fixtures: $dest not found; run from the repository root" >&2
              exit 1
            fi
            for pdf in ${fixtures}/*.pdf; do
              name=$(basename "$pdf")
              cp "$pdf" "$dest/$name"
              # Copies of store paths are read-only.
              chmod u+w "$dest/$name"
            done
          '';
        });
      };
    });

    formatter = forAllSystems ({formatter, ...}: formatter);

    devShells = forAllSystems ({
      pkgs,
      toolchain,
      corpus,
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
        ];

        RUST_BACKTRACE = "1";
        # The directory of PDFs the extraction benchmark (`crates/livre/benches/`) reads.
        LIVRE_BENCH_CORPUS = "${corpus}";
      };
    });
  };
}
