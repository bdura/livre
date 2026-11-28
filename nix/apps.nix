# The flake's apps: `demo` serves the browser demo locally, `fixtures` writes
# the generated fixtures into the tree.
{
  pkgs,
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
}
