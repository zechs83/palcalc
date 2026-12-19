#!/usr/bin/env bash
# Rebuilds PalCalc.SaveReader/runtimes/linux-x64/native/libooz.so from a pinned ooz commit.
#
# It builds the commit named in libooz.source.txt (or one you pass), from the kept copy at
# https://github.com/zechs83/ooz, so the shipped library always matches the source the
# license notices point to. It never picks up newer upstream code by itself: to move to
# a newer libooz, sync zechs83/ooz with zao/ooz, run this with the new commit, and update
# the commit in PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt.
#
# A library only runs on Linux systems whose glibc is at least as new as the one it was
# built on, so build this on an old distro. .github/workflows/build-libooz.yml runs it in
# an Ubuntu 22.04 container; the result needs glibc 2.35 or older, or this script fails.
#
# Needs git, g++, and binutils.
# Usage:  bash packaging/build-libooz.sh [commit]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
native="$root/PalCalc.SaveReader/runtimes/linux-x64/native"
repo="https://github.com/zechs83/ooz"
max_glibc="2.35"
commit="${1:-$(sed -n 's/^commit //p' "$native/libooz.source.txt")}"
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "error: give a full 40-character commit, not '$commit'" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "== Fetching $repo at $commit =="
git -C "$work" init -q src
git -C "$work/src" fetch -q --depth 1 "$repo" "$commit"
git -C "$work/src" checkout -q FETCH_HEAD
git -C "$work/src" submodule -q update --init --depth 1 simde
simde="$(git -C "$work/src/simde" rev-parse HEAD)"

echo "== Building =="
# The same sources and defines as upstream's CMake libooz target.
flags="-std=c++17 -O2 -fPIC -shared -static-libstdc++ -static-libgcc"
sources=(bitknit compr_entropy compr_kraken compr_leviathan compr_match_finder compr_mermaid
         compr_multiarray compr_tans compress kraken lzna)
(cd "$work/src" && g++ $flags -DOOZ_DYNAMIC -DOOZ_BUILD_DLL -Isimde \
    "${sources[@]/%/.cpp}" -o "$work/libooz.so")
strip --strip-unneeded "$work/libooz.so"

echo "== Checking =="
# PalCalc calls this one function.
exports="$(nm -D --defined-only "$work/libooz.so")"
grep -qw Ooz_Decompress <<<"$exports" || { echo "error: Ooz_Decompress isn't exported" >&2; exit 1; }
# Only the C library may be needed, so it loads on a normal Linux install.
extra="$(readelf -d "$work/libooz.so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' \
    | grep -v -E '^(libc\.so\.6|libm\.so\.6|ld-linux-x86-64\.so\.2)$' || true)"
[[ -z "$extra" ]] || { echo "error: it needs libraries a normal install may not have: $extra" >&2; exit 1; }
glibc="$(objdump -T "$work/libooz.so" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
if [[ "$(printf '%s\n%s\n' "$glibc" "$max_glibc" | sort -V | tail -n 1)" != "$max_glibc" ]]; then
    echo "error: it needs glibc $glibc; build it on an older distro (glibc $max_glibc or older)" >&2
    exit 1
fi
echo "Exports Ooz_Decompress, needs only libc, runs on glibc $glibc or newer."

echo "== Installing =="
cp "$work/libooz.so" "$native/libooz.so"
cat > "$native/libooz.source.txt" <<EOF
linux-x64 build of https://github.com/zao/ooz
commit $commit
simde submodule $simde

License: GPL-3.0-or-later
Copyright (C) 2016 Powzix

Built by packaging/build-libooz.sh on Ubuntu 22.04 (.github/workflows/build-libooz.yml):
g++ $flags -DOOZ_DYNAMIC -DOOZ_BUILD_DLL
The shared library exports Ooz_Decompress, the same entry point as costura-win-x64/libooz.dll.
It links only libc (libstdc++ and libgcc are linked in) so a normal linux-x64 machine can load it.
It needs glibc $glibc or newer.
EOF
echo "Done: $native/libooz.so"
