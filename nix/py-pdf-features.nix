# The text feature PDFs of the py-pdf benchmark, each isolating one feature of
# text extraction, written by its `pdf_benchmark/features.py`.
#
# `$out` holds one PDF per wanted entry of `TEXT_FEATURES`, named after the
# feature in lowercase with hyphens ("Two columns" gives `two-columns.pdf`).
# The tests of `livre-layout` read them from the directory that
# `LIVRE_PY_PDF_FEATURES` names. None is in the repository, which would
# redistribute the benchmark's output and with it its licence.
#
# The module imports numpy and Pillow at the top, for its image features.
{pkgs}: let
  benchmarks = pkgs.fetchFromGitHub {
    owner = "py-pdf";
    repo = "benchmarks";
    rev = "25cec17444f2c737558b073e2e5184acbc8819f5";
    hash = "sha256-2HCI/OafSZaTgcz+Ttqr4C/JdPmWiljrPUtZC02qtiU=";
  };

  python = pkgs.python3.withPackages (ps: [ps.numpy ps.pillow]);

  wanted = [
    "Simple text"
    "Line break"
    "Space from a TJ offset"
    "Space from the position"
    "Rotated text"
    "Superscript"
    "Two columns"
    "Right to left"
    "Fake bold"
  ];

  script = pkgs.writeText "py-pdf-features.py" ''
    import json
    import pathlib
    import sys

    sys.path.insert(0, "${benchmarks}")
    from pdf_benchmark.features import TEXT_FEATURES

    out = pathlib.Path(sys.argv[1])
    wanted = json.loads(sys.argv[2])
    features = {feature.name: feature for feature in TEXT_FEATURES}
    for name in wanted:
        path = out / (name.lower().replace(" ", "-") + ".pdf")
        path.write_bytes(features[name].pdf())
  '';
in
  pkgs.runCommand "livre-py-pdf-features" {nativeBuildInputs = [python];} ''
    mkdir -p $out
    python ${script} $out ${pkgs.lib.escapeShellArg (builtins.toJSON wanted)}
  ''
