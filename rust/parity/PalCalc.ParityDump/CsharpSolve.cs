// csharp-solve <scenarios.json> <out>: runs the C# solver on each scenario and writes the
// best path's numbers, for rust/crates/palcalc-solver and palcalc-app. The search uses one
// thread, because the C# solver's other paths can change with the thread count. The best
// path is the one with the smallest breeding time, then the fewest eggs, gold, and steps.
//
// Each scenario is the same shape solver-requests used to read (see SolverInput.Request).
// A scenario the solver refuses is written as { "error": "..." }. A search that finds
// nothing is written as { "found": false }.
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;

static class CsharpSolve
{
    public static void Write(Utf8JsonWriter w, string scenariosPath)
    {
        var db = PalDB.LoadEmbedded();
        var breedingDb = PalBreedingDB.LoadEmbedded(db);
        var worlds = new Dictionary<string, List<PalInstance>>();

        using var scenarios = JsonDocument.Parse(File.ReadAllBytes(scenariosPath));
        w.WriteStartArray();
        foreach (var scenario in scenarios.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            try
            {
                var request = SolverInput.Request(scenario, db, breedingDb, worlds);
                // One thread: the best path stays the same, and the rest of the list can
                // change when C# uses more threads.
                request = WithOneThread(request);
                var result = new BreedingSolver().Solve(request, new SolverStateController());
                var best = Best(result.Results);
                if (best is null)
                {
                    w.WriteBoolean("found", false);
                }
                else
                {
                    w.WriteBoolean("found", true);
                    w.WriteNumber("effort", best.BreedingEffort.Ticks);
                    w.WriteNumber("eggs", best.NumTotalEggs);
                    w.WriteNumber("gold", best.TotalCost);
                    w.WriteNumber("steps", best.NumTotalBreedingSteps);
                    w.WriteNumber("wild", best.NumTotalWildPals);
                    w.WriteNumber("cakes", best.ExpectedSpecialCakes);
                    w.WritePropertyName("tree");
                    WriteNode(w, best);
                }
            }
            catch (Exception e)
            {
                w.WriteString("error", $"{e.GetType().Name}: {e.Message}");
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    // BreedingSolverSettings.MaxThreads is get-only, so the one-thread run is a new settings
    // object with the same limits and the thread count forced to 1.
    static BreedingSolverRequest WithOneThread(BreedingSolverRequest request)
    {
        var s = request.Settings;
        var settings = new BreedingSolverSettings(
            db: s.DB,
            breedingDB: s.BreedingDB,
            gameSettings: s.GameSettings,
            ownedPals: s.OwnedPals,
            resultPruning: s.ResultPruning,
            maxBreedingSteps: s.MaxBreedingSteps,
            maxSolverIterations: s.MaxSolverIterations,
            maxWildPals: s.MaxWildPals,
            allowedWildPals: s.AllowedWildPals,
            bannedBredPals: s.BannedBredPals,
            maxInputIrrelevantPassives: s.MaxInputIrrelevantPassives,
            maxBredIrrelevantPassives: s.MaxBredIrrelevantPassives,
            maxEffort: s.MaxEffort,
            maxThreads: 1,
            maxSurgeryCost: s.MaxSurgeryCost,
            allowedSurgeryPassives: s.SurgeryPassives,
            skipSurgeryPassivesDuringSearch: s.SkipSurgeryPassivesDuringSearch,
            useGenderReversers: s.UseGenderReversers,
            specialCakePolicy: s.SpecialCakePolicy,
            trainPals: s.TrainPals);
        return new BreedingSolverRequest(request.Target, settings);
    }

    static IPalReference? Best(IReadOnlyList<IPalReference> results)
    {
        IPalReference? best = null;
        foreach (var result in results)
        {
            if (best is null || Better(result, best))
                best = result;
        }
        return best;
    }

    static bool Better(IPalReference a, IPalReference b)
    {
        var time = a.BreedingEffort.CompareTo(b.BreedingEffort);
        if (time != 0) return time < 0;
        if (a.NumTotalEggs != b.NumTotalEggs) return a.NumTotalEggs < b.NumTotalEggs;
        if (a.TotalCost != b.TotalCost) return a.TotalCost < b.TotalCost;
        return a.NumTotalBreedingSteps < b.NumTotalBreedingSteps;
    }

    static void WriteNode(Utf8JsonWriter w, IPalReference node)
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
                w.WritePropertyName("parent1");
                WriteNode(w, bred.Parent1);
                w.WritePropertyName("parent2");
                WriteNode(w, bred.Parent2);
                break;
            case WildPalReference wild:
                w.WriteNumber("captures", wild.CapturesRequiredForGender);
                break;
            case SurgeryTablePalReference surgery:
                w.WritePropertyName("input");
                WriteNode(w, surgery.Input);
                break;
        }
        w.WriteEndObject();
    }

    static void WriteNames(Utf8JsonWriter w, string name, List<PassiveSkill> passives)
    {
        w.WriteStartArray(name);
        foreach (var p in passives)
            w.WriteStringValue(p.InternalName);
        w.WriteEndArray();
    }
}
