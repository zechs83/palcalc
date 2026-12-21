// path-text <cases.json> <out>: Rust's search results rebuilt and described the way the C#
// Avalonia app does, for rust/crates/palcalc-app/tests/path_text_parity.rs.
//
// Each case is { "scenario": (as solver-requests reads it), "response": (the Rust solver's
// reply, PROTOCOL.md) }. The reply is rebuilt into IPalReferences by the bridge's
// RustResultReader, as the app gets them, and each path is formatted by the app's own code
// (BreedingPathFormatter and friends, compiled in from PalCalc.UI.Avalonia; MakeRow's few
// lines are copied below). Written per case:
//   "rows": what the results list and table show for each path;
//   "nodes": for each reply node, the numbers C# works out for it, and "parent1": which node
//            C# put first (it orders two of one species by a value that changes every launch).
// Line breaks in the text are written as "\n" on every system.
using System.Globalization;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Rust;
using PalCalc.UI.Avalonia.Services;

static class PathText
{
    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        var db = PalDB.LoadEmbedded();
        var breedingDb = PalBreedingDB.LoadEmbedded(db);
        var data = RustGameData.Prepare(db, breedingDb, out _);
        var worlds = new Dictionary<string, List<PalInstance>>();

        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            try
            {
                var request = SolverInput.Request(c.GetProperty("scenario"), db, breedingDb, worlds);
                var response = c.GetProperty("response");
                var nodes = RustResultReader.ReadNodes(response, request.Target, request.Settings, data);
                var settings = request.Settings.GameSettings;

                w.WriteStartArray("rows");
                var rank = 1;
                foreach (var i in response.GetProperty("results").EnumerateArray())
                    WriteRow(w, nodes[i.GetInt32()], rank++, settings, db);
                w.WriteEndArray();

                var places = new Dictionary<IPalReference, int>(ReferenceEqualityComparer.Instance);
                for (var i = 0; i < nodes.Count; i++)
                    places.TryAdd(nodes[i], i);
                w.WriteStartArray("nodes");
                foreach (var node in nodes)
                    WriteNode(w, node, places);
                w.WriteEndArray();
            }
            catch (Exception e)
            {
                w.WriteString("error", $"{e.GetType().Name}: {e.Message}");
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    // SolverResultsViewModel.MakeRow, plus the table columns BreedingSolutionRow reads.
    static void WriteRow(Utf8JsonWriter w, IPalReference pal, int rank, GameSettings settings, PalDB db)
    {
        var palName = pal.Pal?.Name;
        var name = string.IsNullOrWhiteSpace(palName) ? pal.Pal?.InternalName : palName;
        if (string.IsNullOrWhiteSpace(name))
            name = "Unknown pal";

        w.WriteStartObject();
        w.WriteString("title", $"{rank.ToString(CultureInfo.InvariantCulture)}. {name}");
        w.WriteString("effort", BreedingPathFormatter.FormatTotalEffort(pal.BreedingEffort, pal.NumTotalBreedingSteps));
        w.WriteString("steps", BreedingPathFormatter.FormatSteps(pal.NumTotalBreedingSteps));
        w.WriteString("wild", BreedingPathFormatter.FormatWildPals(pal.NumTotalWildPals));
        w.WriteString("passives", BreedingPathFormatter.FormatPassives(pal.EffectivePassives));
        w.WriteString("ivs", BreedingPathFormatter.FormatIvs(pal.IVs));
        w.WriteString("text", BreedingPathFormatter.Format(pal, settings, db).Replace("\r\n", "\n"));
        w.WriteNumber("effortTicks", pal.BreedingEffort.Ticks);
        w.WriteString("clock", BreedingResultFormatter.FormatEffortClock(pal.BreedingEffort));
        w.WriteString("stepsCount", BreedingResultFormatter.FormatSteps(pal.NumTotalBreedingSteps));
        w.WriteString("cakes", BreedingResultFormatter.FormatCakes(pal.NumTotalEggs));
        w.WriteString("locations", BreedingResultFormatter.FormatInputLocations(pal));
        w.WriteEndObject();
    }

    static void WriteNode(Utf8JsonWriter w, IPalReference node, Dictionary<IPalReference, int> places)
    {
        w.WriteStartObject();
        w.WriteString("kind", node switch
        {
            OwnedPalReference => "owned",
            CompositeOwnedPalReference => "composite",
            WildPalReference => "wild",
            BredPalReference => "bred",
            SurgeryTablePalReference => "surgery",
            _ => node.GetType().Name,
        });
        w.WriteString("pal", node.Pal.InternalName);
        w.WriteString("gender", node.Gender.ToString());
        w.WriteNumber("effort", node.BreedingEffort.Ticks);
        w.WriteNumber("selfEffort", node.SelfBreedingEffort.Ticks);
        w.WriteNumber("steps", node.NumTotalBreedingSteps);
        w.WriteNumber("wild", node.NumTotalWildPals);
        w.WriteNumber("eggs", node.NumTotalEggs);
        w.WriteNumber("gold", node.TotalCost);
        w.WriteNumber("cakes", node.ExpectedSpecialCakes);
        WriteNames(w, "passives", node.EffectivePassives);
        WriteNames(w, "actual", node.ActualPassives);
        w.WriteStartArray("ivs");
        foreach (var iv in new[] { node.IVs.HP, node.IVs.Attack, node.IVs.Defense })
        {
            w.WriteStartArray();
            w.WriteNumberValue(iv.IsRelevant ? 1 : 0);
            w.WriteNumberValue(iv.Min);
            w.WriteNumberValue(iv.Max);
            w.WriteEndArray();
        }
        w.WriteEndArray();
        switch (node)
        {
            case BredPalReference bred:
                w.WriteNumber("avgEggs", bred.AvgRequiredBreedings);
                w.WriteNumber("parent1", places.GetValueOrDefault(bred.Parent1, -1));
                w.WriteNumber("parent2", places.GetValueOrDefault(bred.Parent2, -1));
                break;
            case WildPalReference wild:
                w.WriteNumber("captures", wild.CapturesRequiredForGender);
                break;
        }
        w.WriteEndObject();
    }

    static void WriteNames(Utf8JsonWriter w, string name, IEnumerable<PassiveSkill>? passives)
    {
        w.WriteStartArray(name);
        foreach (var p in passives ?? [])
            w.WriteStringValue(p?.Name);
        w.WriteEndArray();
    }
}
