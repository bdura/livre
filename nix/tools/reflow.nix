# reflow: rewraps Markdown prose to a soft column limit. Not in nixpkgs, so
# built here from its repository.
{pkgs}:
pkgs.rustPlatform.buildRustPackage {
  pname = "reflow";
  version = "0.1.0-unstable-6d8c266";
  src = pkgs.fetchFromGitea {
    domain = "codeberg.org";
    owner = "bdura";
    repo = "reflow";
    rev = "6d8c266cdc6c7af25c7992323373465d9142e312";
    hash = "sha256-QGZADt5noL7TvJ5fdq+c2tu9bpqswlaRZwkYn/HcUvc=";
  };
  cargoHash = "sha256-8DKPyU31kFatylWe/uTuRPkugIja9208vrmjoZCCSKQ=";
  # A CLI test runs `git init` to check that ignore rules apply.
  nativeCheckInputs = [pkgs.git];
  meta = {
    description = "Rewrap Markdown prose to a soft column limit";
    homepage = "https://codeberg.org/bdura/reflow";
    mainProgram = "reflow";
  };
}
