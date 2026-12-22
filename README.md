# Rusty PalCalc

**A Palworld breeding calculator for Linux and Windows.**

Rusty PalCalc was written by [zechs83](https://github.com/zechs83), based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc). It reads a Palworld save, searches for breeding paths from the Pals you already own, and shows those paths as a breeding tree.

This is the first version, **0.1.0 beta**. Expect rough edges, and please [report problems](https://github.com/zechs83/palcalc/issues).

The program runs on your computer and reads save files directly. It never changes a save.

> **Xbox / Game Pass saves are not supported.** If you play on Xbox or Game Pass, use the original [tylercamp/palcalc](https://github.com/tylercamp/palcalc) on Windows.

[Report a problem](https://github.com/zechs83/palcalc/issues) · [Original PalCalc](https://github.com/tylercamp/palcalc) · [Changelog](CHANGELOG.md) · [Limitations](LIMITATIONS.md)

## Getting it

There is no download yet. For now you build it from source. You need [Rust](https://rustup.rs/), and the right Rust version is picked automatically from `rust/rust-toolchain.toml`.

```fish
git clone https://github.com/zechs83/palcalc.git
cd palcalc/rust
cargo run --release -p rusty-palcalc
```

The program ends up at `rust/target/release/rusty-palcalc` (`rusty-palcalc.exe` on Windows). You can copy it anywhere. It keeps its settings in a `data` folder beside itself.

## What it does

The tabs walk you through a search, one step at a time:

1. **Load save:** pick a Steam save from the list, or browse to a `Level.sav`. Recent saves are remembered. Game Settings (breeding time, multiple breeding farms, and so on) are on this tab too.
2. **Filters:** choose which guilds, players, and storage (party, Palbox, bases, Dimensional Pal Storage, Global Palbox) to take Pals from, and which wild and bred Pals the search may use.
3. **Target:** pick the Pal you want, its gender, its required and optional passives, minimum IVs, and attack skills. Passive presets can be saved and reused.
4. **Solve:** set the search limits (breeding steps, wild Pals, gold, surgery, gender reversers, Special Cakes) and run the search. The breeding steps show as text.
5. **Breeding Dashboard:** almost every option on one screen, a list of Target Pals, the ranked results, and the selected path drawn as a tree. Drag to pan, scroll or use − / + to zoom, and Fit to see the whole tree.

The dashboard and the stepped tabs share the same settings, so a change on one shows up on the other.

### What is saved

The `data` folder beside the program keeps:

- `settings.json`: Game Settings, search limits, Filters (per world), recent saves, and "Start here next time".
- `targets.json`: the dashboard's Target Pals list.
- `presets.json`: passive presets.
- `paths.json`: each Target Pal card's last breeding paths.
- `log.txt`: a log of what happened, to attach to a bug report.

The **Target** tab starts empty every time. Each Target Pal card keeps its last breeding paths until you run that card again. They show when the save they came from is loaded. If the game has saved since, the results say so: run again to use your current Pals. Saved paths are dropped when an update changes the game data.

**Reset All Settings to Default** (on the dashboard) puts the settings back. It keeps your Target Pals, presets, recent saves, and the loaded save.

## How it differs from original PalCalc

- **Runs on Linux and Windows.** The original runs on Windows only.
- **Steam saves only.** No Xbox or Game Pass saves.
- **Rewritten in Rust.** The save reader and the breeding search are new Rust code. Tests check them against the original C# engine, so for the same save and settings they should give the same best path. See [rust/README.md](rust/README.md#c-vs-rust-differences) for the small differences.
- **Stepped tabs plus a dashboard.** The original has one main window. Here, the first four tabs guide a new user, and the Breeding Dashboard works like the original's all-in-one layout.
- **English only, dark theme only.** The original's translations are credited in About, but this program isn't translated yet.
- **The Target tab starts empty.** Each Target Pal card's last paths are saved, as the original keeps solved trees.
- **New windows start with the original's defaults:** up to 10 breeding steps, 1 wild Pal, 3 irrelevant passives on input Pals, no time limit, and every guild and player checked.

## Known bugs and rough edges

- This is a beta. Some screens haven't had much use outside testing yet.
- **Linux desktop file:** Wayland only shows a window icon if a desktop file exists, so on Linux the program writes `rusty-palcalc.desktop` and its icon into your local share folder (`$XDG_DATA_HOME`, usually `~/.local/share`). Because of this, Rusty PalCalc also shows up in your app menu. These are the only files it writes outside its `data` folder. Delete `applications/rusty-palcalc.desktop` and `icons/hicolor/512x512/apps/rusty-palcalc.png` from that folder to remove them.
- **Results can vary a little** between searches with many equal paths. The best path stays the same, but the other paths in a long list can differ from the original app's list.
- The search has the same limits as the original solver: it can miss a valid or faster plan. See [LIMITATIONS.md](LIMITATIONS.md).

## For developers

The Rust workspace, its crates, and the test commands are described in [rust/README.md](rust/README.md). The original Windows PalCalc projects stay in this repository, so game-data updates can be synced from upstream and the C# engine can stay the reference for tests.

## License

Rusty PalCalc as a whole is covered by the GPL-3.0 (it includes a GPL Oodle decoder and uses Slint under its GPL option). Most of the Rust crates and the original PalCalc code are MIT. See [rust/README.md](rust/README.md#licenses) and [LICENSE.txt](LICENSE.txt).
