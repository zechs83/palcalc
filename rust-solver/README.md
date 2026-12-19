# Rust solver (experiment)

A port of the PalCalc breeding solver (`PalCalc.Solver`, originally by Tyler Camp, MIT License) to Rust, loaded by PalCalc Avalonia Edition. Save reading, game data, and the app's screens stay in C#.

**Status:** Phase 1 of 5. The bridge works: C# loads the Rust library, reads its version, and passes JSON both ways. No solver code has been ported yet, and the app doesn't use this folder yet.

## What's here

| Folder | What it is |
|---|---|
| `palcalc-solver-rs/` | The Rust library. Builds `libpalcalc_solver.so` (Linux) or `palcalc_solver.dll` (Windows). |
| `PalCalc.Solver.Rust/` | The C# bridge. Loads the library and turns its replies into C# objects. `dotnet build` runs `cargo build` for you. |
| `PalCalc.Solver.Rust.Tests/` | Tests for the bridge. |

CI: `.github/workflows/rust-solver.yml` builds and tests this folder on Linux and Windows whenever it changes.

## Build and test (fish)

You need Rust (`sudo pacman -S rustup`, then `rustup default stable`). The exact Rust version is pinned in `palcalc-solver-rs/rust-toolchain.toml` and installs itself on first use.

```fish
cd ~/Documents/Projects/palcalc/rust-solver/palcalc-solver-rs
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

cd ~/Documents/Projects/palcalc
dotnet test rust-solver/PalCalc.Solver.Rust.Tests/PalCalc.Solver.Rust.Tests.csproj -warnaserror
```

## How C# talks to Rust

- Rust exports plain C functions named `pcs_*` (see `palcalc-solver-rs/src/lib.rs`).
- Requests go in as JSON text. Replies come back as JSON: `{"ok":true,"value":...}` or `{"ok":false,"error":"..."}`.
- Rust owns each reply string; the bridge copies it and hands it back to `pcs_free_string`.
- A Rust panic is caught before it reaches C#, so it becomes an error message instead of a crash.

## Removing it

Everything for this experiment lives in this folder, plus a few marked lines elsewhere.

1. Delete this folder: `rm -r ~/Documents/Projects/palcalc/rust-solver`
2. Delete `.github/workflows/rust-solver.yml`.
3. Find any remaining lines outside the folder and delete them:
   ```fish
   grep -rn RUST-SOLVER ~/Documents/Projects/palcalc --exclude-dir=bin --exclude-dir=obj
   ```
   (Phase 1 has none; later phases mark each one with a `RUST-SOLVER` comment.)
4. Build and test the app as usual. It uses the C# solver.
