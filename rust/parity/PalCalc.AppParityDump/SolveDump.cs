// solve <cases.json> <out.json>: what the Solve screen shows before a search
// (SolverResultsViewModel, the number boxes, and the surgery list), for
// rust/crates/palcalc-app/tests/solve_parity.rs. The search itself is not run here.
//
// Each case is { "world": folder (optional), "steps": [...] }.
// A step is one of:
//   { "op": "box", "which": 0..6, "text" }   breeding, wild, solver steps, threads,
//                                            days, input passives, bred passives
//   { "op": "cakes", "on": true|false }
//   { "op": "gold", "text" }
//   { "op": "reversers", "on": true|false }
//   { "op": "skip", "on": true|false }
//   { "op": "query", "text" }
//   { "op": "click", "i" }                   toggle that surgery passive
//   { "op": "bulk", "what": 0|1|2 }          all, clear, defaults
//   { "op": "pickSpecies", "i" }
//   { "op": "iv", "which": 0|1|2, "text" }
//   { "op": "reset" }
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class SolveDump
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

            w.WriteStartObject();
            w.WriteNumber("cores", window.Solve.Settings.ProcessorCount);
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
        OriginalDefaults.BlankDaysBox(window);
        return window;
    }

    static void Apply(MainWindowViewModel window, JsonElement step)
    {
        var solve = window.Solve;
        var text = step.TryGetProperty("text", out var t) ? t.GetString() ?? "" : "";
        switch (step.GetProperty("op").GetString())
        {
            case "box":
                switch (step.GetProperty("which").GetInt32())
                {
                    case 0: solve.MaxBreedingStepsText = text; break;
                    case 1: solve.MaxWildPalsText = text; break;
                    case 2: solve.MaxSolverIterationsText = text; break;
                    case 3: solve.MaxThreadsText = text; break;
                    case 4: solve.MaxEffortDaysText = text; break;
                    case 5: solve.MaxInputIrrelevantPassivesText = text; break;
                    case 6: solve.MaxBredIrrelevantPassivesText = text; break;
                }
                break;
            case "cakes":
                solve.AllowSpecialCakesForPassives = step.GetProperty("on").GetBoolean();
                break;
            case "gold":
                solve.Surgery.MaxGoldCostText = text;
                break;
            case "reversers":
                solve.Surgery.UseGenderReversers = step.GetProperty("on").GetBoolean();
                break;
            case "skip":
                solve.Surgery.SkipSurgerySearch = step.GetProperty("on").GetBoolean();
                break;
            case "query":
                solve.Surgery.PassiveQuery = text;
                break;
            case "click":
                {
                    var list = solve.Surgery.Passives;
                    if (list.Count == 0)
                        break;
                    var row = list[step.GetProperty("i").GetInt32() % list.Count];
                    row.IsAllowed = !row.IsAllowed;
                    break;
                }
            case "bulk":
                switch (step.GetProperty("what").GetInt32())
                {
                    case 0: solve.Surgery.SelectAllCommand.Execute(null); break;
                    case 1: solve.Surgery.ClearCommand.Execute(null); break;
                    default: solve.Surgery.ResetToDefaultsCommand.Execute(null); break;
                }
                break;
            case "pickSpecies":
                {
                    var all = window.Target.AllSpecies;
                    if (all.Count > 0)
                        window.Target.SelectedSpecies = all[step.GetProperty("i").GetInt32() % all.Count];
                    break;
                }
            case "iv":
                switch (step.GetProperty("which").GetInt32())
                {
                    case 0: window.Target.MinHpText = text; break;
                    case 1: window.Target.MinAttackText = text; break;
                    default: window.Target.MinDefenseText = text; break;
                }
                break;
            case "reset":
                window.Target.ResetTargetCommand.Execute(null);
                break;
        }
    }

    static void WriteState(Utf8JsonWriter w, MainWindowViewModel window)
    {
        var solve = window.Solve;
        // Blank Max days is valid. Avalonia marks it invalid, so read the boxes with
        // a temporary 1 and then put the blank back.
        var blankDays = OriginalDefaults.BlankDays(window);
        if (blankDays)
            solve.MaxEffortDaysText = "1";
        w.WriteStartObject();
        w.WriteString("save", solve.SaveSummary);
        w.WriteString("target", solve.TargetSummary);
        w.WriteString("readiness", solve.Readiness);
        w.WriteString("help", solve.SettingsAreValid
            ? solve.SettingsHelp.Replace(
                "Days drops any path slower than that.",
                "A blank Max days box keeps every path; a number drops any path slower than that.",
                StringComparison.Ordinal)
            : solve.SettingsHelp);
        w.WriteBoolean("valid", solve.SettingsAreValid);
        w.WriteString("time", solve.TimeAssumption);
        w.WriteString("surgeryHelp", solve.Surgery.Help);
        w.WriteString("surgeryStatus", solve.Surgery.FilterStatus);
        w.WriteBoolean("canRun", solve.CanRunSolver);
        w.WriteBoolean("canEdit", solve.CanEditSettings);
        w.WriteString("breeding", solve.MaxBreedingStepsText);
        w.WriteString("iterations", solve.MaxSolverIterationsText);
        w.WriteString("gold", solve.Surgery.MaxGoldCostText);
        w.WriteStartArray("rows");
        foreach (var row in solve.Surgery.FilteredPassives)
        {
            w.WriteStartArray();
            w.WriteStringValue(row.Name);
            w.WriteStringValue(row.Detail);
            w.WriteBooleanValue(row.IsAllowed);
            w.WriteEndArray();
        }
        w.WriteEndArray();
        w.WriteEndObject();
        if (blankDays)
            solve.MaxEffortDaysText = "";
    }
}
