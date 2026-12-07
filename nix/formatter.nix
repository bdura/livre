# The flake's formatter: treefmt running alejandra on Nix, rustfmt on Rust,
# taplo on TOML, rumdl then reflow on Markdown, prettier on the demo's
# TypeScript, JavaScript, JSON, HTML and CSS and on the YAML workflows,
# typstyle on the Typst source of the layout sample, and ruff on the Python
# package and its stub. treefmt walks only the files git knows about, so
# `nix fmt` formats the whole repository and leaves `.worktrees` alone.
# The `formatting` check runs the same configuration.
#
# Left alone: the changelogs, which release-plz writes, and the files that are
# data rather than source (PDFs, AFM metrics, the glyph list and the tables
# built from them, `Cargo.lock`, the trybuild `.stderr` snapshots).
{
  pkgs,
  # A toolchain with `rustfmt`, from `toolchain.nix`.
  toolchain,
}: let
  # Plain rustfmt does not read the edition from the manifest.
  inherit ((pkgs.lib.importTOML ../Cargo.toml).workspace.package) edition;

  reflow = import ./tools/reflow.nix {inherit pkgs;};
in
  pkgs.treefmt.withConfig {
    runtimeInputs = [pkgs.alejandra toolchain pkgs.taplo pkgs.rumdl reflow pkgs.prettier pkgs.typstyle pkgs.ruff];
    settings = {
      on-unmatched = "debug";
      tree-root-file = "flake.nix";
      excludes = ["**/CHANGELOG.md"];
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
      formatter.taplo = {
        command = "taplo";
        options = ["fmt"];
        includes = ["*.toml"];
      };
      # On Markdown, rumdl applies its fixes before reflow rewraps the prose.
      formatter.rumdl = {
        command = "rumdl";
        options = ["fmt" "--silent"];
        includes = ["*.md"];
        priority = 1;
      };
      formatter.reflow = {
        command = "reflow";
        includes = ["*.md"];
        priority = 2;
      };
      # Reads `.prettierrc.toml`.
      formatter.prettier = {
        command = "prettier";
        options = ["--write"];
        includes = ["*.ts" "*.mjs" "*.json" "*.html" "*.css" "*.yml"];
      };
      formatter.typstyle = {
        command = "typstyle";
        options = ["--inplace"];
        includes = ["*.typ"];
      };
      # Reads `python/pyproject.toml`.
      formatter.ruff = {
        command = "ruff";
        options = ["format"];
        includes = ["*.py" "*.pyi"];
      };
    };
  }
