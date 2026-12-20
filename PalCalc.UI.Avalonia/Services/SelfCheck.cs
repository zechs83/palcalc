using System.Reflection;
using System.Text;
using PalCalc.Model;
using PalCalc.SaveReader;
using PalCalc.Solver;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// <c>--self-check</c> on the command line: proves a download works without opening a
/// window. It checks that libooz (the save decompressor packed inside the single file)
/// loads and decodes a known sample, that the Rust solver finds the same best path as the
/// C# solver on a tiny search, and, given a save folder, reads that save. The
/// release workflow runs it on every download before publishing; exit code 0 means OK.
/// </summary>
public static class SelfCheck
{
    public const string Flag = "--self-check";

    // Kraken block produced by zao/ooz (`ooz -z --kraken`) from SamplePlainBytes(), with
    // the tool's 8-byte size header removed. A Palworld PlM1 save stores the same kind of block.
    public const string KrakenSampleHex =
        "8c0600004680004450616c43616c632030046c002d00081c08023217b40c4ff803f7ab88e19394a099a1e7287b78666d6f6b6f47b9fb0009fffc0410100009142e0100000000000000000080";

    /// <summary>The bytes <see cref="KrakenSampleHex"/> decodes to.</summary>
    public static byte[] SamplePlainBytes()
    {
        var body = new byte[256];
        for (var i = 0; i < body.Length; i++)
            body[i] = (byte)i;

        return Encoding.ASCII.GetBytes("PalCalc linux oodle ")
            .Concat(body)
            .Concat(Encoding.ASCII.GetBytes(" trailing-marker"))
            .ToArray();
    }

    /// <summary>The app version without the build suffix, such as <c>1.0.0</c>.</summary>
    public static string AppVersion
    {
        get
        {
            var informational = typeof(SelfCheck).Assembly
                .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion ?? "";
            var plus = informational.IndexOf('+');
            return plus >= 0 ? informational[..plus] : informational;
        }
    }

    public static bool IsRequested(string[] args) =>
        args.Length > 0 && string.Equals(args[0], Flag, StringComparison.OrdinalIgnoreCase);

    /// <summary>Runs the checks and writes one line per check. Returns the process exit code.</summary>
    public static int Run(string[] args, TextWriter output, ISaveLoadService? saves = null)
    {
        output.WriteLine($"PalCalc Avalonia Edition {AppVersion}");
        var ok = true;
        try
        {
            if (LibOoz.IsMissingDependencies)
            {
                output.WriteLine("FAIL libooz: the library didn't load. " + SaveLoadService.OozMissingMessage);
                ok = false;
            }
            else
            {
                var expected = SamplePlainBytes();
                var decoded = LibOoz.Ooz_Decompress(Convert.FromHexString(KrakenSampleHex), expected.Length);
                var match = decoded.Take(expected.Length).SequenceEqual(expected);
                output.WriteLine(match ? "OK   libooz: loaded and decoded the sample" : "FAIL libooz: the sample decoded to the wrong bytes");
                ok &= match;
            }
        }
        catch (Exception ex)
        {
            output.WriteLine($"FAIL libooz: {ex.GetType().Name}: {ex.Message}");
            ok = false;
        }

        // RUST-SOLVER: remove this check with rust-solver/ (see rust-solver/README.md).
        ok &= CheckRustSolver(output);

        if (args.Length > 1)
        {
            try
            {
                var save = (saves ?? new SaveLoadService()).Load(args[1]);
                output.WriteLine($"OK   save: {save.WorldName}, {save.Pals.Count} pals, {save.Players.Count} players");
            }
            catch (Exception ex)
            {
                output.WriteLine($"FAIL save: {ex.Message}");
                ok = false;
            }
        }

        return ok ? 0 : 1;
    }

    // RUST-SOLVER: this method. Two owned Lamballs, each with one wanted passive, and a
    // target that needs both: one breeding step. Both solvers must agree on the time.
    private static bool CheckRustSolver(TextWriter output)
    {
        try
        {
            if (RustSolverEngine.UnavailableReason is { } reason)
            {
                output.WriteLine("FAIL rust solver: " + reason);
                return false;
            }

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

            static TimeSpan? Best(SolverRunResult result) =>
                result.Results.Count == 0 ? null : result.Results.Min(pal => pal.BreedingEffort);

            var rust = Best(new RustSolverEngine().Solve(request, new SolverStateController(), _ => { }));
            var csharp = Best(new BreedingSolverEngine().Solve(request, new SolverStateController(), _ => { }));
            if (rust is null || rust != csharp)
            {
                output.WriteLine($"FAIL rust solver: best path took {rust?.ToString() ?? "none"}, the C# solver's took {csharp?.ToString() ?? "none"}");
                return false;
            }

            output.WriteLine("OK   rust solver: loaded and found the same best path as the C# solver");
            return true;
        }
        catch (Exception ex)
        {
            output.WriteLine($"FAIL rust solver: {ex.GetType().Name}: {ex.Message}");
            return false;
        }
    }
}
