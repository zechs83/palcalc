// load-save <cases.json> <out.json>: what the Load save screen shows (LoadSaveViewModel),
// for rust/crates/palcalc-app/tests/load_save_parity.rs. Dates are written with US English
// settings (en-US), as the Rust app writes them.
//
// Each case is one of:
//   { "load": text typed in the save box, "queries": [search text, ...],
//     "palbox": [width text, height text] or null }:
//     loads it as the Load button does and writes the error or the summary, every row,
//     for each query the list line and the rows kept (places in "rows"), the button's
//     label, the recent entry, and with "palbox" the rows' locations after that Palbox
//     size is typed;
//   { "recent": [{ "path", "label" }], "detected": [{ "folder", "label", "time" (Unix
//     seconds, or null for none) }], "savePath" }:
//     restores those recent saves and save path, then adds the detected saves, and writes
//     the dropdown's entries, the picked one, and the save path.
using System.Globalization;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class LoadSaveDump
{
    sealed class NoPicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            if (c.TryGetProperty("load", out var load))
                WriteLoad(w, c, load.GetString()!);
            else
                WriteChoices(w, c);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static void WriteLoad(Utf8JsonWriter w, JsonElement c, string input)
    {
        var vm = new LoadSaveViewModel(new SaveLoadService(), new NoPicker());
        vm.SavePath = input;
        if (vm.LoadCommand.CanExecute(null))
            vm.LoadCommand.ExecuteAsync(null).GetAwaiter().GetResult();
        w.WriteString("savePath", vm.SavePath);
        w.WriteBoolean("hasSave", vm.HasSave);
        w.WriteString("error", vm.ErrorMessage);
        w.WriteString("loadButton", vm.LoadButtonLabel);
        w.WriteString("loadButtonTip", vm.LoadButtonTip);
        if (!vm.HasSave)
            return;

        w.WriteString("worldName", vm.WorldName);
        w.WriteString("worldFolder", vm.WorldFolder);
        w.WriteString("detailLine", vm.DetailLine);
        w.WriteString("countsLine", vm.CountsLine);
        w.WriteString("playersLine", vm.PlayersLine);
        w.WriteString("guildsLine", vm.GuildsLine);
        w.WriteString("modifiedLine", vm.ModifiedLine);
        w.WriteString("savePanelLabel", vm.SavePanelLabel);
        w.WriteString("recentLabel", vm.RecentSaves[0].Label);
        w.WriteString("recentPath", vm.RecentSaves[0].Path);
        w.WriteString("listStatus", vm.ListStatus);

        var rows = vm.FilteredPals.ToList();
        w.WriteStartArray("rows");
        foreach (var r in rows)
        {
            w.WriteStartArray();
            w.WriteNumberValue(vm.Pals.ToList().IndexOf(r.SourcePal!));
            foreach (var text in new[] { r.Species, r.Nickname, r.Gender, r.Passives, r.Owner, r.Location })
                w.WriteStringValue(text);
            foreach (var n in new[] { r.Level, r.Hp, r.Attack, r.Defense })
                w.WriteNumberValue(n);
            w.WriteEndArray();
        }
        w.WriteEndArray();

        w.WriteStartArray("queries");
        foreach (var q in c.GetProperty("queries").EnumerateArray())
        {
            vm.SearchText = q.GetString()!;
            w.WriteStartObject();
            w.WriteString("status", vm.ListStatus);
            w.WriteStartArray("kept");
            foreach (var r in vm.FilteredPals)
                w.WriteNumberValue(rows.IndexOf(r));
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
        vm.SearchText = "";

        if (c.TryGetProperty("palbox", out var palbox) && palbox.ValueKind == JsonValueKind.Array)
        {
            vm.GameSettings.PalboxTabWidthText = palbox[0].GetString()!;
            vm.GameSettings.PalboxTabHeightText = palbox[1].GetString()!;
            w.WriteStartArray("locations");
            foreach (var r in rows)
                w.WriteStringValue(r.Location);
            w.WriteEndArray();
        }
    }

    static void WriteChoices(Utf8JsonWriter w, JsonElement c)
    {
        var detected = c.GetProperty("detected").EnumerateArray()
            .Select(d => new DetectedSave(
                d.GetProperty("folder").GetString()!,
                d.GetProperty("label").GetString()!,
                d.GetProperty("time").ValueKind == JsonValueKind.Null
                    ? DateTime.MinValue
                    : DateTimeOffset.FromUnixTimeSeconds(d.GetProperty("time").GetInt64()).LocalDateTime))
            .ToList();
        var vm = new LoadSaveViewModel(new SaveLoadService(), new NoPicker(), () => detected);
        var recent = c.GetProperty("recent").EnumerateArray()
            .Select((r, i) => new RecentSaveEntry
            {
                Path = r.GetProperty("path").GetString()!,
                Label = r.GetProperty("label").GetString()!,
                LastOpenedUtc = new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddMinutes(-i),
            })
            .ToList();
        vm.RestoreRemembered(c.GetProperty("savePath").GetString(), recent);
        vm.DetectSavesAsync().GetAwaiter().GetResult();

        w.WriteString("savePath", vm.SavePath);
        w.WriteNumber("selected", vm.SelectedSaveChoice is null ? -1 : vm.SaveChoices.IndexOf(vm.SelectedSaveChoice));
        w.WriteStartArray("choices");
        foreach (var choice in vm.SaveChoices)
        {
            w.WriteStartObject();
            w.WriteString("path", choice.Path);
            w.WriteString("label", choice.Label);
            w.WriteString("detail", choice.Detail);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }
}
