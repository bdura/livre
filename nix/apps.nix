# The flake's apps: `demo` serves the browser demo locally, `fixtures` writes
# the generated fixtures into the tree, `release-plz` is what the release
# workflow runs.
{
  pkgs,
  # The Rust toolchains, from `toolchain.nix`.
  toolchain,
  # `packages.demo`, from `demo.nix`.
  demo,
  # The generated fixtures, from `fixtures.nix`.
  fixtures,
  ...
}: let
  app = drv: {
    type = "app";
    program = pkgs.lib.getExe drv;
  };
in {
  # Extra arguments go to static-web-server.
  demo = app (pkgs.writeShellApplication {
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

  # Run from the repository root.
  fixtures = app (pkgs.writeShellApplication {
    name = "fixtures";
    text = ''
      for dir in ${fixtures}/*/; do
        dest=crates/$(basename "$dir")/tests/resources
        if [ ! -d "$dest" ]; then
          echo "fixtures: $dest not found; run from the repository root" >&2
          exit 1
        fi
        for pdf in "$dir"*.pdf; do
          name=$(basename "$pdf")
          cp "$pdf" "$dest/$name"
          # Copies of store paths are read-only.
          chmod u+w "$dest/$name"
        done
      done
    '';
  });

  # release-plz with what it calls. `cargo publish` verifies each crate by
  # building it, so it builds with the toolchain of the checks; the linker is
  # the caller's.
  release-plz = app (pkgs.writeShellApplication {
    name = "release-plz";
    runtimeInputs = [
      toolchain.stable
      pkgs.git
      # Tells `release-pr` whether the public API broke, to pick the next version.
      pkgs.cargo-semver-checks
    ];
    text = ''
      exec ${pkgs.lib.getExe pkgs.release-plz} "$@"
    '';
  });
}
