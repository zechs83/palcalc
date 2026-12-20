# Rust solver (experiment)

A port of the PalCalc breeding solver (`PalCalc.Solver`, originally by Tyler Camp, MIT License) to Rust, loaded by PalCalc Avalonia Edition. Save reading, game data, and the app's screens stay in C#.

**Status:** Phase 5, step 1: the app uses it. `RustBreedingSolver` runs the breeding search in Rust on every core (or the "max threads" setting) with live progress, Pause, and Cancel, and its results come back as the same objects the C# solver returns. Unlike C#, the result list is the same whatever the thread count. Every solver feature works: required attacks, Special Cakes (for attacks, and for passives), Gender Reversers, and surgery. Paths come back with each parent's attack loadout, their cake count, and any surgery. Checked against C#: the breeding math bit for bit, the starting list entry for entry, and the search's best path and every bred Pal's time and cakes over random searches.

In the app, the **Solver** setting (Solve tab and Breeding Dashboard & Tree) picks Rust (the default) or C#. If the Rust library can't be loaded, or a search fails in it, that search runs in C# and the outcome says so; the details go to `data/log.txt`. `--self-check` runs a tiny search in both and fails if Rust is missing or disagrees. The single-file download packs the library inside (`BundleRustSolver` in the app's `.csproj`). Still to do (step 2): building the library for older Linux and for Windows in the release workflow, and the license notices.

## What's here

| Folder | What it is |
|---|---|
| `palcalc-solver-rs/` | The Rust library. Builds `libpalcalc_solver.so` (Linux) or `palcalc_solver.dll` (Windows). |
| `PalCalc.Solver.Rust/` | The C# bridge. `RustBreedingSolver` is used like the C# `BreedingSolver`. `dotnet build` runs `cargo build` for you. |
| `PalCalc.Solver.Rust.Tests/` | Tests: Rust's answers against the C# solver's (whole searches and single formulas), plus progress, Pause, Cancel, and errors. |
| `PROTOCOL.md` | The JSON formats and C functions shared by both sides. |

Rust libraries used (all MIT or Apache-2.0, versions locked in `palcalc-solver-rs/Cargo.lock`): `serde` and `serde_json` (JSON), `rayon` (splitting work across cores, with its helpers `rayon-core`, `crossbeam-*`, and `either`). Their notices join the download's `THIRD-PARTY-NOTICES.txt` once the app ships the Rust solver (Phase 5).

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
   They are:
   - `PalCalc.Solver/PalCalc.Solver.csproj`: one line that lets these tests reach the C# solver's internal formulas.
   - `PalCalc.UI.Avalonia/PalCalc.UI.Avalonia.csproj`: the reference to `PalCalc.Solver.Rust` and the `BundleRustSolver` step.
   - `PalCalc.UI.Avalonia/Services/RustSolverEngine.cs` and `PalCalc.UI.Avalonia.Tests/SolverChoiceTests.cs`: delete both files.
   - The Solver setting: `SolverSettingsViewModel.cs`, `PortableSettings.cs`, `RememberedSettings.cs`, `MainWindowViewModel.cs` (reset), `HelpText.cs`, and the dropdowns in `SolverResultsView.axaml` and `BreedingTreeView.axaml`.
   - `App.axaml.cs`: drop the `engine:` argument (the app then uses the C# solver).
   - The outcome notice: `BreedingSolverEngine.cs` (`Notice`) and `SolverResultsViewModel.cs` (`AppendNotice`).
   - `README.md`: the Rust notes in "For contributors".
   - `SelfCheck.cs` (`CheckRustSolver`), plus the marked lines in `SelfCheckTests.cs`, `PortableSettingsTests.cs`, and `SolverResultsViewModelTests.cs`.
4. Build and test the app as usual. It uses the C# solver, and building no longer needs Rust.
