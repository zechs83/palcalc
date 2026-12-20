#!/usr/bin/env bash
# Checks a Rust solver library before it goes into a download, so it loads on users' machines:
#   libpalcalc_solver.so (linux-x64): exports pcs_solve, needs only the C library and GCC's
#       libgcc_s (both on every desktop Linux), and needs glibc 2.35 or older (so it runs on
#       Ubuntu 22.04, Mint 21, Debian 12, and anything newer).
#   palcalc_solver.dll (win-x64): exports pcs_solve and loads only DLLs that are part of
#       Windows itself (no Visual C++ Redistributable, no MinGW DLLs).
# build-library.sh runs this on what it builds.
#
# Needs binutils, and for a .dll the MinGW binutils (x86_64-w64-mingw32-objdump) or a
# plain objdump that reads Windows files.
# Usage:  bash rust-solver/packaging/check-library.sh file.so|file.dll ...
set -euo pipefail

max_glibc="2.35"
fail() { echo "FAIL $*" >&2; exit 1; }

check_so() {
    local so="$1" name extra glibc
    name="$(basename "$so")"
    nm -D --defined-only "$so" | grep -qw pcs_solve || fail "$name: pcs_solve isn't exported"
    extra="$(readelf -d "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' \
        | grep -v -E '^(libc\.so\.6|libm\.so\.6|libgcc_s\.so\.1|ld-linux-x86-64\.so\.2)$' || true)"
    [[ -z "$extra" ]] || fail "$name needs libraries a normal install may not have: $(echo $extra)"
    glibc="$(objdump -T "$so" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
    [[ "$(printf '%s\n%s\n' "$glibc" "$max_glibc" | sort -V | tail -n 1)" == "$max_glibc" ]] \
        || fail "$name needs glibc $glibc, newer than $max_glibc. Build it on Ubuntu 22.04 (the release workflow does)."
    echo "OK   $name: exports pcs_solve, needs only libc and libgcc_s, runs on glibc $glibc or newer"
}

check_dll() {
    local dll="$1" name pe_objdump pe imports extra
    name="$(basename "$dll")"
    pe_objdump="$(command -v x86_64-w64-mingw32-objdump || command -v objdump)"
    pe="$("$pe_objdump" -p "$dll")" || fail "$name: $pe_objdump can't read it"
    grep -qE '[[:space:]]pcs_solve$' <<<"$pe" || fail "$name: pcs_solve isn't exported"
    imports="$(sed -n 's/^[[:space:]]*DLL Name: //p' <<<"$pe")"
    # All of these come with every Windows 10 and 11. VCRUNTIME140, MSVCP140, libgcc_s,
    # libstdc++, and libwinpthread don't, so they aren't on the list.
    extra="$(grep -v -i -E '^(kernel32|ntdll|msvcrt|ucrtbase|userenv|ws2_32|advapi32|bcrypt|bcryptprimitives|synchronization|api-ms-win-[a-z0-9-]+)\.dll$' <<<"$imports" || true)"
    [[ -z "$extra" ]] || fail "$name needs DLLs that aren't part of Windows: $(echo $extra)"
    echo "OK   $name: exports pcs_solve, loads only Windows DLLs ($(echo $imports))"
}

[[ $# -gt 0 ]] || fail "usage: check-library.sh file.so|file.dll ..."
for file in "$@"; do
    case "$file" in
        *.so) check_so "$file" ;;
        *.dll) check_dll "$file" ;;
        *) fail "$file: expected a .so or .dll" ;;
    esac
done
