# Changelog

What changed in each version of Rusty PalCalc, newest first.

<!--
  When a version is released, add a section for it at the top, headed with the
  version and an optional date (for example "## 0.1.0 beta - Jan 5, 2027").
  Write it for players, not programmers.
-->

## 0.1.0 beta (not released yet)

The first version of Rusty PalCalc, a Palworld breeding calculator for Linux and Windows based on the original PalCalc by Tyler Camp.

- Reads Steam saves on Linux (including Proton and Flatpak Steam) and Windows. Xbox and Game Pass saves aren't supported.
- Step-by-step tabs (Load save, Filters, Target, Solve) and a Breeding Dashboard with the ranked results and a zoomable breeding tree.
- Targets with required and optional passives, minimum IVs, attack skills, and gender. Passive presets can be saved.
- Search options for wild Pals, gold, surgery, gender reversers, and Special Cakes.
- Settings, Filters, recent saves, Target Pals, presets, and each Target Pal's last breeding paths are kept in a `data` folder beside the program.
- Downloads for Linux (`.tar.gz`) and Windows (`.zip`): unpack and double-click. No install needed, and nothing is written outside the program's folder.

Earlier v1.0.x releases in this repository were a different app, PalCalc Avalonia Edition, which Rusty PalCalc replaces.
