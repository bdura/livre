# The Python package: an `abi3` wheel built by maturin over the shared
# `cargoArtifacts`, and the pytest run against it, installed, on a given Python.
# `source` is the package and its tests, for the static checks.
{
  pkgs,
  craneLib,
  # The arguments every cargo derivation shares, from `flake.nix`.
  commonArgs,
  # The workspace's dependencies, compiled once from `commonArgs`.
  cargoArtifacts,
}: let
  inherit (pkgs) lib;
  fs = lib.fileset;
  root = ../.;

  # Kept apart from the cargo sources, so that a Python edit rebuilds no cargo
  # check, and from the tests, so that a test edit does not rebuild the wheel.
  # Local `maturin develop` builds and bytecode are left out by extension.
  packageFiles = fs.unions [
    (root + "/python/pyproject.toml")
    # The wheel's long description.
    (root + "/python/README.md")
    (fs.fileFilter (file: lib.any file.hasExt ["py" "pyi" "typed"]) (root + "/python/livre"))
  ];
  testFiles = fs.unions [
    (root + "/python/pyproject.toml")
    # Its examples are run by `test_readme.py`.
    (root + "/python/README.md")
    (fs.fileFilter (file: lib.any file.hasExt ["py" "json"]) (root + "/python/tests"))
  ];
  toSource = fileset:
    fs.toSource {
      root = root + "/python";
      inherit fileset;
    };

  package = toSource packageFiles;
  tests = toSource testFiles;
  # Both, for the static checks.
  source = toSource (fs.union packageFiles testFiles);

  wheel = craneLib.mkCargoDerivation (
    commonArgs
    // {
      inherit cargoArtifacts;
      pname = "livre-python-wheel";
      inherit (craneLib.crateNameFromCargoToml {cargoToml = root + "/crates/livre-python/Cargo.toml";}) version;
      nativeBuildInputs = commonArgs.nativeBuildInputs ++ [pkgs.maturin];
      doCheck = false;
      doInstallCargoArtifacts = false;
      # The wheel's tag comes from PyO3's `abi3-py311` feature, not from the
      # interpreter. On Linux, `linux` skips the manylinux audit: a wheel linked
      # against the store's glibc is for this system only.
      buildPhaseCargoCommand = ''
        # The cargo sources hold `pyproject.toml` already, as every TOML file.
        mkdir -p python
        cp -r --no-preserve=mode ${package}/. python/
        cd python
        maturin build --release --locked --offline --out "$NIX_BUILD_TOP/wheel" \
          ${lib.optionalString pkgs.stdenv.hostPlatform.isLinux "--compatibility linux"}
        cd ..
      '';
      installPhaseCommand = ''
        mkdir -p $out
        cp "$NIX_BUILD_TOP"/wheel/livre-*-cp311-abi3-*.whl $out/
      '';
    }
  );

  # pytest over `python/tests`, with the wheel unpacked onto the path: a wheel
  # is a zip. The test source holds no `livre/`, so the import can only find
  # the wheel's.
  test = python: let
    env = python.withPackages (ps: [ps.pytest]);
  in
    pkgs.runCommand "livre-python-test-${python.version}" {
      LIVRE_TEST_RESOURCES = "${commonArgs.src}/crates/livre/tests/resources";
    } ''
      ${env.interpreter} -m zipfile -e ${wheel}/*.whl site
      cp -r --no-preserve=mode ${tests} python
      cd python
      export PYTHONPATH="$NIX_BUILD_TOP/site"
      ${env.interpreter} -c 'import sys, livre; print("Python", sys.version, "livre from", livre.__file__)'
      ${env.interpreter} -m pytest -p no:cacheprovider -v
      touch $out
    '';
in {
  inherit source wheel test;
}
