// self-check <cases.json> <out.json>: the C# app's --self-check, for
// rust/crates/palcalc-app/tests/self_check_parity.rs.
//
// Writes a list with one object (the tests read lists): { "solverTicks": the C# solver's best time for the self-check's sample search
// (set up as SelfCheck.CheckRustSolver does, which is private), "saves": [line, ...] }:
// for each case (a folder, as typed after --self-check), the "save:" line SelfCheck.Run
// prints. Its other lines (libooz, the Rust solver) are left out: the Rust app checks
// its own decoder and solver.
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.Services;

static class SelfCheckDump
{
    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        w.WriteStartObject();
        w.WriteNumber("solverTicks", SampleBestTicks());
        w.WriteStartArray("saves");
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            var output = new StringWriter();
            SelfCheck.Run(["--self-check", c.GetString()!], output);
            // The save line is the last; its message may have several lines.
            var text = output.ToString();
            var at = Math.Max(text.IndexOf("\nOK   save:", StringComparison.Ordinal), text.IndexOf("\nFAIL save:", StringComparison.Ordinal));
            w.WriteStringValue(text[(at + 1)..].TrimEnd('\n').Replace("\r\n", "\n"));
        }
        w.WriteEndArray();
        w.WriteEndObject();
        w.WriteEndArray();
    }

    static long SampleBestTicks()
    {
        var db = PalDB.LoadEmbedded();
        var lamball = "Lamball".ToPal(db);
        var swift = "Swift".ToStandardPassive(db);
        var runner = "Runner".ToStandardPassive(db);
        PalInstance Owned(PalGender gender, PassiveSkill passive, int index) => new()
        {
            OwnerPlayerId = "self-check",
            Pal = lamball,
            Gender = gender,
            PassiveSkills = [passive],
            Location = new PalLocation { ContainerId = "self-check", Type = LocationType.Palbox, Index = index },
            Level = 1,
            ActiveSkills = [],
            EquippedActiveSkills = [],
        };
        var limits = new SolverSearchLimits(
            MaxBreedingSteps: 2, MaxWildPals: 0, MaxThreads: 1, MaxEffort: TimeSpan.FromDays(7), MaxSolverIterations: 2);
        var settings = SolverSettingsFactory.Create(
            db,
            [Owned(PalGender.MALE, swift, 0), Owned(PalGender.FEMALE, runner, 1)],
            limits,
            new GameSettings(),
            new SurgerySearchOptions(false, 0, false, []));
        var request = new BreedingSolverRequest(
            new PalSpecifier { Pal = lamball, RequiredPassives = [swift, runner] },
            settings);
        var result = new BreedingSolverEngine().Solve(request, new SolverStateController(), _ => { });
        return result.Results.Min(pal => pal.BreedingEffort).Ticks;
    }
}
