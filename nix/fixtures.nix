# The generated PDF fixtures, one directory per crate: `$out/<crate>/` holds
# what belongs in `crates/<crate>/tests/resources/`. The `fixtures` app copies
# them there, the `fixtures` check compares them against the committed files.
#
# `livre/` holds rewrites of the committed `text.pdf` by a pinned qpdf,
# `livre-layout/` the py-pdf feature PDFs of `py-pdf-features.nix`.
#
# The encrypted rewrites of `text.pdf` all use the owner password `owner` and,
# except `text-aes-128-user.pdf`, an empty user password. qpdf refuses
# `--deterministic-id` with encryption, so they use `--static-id`, which writes
# a fixed `/ID` (the digits of pi) from which the file key is derived.
# `--static-aes-iv` fixes the AES initialisation vectors, otherwise random.
# Both are qpdf's testing options and would weaken real documents; they are
# acceptable here because the files are test data. `--allow-weak-crypto` lets
# qpdf write RC4, which it refuses by default.
{pkgs}: let
  features = import ./py-pdf-features.nix {inherit pkgs;};
in
  pkgs.runCommand "livre-fixtures" {nativeBuildInputs = [pkgs.qpdf];} ''
    mkdir -p $out/livre-layout
    cp ${features}/*.pdf $out/livre-layout/

    mkdir -p $out/livre
    text=${../crates/livre/tests/resources/text.pdf}

    # qpdf writes cross-reference streams with a PNG predictor; `--deterministic-id`
    # makes `/ID` a hash of the content, so the output is reproducible.
    qpdf --object-streams=generate --deterministic-id $text $out/livre/text-xref-stream.pdf

    # V1/R2, 40-bit RC4.
    qpdf --static-id --allow-weak-crypto \
      --encrypt "" owner 40 -- $text $out/livre/text-rc4-40.pdf
    # V2/R3, 128-bit RC4.
    qpdf --static-id --allow-weak-crypto \
      --encrypt "" owner 128 --use-aes=n -- $text $out/livre/text-rc4-128.pdf
    # V4/R4, AES-128 through the `/StdCF` crypt filter.
    qpdf --static-id --static-aes-iv \
      --encrypt "" owner 128 --use-aes=y -- $text $out/livre/text-aes-128.pdf
    # Encrypted objects inside object streams, with a cross-reference stream.
    qpdf --static-id --static-aes-iv --object-streams=generate \
      --encrypt "" owner 128 --use-aes=y -- $text $out/livre/text-aes-128-objstm.pdf
    # `/EncryptMetadata false`, which changes the file key.
    qpdf --static-id --static-aes-iv \
      --encrypt "" owner 128 --use-aes=y --cleartext-metadata -- \
      $text $out/livre/text-aes-128-cleartext.pdf
    # A non-empty user password, which livre cannot supply.
    qpdf --static-id --static-aes-iv \
      --encrypt user owner 128 --use-aes=y -- $text $out/livre/text-aes-128-user.pdf
  ''
