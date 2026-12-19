#!/usr/bin/env bash
# Rebuilds both libooz builds PalCalc ships, from a pinned ooz commit:
#   PalCalc.SaveReader/runtimes/linux-x64/native/libooz.so   (g++)
#   PalCalc.SaveReader/runtimes/win-x64/native/libooz.dll    (MinGW-w64 cross compiler)
# each with a libooz.source.txt beside it naming the exact source.
#
# It builds the commit named in the linux-x64 libooz.source.txt (or one you pass), from
# the kept copy at https://github.com/zechs83/ooz, so the shipped libraries always match
# the source the license notices point to. It never picks up newer upstream code by
# itself: to move to a newer libooz, sync zechs83/ooz with zao/ooz, run this with the new
# commit, and update the commit in PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt.
#
# A Linux library only runs on systems whose glibc is at least as new as the one it was
# built on, so build this on an old distro: .github/workflows/build-libooz.yml runs it in
# an Ubuntu 22.04 container. The Windows DLL links everything in statically, so it needs
# no Visual C++ Redistributable. packaging/check-libooz.sh checks both before they're
# installed; if either fails, nothing is replaced.
#
# (PalCalc.SaveReader/costura-win-x64/libooz.dll is the original PalCalc's own build,
# used by the WPF app. This script doesn't touch it.)
#
# Needs git, g++, g++-mingw-w64-x86-64 (posix threads), and binutils.
# Usage:  bash packaging/build-libooz.sh [commit]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
linux="$root/PalCalc.SaveReader/runtimes/linux-x64/native"
windows="$root/PalCalc.SaveReader/runtimes/win-x64/native"
repo="https://github.com/zechs83/ooz"
commit="${1:-$(sed -n 's/^commit //p' "$linux/libooz.source.txt")}"
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "error: give a full 40-character commit, not '$commit'" >&2; exit 1; }
mingw="$(command -v x86_64-w64-mingw32-g++-posix || command -v x86_64-w64-mingw32-g++ || true)"
[[ -n "$mingw" ]] || { echo "error: the MinGW-w64 C++ compiler (x86_64-w64-mingw32-g++) isn't installed" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "== Fetching $repo at $commit =="
git -C "$work" init -q src
git -C "$work/src" fetch -q --depth 1 "$repo" "$commit"
git -C "$work/src" checkout -q FETCH_HEAD
git -C "$work/src" submodule -q update --init --depth 1 simde
simde="$(git -C "$work/src/simde" rev-parse HEAD)"

# The same sources and defines as upstream's CMake libooz target.
sources=(bitknit compr_entropy compr_kraken compr_leviathan compr_match_finder compr_mermaid
         compr_multiarray compr_tans compress kraken lzna)
defines="-DOOZ_DYNAMIC -DOOZ_BUILD_DLL"

echo "== Building linux-x64 =="
linux_flags="-std=c++17 -O2 -fPIC -shared -static-libstdc++ -static-libgcc"
(cd "$work/src" && g++ $linux_flags $defines -Isimde "${sources[@]/%/.cpp}" -o "$work/libooz.so")
strip --strip-unneeded "$work/libooz.so"

echo "== Building win-x64 =="
# -static links libstdc++, libgcc, and winpthread in, so it loads only Windows' own DLLs.
windows_flags="-std=c++17 -O2 -shared -static -static-libstdc++ -static-libgcc"
(cd "$work/src" && "$mingw" $windows_flags $defines -Isimde "${sources[@]/%/.cpp}" -o "$work/libooz.dll")
"$(command -v x86_64-w64-mingw32-strip || echo strip)" --strip-unneeded "$work/libooz.dll"

echo "== Checking =="
bash "$root/packaging/check-libooz.sh" "$work/libooz.so" "$work/libooz.dll"
glibc="$(objdump -T "$work/libooz.so" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
mingw_version="$("$mingw" -dumpfullversion)"

echo "== Installing =="
mkdir -p "$windows"
cp "$work/libooz.so" "$linux/libooz.so"
cp "$work/libooz.dll" "$windows/libooz.dll"
cat > "$linux/libooz.source.txt" <<EOF
linux-x64 build of https://github.com/zao/ooz
commit $commit
simde submodule $simde

License: GPL-3.0-or-later
Copyright (C) 2016 Powzix

Built by packaging/build-libooz.sh on Ubuntu 22.04 (.github/workflows/build-libooz.yml):
g++ $linux_flags $defines
The shared library exports Ooz_Decompress, the same entry point as ../../win-x64/native/libooz.dll.
It links only libc (libstdc++ and libgcc are linked in) so a normal linux-x64 machine can load it.
It needs glibc $glibc or newer.
EOF
cat > "$windows/libooz.source.txt" <<EOF
win-x64 build of https://github.com/zao/ooz
commit $commit
simde submodule $simde

License: GPL-3.0-or-later
Copyright (C) 2016 Powzix

Built by packaging/build-libooz.sh on Ubuntu 22.04 (.github/workflows/build-libooz.yml),
cross-compiled with MinGW-w64 g++ $mingw_version:
x86_64-w64-mingw32-g++ $windows_flags $defines
The DLL exports Ooz_Decompress and links libstdc++, libgcc, and winpthread in, so it loads
only DLLs that are part of Windows: no Visual C++ Redistributable needed.
PalCalc Avalonia Edition's Windows download uses this file. The WPF app keeps using
../../../costura-win-x64/libooz.dll, the original PalCalc's own build.
EOF
echo "Done: $linux/libooz.so and $windows/libooz.dll"
