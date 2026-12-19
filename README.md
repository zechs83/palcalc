# PalCalc Avalonia Edition

**An automatic Palworld breeding tree calculator, rebuilt for Linux.**

PalCalc Avalonia Edition was written by [zechs83](https://github.com/zechs83), based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc). It is a new interface built with [Avalonia UI](https://avaloniaui.net/). It uses the same breeding engine, game data, and save reader as the original, so the answers are the same. It runs on Linux today, with a Windows download planned.

Load your save, choose exactly what you want, and PalCalc builds complete breeding trees from the Pals you already own. It compares paths by breeding and inheritance odds, not just the number of steps, and accounts for passive skills, attack skills, and IVs.

PalCalc runs locally and reads your save files directly. It never changes your save.

> **Xbox / Game Pass saves are not supported.** Reading Xbox saves needs Windows-only code. If you play on Xbox or Game Pass, use the original [tylercamp/palcalc](https://github.com/tylercamp/palcalc) on Windows.

[Releases](https://github.com/zechs83/palcalc/releases) · [Report a problem](https://github.com/zechs83/palcalc/issues) · [Original PalCalc](https://github.com/tylercamp/palcalc)

## Get it

Ready-to-run downloads are coming soon on the [Releases](https://github.com/zechs83/palcalc/releases) page. Until then, run it from source.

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

The Avalonia app targets .NET 11 on x64. The engine libraries target .NET 9 and build on Linux.

```fish
dotnet build PalCalc.UI.Avalonia/PalCalc.UI.Avalonia.csproj -warnaserror
dotnet test PalCalc.UI.Avalonia.Tests/PalCalc.UI.Avalonia.Tests.csproj -warnaserror
dotnet run --project PalCalc.UI.Avalonia
```

The main projects:

- [`PalCalc.Model`](./PalCalc.Model/) contains game data and shared domain models
- [`PalCalc.SaveReader`](./PalCalc.SaveReader/) reads Palworld save files
- [`PalCalc.Solver`](./PalCalc.Solver/) calculates and compares breeding paths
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

The Linux build includes `libooz.so`, built from [ooz by zao](https://github.com/zao/ooz), which is licensed under the GNU General Public License, version 3 or later. Its source commit is listed in [`libooz.source.txt`](./PalCalc.SaveReader/runtimes/linux-x64/native/libooz.source.txt).

PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc. All Palworld assets are owned by Pocket Pair, Inc.
