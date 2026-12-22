# Rusty PalCalc

**A Palworld breeding calculator for Linux and Windows.**

Rusty PalCalc was written by [zechs83](https://github.com/zechs83), based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc). It reads a Palworld save, searches for breeding paths from the Pals you already own, and shows those paths as a breeding tree. The version is **0.1.0 beta**.

The program runs locally and reads save files directly. It never changes a save.

> **Xbox / Game Pass saves are not supported.** If you play on Xbox or Game Pass, use the original [tylercamp/palcalc](https://github.com/tylercamp/palcalc) on Windows.

[Report a problem](https://github.com/zechs83/palcalc/issues) · [Original PalCalc](https://github.com/tylercamp/palcalc)

## Build and run

You need Rust. The comparison tests also need the .NET SDK, because they run the C# engine in `rust/parity/PalCalc.ParityDump`.

```fish
cd rust
cargo run --release -p rusty-palcalc
```

Settings, Target Pals, and presets are kept in a `data` folder beside the program.

## What it does

Load a save, choose the Pals and players to use, pick a target Pal, and run the search. The Breeding Dashboard shows the ranked paths and draws the selected path as a tree. About and Licenses are on the tab bar.

The original Windows PalCalc project stays in this repository so game-data updates can be synced from upstream. The C# engine is also the comparison for save reading and breeding searches.

## Tests

```fish
cd rust
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

To compare real saves with the C# reader, set `PALCALC_TEST_SAVES` to a folder of them. Saves stay on your computer and are never committed.
