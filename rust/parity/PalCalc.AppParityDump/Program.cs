// PalCalc.AppParityDump: what the C# Avalonia app's own code does, as JSON, for the Rust
// crate that replaces it (rust/crates/palcalc-app). Usage:
//
//   PalCalc.AppParityDump settings <cases.json> <out.json>
//
// settings: the files in data/ (settings.json, targets.json, presets.json) read, and the
// settings they hold restored into the app's view models and saved again (see Settings.cs).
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

    default:
        Console.Error.WriteLine("usage: PalCalc.AppParityDump settings <cases.json> <out.json>");
        return 2;
}
