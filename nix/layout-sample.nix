# The layout sample: `layout-sample.typ` typeset by Typst, a page of prose then
# a page per case the grouping of `livre-layout` meets.
#
# `$out/layout.pdf` is the document. The tests of `livre-layout` read it from
# the path `LIVRE_LAYOUT_SAMPLE` names, and the demo offers it. It is not in the
# repository: the source is.
#
# Only Typst's bundled fonts are used, and the timestamp is fixed, so the same
# Typst gives the same bytes.
{pkgs}:
pkgs.runCommand "livre-layout-sample" {
  nativeBuildInputs = [pkgs.typst];
  # Typst dates the document from it rather than from the clock.
  SOURCE_DATE_EPOCH = "0";
} ''
  mkdir -p $out
  typst compile --ignore-system-fonts ${./layout-sample.typ} $out/layout.pdf
''
