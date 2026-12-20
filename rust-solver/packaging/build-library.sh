#!/usr/bin/env bash
# Builds the Rust solver library for a download and checks it with check-library.sh:
#   linux   -> <out>/libpalcalc_solver.so   Build on Ubuntu 22.04 (glibc 2.35) so it runs on
#                                           older Linux too; a newer system fails the check.
#   windows -> <out>/palcalc_solver.dll     Cross-built with MinGW-w64 (x86_64-w64-mingw32-gcc).
# The release workflow runs this; the app's BundleRustSolver step packs the result into the
# single-file download (-p:RustSolverLibrary=<file>). The Rust version comes from
# palcalc-solver-rs/rust-toolchain.toml and the crate versions from Cargo.lock.
#
# Usage:  bash rust-solver/packaging/build-library.sh linux|windows <out folder>
set -euo pipefail

target="${1:-}"
out="${2:-}"
[[ -n "$target" && -n "$out" ]] || { echo "usage: build-library.sh linux|windows <out folder>" >&2; exit 1; }
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate="$here/../palcalc-solver-rs"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

cd "$crate"
# Installs the Rust version from rust-toolchain.toml if this machine doesn't have it yet.
rustup toolchain install
case "$target" in
    linux)
        cargo build --release --locked
        cp target/release/libpalcalc_solver.so "$out/"
        file="$out/libpalcalc_solver.so"
        ;;
    windows)
        # The -gnu target needs no Microsoft tools, and Rust links its runtime pieces
        # statically, so the .dll needs nothing beyond Windows itself.
        rustup target add x86_64-pc-windows-gnu
        cargo build --release --locked --target x86_64-pc-windows-gnu
        cp target/x86_64-pc-windows-gnu/release/palcalc_solver.dll "$out/"
        file="$out/palcalc_solver.dll"
        ;;
    *)
        echo "build-library.sh: expected linux or windows, got '$target'" >&2
        exit 1
        ;;
esac

bash "$here/check-library.sh" "$file"
