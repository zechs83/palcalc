// dashboard <cases.json> <out.json>: what the Breeding Dashboard & Tree workspace
// shows (TargetPalListViewModel, Reset All Settings, Start here next time), for
// rust/crates/palcalc-app/tests/dashboard_parity.rs. The search itself is not run.
//
// Each case is { "world": folder (optional), "restore": [{ "id", "species" }] (optional),
// "steps": [...] }.
// A step is one of:
//   { "op": "pickSpecies", "i" }
//   { "op": "iv", "which": 0|1|2, "text" }
//   { "op": "gender", "g": "Any"|"Male"|"Female" }
//   { "op": "clearSpecies" }
//   { "op": "resetTarget" }
//   { "op": "new" }
//   { "op": "select", "i" }
//   { "op": "delete", "i" }
//   { "op": "reset" }                 Reset All Settings to Default
//   { "op": "startHere", "on": true|false }
//   { "op": "game", "text" }          Breeding time (seconds)
//   { "op": "wild", "text" }          Max Wild Pals
//   { "op": "gold", "text" }
//   { "op": "tab", "i" }
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class DashboardDump
{
    sealed class NoPicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        var db = PalDB.LoadEmbedded();
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            var window = NewWindow(db);
            if (c.TryGetProperty("world", out var world) && world.ValueKind == JsonValueKind.String)
            {
                window.LoadSave.SavePath = world.GetString()!;
                if (window.LoadSave.LoadCommand.CanExecute(null))
                    window.LoadSave.LoadCommand.ExecuteAsync(null).GetAwaiter().GetResult();
                OriginalDefaults.CheckFreshPlayers(window);
            }

            if (c.TryGetProperty("restore", out var restore) && restore.ValueKind == JsonValueKind.Array)
            {
                var snapshots = new List<TargetPalSnapshot>();
                foreach (var item in restore.EnumerateArray())
                {
                    var id = item.GetProperty("id").GetString() ?? "";
                    var i = item.GetProperty("species").GetInt32();
                    if (window.Target.AllSpecies.Count == 0)
                        continue;
                    var option = window.Target.AllSpecies[i % window.Target.AllSpecies.Count];
                    snapshots.Add(new TargetPalSnapshot
                    {
                        Id = id,
                        Species = option.Pal,
                        SpeciesInternalName = option.Pal.InternalName,
                    });
                }
                window.TargetPals.Restore(snapshots);
            }

            window.SelectedTabIndex = 4;
            w.WriteStartObject();
            w.WriteString("emptyTitle", window.BreedingTree.EmptyTitle);
            w.WriteString("emptyMessage", window.BreedingTree.EmptyMessage);
            w.WriteString("resetTitle", MainWindowViewModel.ResetConfirmTitle);
            w.WriteString("resetMessage", MainWindowViewModel.ResetConfirmMessage.Replace("\r\n", "\n"));
            w.WriteStartArray("states");
            WriteState(w, window);
            if (c.TryGetProperty("steps", out var steps))
            {
                foreach (var step in steps.EnumerateArray())
                {
                    Apply(window, step);
                    WriteState(w, window);
                }
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static MainWindowViewModel NewWindow(PalDB db)
    {
        var load = new LoadSaveViewModel(new SaveLoadService(), new NoPicker());
        var filters = new FiltersViewModel(load, db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(db);
        var settings = new SolverSettingsViewModel();
        var solve = new SolverResultsViewModel(load, target, db, filters: filters, settings: settings);
        var window = new MainWindowViewModel(load, target, solve, db, filters);
        OriginalDefaults.ApplySolver(window);
        return window;
    }

    static void Apply(MainWindowViewModel window, JsonElement step)
    {
        var t = window.Target;
        switch (step.GetProperty("op").GetString())
        {
            case "pickSpecies":
                {
                    var i = step.GetProperty("i").GetInt32();
                    if (t.AllSpecies.Count > 0)
                        t.SelectedSpecies = t.AllSpecies[i % t.AllSpecies.Count];
                    break;
                }
            case "iv":
                {
                    var text = step.GetProperty("text").GetString() ?? "";
                    switch (step.GetProperty("which").GetInt32())
                    {
                        case 0: t.MinHpText = text; break;
                        case 1: t.MinAttackText = text; break;
                        default: t.MinDefenseText = text; break;
                    }
                    break;
                }
            case "gender":
                {
                    var label = step.GetProperty("g").GetString();
                    t.SelectedGender = t.Genders.FirstOrDefault(g => g.Label == label) ?? GenderChoice.Any;
                    break;
                }
            case "clearSpecies":
                t.ClearSpeciesCommand.Execute(null);
                break;
            case "resetTarget":
                t.ResetTargetCommand.Execute(null);
                break;
            case "new":
                window.TargetPals.NewCommand.Execute(null);
                break;
            case "select":
                {
                    var i = step.GetProperty("i").GetInt32();
                    if (i >= 0 && i < window.TargetPals.Targets.Count)
                        window.TargetPals.SelectCommand.Execute(window.TargetPals.Targets[i]);
                    break;
                }
            case "delete":
                {
                    var i = step.GetProperty("i").GetInt32();
                    if (i >= 0 && i < window.TargetPals.Targets.Count)
                        window.TargetPals.Delete(window.TargetPals.Targets[i]);
                    break;
                }
            case "reset":
                window.ResetSettingsToDefaults();
                OriginalDefaults.ApplySolver(window);
                OriginalDefaults.CheckFreshPlayers(window);
                break;
            case "startHere":
                window.LoadSave.StartOnDashboard = step.GetProperty("on").GetBoolean();
                break;
            case "game":
                window.LoadSave.GameSettings.BreedingTimeSecondsText = step.GetProperty("text").GetString() ?? "";
                break;
            case "wild":
                window.Solve.Settings.MaxWildPalsText = step.GetProperty("text").GetString() ?? "";
                break;
            case "gold":
                window.Solve.Surgery.MaxGoldCostText = step.GetProperty("text").GetString() ?? "";
                break;
            case "tab":
                window.SelectedTabIndex = step.GetProperty("i").GetInt32();
                break;
        }
    }

    static void WriteState(Utf8JsonWriter w, MainWindowViewModel window)
    {
        w.WriteStartObject();
        w.WriteBoolean("hasSave", window.LoadSave.HasSave);
        w.WriteString("saveLabel", window.LoadSave.SavePanelLabel);
        w.WriteBoolean("startHere", window.LoadSave.StartOnDashboard);
        w.WriteBoolean("showReset", window.ShowResetSettings);
        w.WriteBoolean("canReset", window.ResetAllSettingsCommand.CanExecute(null));
        w.WriteString("gameBreeding", window.LoadSave.GameSettings.BreedingTimeSecondsText);
        w.WriteBoolean("gameFarms", window.LoadSave.GameSettings.MultipleBreedingFarms);
        w.WriteString("maxWild", window.Solve.Settings.MaxWildPalsText);
        w.WriteString("maxBreeding", window.Solve.Settings.MaxBreedingStepsText);
        w.WriteString("gold", window.Solve.Surgery.MaxGoldCostText);
        w.WriteBoolean("reversers", window.Solve.Surgery.UseGenderReversers);
        w.WriteBoolean("hasSpecies", window.Target.HasSpecies);
        w.WriteString("species", window.Target.SelectedSpecies?.Name ?? "");
        w.WriteNumber("selected", IndexOf(window));
        w.WriteString("resultsHeader", window.BreedingTree.ResultsHeader);
        w.WriteString("filtersSummary", window.Filters.IncludedSummary);
        w.WriteNumber("presetCount", window.Target.Presets.Presets.Count);
        w.WriteStartArray("cards");
        foreach (var card in window.TargetPals.Targets)
        {
            w.WriteStartObject();
            w.WriteString("species", card.SpeciesName);
            w.WriteString("passives", card.PassivesSummary);
            w.WriteString("initials", card.Initials);
            w.WriteBoolean("selected", card.IsSelected);
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteEndObject();
    }

    static int IndexOf(MainWindowViewModel window)
    {
        var selected = window.TargetPals.SelectedTarget;
        if (selected is null)
            return -1;
        return window.TargetPals.Targets.IndexOf(selected);
    }
}
