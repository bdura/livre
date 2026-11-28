# The flake's formatter: treefmt running alejandra on Nix files and rustfmt on
# Rust files. treefmt walks only the files git knows about, so `nix fmt`
# formats the whole repository and leaves `.worktrees` alone. The `formatting`
# check runs the same configuration.
{
  pkgs,
  # A toolchain with `rustfmt`, from `toolchain.nix`.
  toolchain,
}: let
  # Plain rustfmt does not read the edition from the manifest.
  inherit ((pkgs.lib.importTOML ../Cargo.toml).workspace.package) edition;
in
  pkgs.treefmt.withConfig {
    runtimeInputs = [pkgs.alejandra toolchain];
    settings = {
      on-unmatched = "debug";
      tree-root-file = "flake.nix";
      formatter.alejandra = {
        command = "alejandra";
        options = ["--quiet"];
        includes = ["*.nix"];
      };
      formatter.rustfmt = {
        command = "rustfmt";
        options = ["--edition" edition];
        includes = ["*.rs"];
      };
    };
  }
