// target <cases.json> <out.json>: what the Target screen shows (TargetSelectionViewModel,
// presets, and the tab bar's Next button), for rust/crates/palcalc-app/tests/target_parity.rs.
//
// Each case is one of:
//   { "options": true }: writes the species, passive, and attack catalogs, in order;
//   { "world": folder (optional), "made": { name: world } (optional), "presets": [...]
//     (optional), "steps": [...] }:
//     builds the window as the app does, optionally restores presets and loads a world,
//     opens Target, then writes what the screen shows after that and after each step.
//     A step is one of:
//       { "op": "species", "text" }           type in the Pal picker
//       { "op": "pickSpecies", "i" }          pick the i-th species
//       { "op": "clearSpecies" }
//       { "op": "gender", "g": "Any"|"Male"|"Female" }
//       { "op": "passive", "req": true|false, "slot", "text" }
//       { "op": "pickPassive", "req", "slot", "i" }
//       { "op": "attack", "slot", "text" }
//       { "op": "pickAttack", "slot", "i" }
//       { "op": "iv", "which": 0|1|2, "text" }
//       { "op": "reset" }
//       { "op": "applyPreset", "i" }
//       { "op": "savePreset", "name" }
//       { "op": "renamePreset", "i", "name" }
//       { "op": "overwritePreset", "i" }
//       { "op": "deletePreset", "i" }
//       { "op": "guild", "g" }                click a Filters guild (availability)
//       { "op": "maxWild", "text" }
//       { "op": "load", "world" }
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class TargetDump
{
    sealed class NoPicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    sealed class MadeSaves(JsonElement made, PalDB db) : ISaveLoadService
    {
        public LoadedSave Load(string path) =>
            made.TryGetProperty(Path.GetFileName(path), out var world)
                ? Sources.MakeWorld(world, db, path)
                : throw new SaveLoadException("No made-up world there.");
    }

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        var db = PalDB.LoadEmbedded();
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            if (c.TryGetProperty("options", out _))
                WriteOptions(w, db);
            else
                WriteCase(w, db, c);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static void WriteOptions(Utf8JsonWriter w, PalDB db)
    {
        var window = NewWindow(db);
        var t = window.Target;
        w.WriteStartArray("species");
        foreach (var o in t.AllSpecies)
        {
            w.WriteStartArray();
            w.WriteStringValue(o.Display);
            w.WriteStringValue(o.Name);
            w.WriteStringValue(o.Dex);
            w.WriteEndArray();
        }
        w.WriteEndArray();
        w.WriteStartArray("passives");
        foreach (var o in t.AllPassives)
            w.WriteStringValue(o.Name);
        w.WriteEndArray();
        w.WriteStartArray("attacks");
        foreach (var o in t.AllAttacks)
        {
            w.WriteStartArray();
            w.WriteStringValue(o.Name);
            w.WriteStringValue(o.ElementName);
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    static void WriteCase(Utf8JsonWriter w, PalDB db, JsonElement c)
    {
        var window = NewWindow(db, c.TryGetProperty("made", out var made) ? new MadeSaves(made, db) : new SaveLoadService());
        if (c.TryGetProperty("presets", out var presets) && presets.ValueKind == JsonValueKind.Array)
        {
            window.Target.Presets.Restore(presets.EnumerateArray().Select(p => (
                p.GetProperty("name").GetString()!,
                Skills(db, p, "required"),
                Skills(db, p, "optional"))));
        }
        if (c.TryGetProperty("world", out var world) && world.ValueKind == JsonValueKind.String)
            Load(window, world.GetString()!);
        window.SelectedTabIndex = 2;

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
    }

    static IReadOnlyList<PassiveSkill> Skills(PalDB db, JsonElement preset, string key)
    {
        if (!preset.TryGetProperty(key, out var list) || list.ValueKind != JsonValueKind.Array)
            return [];
        return list.EnumerateArray()
            .Select(n => (n.GetString() ?? "").InternalToStandardPassive(db))
            .OfType<PassiveSkill>()
            .ToList();
    }

    static void Load(MainWindowViewModel window, string folder)
    {
        window.LoadSave.SavePath = folder;
        if (window.LoadSave.LoadCommand.CanExecute(null))
            window.LoadSave.LoadCommand.ExecuteAsync(null).GetAwaiter().GetResult();
        OriginalDefaults.CheckFreshPlayers(window);
    }

    static void Apply(MainWindowViewModel window, JsonElement step)
    {
        var t = window.Target;
        switch (step.GetProperty("op").GetString())
        {
            case "species":
                t.SpeciesSearchText = step.GetProperty("text").GetString()!;
                break;
            case "pickSpecies":
                {
                    var i = step.GetProperty("i").GetInt32();
                    if (t.AllSpecies.Count > 0)
                        t.SelectedSpecies = t.AllSpecies[i % t.AllSpecies.Count];
                    break;
                }
            case "clearSpecies":
                t.ClearSpeciesCommand.Execute(null);
                break;
            case "gender":
                {
                    var label = step.GetProperty("g").GetString();
                    t.SelectedGender = t.Genders.FirstOrDefault(g => g.Label == label) ?? GenderChoice.Any;
                    break;
                }
            case "passive":
                {
                    var slots = step.GetProperty("req").GetBoolean() ? t.RequiredSlots : t.OptionalSlots;
                    var slot = slots[step.GetProperty("slot").GetInt32() % slots.Count];
                    slot.Query = step.GetProperty("text").GetString()!;
                    break;
                }
            case "pickPassive":
                {
                    var slots = step.GetProperty("req").GetBoolean() ? t.RequiredSlots : t.OptionalSlots;
                    var slot = slots[step.GetProperty("slot").GetInt32() % slots.Count];
                    var i = step.GetProperty("i").GetInt32();
                    if (t.AllPassives.Count > 0)
                        slot.Selected = t.AllPassives[i % t.AllPassives.Count];
                    break;
                }
            case "attack":
                {
                    var slot = t.AttackSlots[step.GetProperty("slot").GetInt32() % t.AttackSlots.Count];
                    slot.Query = step.GetProperty("text").GetString()!;
                    break;
                }
            case "pickAttack":
                {
                    var slot = t.AttackSlots[step.GetProperty("slot").GetInt32() % t.AttackSlots.Count];
                    var i = step.GetProperty("i").GetInt32();
                    if (t.AllAttacks.Count > 0)
                        slot.Selected = t.AllAttacks[i % t.AllAttacks.Count];
                    break;
                }
            case "iv":
                {
                    var text = step.GetProperty("text").GetString()!;
                    switch (step.GetProperty("which").GetInt32())
                    {
                        case 0: t.MinHpText = text; break;
                        case 1: t.MinAttackText = text; break;
                        default: t.MinDefenseText = text; break;
                    }
                    break;
                }
            case "reset":
                t.ResetTargetCommand.Execute(null);
                break;
            case "applyPreset":
                {
                    if (t.Presets.Presets.Count == 0)
                        break;
                    var i = step.GetProperty("i").GetInt32() % t.Presets.Presets.Count;
                    t.Presets.Apply(t.Presets.Presets[i]);
                    break;
                }
            case "savePreset":
                {
                    var name = step.GetProperty("name").GetString()!;
                    if (t.Presets.ValidateName(name).Length == 0)
                        t.Presets.Add(name.Trim(), t.CurrentRequiredPassives, t.CurrentOptionalPassives);
                    break;
                }
            case "renamePreset":
                {
                    if (t.Presets.Presets.Count == 0)
                        break;
                    var preset = t.Presets.Presets[step.GetProperty("i").GetInt32() % t.Presets.Presets.Count];
                    var name = step.GetProperty("name").GetString()!;
                    if (t.Presets.ValidateName(name, preset).Length == 0)
                    {
                        preset.Name = name.Trim();
                        t.Presets.Presets.Remove(preset);
                        // Re-insert in name order the same way RenameAsync does.
                        var index = 0;
                        while (index < t.Presets.Presets.Count
                            && string.Compare(t.Presets.Presets[index].Name, preset.Name, StringComparison.CurrentCultureIgnoreCase) <= 0)
                            index++;
                        t.Presets.Presets.Insert(index, preset);
                    }
                    break;
                }
            case "overwritePreset":
                {
                    if (t.Presets.Presets.Count == 0)
                        break;
                    var preset = t.Presets.Presets[step.GetProperty("i").GetInt32() % t.Presets.Presets.Count];
                    Overwrite(preset, t.CurrentRequiredPassives, t.CurrentOptionalPassives);
                    break;
                }
            case "deletePreset":
                {
                    if (t.Presets.Presets.Count == 0)
                        break;
                    var preset = t.Presets.Presets[step.GetProperty("i").GetInt32() % t.Presets.Presets.Count];
                    t.Presets.Presets.Remove(preset);
                    break;
                }
            case "guild":
                {
                    var f = window.Filters;
                    if (f.Guilds.Count == 0)
                        break;
                    var guild = f.Guilds[step.GetProperty("g").GetInt32() % f.Guilds.Count];
                    guild.IsChecked = guild.IsChecked != true;
                    break;
                }
            case "maxWild":
                window.Solve.Settings.MaxWildPalsText = step.GetProperty("text").GetString()!;
                break;
            case "load":
                Load(window, step.GetProperty("world").GetString()!);
                break;
            default:
                throw new ArgumentException($"unknown step {step}");
        }
    }

    static void Overwrite(PassivePresetViewModel preset, IReadOnlyList<PassiveSkill> required, IReadOnlyList<PassiveSkill> optional)
    {
        var method = typeof(PassivePresetViewModel).GetMethod("SetPassives", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
        method!.Invoke(preset, [required, optional]);
    }

    static void WriteState(Utf8JsonWriter w, MainWindowViewModel window)
    {
        var t = window.Target;
        w.WriteStartObject();
        w.WriteBoolean("hasSave", window.LoadSave.HasSave);
        w.WriteString("species", t.SelectedSpecies?.Display ?? "");
        w.WriteString("speciesQuery", t.SpeciesSearchText);
        w.WriteString("gender", t.SelectedGender?.Label ?? "");
        WriteSlots(w, "required", t.RequiredSlots.Select(s => (s.Query, s.Selected?.Name ?? "")));
        WriteSlots(w, "optional", t.OptionalSlots.Select(s => (s.Query, s.Selected?.Name ?? "")));
        WriteSlots(w, "attacks", t.AttackSlots.Select(s => (s.Query, s.Selected?.Name ?? "")));
        w.WriteString("minHp", t.MinHpText);
        w.WriteString("minAttack", t.MinAttackText);
        w.WriteString("minDefense", t.MinDefenseText);
        w.WriteString("passiveMessage", t.PassiveMessage);
        w.WriteString("attackMessage", t.AttackMessage);
        w.WriteString("readiness", t.ReadinessLabel);
        w.WriteString("summary", t.Summary);
        w.WriteString("validation", t.ValidationMessage);
        // C# joins these lines with Environment.NewLine (`\r\n` on Windows). Rust and
        // the Slint screen use `\n`, same as the path-text dump.
        w.WriteString("details", t.SpecifierDetails.Replace("\r\n", "\n"));
        w.WriteBoolean("isValid", t.IsValid);
        w.WriteBoolean("hasSpecies", t.HasSpecies);
        w.WriteBoolean("hpOk", t.HpIsValid);
        w.WriteBoolean("attackOk", t.AttackIsValid);
        w.WriteBoolean("defenseOk", t.DefenseIsValid);
        w.WriteString("hpHint", t.HpHint);
        w.WriteString("attackHint", t.AttackHint);
        w.WriteString("defenseHint", t.DefenseHint);

        w.WriteStartArray("passiveWarnings");
        foreach (var o in t.AllPassives)
            w.WriteBooleanValue(o.HasWarning);
        w.WriteEndArray();
        w.WriteStartArray("attackWarnings");
        foreach (var o in t.AllAttacks)
            w.WriteBooleanValue(o.HasWarning);
        w.WriteEndArray();

        w.WriteStartArray("presets");
        foreach (var p in t.Presets.Presets)
        {
            w.WriteStartArray();
            w.WriteStringValue(p.Name);
            w.WriteStringValue(p.Summary);
            w.WriteEndArray();
        }
        w.WriteEndArray();

        w.WriteStartArray("next");
        w.WriteBooleanValue(window.ShowNextButton);
        w.WriteBooleanValue(window.NextButtonReady);
        w.WriteStringValue(window.NextButtonLabel);
        w.WriteEndArray();
        w.WriteEndObject();
    }

    static void WriteSlots(Utf8JsonWriter w, string name, IEnumerable<(string Query, string Selected)> slots)
    {
        w.WriteStartArray(name);
        foreach (var (query, selected) in slots)
        {
            w.WriteStartArray();
            w.WriteStringValue(query);
            w.WriteStringValue(selected);
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    static MainWindowViewModel NewWindow(PalDB db, ISaveLoadService? saves = null)
    {
        var load = new LoadSaveViewModel(saves ?? new SaveLoadService(), new NoPicker());
        var filters = new FiltersViewModel(load, db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(db);
        var settings = new SolverSettingsViewModel();
        var solve = new SolverResultsViewModel(load, target, db, filters: filters, settings: settings);
        var window = new MainWindowViewModel(load, target, solve, db, filters);
        OriginalDefaults.ApplySolver(window);
        return window;
    }
}
