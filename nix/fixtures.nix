# The generated PDF fixtures, one directory per crate: `$out/<crate>/` holds
# what belongs in `crates/<crate>/tests/resources/`. The `fixtures` app copies
# them there, the `fixtures` check compares them against the committed files.
#
# `livre/` holds rewrites of the committed `text.pdf` by a pinned qpdf.
#
# The encrypted rewrites of `text.pdf` all use the owner password `owner` and,
# except `text-aes-128-user.pdf`, an empty user password. qpdf refuses
# `--deterministic-id` with encryption, so they use `--static-id`, which writes
# a fixed `/ID` (the digits of pi) from which the file key is derived.
# `--static-aes-iv` fixes the AES initialisation vectors, otherwise random.
# Both are qpdf's testing options and would weaken real documents; they are
# acceptable here because the files are test data. `--allow-weak-crypto` lets
# qpdf write RC4, which it refuses by default.
#
# `text-display.pdf` is the page of `text.pdf` four times, rotated by 0, 90, 180
# and 270 degrees, under a `/CropBox` that the root `/Pages` node holds and the
# four pages inherit. qpdf has no option that writes a `/CropBox`, so it goes
# through QDF, qpdf's form meant for editing by hand: `sed` adds the entry,
# `fix-qdf` repairs the offsets and lengths, and a last pass writes a normal
# file. The crop box is offset from the media box by a different amount on each
# side and cuts into no text, so a mix-up of sides or rotations shows.
{pkgs}:
pkgs.runCommand "livre-fixtures" {nativeBuildInputs = [pkgs.qpdf];} ''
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

  # The four pages share one content stream and each holds its own `/MediaBox`.
  # The last pass keeps the first half of its input's `/ID`, so this one must be
  # deterministic too.
  qpdf --qdf --object-streams=disable --deterministic-id \
    --empty --pages $text 1,1,1,1 -- \
    --rotate=+90:2 --rotate=+180:3 --rotate=+270:4 rotated.qdf
  # QDF writes one entry per line: this `/Type /Pages` line is the root's alone.
  LC_ALL=C sed 's|^  /Type /Pages$|  /CropBox [36 54 560 760]\n  /Type /Pages|' \
    rotated.qdf >cropped.qdf
  # Fail rather than write a file without the crop box if qpdf's layout changes.
  [ "$(LC_ALL=C grep -ac '^  /CropBox' cropped.qdf)" -eq 1 ]
  fix-qdf cropped.qdf >fixed.qdf
  qpdf --deterministic-id fixed.qdf $out/livre/text-display.pdf
''
