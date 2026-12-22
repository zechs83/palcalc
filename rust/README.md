# Rusty PalCalc

Rusty PalCalc is PalCalc Avalonia Edition rewritten in Rust, one section at a time, GUI last. Each section becomes a crate in this Cargo workspace and is checked against the C# version before anything switches over. The original PalCalc is by Tyler Camp (MIT License); game data still comes from upstream's `PalCalc.Model/db.json` and `breeding.json`, so Palworld updates keep arriving by syncing from upstream.

## Plan

| # | Section | Status |
|---|---|---|
| 0 | Cargo workspace + Slint trial app | **Done** (this layout, `prototypes/slint-trial`) |
| 1 | Game data (`PalCalc.Model`): read `db.json`/`breeding.json` directly | **Done** (`crates/palcalc-data`) |
| 2 | Save reader (`PalCalc.SaveReader`): 2a Oodle decoder and save files (`crates/palcalc-ooz`, `crates/palcalc-save`), 2b the save data format (GVAS, `crates/palcalc-gvas`), 2c Pals, players, and guilds | **Done** (2c: `crates/palcalc-savegame` loads a whole world folder) |
| 3 | Solver cleanup: 3a a Rust-native API, 3b the path text the screens show | **Done** (3a: `crates/palcalc-solver/src/native.rs`; 3b: `crates/palcalc-app`) |
| 4 | App logic without screens: 4a settings, Target Pals, presets (same `data/*.json` files), 4b finding saves and filters, 4c log, self-check | **Done** (4a: `crates/palcalc-app/src/files.rs`, `remembered.rs`; 4b: `saves.rs`, `sources.rs`, `search.rs`; 4c: `log_file.rs`, `self_check.rs`) |
| 5 | GUI in Slint, tab by tab: 5a window + Load save, 5b Filters, 5c Target, 5d Solve, 5e Breeding Dashboard, 5f About | 5a, 5b, 5c, 5d, 5e, and 5f done (`crates/rusty-palcalc`) |
| 6 | Switch over: Rust downloads, then remove the C# Avalonia app and this bridge | |

Until step 6 the app players download is still the C# Avalonia app, which already uses the Rust solver through the C# bridge (`bridge/`).

## What's here

| Folder | What it is |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | The workspace: its members, locked crate versions, and the pinned Rust version (installs itself on first use). Everything builds into `target/`. |
| `crates/palcalc-data/` | The game data: every Pal, passive, attack, and element, and the breeding table, read from upstream's `PalCalc.Model/db.json` and `breeding.json` (packed into the program), with the lookups the C# `PalDB` and `PalBreedingDB` offer. The solver builds its game data from it when Rust calls it directly. |
| `crates/palcalc-ooz/` | Unpacks Oodle Kraken and Mermaid data (Palworld's `PlM` saves): a Rust translation of ooz, the code behind the `libooz` library the C# app uses. **GPL-3.0-or-later** (see Licenses). `make-samples.sh` remakes its test samples. |
| `crates/palcalc-save/` | Opens save files: reads the header and unpacks the data (Oodle through `palcalc-ooz`, or zlib), like the C# `CompressedSAV`. Xbox / Game Pass saves aren't supported. |
| `crates/palcalc-gvas/` | Reads the data inside an unpacked save (Unreal's GVAS format), like the C# `FArchiveReader` and `FArchive/Custom/` readers: walks the tree of properties and reports each value, with its path, to a handler, which can skip parts it doesn't need. `cargo run --release -p palcalc-gvas --example walk -- <file.sav>` times a save. `crates/palcalc-savegame` turns it into Pals, players, and guilds. |
| `crates/palcalc-savegame/` | Turns save data into Pals, players, and worlds, like the C# `SaveFile/` classes: `LevelMeta.sav` (world name, host, day), `Players/*.sav` (a player's IDs and Pal containers), Dimensional and Global Pal Storage, and `Level.sav` (characters, Pal containers, guilds, bases, map objects). `load_world` loads a whole world folder the way the app does, including C#'s guesses (containers not listed anywhere are guessed by size, players only seen as owners become "Unknown" players). Where C# would fail on a save (a value of the wrong type, a missing value it needs), this fails too. `cargo run --release -p palcalc-savegame --example load -- <world folder>` times a world. |
| `crates/palcalc-solver/` | The breeding solver. Builds `libpalcalc_solver.so` (Linux) or `palcalc_solver.dll` (Windows) for the C# app, and a Rust library for the Rust app: `native.rs` takes `palcalc-data`'s game data and a save's Pals and returns the paths without JSON, building exactly the input C# sends (`tests/native_parity.rs` checks it). |
| `crates/palcalc-app/` | Rusty PalCalc's app logic without screens. So far: each breeding path written out step by step, and the results table's labels (time, steps, cakes, where the Pals are), in the same words as the C# app (`tests/path_text_parity.rs`); and the files in `data/` (settings, Target Pals, presets) in the C# app's exact format, so either app reads what the other wrote, with the same rules for restoring them into the screens and turning them into search settings (`tests/settings_parity.rs`); finding Steam saves and turning a typed path into a world folder (`tests/saves_parity.rs`); the Filters rules and owner names (`tests/sources_parity.rs`); the log file `data/log.txt`, with the same lines and the same new files at 1 MB (`tests/log_parity.rs`); `--self-check`: the Oodle decoder, a tiny search, and loading a save, with the same `save:` line as the C# app (`tests/self_check_parity.rs`); and what the Load save tab shows (the save dropdown, the summary, the Pal list and its search, with the C# app's words and dates in US English) and the tab bar's Next button (`tests/load_save_parity.rs`); and the Filters tab: the guild and player boxes, container counts, checklists, and the Next button as boxes are clicked (`tests/filters_parity.rs`); the Target tab: species, gender, 4 required + 4 optional passives, 6 attacks, minimum IVs, the summary, availability warnings, and presets (`tests/target_parity.rs`); and the Solve tab: the readiness line, the number-box messages, the surgery list, and the sentences a search shows (`tests/solve_parity.rs`); and the Breeding Dashboard: Target Pals cards, their labels, New / select / delete, restore with nothing selected, Reset All Settings, and the start-here checkbox (`tests/dashboard_parity.rs`); and the breeding tree: cards, connectors, zoom, passive hover text, and the completion mark (`tests/tree_parity.rs`); and the About overlay's credits, links, and version label. |
| `crates/rusty-palcalc/` | **Rusty PalCalc, the program.** Slint screens (`ui/*.slint`) filled from `palcalc-app` (`src/app.rs`). So far: the window and tab bar with its Next button, the **Load save** tab (save dropdown, Browse, Load / Reload, Game Settings, the save summary, the searchable Pal list), the **Filters** tab (guild and player boxes start checked and are remembered per world, containers with their counts, the wild and bred checklists with portraits), the **Target** tab (searchable Pal, gender, Required / Optional / Attack Skills, minimum IVs, summary, presets in `data/presets.json`; the form itself starts empty every launch), the **Solve** tab (number boxes that start at 10 breeding steps, 1 wild pal, and 3 input irrelevant passives, a blank Max days box that keeps every path, and the surgery list the settings file already stores, Run / Pause / Resume / Cancel, then the ranked paths and the breeding steps), and the **Breeding Dashboard** tab (left: the save, Game Settings, and Target Pals; center: the same solver boxes on one row with short number boxes, the start-here checkbox on one line above the search result, Run, a progress bar while a search runs, and the selected path as a left-to-right tree with pan, zoom, and Fit. Hover a passive pill for that skill's description. Bred, wild, and surgery cards have a completion circle: click it to mark that step and every parent behind it done; opening Allowed Surgery Passives, Allowed Bred Pals, or Allowed Wild Pals covers that tree area, and the same button closes it; right: the same Target editor, Source Pals, and the results table). While a search is running, every option box stays locked until the search stops. The Solve tab still shows the breeding-steps text. The search is the Rust solver. Paths are not saved, and clearing the Pal clears them. Target Pals go to `data/targets.json` half a second after a card change; at launch the cards come back with no card selected, so the Target editor still starts empty. Reset All Settings asks first and keeps Target Pals, their paths, presets, and recent saves. Settings are saved to `data/settings.json` half a second after the last change. The log file, `--self-check`, and the "Something went wrong" box are in place. **About** is on the tab bar even before a save loads: who wrote this program, the original PalCalc, the credits, and Licenses. The version is 0.1.0 beta. `tests/load_save_screen.rs`, `tests/filters_screen.rs`, `tests/target_screen.rs`, `tests/solve_screen.rs`, `tests/dashboard_screen.rs`, `tests/tree_screen.rs`, and `tests/about_screen.rs` drive the window without a screen. The Pal portraits come from `PalCalc.UI/Resources/Pals`, packed in by `build.rs`. The window icon is `assets/icon.png`. On Linux the window also sets the app id `rusty-palcalc` and writes `~/.local/share/applications/rusty-palcalc.desktop` plus the icon under `~/.local/share/icons/`, because Wayland title bars read the icon from that desktop file. **GPL-3.0-or-later** (Slint's GPL option and `palcalc-ooz`). |
| `prototypes/slint-trial/` | A small Slint app that tries what the real screens need: dark theme, a searchable Pal dropdown, a zoomable breeding tree with portraits, one-file builds. Not shipped. |
| `parity/PalCalc.AppParityDump/` | A small C# program that runs the Avalonia app's own code without a window (its view models and services) and writes what it does as JSON, for `crates/palcalc-app`'s tests. It goes when the C# app is removed. |
| `parity/PalCalc.ParityDump/` | A small C# program that writes what the C# engine reads as plain JSON (game data; unpacked saves as lengths and hashes; what the save reader finds inside each save; the players, world details, and Pals read from it; what the solver is asked; how the app describes a path). Each crate's `tests/*parity.rs` runs it and compares. It stays after the C# app is removed, without its `solver-*` and `path-text` commands (they use the bridge and the app's text code). |
| `bridge/PalCalc.Solver.Rust/` | The C# bridge. `RustBreedingSolver` is used like the C# `BreedingSolver`. `dotnet build` runs `cargo build` for you. |
| `bridge/PalCalc.Solver.Rust.Tests/` | Tests: the Rust solver's answers against the C# solver's (whole searches and single formulas), plus progress, Pause, Cancel, and errors. |
| `bridge/PROTOCOL.md` | The JSON formats and C functions the bridge uses. |
| `packaging/` | `build-library.sh` builds the solver library for a download (`linux` or `windows`); `check-library.sh` checks it will load on users' machines. |

CI: `.github/workflows/rust.yml` runs format, lint, and tests (including the C# comparisons) for the whole workspace and the bridge on Linux and Windows, builds and checks both solver libraries, and builds Rusty PalCalc and the Slint trial for both systems (download them from the run's Summary page, artifact `rusty-palcalc-linux` or `-windows`).

## Try Rusty PalCalc

```fish
cd rust
cargo run --release -p rusty-palcalc
```

Its settings go in `target/release/data/`, apart from the C# app's. `cargo run --release -p rusty-palcalc -- --screenshot <folder> [world folder]` draws the Load save, Filters, Target, Solve, and Breeding Dashboard tabs into PNG files without opening a window. A search draws the tree, and the last shots are About and Licenses.

## Build and test (fish)

You need Rust (`sudo pacman -S rustup`, then `rustup default stable`) and the .NET SDK: the comparison tests run the C# program in `parity/`. To run the Rust tests without .NET, set `PALCALC_SKIP_CSHARP_PARITY=1` (CI never skips them).

To also compare real saves with the C# reader, point `PALCALC_TEST_SAVES` at a folder of them (every `.sav` file and every world folder under it is checked; saves stay on your computer and are never committed):

```fish
PALCALC_TEST_SAVES=/path/to/saves cargo test --release -p palcalc-save -p palcalc-gvas -p palcalc-savegame -p palcalc-solver -p palcalc-app
```

To compare a real `data/` folder (the C# app's settings, Target Pals, and presets) the same way, point `PALCALC_TEST_DATA` at it. The test only reads it:

```fish
PALCALC_TEST_DATA=/path/to/data cargo test --release -p palcalc-app --test settings_parity
```

```fish
cd rust
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd ..
dotnet test rust/bridge/PalCalc.Solver.Rust.Tests/PalCalc.Solver.Rust.Tests.csproj -warnaserror
```

## The Slint trial

```fish
cd rust
cargo run --release -p slint-trial
```

- **Searchable dropdown:** click the box, type part of a name, press Enter or click a Pal.
- **Breeding tree:** a sample layout (not a real path). The mouse wheel zooms around the cursor, dragging pans, Fit shows the whole tree.
- **About:** the "Made with Slint" credit the real app carries.

`cargo run --release -p slint-trial -- --screenshot <folder>` draws each tab into PNG files without opening a window. The trial's tests (`tests/headless.rs`) drive the real screens the same way, with clicks, typing, the wheel, and dragging, so screen behavior is tested in CI.

Its Pal list comes from `palcalc-data`.

What the trial found:
- The tree pans with its own drag handling. Slint's built-in scroll area keeps gliding after the mouse is let go, and a small wobble just before letting go could fling the tree hundreds of pixels.
- Fonts are found through fontconfig, which is loaded at runtime (`fontique`'s `fontconfig-dlopen`), so building needs no system packages and the Linux file needs only the C library and GCC's runtime (`libc`, `libm`, `libgcc_s`). A Linux file built on Ubuntu 22.04 runs on glibc 2.35 and newer.
- The release file is about 27 MB with all 302 portraits packed in.

## Licenses

The code in this workspace is MIT, except `crates/palcalc-ooz`, which is **GPL-3.0-or-later** because it's translated from ooz, and `crates/rusty-palcalc` (the program), which is **GPL-3.0-or-later** because it includes both and uses Slint under its GPL option. So the Rusty PalCalc download, which includes it, is covered by the GPL-3.0 as a whole: each release must offer its source (this repository at the release's tag) and carry the GPL text. That's the same deal the C# download already has for `libooz`; there the library is a separate file, here it's built in. The MIT code stays MIT on its own.

- **Save files** (`palcalc-save`) use `flate2` with `miniz_oxide`, `adler2`, `simd-adler32`, `crc32fast`, and `cfg-if` for zlib, all usable under the MIT License. The About window's Licenses view lists the crates built into Rusty PalCalc.
- **Slint** is used under its GPL-3.0 option (Rusty PalCalc is GPL as a whole already); About carries the "Made with Slint" credit. The Slint trial app used the Royalty-free License 2.0, which asks for that credit.
- **Rusty PalCalc** also uses `rfd` (file dialog), `open` (opens the log folder and links), `chrono` (local time in the log and dates), and `log`, all MIT or MIT/Apache-2.0. The full crate list is in `crates/rusty-palcalc/Licenses/THIRD-PARTY-NOTICES.txt`.
- The solver ships these crates inside its library, all used under the MIT License: `serde`, `serde_core`, `serde_json`, `itoa`, `zmij`, `memchr`, `rayon`, `rayon-core`, `crossbeam-deque`, `crossbeam-epoch`, `crossbeam-utils`, `either`. They're listed in the Avalonia download's `THIRD-PARTY-NOTICES.txt`; when the solver gains a crate, add it there too. (`serde_derive`, `syn`, `quote`, `proc-macro2`, and `unicode-ident` run only while building.)

## How the C# app talks to the Rust solver

See [bridge/PROTOCOL.md](bridge/PROTOCOL.md). In short:

- Rust exports plain C functions named `pcs_*` (see `crates/palcalc-solver/src/lib.rs`).
- Game data (Pals, passives, attacks, breeding table) is sent once and kept in Rust under a handle.
- Each search is one JSON request. Progress and Pause/Cancel go through two callbacks.
- Replies are JSON: `{"ok":true,"value":...}` or `{"ok":false,"error":"..."}`. A Rust panic becomes an error message instead of a crash.

In the app, the **Solver** setting (Solve tab and Breeding Dashboard & Tree) picks Rust (the default) or C#. If the Rust library can't be loaded, or a search fails in it, that search runs in C# and the outcome says so; the details go to `data/log.txt`. `--self-check` runs a tiny search in both. The single-file download packs the library inside (`BundleRustSolver` in the app's `.csproj`); each release builds it with `packaging/build-library.sh`.

## Removing the C# bridge (step 6)

Every line outside `rust/` that exists only for the bridge carries a `RUST-SOLVER` comment:

```fish
grep -rn RUST-SOLVER . --exclude-dir=bin --exclude-dir=obj --exclude-dir=target
```

They are:
- `PalCalc.Solver/PalCalc.Solver.csproj`: one line that lets the bridge tests reach the C# solver's internal formulas.
- `PalCalc.UI.Avalonia/PalCalc.UI.Avalonia.csproj`: the reference to `PalCalc.Solver.Rust` and the `BundleRustSolver` step.
- `PalCalc.UI.Avalonia/Services/RustSolverEngine.cs` and `PalCalc.UI.Avalonia.Tests/SolverChoiceTests.cs`: whole files.
- The Solver setting: `SolverSettingsViewModel.cs`, `PortableSettings.cs`, `RememberedSettings.cs`, `MainWindowViewModel.cs` (reset), `HelpText.cs`, and the dropdowns in `SolverResultsView.axaml` and `BreedingTreeView.axaml`.
- `App.axaml.cs`: the `engine:` argument.
- The outcome notice: `BreedingSolverEngine.cs` (`Notice`) and `SolverResultsViewModel.cs` (`AppendNotice`).
- `README.md`: the Rust notes in "For contributors".
- `packaging/build-local.sh` and `.github/workflows/avalonia-release.yml`: the marked library steps and the `rust-solver` job.
- `PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt`: the "Rust solver" section (no marker, since the app shows this file).
- `SelfCheck.cs` (`CheckRustSolver`), plus the marked lines in `SelfCheckTests.cs`, `PortableSettingsTests.cs`, and `SolverResultsViewModelTests.cs`.

At step 6 most of these go away with the C# Avalonia app itself.
