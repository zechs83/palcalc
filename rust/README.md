# Rusty PalCalc

Rusty PalCalc is a Rust rewrite of PalCalc. The original PalCalc is by Tyler Camp (MIT License). Game data still comes from upstream's `PalCalc.Model/db.json` and `breeding.json`, so Palworld updates can be synced from upstream and then checked against the C# engine.

The program version is 0.1.0 beta.

## What's here

| Folder | What it is |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | The workspace: its members, locked crate versions, and the pinned Rust version. Everything builds into `target/`. |
| `crates/palcalc-data/` | Game data read from `PalCalc.Model/db.json` and `breeding.json`. |
| `crates/palcalc-ooz/` | Oodle Kraken and Mermaid decoder, translated from ooz. **GPL-3.0-or-later**. |
| `crates/palcalc-save/` | Opens save files and unpacks the data. Xbox / Game Pass saves aren't supported. |
| `crates/palcalc-gvas/` | Reads the GVAS data inside an unpacked save. |
| `crates/palcalc-savegame/` | Turns save data into Pals, players, and worlds. |
| `crates/palcalc-solver/` | The breeding solver. |
| `crates/palcalc-app/` | App logic without screens: path text, settings files, save finding, Filters, the log, and the self-check. |
| `crates/rusty-palcalc/` | The program. Slint screens filled from `palcalc-app`. **GPL-3.0-or-later**. |
| `parity/PalCalc.ParityDump/` | A C# program that writes what the C# engine reads, and the C# solver's best path, as JSON. The Rust tests compare against it. |

CI: `.github/workflows/rust.yml` runs format, lint, and tests on Linux and Windows, and builds Rusty PalCalc for both systems.

## Try Rusty PalCalc

```fish
cd rust
cargo run --release -p rusty-palcalc
```

Settings go in `target/release/data/`. `cargo run --release -p rusty-palcalc -- --screenshot <folder> [world folder]` draws the screens into PNG files without opening a window.

## Build and test (fish)

You need Rust and the .NET SDK. The comparison tests run `parity/PalCalc.ParityDump`. To run the Rust tests without .NET, set `PALCALC_SKIP_CSHARP_PARITY=1` (CI never skips them).

```fish
cd rust
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

To compare real saves with the C# reader, point `PALCALC_TEST_SAVES` at a folder of them. Saves stay on your computer and are never committed.

```fish
PALCALC_TEST_SAVES=/path/to/saves cargo test --release -p palcalc-save -p palcalc-gvas -p palcalc-savegame -p palcalc-solver -p palcalc-app
```

## Licenses

The code in this workspace is MIT, except `crates/palcalc-ooz`, which is **GPL-3.0-or-later** because it's translated from ooz, and `crates/rusty-palcalc`, which is **GPL-3.0-or-later** because it includes both and uses Slint under its GPL option. A Rusty PalCalc download is covered by the GPL-3.0 as a whole.

- **Save files** use `flate2` and related crates, all usable under the MIT License.
- **Slint** is used under its GPL-3.0 option. About carries the "Made with Slint" credit.
- The full crate list is in `crates/rusty-palcalc/Licenses/THIRD-PARTY-NOTICES.txt`.
