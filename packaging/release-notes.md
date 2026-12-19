**PalCalc Avalonia Edition**, an automatic Palworld breeding tree calculator for Linux and Windows. Written by zechs83, based on the original [PalCalc by Tyler Camp](https://github.com/tylercamp/palcalc).

Steam saves only. **Xbox / Game Pass saves are not supported.** For those, use the original [PalCalc](https://github.com/tylercamp/palcalc) on Windows.

## What's new in VERSION

CHANGES

Full history: [CHANGELOG.md](https://github.com/zechs83/palcalc/blob/main/CHANGELOG.md)

## Download

Pick the one file for your system. Nothing to install, and you don't need .NET.

- **Linux (64-bit, glibc 2.35 or newer: CachyOS, Arch, Ubuntu 22.04+, Linux Mint 21+, Debian 12+, Fedora 36+):** `PalCalc-Avalonia-Edition-VERSION-linux-x64`
- **Windows 10 and 11 (64-bit):** `PalCalc-Avalonia-Edition-VERSION-win-x64.exe`

Put the file in its own folder first, for example `~/Games/PalCalc` or `Documents\PalCalc`. The app keeps its settings in a `data` folder beside the file.

## Running it on Linux

Your browser saves downloads without permission to run, so allow that once:

- **In your file manager:** right-click the file, open **Properties** → **Permissions**, and turn on the option to allow running it as a program (it's named "Allow executing file as program" or "Executable as Program", depending on your system). Then double-click the file.
- **Or in a terminal:** `chmod +x PalCalc-Avalonia-Edition-*-linux-x64` and then `./PalCalc-Avalonia-Edition-*-linux-x64`.

## Running it on Windows

The file isn't signed with a paid certificate, so the first time you open it Windows shows **"Windows protected your PC"**. Click **More info**, then **Run anyway**. Windows remembers that choice for this file.

If a save won't load with a message about libooz, install the [Microsoft Visual C++ Redistributable (x64)](https://aka.ms/vc14/vc_redist.x64.exe) and try again.

## Licenses

PalCalc is under the MIT License (`LICENSE.txt`). The download includes libooz, which is under GPL-3.0-or-later (`GPL-3.0.txt`); `THIRD-PARTY-NOTICES.txt` says where its source is and lists the other libraries. The same texts are in the app under **About → Licenses**.

PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc.
