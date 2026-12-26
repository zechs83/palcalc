# Changelog

What changed in each version of Rusty PalCalc, newest first.

<!--
  When a version is released, add a section for it at the top, headed with the
  version and an optional date (for example "## 0.1.0-beta - Jan 5, 2027"). Versions follow semver.org.
  Write it for players, not programmers.
-->

## Unreleased

- The Load save tab now lists each player in the save under **Detected Players**, showing whether their player file and Dimensional Pal Storage file were found, plus whether the Global Palbox was found.
- When player files are missing (for example a server save copied without its Players folder), the Load save tab and the dashboard's Save pane now warn that those players' Dimensional Pal Storage can't be read.
- When the fastest result is a Pal you already own, an amber note now says so and points you to the other results for ways to breed more. The results list is highlighted for a moment when the search finishes.
- New **Avoid Philanthropist Pals** checkbox on the Solve tab and the dashboard (off by default). It keeps your Pals with Philanthropist out of a search, so their children can't inherit it, unless your target asks for Philanthropist.
- Gold and rainbow passives on the breeding tree now have their in-game look, with the triangle pattern behind them. Rainbow ones fade from green to purple instead of being dark red.
- Hovering a Pal's picture or name on the breeding tree shows its Paldex number. The tooltips there also have a solid dark background now, so they are easier to read.
- Hovering **Minimum IVs** on the Target editor explains which of your Pals a search picks when several would work equally.

## 0.1.0-beta.3 - Dec 23, 2026

- The Target tab's passive and attack lists now check whether each skill can actually reach the chosen Pal: your Pals that have it must be close enough within Max Breeding Steps, wild Pals must be allowed and close enough, and surgery must be allowed and within Max gold.
- Skills that can't be used are greyed out and can't be picked. Hovering the warning sign lists each reason.
- A chosen skill that can't be used (for example from a preset) shows the same reasons when you hover its box.
- New Search Passive Skills panel, opened with the 🔍 button beside Presets on the Target editor. It lists every passive with its tier and description, finds them by name or description even with small typos, and sorts by any column.
- Passive skill rank icons on the breeding tree are now the game's own icons, so the higher ranks are no longer squashed or overlapped.
- Hovering a greyed-out skill in the Target pickers now shows why it can't be used (the reasons didn't appear before).
- Fixed the Target editor staying locked after a search finished or was canceled, if a skills tab was clicked while it ran.
- The Pal, passive, and attack pickers on the Target editor now also find near matches, so a small typo like "lmaball" still finds Lamball. Typing a Paldeck number lists every Pal whose number contains it.
- New Export Save CSV button on the Load save tab and in the dashboard's Save pane. It writes every Pal in your save to a spreadsheet file: species, gender, level, owner, location, map coordinates of its base, IVs, passives, and attacks.
- On the breeding tree, an owned male and female pair that can be used as either gender is now one card listing both Pals side by side, with a purple glowing border, instead of three cards.
- A new copy now comes with eleven passive presets, each a full set of four passives: Combat Pal, Tank, Worker Pal, Low-Upkeep Worker, Night Shift Worker, Mount, Flying Mount, Water Mount, Rancher, Party Buddy, and Gathering Buddy. They can be renamed, changed, or deleted like your own. If you already have saved presets, nothing changes.
- The **About** button is now a **Help** menu with Debug Logging, Export Crash Log, Check for Updates (not working yet), and About.
- **Debug Logging** adds more detail to the log until the app closes. Turn it on, then repeat a problem before reporting it.
- **Export Crash Log** saves a ZIP to attach to a bug report: your settings, Target Pals, presets, saved paths, log files, and the last two saves you loaded. It includes your save files, so share it only with people you trust. It's also on the "Something went wrong" box.
- The Target editor's Minimum IVs box and skills box each have their own **Reset** button, which clears only that box. The Reset button at the top is now **Reset All** and clears the whole Target.
- Fixed a minimum IV box keeping its number after Reset when you had typed in it.
- The breeding tree no longer has long, crossing lines when one Pal is used for several breedings. That Pal now gets a card beside each breeding it feeds, marked **Used 2×**, **Used 3×**, and so on, and every card sits right next to the one it breeds into.

## 0.1.0-beta.2 - Dec 23, 2026

- Surgery gold is no longer counted twice when optional surgery is added on top of required surgery. The original PalCalc has the same fix.
- The version is shown exactly as tagged (0.1.0-beta.2).
- About and the README now say plainly that Rusty PalCalc is free, comes with no warranty, and is used at your own risk.
- The Licenses window and the downloads now carry the full copyright notice and license text of everything built into the program.

## 0.1.0-beta - Dec 22, 2026

The first version of Rusty PalCalc, a Palworld breeding calculator for Linux and Windows based on the original PalCalc by Tyler Camp.

- Reads Steam saves on Linux (including Proton and Flatpak Steam) and Windows. Xbox and Game Pass saves aren't supported.
- Step-by-step tabs (Load save, Filters, Target, Solve) and a Breeding Dashboard with the ranked results and a zoomable breeding tree.
- The breeding tree shows each Pal's passives two to a row, wanted ones first, with what each passive does on hover. Arrows run straight from parent to child and go around cards instead of over them.
- Targets with required and optional passives, minimum IVs, attack skills, and gender. Passive presets can be saved.
- Search options for wild Pals, gold, surgery, gender reversers, and Special Cakes.
- Settings, Filters, recent saves, Target Pals, presets, and each Target Pal's last breeding paths are kept in a `data` folder beside the program. A card's paths come back after a restart, with a note if the game has saved since.
- Downloads for Linux (`.tar.gz`) and Windows (`.zip`): unpack and double-click. No install needed, and nothing is written outside the program's folder. On Windows it opens without a console window.
