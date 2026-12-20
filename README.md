# PalCalc Avalonia Edition

**An automatic Palworld breeding tree calculator for Linux and Windows.**

PalCalc Avalonia Edition was written by [zechs83](https://github.com/zechs83), based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc). It is a new interface built with [Avalonia UI](https://avaloniaui.net/). It uses the same breeding engine, game data, and save reader as the original, so the answers are the same. It runs on 64-bit Linux (including CachyOS and other Arch-based systems) and 64-bit Windows 10 and 11.

Load your save, choose exactly what you want, and PalCalc builds complete breeding trees from the Pals you already own. It compares paths by breeding and inheritance odds, not just the number of steps, and accounts for passive skills, attack skills, and IVs.

PalCalc runs locally and reads your save files directly. It never changes your save.

> **Xbox / Game Pass saves are not supported.** Reading Xbox saves needs Windows-only code. If you play on Xbox or Game Pass, use the original [tylercamp/palcalc](https://github.com/tylercamp/palcalc) on Windows.

[Releases](https://github.com/zechs83/palcalc/releases) · [Report a problem](https://github.com/zechs83/palcalc/issues) · [Original PalCalc](https://github.com/tylercamp/palcalc)

## Get it

Download one file from the [latest release](https://github.com/zechs83/palcalc/releases/latest). There's nothing to install, and you don't need .NET.

- **Linux:** `PalCalc-Avalonia-Edition-v…-linux-x64` (64-bit, glibc 2.35 or newer: Ubuntu 22.04, Linux Mint 21, Debian 12, Fedora 36, or newer; CachyOS and Arch are fine)
- **Windows:** `PalCalc-Avalonia-Edition-v…-win-x64.exe`

Put the file in its own folder first, for example `~/Games/PalCalc` or `Documents\PalCalc`. The app keeps its settings in a `data` folder beside the file, so you can move the whole folder to another computer.

### Linux: allow the file to run (once)

Browsers save downloads without permission to run.

- **In your file manager:** right-click the file, open **Properties** → **Permissions**, and turn on the option to allow running it as a program (it's named "Allow executing file as program" or "Executable as Program", depending on your system). Then double-click the file.
- **Or in a terminal** (fish or bash):

```fish
cd ~/Games/PalCalc
chmod +x PalCalc-Avalonia-Edition-*-linux-x64
./PalCalc-Avalonia-Edition-*-linux-x64
```

### Windows: "Windows protected your PC"

The `.exe` isn't signed with a paid certificate, so the first time you open it Windows shows **"Windows protected your PC"**. Click **More info**, then **Run anyway**. Windows remembers that choice for this file.

### Updating

See what changed in [CHANGELOG.md](./CHANGELOG.md). Download the new file from the latest release and put it in the same folder, replacing the old one. Your `data` folder stays, so your settings and Target Pals carry over.

### Run from source (optional)

1. Install the [.NET 11 SDK](https://dotnet.microsoft.com/download). On Arch-based distributions: `sudo pacman -S dotnet-sdk`
2. Download the code and start the app:

```fish
git clone https://github.com/zechs83/palcalc.git
cd palcalc
dotnet run --project PalCalc.UI.Avalonia
```

To update later, run `git pull` in the `palcalc` folder, then start the app the same way.

## How it works

The first four tabs walk you through a search. The last tab puts almost every option next to the breeding tree.

1. **Load save:** pick your world from the list. Steam saves are found automatically, including Proton and Flatpak Steam on Linux. You can also browse to any `Level.sav`, such as a copy of a server save.
2. **Filters:** choose which guilds, players, and containers (Palbox, party, bases, viewing cages) to use, and which wild or bred Pals are allowed.
3. **Target:** choose the Pal, gender, required and optional passive skills, attack skills, and minimum IVs.
4. **Solve:** set the search limits and run the solver. Results are ranked, and each one comes with step-by-step breeding instructions.
5. **Breeding Dashboard & Tree:** a three-pane workspace with your saved Target Pals, the solver settings, the breeding tree, and the results table.

Every breeding step says where to find the Pals it needs, what to equip, and about how long the step takes.

Settings, filters, your Target Pals list, and passive presets are saved in a `data` folder beside the app. Nothing is written to your home folder's config directories, so you can copy the whole folder to another computer. The same folder holds `log.txt`, which is handy to attach when you [report a problem](https://github.com/zechs83/palcalc/issues). It lists file paths on your computer, so look it over before sharing.

## Features

- **Start with the Pals you actually have**
  - Steam save detection on Linux, plus any `Level.sav` you browse to
  - Routes use your owned Pals, and wild Pals only when you allow them
  - Focus the search on specific guilds or players
- **Ask for exactly the Pal you want**
  - Species, gender, up to 4 required and 4 optional passive skills, up to 6 attack skills, and minimum IVs in one search
  - Passive Skill Presets for combinations you use often
  - Keep several Target Pals on the dashboard and switch between them
- **Get a complete plan with realistic estimates**
  - Paths are compared by their chances of success, not just their number of steps
  - Time estimates account for gender odds and the chances of inheriting passives, attacks, and IVs
  - Gender Reversers, Surgery Table options, and Special Cakes are included when you enable them
  - You control the limits for breeding steps, wild Pals, and unwanted passives
- **Easy to come back to**
  - "Start here next time" opens your last save on the dashboard when the app starts
  - Reset All Settings to Default puts the settings back without touching your Target Pals or presets

Curious how PalCalc reaches its answers? Start with the [Palworld breeding mechanics and probabilities](./PALWORLD-BREEDING-MECHANICS.md). [PalCalc's limitations](./LIMITATIONS.md) explains which breeding options the solver skips and where its estimates simplify the game. For more detail, read about the [full solver process](./PalCalc.Solver/README.md) or follow the example [step-by-step passive inheritance calculation](./PalCalc.Solver/README-BREED-ESTIMATE.md).

PalCalc's save support is based on [palworld-save-tools by cheahjs](https://github.com/cheahjs/palworld-save-tools). Its breeding-effort calculations were first built on community research into [passive inheritance mechanics](https://www.reddit.com/r/Palworld/comments/1af9in7/passive_skill_inheritance_mechanics_in_breeding/).

## For contributors

The Avalonia app targets .NET 11 on x64. The engine libraries target .NET 9 and build on Linux. Building the app also builds the Rust solver, so you need Rust too (`sudo pacman -S rustup`, then `rustup default stable`); see [rust](./rust/README.md). <!-- RUST-SOLVER -->

```fish
dotnet build PalCalc.UI.Avalonia/PalCalc.UI.Avalonia.csproj -warnaserror
dotnet test PalCalc.UI.Avalonia.Tests/PalCalc.UI.Avalonia.Tests.csproj -warnaserror
dotnet run --project PalCalc.UI.Avalonia
```

To build the two downloads into `dist/` (the Windows file is cross-built, so this works on Linux):

```fish
bash packaging/build-local.sh 1.0.0
```

The Windows file's Rust solver is cross-built with MinGW-w64 (`sudo pacman -S mingw-w64-gcc`). Without it the script still builds both files, and the Windows one uses the C# solver; release builds from GitHub always include it. <!-- RUST-SOLVER -->

A downloaded file can test itself without opening a window: `--self-check` checks that the save decompressor loads and that the Rust solver gives the same answer as the C# one, and with a save folder after it, reads that save. Pushing a version tag such as `v1.0.0` runs [the release workflow](./.github/workflows/avalonia-release.yml), which builds both files, checks the Windows one on Windows, and creates the GitHub Release.

The main projects:

- [`PalCalc.Model`](./PalCalc.Model/) contains game data and shared domain models
- [`PalCalc.SaveReader`](./PalCalc.SaveReader/) reads Palworld save files
- [`PalCalc.Solver`](./PalCalc.Solver/) calculates and compares breeding paths
- [`rust`](./rust/) is Rusty PalCalc, the Rust version of PalCalc, being built one section at a time. Its solver is already the app's default: several times faster than the C# one
- [`PalCalc.UI.Avalonia`](./PalCalc.UI.Avalonia/) is this app
- [`PalCalc.UI`](./PalCalc.UI/) is the original Windows WPF app. It is kept unchanged so game-data updates from the original project stay easy to bring in.

To update Palworld game data, use [`PalCalc.GenDB`](./PalCalc.GenDB/). It rebuilds `PalCalc.Model/db.json` from locally installed game files; do not edit that file manually. See the [database-generation guide](./PalCalc.GenDB/README.md) for setup instructions.

For mechanics research, use the [research introduction](docres/research/palworld-breeding/README.md)
to choose a starting point:

- [Review existing findings](docres/research/palworld-breeding/README.md#review-existing-findings)
- [Investigate another mechanic](docres/research/palworld-breeding/README.md#run-an-assessment-yourself)
- [Check a new game version](docres/research/palworld-breeding/README.md#check-a-game-update)

Bug reports and pull requests for this edition are welcome in [GitHub Issues](https://github.com/zechs83/palcalc/issues). Problems with the original Windows app belong in the [original project's issues](https://github.com/tylercamp/palcalc/issues).

## License

PalCalc is available under the [MIT License](./LICENSE.txt), Copyright (c) 2024 Tyler Camp.

The downloads include libooz (`libooz.so` on Linux, `libooz.dll` on Windows), both built by this project from [zao's version of ooz](https://github.com/zao/ooz) (originally written by [Powzix](https://github.com/powzix/ooz); a copy of the exact source is kept at [zechs83/ooz](https://github.com/zechs83/ooz)), which is licensed under the GNU General Public License, version 3 or later ([full text](./PalCalc.UI.Avalonia/Licenses/GPL-3.0.txt)). Where its source is, and the licenses of the other libraries, are in [`THIRD-PARTY-NOTICES.txt`](./PalCalc.UI.Avalonia/Licenses/THIRD-PARTY-NOTICES.txt). The app shows the same texts under **About → Licenses**.

PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc. All Palworld assets are owned by Pocket Pair, Inc.
