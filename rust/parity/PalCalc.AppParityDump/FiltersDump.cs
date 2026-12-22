// filters <cases.json> <out.json>: what the Filters screen shows (FiltersViewModel and the
// tab bar's Next button), for rust/crates/palcalc-app/tests/filters_parity.rs.
//
// Each case is one of:
//   { "options": true }: writes both checklists' entries ([display, detail] each), in order;
//   { "world": folder, "made": { name: world } (optional), "restore": [{ "worldFolder",
//     "playerIds" }] or null, "steps": [...] }:
//     builds the window as the app does, puts back the remembered player checks, loads the
//     world, opens Filters, then writes what the screen shows after loading and after each
//     step. With "made", loading a folder whose last part is one of its names gives that
//     made-up world (Sources.MakeWorld; world folder = the folder as loaded), and any other
//     folder fails. A step is one of (guild and player numbers wrap around the tree; a step with
//     nothing to act on does nothing):
//       { "op": "player", "g", "p" }    click player p of guild g
//       { "op": "guild", "g" }          click guild g
//       { "op": "container", "key" }    click a container
//       { "op": "query", "list": "wild"|"bred", "text" }   type in a checklist's search
//       { "op": "pal", "list", "i" }    click the i-th Pal of the checklist (all Pals)
//       { "op": "bulk", "list", "what": "all"|"clear"|"reset" }
//       { "op": "maxWild", "text" }     type in Solve's "Max wild pals" box
//       { "op": "load", "world" }       load a world (the same one reads it again)
//       { "op": "reset" }               Reset All Settings' Filters part
//       { "op": "restore", "list" }     put back remembered player checks
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class FiltersDump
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
        foreach (var (name, list) in new[] { ("wild", window.Filters.WildPals), ("bred", window.Filters.BredPals) })
        {
            w.WriteStartArray(name);
            foreach (var o in list.Pals)
            {
                w.WriteStartArray();
                w.WriteStringValue(o.Display);
                w.WriteStringValue(o.Detail);
                w.WriteEndArray();
            }
            w.WriteEndArray();
        }
    }

    static void WriteCase(Utf8JsonWriter w, PalDB db, JsonElement c)
    {
        var window = NewWindow(db, c.TryGetProperty("made", out var made) ? new MadeSaves(made, db) : new SaveLoadService());
        if (c.TryGetProperty("restore", out var restore) && restore.ValueKind == JsonValueKind.Array)
            window.Filters.RestorePlayersByWorld(Selections(restore));
        Load(window, c.GetProperty("world").GetString()!);
        window.SelectedTabIndex = 1;

        w.WriteStartArray("states");
        WriteState(w, window);
        foreach (var step in c.GetProperty("steps").EnumerateArray())
        {
            Apply(window, step);
            WriteState(w, window);
        }
        w.WriteEndArray();
    }

    static List<WorldPlayerSelection> Selections(JsonElement list) =>
        list.EnumerateArray()
            .Select(item => new WorldPlayerSelection
            {
                WorldFolder = item.GetProperty("worldFolder").GetString()!,
                PlayerIds = item.GetProperty("playerIds").EnumerateArray().Select(id => id.GetString()!).ToList(),
            })
            .ToList();

    static void Load(MainWindowViewModel window, string folder)
    {
        window.LoadSave.SavePath = folder;
        if (window.LoadSave.LoadCommand.CanExecute(null))
            window.LoadSave.LoadCommand.ExecuteAsync(null).GetAwaiter().GetResult();
        OriginalDefaults.CheckFreshPlayers(window);
    }

    static PalAllowListViewModel List(MainWindowViewModel window, JsonElement step) =>
        step.GetProperty("list").GetString() == "wild" ? window.Filters.WildPals : window.Filters.BredPals;

    static void Apply(MainWindowViewModel window, JsonElement step)
    {
        var f = window.Filters;
        switch (step.GetProperty("op").GetString())
        {
            case "player":
                {
                    if (f.Guilds.Count == 0)
                        break;
                    var guild = f.Guilds[step.GetProperty("g").GetInt32() % f.Guilds.Count];
                    if (guild.Players.Count == 0)
                        break;
                    var player = guild.Players[step.GetProperty("p").GetInt32() % guild.Players.Count];
                    player.IsChecked = !player.IsChecked;
                    break;
                }
            case "guild":
                {
                    if (f.Guilds.Count == 0)
                        break;
                    var guild = f.Guilds[step.GetProperty("g").GetInt32() % f.Guilds.Count];
                    // What a click writes: the box's next value (a partly filled box reads null).
                    guild.IsChecked = guild.IsChecked != true;
                    break;
                }
            case "container":
                {
                    var key = step.GetProperty("key").GetString();
                    var container = f.Containers.First(item => item.Key == key);
                    container.IsIncluded = !container.IsIncluded;
                    break;
                }
            case "query":
                List(window, step).Query = step.GetProperty("text").GetString()!;
                break;
            case "pal":
                {
                    var list = List(window, step);
                    var option = list.Pals[step.GetProperty("i").GetInt32() % list.Pals.Count];
                    option.IsAllowed = !option.IsAllowed;
                    break;
                }
            case "bulk":
                {
                    var list = List(window, step);
                    var command = step.GetProperty("what").GetString() switch
                    {
                        "all" => list.SelectAllCommand,
                        "clear" => list.ClearCommand,
                        _ => list.ResetToDefaultsCommand,
                    };
                    command.Execute(null);
                    break;
                }
            case "maxWild":
                window.Solve.Settings.MaxWildPalsText = step.GetProperty("text").GetString()!;
                break;
            case "load":
                Load(window, step.GetProperty("world").GetString()!);
                break;
            case "reset":
                f.ResetToDefaults();
                OriginalDefaults.CheckFreshPlayers(window);
                break;
            case "restore":
                f.RestorePlayersByWorld(Selections(step.GetProperty("list")));
                // Restore rebuilds only when nothing is checked. A world with no
                // saved checks then starts checked, same as a first load. Do not
                // do this while some players are still checked: that would wipe
                // the boxes the user already set.
                if (!f.Guilds.SelectMany(guild => guild.Players).Any(player => player.IsChecked))
                    OriginalDefaults.CheckFreshPlayers(window);
                break;
            default:
                throw new ArgumentException($"unknown step {step}");
        }
    }

    static void WriteState(Utf8JsonWriter w, MainWindowViewModel window)
    {
        var f = window.Filters;
        w.WriteStartObject();
        w.WriteBoolean("hasSave", window.LoadSave.HasSave);
        w.WriteString("summary", f.IncludedSummary);
        w.WriteString("playerHelp", f.PlayerHelp.Replace("start unchecked", "start checked", StringComparison.Ordinal));

        w.WriteStartArray("guilds");
        foreach (var g in f.Guilds)
        {
            w.WriteStartObject();
            w.WriteString("label", g.Label);
            w.WriteString("id", g.GuildId);
            if (g.IsChecked is bool state)
                w.WriteBoolean("state", state);
            else
                w.WriteNull("state");
            w.WriteStartArray("players");
            foreach (var p in g.Players)
            {
                w.WriteStartArray();
                w.WriteStringValue(p.Label);
                w.WriteStringValue(p.PlayerId);
                w.WriteBooleanValue(p.IsChecked);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("containers");
        foreach (var c in f.Containers)
        {
            w.WriteStartArray();
            w.WriteStringValue(c.Key);
            w.WriteStringValue(c.Label);
            w.WriteStringValue(c.Hint);
            w.WriteStringValue(c.CountLabel);
            w.WriteBooleanValue(c.IsIncluded);
            w.WriteEndArray();
        }
        w.WriteEndArray();

        foreach (var (name, list) in new[] { ("wild", f.WildPals), ("bred", f.BredPals) })
        {
            w.WriteStartObject(name);
            w.WriteString("status", list.FilterStatus);
            // The places shown, or null when the search shows every Pal.
            if (list.FilteredPals.Count == list.Pals.Count)
            {
                w.WriteNull("shown");
            }
            else
            {
                w.WriteStartArray("shown");
                var places = list.Pals.Select((option, i) => (option, i)).ToDictionary(item => item.option, item => item.i);
                foreach (var option in list.FilteredPals)
                    w.WriteNumberValue(places[option]);
                w.WriteEndArray();
            }
            w.WriteStartArray("off");
            for (var i = 0; i < list.Pals.Count; i++)
            {
                if (!list.Pals[i].IsAllowed)
                    w.WriteNumberValue(i);
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }

        var save = window.LoadSave.CurrentSave;
        var index = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
        foreach (var (pal, i) in (save?.Pals ?? []).Select((pal, i) => (pal, i)))
            index.TryAdd(pal, i);
        w.WriteStartArray("sources");
        foreach (var pal in f.SourcePals)
            w.WriteNumberValue(index[pal]);
        w.WriteEndArray();

        w.WriteStartArray("next");
        w.WriteBooleanValue(window.ShowNextButton);
        w.WriteBooleanValue(window.NextButtonReady);
        w.WriteStringValue(window.NextButtonLabel);
        w.WriteEndArray();

        w.WriteStartArray("playersByWorld");
        foreach (var item in f.PlayersByWorld)
        {
            w.WriteStartObject();
            w.WriteString("worldFolder", item.WorldFolder);
            w.WriteStartArray("playerIds");
            foreach (var id in item.PlayerIds)
                w.WriteStringValue(id);
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteEndObject();
    }

    // The window's view models as the app builds them (App.axaml.cs).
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
