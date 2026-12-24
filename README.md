<p align="center">
  <img src="docs/rusty-palcalc-icon.png" alt="Rusty PalCalc icon" width="160">
</p>

<h1 align="center">Rusty PalCalc</h1>

<p align="center"><strong>A Palworld breeding calculator for Linux and Windows.</strong></p>

<p align="center">
  <a href="https://github.com/zechs83/palcalc/actions/workflows/rust.yml"><img src="https://github.com/zechs83/palcalc/actions/workflows/rust.yml/badge.svg?branch=main&event=push" alt="Build status"></a>
  <a href="https://github.com/zechs83/palcalc/releases"><img src="https://img.shields.io/github/v/release/zechs83/palcalc?include_prereleases&sort=semver&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows-blue" alt="Platforms: Linux and Windows">
  <a href="rust/crates/rusty-palcalc/Licenses/RUSTY-PALCALC.txt"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://github.com/zechs83/palcalc/releases"><img src="https://img.shields.io/github/downloads/zechs83/palcalc/total?label=downloads" alt="Total downloads"></a>
</p>

<p align="center">
  <a href="https://github.com/zechs83/palcalc/releases"><strong>Download</strong></a> ·
  <a href="https://github.com/zechs83/palcalc/issues">Report a problem</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="LIMITATIONS.md">Limitations</a> ·
  <a href="https://github.com/tylercamp/palcalc">Original PalCalc</a>
</p>

Rusty PalCalc reads your Palworld save, finds the fastest ways to breed the Pal you want from the Pals you already own, and draws each plan as a breeding tree. It was written by [zechs83](https://github.com/zechs83), based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc). It only reads your saves and never changes them.

<p align="center">
  <img src="docs/screenshot-dashboard.png" alt="The Breeding Dashboard: search options, the breeding tree for a Penking with Legend and Artisan, and the ranked results">
</p>

> [!WARNING]
> **Xbox / Game Pass saves are not supported.** If you play on Xbox or Game Pass, use the original [tylercamp/palcalc](https://github.com/tylercamp/palcalc) on Windows.

> [!NOTE]
> This is a beta. Expect rough edges, and please [report problems](https://github.com/zechs83/palcalc/issues).

## Features

- **Finds your Steam saves** on its own, or opens any `Level.sav` you browse to.
- **Breeds from what you own:** choose which guilds, players, and storage to use, and whether wild Pals, bred Pals, surgery, gender reversers, and Special Cakes are allowed.
- **Targets passives, IVs, and attacks:** up to 4 required and 4 optional passives, minimum IVs, and attack skills, with ready-made passive presets.
- **Ranks the plans** by time, with the steps, cakes, and gold each one costs.
- **Draws the breeding tree**, with where to find each Pal and a circle to tick off each step as you go.
- **Two ways to work:** step-by-step tabs for a first search, and a Breeding Dashboard with everything on one screen.
- **Portable:** everything it keeps stays in a `data` folder beside the program. Nothing is installed.
- **Extras:** export a save's Pals to a spreadsheet (CSV), search passives by name or description, and export a crash log for bug reports.

## Download

Get the latest version from the [Releases page](https://github.com/zechs83/palcalc/releases).

| System | File | How to start it |
| --- | --- | --- |
| **Linux** (x86-64, most distros from 2022 on) | `rusty-palcalc-<version>-linux-x86_64.tar.gz` | Unpack it, then double-click `rusty-palcalc`, or run `./rusty-palcalc` in a terminal. |
| **Windows** (64-bit) | `rusty-palcalc-<version>-windows-x86_64.zip` | Unpack it (Extract All), then double-click `rusty-palcalc.exe`. |

The Windows program isn't signed, so Windows may warn about it: click **More info**, then **Run anyway**.

Keep the folder somewhere you can write to: the program keeps everything in a `data` folder beside itself. `SHA256SUMS.txt` on the release lets you check a download (`sha256sum -c SHA256SUMS.txt --ignore-missing`).

<details>
<summary><strong>Building from source</strong></summary>

You need [Rust](https://rustup.rs/), and the right Rust version is picked automatically from `rust/rust-toolchain.toml`.

```fish
git clone https://github.com/zechs83/palcalc.git
cd palcalc/rust
cargo run --release -p rusty-palcalc
```

The program ends up at `rust/target/release/rusty-palcalc` (`rusty-palcalc.exe` on Windows). You can copy it anywhere. It keeps its settings in a `data` folder beside itself.

</details>

## Using it

<details>
<summary><strong>The tabs, step by step</strong></summary>

The tabs walk you through a search, one step at a time:

1. **Load save:** pick a Steam save from the list, or browse to a `Level.sav`. Recent saves are remembered. Game Settings (breeding time, multiple breeding farms, and so on) are on this tab too. **Export Save CSV** writes every Pal in the save to a spreadsheet file.
2. **Filters:** choose which guilds, players, and storage (party, Palbox, bases, Dimensional Pal Storage, Global Palbox) to take Pals from, and which wild and bred Pals the search may use.
3. **Target:** pick the Pal you want, its gender, its required and optional passives, minimum IVs, and attack skills. Passive presets can be saved and reused.
4. **Solve:** set the search limits (breeding steps, wild Pals, gold, surgery, gender reversers, Special Cakes) and run the search. The breeding steps show as text.
5. **Breeding Dashboard:** almost every option on one screen, a list of Target Pals, the ranked results, and the selected path drawn as a tree. Drag to pan, scroll or use − / + to zoom, and Fit to see the whole tree.

The dashboard and the stepped tabs share the same settings, so a change on one shows up on the other.

</details>

<details>
<summary><strong>What is saved</strong></summary>

The `data` folder beside the program keeps:

- `settings.json`: Game Settings, search limits, Filters (per world), recent saves, and "Start here next time".
- `targets.json`: the dashboard's Target Pals list.
- `presets.json`: passive presets. A new copy starts with eleven ready-made ones (Combat Pal, Worker Pal, Mount, and more), which you can change or delete.
- `paths.json`: each Target Pal card's last breeding paths.
- `log.txt`: a log of what happened. **Help > Export Crash Log** packs it, the files above, and your last two loaded saves into one ZIP to attach to a bug report.

The **Target** tab starts empty every time. Each Target Pal card keeps its last breeding paths until you run that card again. They show when the save they came from is loaded. If the game has saved since, the results say so: run again to use your current Pals. Saved paths are dropped when an update changes the game data.

**Reset All Settings to Default** (on the dashboard) puts the settings back. It keeps your Target Pals, presets, recent saves, and the loaded save.

</details>

<details>
<summary><strong>How it differs from the original PalCalc</strong></summary>

- **Runs on Linux and Windows.** The original runs on Windows only.
- **Steam saves only.** No Xbox or Game Pass saves.
- **Rewritten in Rust.** The save reader and the breeding search are new Rust code. Tests check them against the original C# engine, so for the same save and settings they should give the same best path. See [rust/README.md](rust/README.md#c-vs-rust-differences) for the small differences.
- **Stepped tabs plus a dashboard.** The original has one main window. Here, the first four tabs guide a new user, and the Breeding Dashboard works like the original's all-in-one layout.
- **English only, dark theme only.** The original's translations are credited in About, but this program isn't translated yet.
- **The Target tab starts empty.** Each Target Pal card's last paths are saved, as the original keeps solved trees.
- **New windows start with the original's defaults:** up to 10 breeding steps, 1 wild Pal, 3 irrelevant passives on input Pals, no time limit, and every guild and player checked.

</details>

<details>
<summary><strong>Known bugs and rough edges</strong></summary>

- This is a beta. Some screens haven't had much use outside testing yet.
- **No title-bar icon on Wayland.** Wayland desktops take a window's icon from an installed desktop file, and the program doesn't write one (it writes nothing outside its `data` folder), so the title bar shows a generic icon. Windows and X11 show the Rusty PalCalc icon.
- **Results can vary a little** between searches with many equal paths. The best path stays the same, but the other paths in a long list can differ from the original app's list.
- The search has the same limits as the original solver: it can miss a valid or faster plan. See [LIMITATIONS.md](LIMITATIONS.md).

</details>

## For developers

The Rust workspace, its crates, and the test commands are described in [rust/README.md](rust/README.md). The original Windows PalCalc projects stay in this repository, so game-data updates can be synced from upstream and the C# engine can stay the reference for tests.

## Disclaimer

Rusty PalCalc is free software, provided as is, with no warranty of any kind. You use it at your own risk. The authors aren't liable for any damage or loss from using it, including lost or damaged save files. It only reads your saves and never changes them, but keep backups anyway. The exact terms are in sections 15 and 16 of the [GPL-3.0](rust/crates/palcalc-ooz/COPYING).

Rusty PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc. All Palworld assets, including the Pal portraits, are owned by Pocket Pair, Inc.

## License

Rusty PalCalc is free software under the GPL-3.0-or-later. It includes a GPL Oodle decoder and uses Slint under its GPL-3.0 option, so copies of the whole program are shared under GPL version 3. Its libraries and the original PalCalc code are MIT. Everything built into the program, with its license, is listed in [THIRD-PARTY-NOTICES.txt](rust/crates/rusty-palcalc/Licenses/THIRD-PARTY-NOTICES.txt). See also [rust/README.md](rust/README.md#licenses) and [LICENSE.txt](LICENSE.txt).
