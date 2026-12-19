#!/usr/bin/env bash
# Checks the libooz builds PalCalc ships, so they load on users' machines:
#   libooz.so  (linux-x64): exports Ooz_Decompress, needs only the C library, and needs
#              glibc 2.35 or older (it runs on any system with that glibc or newer).
#   libooz.dll (win-x64):   exports Ooz_Decompress and loads only DLLs that are part of
#              Windows itself, so users don't need the Visual C++ Redistributable.
# packaging/build-libooz.sh runs this on what it builds; the release workflow runs it on
# the committed files.
#
# Needs binutils, and for a .dll the MinGW binutils (x86_64-w64-mingw32-objdump) or a
# plain objdump that reads Windows files.
# Usage:  bash packaging/check-libooz.sh [file.so|file.dll ...]   (default: both committed files)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
max_glibc="2.35"
fail() { echo "FAIL $*" >&2; exit 1; }

check_so() {
    local so="$1" exports extra glibc
    exports="$(nm -D --defined-only "$so")"
    grep -qw Ooz_Decompress <<<"$exports" || fail "libooz.so: Ooz_Decompress isn't exported"
    extra="$(readelf -d "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' \
        | grep -v -E '^(libc\.so\.6|libm\.so\.6|ld-linux-x86-64\.so\.2)$' || true)"
    [[ -z "$extra" ]] || fail "libooz.so needs libraries a normal install may not have: $extra"
    glibc="$(objdump -T "$so" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
    [[ "$(printf '%s\n%s\n' "$glibc" "$max_glibc" | sort -V | tail -n 1)" == "$max_glibc" ]] \
        || fail "libooz.so needs glibc $glibc, newer than $max_glibc. Rebuild it with the 'Build libooz' workflow."
    echo "OK   libooz.so: exports Ooz_Decompress, needs only libc, runs on glibc $glibc or newer"
}

check_dll() {
    local dll="$1" pe_objdump pe imports extra
    pe_objdump="$(command -v x86_64-w64-mingw32-objdump || command -v objdump)"
    pe="$("$pe_objdump" -p "$dll")" || fail "libooz.dll: $pe_objdump can't read it"
    grep -qE '[[:space:]]Ooz_Decompress$' <<<"$pe" || fail "libooz.dll: Ooz_Decompress isn't exported"
    imports="$(sed -n 's/^[[:space:]]*DLL Name: //p' <<<"$pe")"
    # KERNEL32, msvcrt, and the Universal C Runtime (api-ms-win-crt-*, ucrtbase) come with
    # every Windows 10 and 11. VCRUNTIME140, MSVCP140, libstdc++, libgcc, and libwinpthread don't.
    extra="$(grep -v -i -E '^(kernel32\.dll|msvcrt\.dll|ucrtbase\.dll|api-ms-win-crt-[a-z0-9-]+\.dll)$' <<<"$imports" || true)"
    [[ -z "$extra" ]] || fail "libooz.dll needs DLLs that aren't part of Windows: $(echo $extra)"
    echo "OK   libooz.dll: exports Ooz_Decompress, loads only Windows DLLs ($(echo $imports))"
}

files=("$@")
if [[ ${#files[@]} -eq 0 ]]; then
    files=("$root/PalCalc.SaveReader/runtimes/linux-x64/native/libooz.so"
           "$root/PalCalc.SaveReader/runtimes/win-x64/native/libooz.dll")
fi
for file in "${files[@]}"; do
    case "$file" in
        *.so) check_so "$file" ;;
        *.dll) check_dll "$file" ;;
        *) fail "$file: expected a .so or .dll" ;;
    esac
done
