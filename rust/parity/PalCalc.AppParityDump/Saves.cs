// saves <cases.json> <out.json>: the C# app's save finding (SaveLocator) and path
// handling (SaveFolderResolver), for rust/crates/palcalc-app/tests/saves_parity.rs.
//
// Each case is { "home", "localAppData" (or null), "inputs": [text or null, ...],
// "vdfs": [text, ...] }, on folders the test made. For each case this writes:
//   "roots":     SaveLocator.SaveGamesRoots(home, localAppData);
//   "libraries": SaveLocator.SteamLibraries(home);
//   "found":     SaveLocator.FindAll(roots): folder, label, and the time as ticks (run
//                with TZ=UTC, so local time is UTC);
//   "inputs":    for each input, SaveFolderResolver.NormalizeSavePath and
//                ResolveWorldFolder (the folder, or the message it shows);
//   "vdfs":      SaveLocator.ParseLibraryFolders of each text.
// Relative inputs are read from the working folder, which the test sets.
using System.Text.Json;
using PalCalc.UI.Avalonia.Services;

static class Saves
{
    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            var home = c.GetProperty("home").GetString()!;
            var local = c.GetProperty("localAppData").GetString();
            w.WriteStartObject();
            var roots = SaveLocator.SaveGamesRoots(home, local);
            Strings(w, "roots", roots);
            Strings(w, "libraries", SaveLocator.SteamLibraries(home));
            w.WriteStartArray("found");
            foreach (var save in SaveLocator.FindAll(roots))
            {
                w.WriteStartObject();
                w.WriteString("folder", save.WorldFolder);
                w.WriteString("label", save.Label);
                w.WriteNumber("ticks", save.LastModified.Ticks);
                w.WriteEndObject();
            }
            w.WriteEndArray();

            w.WriteStartArray("inputs");
            foreach (var input in c.GetProperty("inputs").EnumerateArray())
            {
                var text = input.GetString();
                w.WriteStartObject();
                w.WriteString("normalized", SaveFolderResolver.NormalizeSavePath(text, home));
                try
                {
                    w.WriteString("resolved", SaveFolderResolver.ResolveWorldFolder(text, home));
                }
                catch (SaveLoadException ex)
                {
                    w.WriteString("error", ex.Message);
                }
                w.WriteEndObject();
            }
            w.WriteEndArray();

            w.WriteStartArray("vdfs");
            foreach (var vdf in c.GetProperty("vdfs").EnumerateArray())
            {
                w.WriteStartArray();
                foreach (var path in SaveLocator.ParseLibraryFolders(vdf.GetString()!))
                    w.WriteStringValue(path);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static void Strings(Utf8JsonWriter w, string name, IEnumerable<string> values)
    {
        w.WriteStartArray(name);
        foreach (var v in values)
            w.WriteStringValue(v);
        w.WriteEndArray();
    }
}
