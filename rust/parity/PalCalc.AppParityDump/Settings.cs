// settings <cases.json> <out.json>: the C# app's settings files read and restored, for
// rust/crates/palcalc-app/tests/settings_parity.rs.
//
// Each case is { "settings", "targets", "presets" }: the text of each file in data/, or
// null for no file; and optionally "edits": [[box, text], ...], typed into the number boxes
// after restoring (box: breedingSeconds, incubationMinutes, palboxWidth, palboxHeight,
// maxBreedingSteps, maxSolverIterations, maxGoldCost). For each case this writes:
//   "loaded*":   what PortableSettingsStore read, written back out by the same store (so
//                every value it kept, nulls included, shows in the text);
//   "notice":    the store's notice (empty when all went well);
//   "badFiles":  the *.bad.json copies it made, and whether each matches the original;
//   "savePath":  the save box after restoring;
//   "restored*": RememberedSettings.Restore into the app's real view models, the edits,
//                then Capture / CaptureTargets / CapturePresets, written as the app writes
//                them;
//   "search":    what pressing Run would check and use: the message when a box is wrong
//                (SolverResultsViewModel.TryReadLimits), otherwise the solver settings
//                SolverSettingsFactory.Create builds from the boxes and lists, as RunAsync
//                calls it (with no Pals); and this computer's processor count.
// No save is loaded. Run with TZ=UTC so a time with an offset is written the same way
// on every computer.
using System.Reflection;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class Settings
{
    static readonly string[] FileNames =
    [
        PortableSettingsStore.SettingsFileName,
        PortableSettingsStore.TargetsFileName,
        PortableSettingsStore.PresetsFileName,
    ];

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        var db = PalDB.LoadEmbedded();
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        var root = Directory.CreateTempSubdirectory("palcalc-settings-");
        try
        {
            w.WriteStartArray();
            var n = 0;
            foreach (var c in cases.RootElement.EnumerateArray())
                WriteCase(w, c, db, Path.Combine(root.FullName, (n++).ToString()));
            w.WriteEndArray();
        }
        finally
        {
            root.Delete(recursive: true);
        }
    }

    static void WriteCase(Utf8JsonWriter w, JsonElement c, PalDB db, string folder)
    {
        var data = Path.Combine(folder, "data");
        Directory.CreateDirectory(data);
        var originals = new Dictionary<string, string>();
        foreach (var (name, key) in FileNames.Zip(new[] { "settings", "targets", "presets" }))
        {
            if (c.TryGetProperty(key, out var text) && text.ValueKind == JsonValueKind.String)
            {
                originals[name] = text.GetString()!;
                File.WriteAllText(Path.Combine(data, name), text.GetString());
            }
        }

        var store = new PortableSettingsStore(data);
        var settings = store.LoadSettings();
        var targets = store.LoadTargets();
        var presets = store.LoadPresets();

        w.WriteStartObject();
        w.WriteString("notice", store.Notice);
        w.WriteStartArray("badFiles");
        foreach (var name in FileNames)
        {
            var bad = Path.Combine(data, Path.GetFileNameWithoutExtension(name) + ".bad.json");
            if (!File.Exists(bad))
                continue;
            w.WriteStartObject();
            w.WriteString("name", Path.GetFileName(bad));
            w.WriteBoolean("same", originals.TryGetValue(name, out var original) && File.ReadAllText(bad) == original);
            w.WriteEndObject();
        }
        w.WriteEndArray();

        var loaded = new PortableSettingsStore(Path.Combine(folder, "loaded"));
        loaded.SaveSettings(settings);
        loaded.SaveTargets(targets);
        loaded.SavePresets(presets);
        WriteFiles(w, "loaded", loaded);

        var memory = new InMemorySettingsStore { Settings = settings, Targets = targets, Presets = presets };
        var window = NewWindow(db);
        // Missing fields keep these opening values. A saved field still wins on Restore.
        OriginalDefaults.ApplySolver(window);
        OriginalDefaults.BlankDaysBox(window);
        var remembered = new RememberedSettings(window, memory, db, TimeSpan.Zero);
        remembered.Restore();
        w.WriteString("savePath", window.LoadSave.SavePath);
        if (c.TryGetProperty("edits", out var edits))
        {
            foreach (var edit in edits.EnumerateArray())
                Type(window, edit[0].GetString()!, edit[1].GetString()!);
        }

        var restored = new PortableSettingsStore(Path.Combine(folder, "restored"));
        restored.SaveSettings(remembered.Capture());
        restored.SaveTargets(remembered.CaptureTargets());
        restored.SavePresets(remembered.CapturePresets());
        WriteFiles(w, "restored", restored);
        w.WritePropertyName("search");
        WriteSearch(w, window, db);
        w.WriteEndObject();
    }

    static void WriteSearch(Utf8JsonWriter w, MainWindowViewModel window, PalDB db)
    {
        w.WriteStartObject();
        w.WriteNumber("processorCount", Environment.ProcessorCount);
        // A blank Max days box is valid and means no limit. Avalonia still requires
        // 1 to 60, so read the other boxes with a temporary 1 and then drop the cap.
        var blankDays = OriginalDefaults.BlankDays(window);
        if (blankDays)
            window.Solve.Settings.MaxEffortDaysText = "1";
        // The check Run makes is private; called as it is, so its order counts too.
        var check = typeof(SolverResultsViewModel).GetMethod("TryReadLimits", BindingFlags.NonPublic | BindingFlags.Instance)!;
        object?[] args = [null, null];
        if (!(bool)check.Invoke(window.Solve, args)!)
        {
            if (blankDays)
                window.Solve.Settings.MaxEffortDaysText = "";
            w.WriteString("error", (string)args[1]!);
            w.WriteEndObject();
            return;
        }
        if (blankDays)
            window.Solve.Settings.MaxEffortDaysText = "";

        var filters = window.Solve.Filters;
        var parents = new ParentAllowLists(filters.WildPals.AllowedPals, filters.BredPals.BannedPals);
        var s = SolverSettingsFactory.Create(
            db, [], (SolverSearchLimits)args[0]!, window.LoadSave.GameSettings.ToModel(), window.Solve.Surgery.ToOptions(), parents);
        var game = s.GameSettings;
        w.WriteNumber("breedingTimeTicks", game.BreedingTime.Ticks);
        w.WriteBoolean("multipleBreedingFarms", game.MultipleBreedingFarms);
        w.WriteNumber("massiveEggIncubationTimeTicks", game.MassiveEggIncubationTime.Ticks);
        w.WriteBoolean("multipleIncubators", game.MultipleIncubators);
        w.WriteStartArray("grids");
        foreach (var (type, width) in game.LocationTypeGridWidths.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal))
        {
            w.WriteStartArray();
            w.WriteStringValue(type.ToString());
            w.WriteNumberValue(width);
            if (game.LocationTypeGridHeights.TryGetValue(type, out var height) && height is int rows)
                w.WriteNumberValue(rows);
            else
                w.WriteNullValue();
            w.WriteEndArray();
        }
        w.WriteEndArray();
        w.WriteNumber("maxBreedingSteps", s.MaxBreedingSteps);
        w.WriteNumber("maxSolverIterations", s.MaxSolverIterations);
        w.WriteNumber("maxWildPals", s.MaxWildPals);
        Names(w, "allowedWildPals", s.AllowedWildPals.Select(pal => pal.InternalName));
        Names(w, "bannedBredPals", s.BannedBredPals.Select(pal => pal.InternalName));
        w.WriteNumber("maxInputIrrelevantPassives", s.MaxInputIrrelevantPassives);
        w.WriteNumber("maxBredIrrelevantPassives", s.MaxBredIrrelevantPassives);
        w.WriteNumber("maxEffortTicks", blankDays ? TimeSpan.MaxValue.Ticks : s.MaxEffort.Ticks);
        w.WriteNumber("maxThreads", s.MaxThreads);
        w.WriteNumber("maxSurgeryCost", s.MaxSurgeryCost);
        Names(w, "surgeryPassives", s.SurgeryPassives.Select(skill => skill.InternalName));
        w.WriteBoolean("skipSurgeryPassivesDuringSearch", s.SkipSurgeryPassivesDuringSearch);
        w.WriteBoolean("useGenderReversers", s.UseGenderReversers);
        w.WriteString("specialCakePolicy", s.SpecialCakePolicy.ToString());
        w.WriteBoolean("trainPals", s.TrainPals);
        w.WriteEndObject();
    }

    static void Names(Utf8JsonWriter w, string name, IEnumerable<string> names)
    {
        w.WriteStartArray(name);
        foreach (var n in names)
            w.WriteStringValue(n);
        w.WriteEndArray();
    }

    static void Type(MainWindowViewModel window, string box, string text)
    {
        var game = window.LoadSave.GameSettings;
        var solver = window.Solve.Settings;
        switch (box)
        {
            case "breedingSeconds": game.BreedingTimeSecondsText = text; break;
            case "incubationMinutes": game.MassiveEggIncubationMinutesText = text; break;
            case "palboxWidth": game.PalboxTabWidthText = text; break;
            case "palboxHeight": game.PalboxTabHeightText = text; break;
            case "maxBreedingSteps": solver.MaxBreedingStepsText = text; break;
            case "maxSolverIterations": solver.MaxSolverIterationsText = text; break;
            case "maxGoldCost": window.Solve.Surgery.MaxGoldCostText = text; break;
            default: throw new ArgumentException($"unknown box {box}");
        }
    }

    // The window's view models as the app builds them (App.axaml.cs), without a save.
    static MainWindowViewModel NewWindow(PalDB db)
    {
        var load = new LoadSaveViewModel(new NoSaves(), new NoPicker());
        var filters = new FiltersViewModel(load, db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(db);
        var settings = new SolverSettingsViewModel();
        var solve = new SolverResultsViewModel(load, target, db, filters: filters, settings: settings);
        return new MainWindowViewModel(load, target, solve, db, filters);
    }

    static void WriteFiles(Utf8JsonWriter w, string prefix, PortableSettingsStore store)
    {
        w.WriteString(prefix + "Settings", File.ReadAllText(store.SettingsPath));
        w.WriteString(prefix + "Targets", File.ReadAllText(store.TargetsPath));
        w.WriteString(prefix + "Presets", File.ReadAllText(store.PresetsPath));
    }

    sealed class NoSaves : ISaveLoadService
    {
        public LoadedSave Load(string path) => throw new SaveLoadException("No saves here.");
    }

    sealed class NoPicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }
}
