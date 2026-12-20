# Rust solver (experiment)

A port of the PalCalc breeding solver (`PalCalc.Solver`, originally by Tyler Camp, MIT License) to Rust, loaded by PalCalc Avalonia Edition. Save reading, game data, and the app's screens stay in C#.

**Status:** Phase 3.3a of 5. `RustBreedingSolver` runs the breeding search in Rust (one thread) with live progress, Pause, and Cancel, and its results come back as the same objects the C# solver returns. Checked against C#: the breeding math bit for bit, the starting list entry for entry, and the search's best path and every bred Pal's time over random searches. Not supported yet (refused with an error saying so): required attacks, Special Cakes for passives, surgery, and Gender Reversers; those and multiple threads come in Phase 3.3b–3.5. The app doesn't use this folder yet.

## What's here

| Folder | What it is |
|---|---|
| `palcalc-solver-rs/` | The Rust library. Builds `libpalcalc_solver.so` (Linux) or `palcalc_solver.dll` (Windows). |
| `PalCalc.Solver.Rust/` | The C# bridge. `RustBreedingSolver` is used like the C# `BreedingSolver`. `dotnet build` runs `cargo build` for you. |
| `PalCalc.Solver.Rust.Tests/` | Tests: Rust's answers against the C# solver's (whole searches and single formulas), plus progress, Pause, Cancel, and errors. |
| `PROTOCOL.md` | The JSON formats and C functions shared by both sides. |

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

See [PROTOCOL.md](PROTOCOL.md). In short:

- Rust exports plain C functions named `pcs_*` (see `palcalc-solver-rs/src/lib.rs`).
- Game data (Pals, passives, attacks, breeding table) is sent once and kept in Rust under a handle.
- Each search is one JSON request. Progress and Pause/Cancel go through two callbacks.
- Replies are JSON: `{"ok":true,"value":...}` or `{"ok":false,"error":"..."}`. A Rust panic becomes an error message instead of a crash.

## Removing it

Everything for this experiment lives in this folder, plus a few marked lines elsewhere.

1. Delete this folder: `rm -r ~/Documents/Projects/palcalc/rust-solver`
2. Delete `.github/workflows/rust-solver.yml`.
3. Find any remaining lines outside the folder and delete them:
   ```fish
   grep -rn RUST-SOLVER ~/Documents/Projects/palcalc --exclude-dir=bin --exclude-dir=obj
   ```
   So far that's one line in `PalCalc.Solver/PalCalc.Solver.csproj` that lets these tests reach the C# solver's internal formulas.
4. Build and test the app as usual. It uses the C# solver.
