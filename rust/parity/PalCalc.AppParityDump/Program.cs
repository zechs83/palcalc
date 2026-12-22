// PalCalc.AppParityDump: what the C# Avalonia app's own code does, as JSON, for the Rust
// crate that replaces it (rust/crates/palcalc-app). Usage:
//
//   PalCalc.AppParityDump settings <cases.json> <out.json>
//   PalCalc.AppParityDump saves <cases.json> <out.json>
//   PalCalc.AppParityDump sources <cases.json> <out.json>
//   PalCalc.AppParityDump log <cases.json> <out.json>
//   PalCalc.AppParityDump self-check <cases.json> <out.json>
//   PalCalc.AppParityDump load-save <cases.json> <out.json>
//   PalCalc.AppParityDump filters <cases.json> <out.json>
//   PalCalc.AppParityDump target <cases.json> <out.json>
//   PalCalc.AppParityDump solve <cases.json> <out.json>
//   PalCalc.AppParityDump dashboard <cases.json> <out.json>
//   PalCalc.AppParityDump tree <cases.json> <out.json>
//
// settings: the files in data/ (settings.json, targets.json, presets.json) read, the
//   settings they hold restored into the app's view models and saved again, and the search
//   settings they give (see Settings.cs).
// saves: finding saves and turning typed paths into world folders (see Saves.cs).
// sources: the Filters rules and owner names on a world (see Sources.cs).
// log: the log file in data/ (see LogFile.cs).
// self-check: --self-check's save line and sample search (see SelfCheckDump.cs).
// load-save: what the Load save screen shows (see LoadSaveDump.cs).
// filters: what the Filters screen shows as its boxes are clicked (see FiltersDump.cs).
// target: what the Target screen shows as its pickers and presets change (see TargetDump.cs).
// solve: what the Solve screen shows before a search (see SolveDump.cs).
// dashboard: Target Pals cards, Reset, and Start here next time (see DashboardDump.cs).
// tree: breeding-tree cards, connectors, and zoom math (see TreeDump.cs).
using System.Text.Json;

switch (args)
{
    case ["settings", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            Settings.Write(w, cases);
            return 0;
        }

    case ["saves", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            Saves.Write(w, cases);
            return 0;
        }

    case ["sources", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            Sources.Write(w, cases);
            return 0;
        }

    case ["log", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            LogFile.Write(w, cases);
            return 0;
        }

    case ["self-check", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            SelfCheckDump.Write(w, cases);
            return 0;
        }

    case ["load-save", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            LoadSaveDump.Write(w, cases);
            return 0;
        }

    case ["filters", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            FiltersDump.Write(w, cases);
            return 0;
        }

    case ["target", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            TargetDump.Write(w, cases);
            return 0;
        }

    case ["solve", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            SolveDump.Write(w, cases);
            return 0;
        }

    case ["dashboard", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            DashboardDump.Write(w, cases);
            return 0;
        }

    case ["tree", var cases, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file);
            TreeDump.Write(w, cases);
            return 0;
        }

    default:
        Console.Error.WriteLine("usage: PalCalc.AppParityDump settings|saves|sources|log|self-check|load-save|filters|target|solve|dashboard|tree <cases.json> <out.json>");
        return 2;
}
