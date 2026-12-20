#!/usr/bin/env bash
# Remakes the samples in testdata/ that tests/samples.rs decompresses: made-up inputs
# (written by that test file, so they're the same everywhere) compressed by ooz's own
# compressor, built from the same pinned commit as the libooz PalCalc ships (the commit in
# PalCalc.SaveReader/runtimes/linux-x64/native/libooz.source.txt, from the kept copy at
# https://github.com/zechs83/ooz). Each sample is ooz's output: an 8-byte size, then the
# compressed data.
#
# The list below covers every part of the Kraken and Mermaid decoders that the compressor
# writes (Selkie uses the Mermaid decoder). ooz's compressor crashes on some inputs at
# levels 7 and up, and never writes multi-array blocks or full-size stored quanta: those
# two are built by hand in tests/samples.rs.
#
# Needs git, g++, and cargo. Usage:  bash rust/crates/palcalc-ooz/make-samples.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
repo="https://github.com/zechs83/ooz"
commit="$(sed -n 's/^commit //p' "$root/PalCalc.SaveReader/runtimes/linux-x64/native/libooz.source.txt")"
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "error: no pinned commit found" >&2; exit 1; }

# <input>.<compressor><level>
samples=(
    text.kraken1 text.kraken5 text.mermaid4 text.selkie1
    records.kraken5 records.mermaid1
    wave.kraken5 wave.mermaid1 wave.mermaid5
    far.kraken4 far.mermaid4
    sparse.kraken4 sparse.mermaid1
    zeros.kraken1 zeros.mermaid1
    letters.kraken1 letters.mermaid1
    half.kraken4 half.mermaid4
    random.kraken1
    tiny.kraken1 tiny.mermaid1
    short.kraken1 short.mermaid1 short.selkie1
)

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "== Fetching $repo at $commit =="
git -C "$work" init -q src
git -C "$work/src" fetch -q --depth 1 "$repo" "$commit"
git -C "$work/src" checkout -q FETCH_HEAD
git -C "$work/src" submodule -q update --init --depth 1 simde

echo "== Building the ooz tool =="
(cd "$work/src" && g++ -std=c++17 -O2 -w -Isimde bitknit.cpp compr_entropy.cpp \
    compr_kraken.cpp compr_leviathan.cpp compr_match_finder.cpp compr_mermaid.cpp \
    compr_multiarray.cpp compr_tans.cpp compress.cpp kraken.cpp lzna.cpp -o "$work/ooz")

echo "== Writing the inputs =="
mkdir -p "$work/in"
(cd "$root/rust" && PALCALC_OOZ_WRITE_INPUTS="$work/in" \
    cargo test -q -p palcalc-ooz --test samples write_inputs -- --ignored)

echo "== Compressing =="
rm -f "$here"/testdata/*.ooz
mkdir -p "$here/testdata"
for sample in "${samples[@]}"; do
    input="${sample%%.*}"
    method="${sample#*.}"
    compressor="${method%[0-9]}"
    level="${method#"$compressor"}"
    "$work/ooz" -z -q --"$compressor" --level="$level" "$work/in/$input" "$here/testdata/$sample.ooz"
done
ls -l "$here/testdata"
echo "Done. Run: cargo test -p palcalc-ooz"
