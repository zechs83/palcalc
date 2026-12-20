#!/usr/bin/env bash
# Builds the two downloads into dist/:
#   PalCalc-Avalonia-Edition-<version>-linux-x64      (one file, runs on 64-bit Linux)
#   PalCalc-Avalonia-Edition-<version>-win-x64.exe    (one file, runs on 64-bit Windows)
# plus LICENSE.txt, THIRD-PARTY-NOTICES.txt, and GPL-3.0.txt to attach beside them.
#
# Both are self-contained (no .NET install needed). The Windows file is cross-built
# here, so this works from Linux. The release workflow runs this same script.
#
# RUST-SOLVER: both files carry the Rust solver library (rust-solver/packaging/). With
# RUST_SOLVER_LIBS set to a folder holding libpalcalc_solver.so and palcalc_solver.dll (the
# release workflow builds them on Ubuntu 22.04 and with MinGW), those are used and required.
# Without it, this builds them here; if the Windows one can't be built (no MinGW-w64:
# `sudo pacman -S mingw-w64-gcc`), the Windows file uses the C# solver and this says so.
#
# Usage:  bash packaging/build-local.sh [version]      (version defaults to 1.0.0)
set -euo pipefail

version="${1:-1.0.0}"
version="${version#v}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dist="$root/dist"
work="$root/publish/avalonia"
project="$root/PalCalc.UI.Avalonia/PalCalc.UI.Avalonia.csproj"
name="PalCalc-Avalonia-Edition-v$version"

rm -rf "$dist" "$work"
mkdir -p "$dist"

# RUST-SOLVER: find or build the Rust solver library for each download. Remove with rust-solver/.
rust_libs="${RUST_SOLVER_LIBS:-}"
rust_required=true
if [[ -z "$rust_libs" ]]; then
    rust_libs="$work/rust-solver"
    echo "== Building the Rust solver library =="
    bash "$root/rust-solver/packaging/build-library.sh" linux "$rust_libs"
    if command -v x86_64-w64-mingw32-gcc >/dev/null; then
        bash "$root/rust-solver/packaging/build-library.sh" windows "$rust_libs"
    else
        rust_required=false
        echo "NOTE: MinGW-w64 isn't installed, so the Windows file will use the C# solver."
        echo "      Release builds from GitHub include it. To build it here: sudo pacman -S mingw-w64-gcc"
    fi
fi
rust_libs="$(cd "$rust_libs" && pwd)"
declare -A rust_lib=([linux-x64]="$rust_libs/libpalcalc_solver.so" [win-x64]="$rust_libs/palcalc_solver.dll")

for rid in linux-x64 win-x64; do
    echo "== Building $rid =="
    dotnet publish "$project" -c Release -r "$rid" \
        -p:PublishSingleFile=true -p:Version="$version" \
        -p:RustSolverLibrary="${rust_lib[$rid]}" -p:RequireRustSolver="$rust_required" \
        -o "$work/$rid"
done

cp "$work/linux-x64/PalCalc.UI.Avalonia" "$dist/$name-linux-x64"
chmod +x "$dist/$name-linux-x64"
cp "$work/win-x64/PalCalc.UI.Avalonia.exe" "$dist/$name-win-x64.exe"
cp "$root/LICENSE.txt" "$root/PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt" \
   "$root/PalCalc.UI.Avalonia/Licenses/GPL-3.0.txt" "$dist/"

# Prove the Linux file starts and can decompress a save. The Windows file is checked
# on a Windows machine by the release workflow.
if [[ "$(uname -s)" == "Linux" && "$(uname -m)" == "x86_64" ]]; then
    echo "== Self-check (linux-x64) =="
    "$dist/$name-linux-x64" --self-check
fi

echo
echo "Done. The downloads are in $dist:"
ls -lh "$dist"
