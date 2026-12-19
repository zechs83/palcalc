#!/usr/bin/env bash
# Builds libooz.so (linux-x64) from the newest source of https://github.com/zao/ooz
# and puts it where PalCalc.SaveReader picks it up. It also writes the exact commit it
# used into libooz.source.txt and THIRD-PARTY-NOTICES.txt, so every build says which
# libooz it contains.
#
# The release workflow runs this before building the app. To try it locally you need
# git, cmake, and g++.
#
# Usage:  bash packaging/build-libooz.sh [branch, tag, or commit]   (defaults to the newest)
set -euo pipefail

repo="https://github.com/zao/ooz"
ref="${1:-HEAD}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
native="$root/PalCalc.SaveReader/runtimes/linux-x64/native"
notices="$root/PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt"
flags="-O2 -static-libstdc++ -static-libgcc"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "== Fetching $repo ($ref) =="
git -C "$work" init -q src
git -C "$work/src" fetch -q --depth 1 "$repo" "$ref"
git -C "$work/src" checkout -q FETCH_HEAD
git -C "$work/src" submodule -q update --init --depth 1 simde
commit="$(git -C "$work/src" rev-parse HEAD)"
simde="$(git -C "$work/src/simde" rev-parse HEAD)"
echo "libooz commit $commit (simde $simde)"

echo "== Building =="
# Upstream's own libooz target, without the extra tools (they need libsodium).
cmake -S "$work/src" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
    -DOOZ_BUILD_BUN=OFF -DOOZ_BUILD_EXE=OFF \
    -DCMAKE_CXX_FLAGS_RELEASE="-O2" \
    -DCMAKE_SHARED_LINKER_FLAGS="-static-libstdc++ -static-libgcc" >/dev/null
cmake --build "$work/build" --parallel >/dev/null
lib="$(find "$work/build" -maxdepth 1 -name '*.so' | head -n 1)"
[[ -n "$lib" ]] || { echo "error: the build made no .so file" >&2; exit 1; }
strip --strip-unneeded "$lib"

echo "== Checking =="
# PalCalc calls this one function.
# (Read nm's output whole: with pipefail, grep -q quitting early would fail the pipe.)
exports="$(nm -D --defined-only "$lib")"
if ! grep -qw Ooz_Decompress <<<"$exports"; then
    echo "error: $lib does not export Ooz_Decompress" >&2
    exit 1
fi
# Only the C library may be needed, so it loads on a normal Linux install.
extra="$(readelf -d "$lib" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' \
    | grep -v -E '^(libc\.so\.6|libm\.so\.6|ld-linux-x86-64\.so\.2)$' || true)"
if [[ -n "$extra" ]]; then
    echo "error: $lib needs libraries a normal install may not have: $extra" >&2
    exit 1
fi
glibc="$(objdump -T "$lib" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1)"
echo "Exports Ooz_Decompress, needs only libc, oldest glibc it runs on: ${glibc#GLIBC_}"

echo "== Installing =="
cp "$lib" "$native/libooz.so"
cat > "$native/libooz.source.txt" <<EOF
linux-x64 build of $repo
commit $commit
simde submodule $simde

License: GPL-3.0-or-later
Copyright (C) 2016 Powzix

Built by packaging/build-libooz.sh: upstream's CMake libooz target with $flags.
The shared library exports Ooz_Decompress, the same entry point as costura-win-x64/libooz.dll.
It links only libc (libstdc++ and libgcc are linked in) so a normal linux-x64 machine can load it.
Oldest glibc it runs on: ${glibc#GLIBC_}
EOF
sed -i -E \
    -e "s|(built from commit )[0-9a-f]{40}|\1$commit|" \
    -e "s|(github.com/zao/ooz/tree/)[0-9a-f]{40}|\1$commit|" \
    -e "s|(simde submodule )[0-9a-f]{40}|\1$simde|" \
    "$notices"
grep -q "$commit" "$notices" || { echo "error: could not record the commit in $notices" >&2; exit 1; }

echo "Done. $native/libooz.so is libooz $commit."
