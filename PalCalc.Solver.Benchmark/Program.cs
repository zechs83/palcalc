using System.Diagnostics;
using System.Globalization;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;

// Times the C# breeding solver on fixed searches against one save.
//
//   dotnet run -c Release --project PalCalc.Solver.Benchmark -- <save folder> [options]
//
//   --runs N             times to run each search (default 3; the first run includes warm-up)
//   --timeout-minutes M  give up on one run after M minutes (default 10)
//   --only NAME          run just one search: easy, typical, or hard
//
// Every Pal in the save is a possible parent (all containers, all players), which is the
// heaviest input the app can send. Other settings are the app's defaults unless a search
// below says otherwise. Target passives are the ones most common in the save, so the
// solver does real work on any save instead of giving up on a passive nobody has.

var options = BenchmarkOptions.Parse(args);
if (options is null)
{
    Console.Error.WriteLine("Usage: PalCalc.Solver.Benchmark <save folder or Level.sav> [--runs N] [--timeout-minutes M] [--only easy|typical|hard]");
    return 2;
}

#if DEBUG
Console.WriteLine("WARNING: this is a Debug build. Use `-c Release` for real numbers.\n");
#endif

var db = PalDB.LoadEmbedded();
var loadTimer = Stopwatch.StartNew();
var save = new SaveLoadService().Load(options.SavePath);
loadTimer.Stop();

Console.WriteLine($"Save:     {save.WorldName} ({save.Pals.Count:N0} Pals, loaded in {loadTimer.Elapsed.TotalSeconds:F1} s)");
Console.WriteLine($"Machine:  {Environment.ProcessorCount} threads, {RuntimeInfo()}");
Console.WriteLine($"Runs:     {options.Runs} per search, timeout {options.Timeout.TotalMinutes:F0} min\n");

// Most common passives first; ties broken by name so the same save always gives the same searches.
var commonPassives = save.Pals
    .SelectMany(pal => pal.PassiveSkills ?? [])
    .Where(skill => skill is not null)
    .GroupBy(skill => skill.InternalName)
    .OrderByDescending(group => group.Count())
    .ThenBy(group => group.Key, StringComparer.Ordinal)
    .Select(group => group.First())
    .ToList();

var scenarios = Scenario.All(db, commonPassives)
    .Where(s => options.Only is null || s.Name.Equals(options.Only, StringComparison.OrdinalIgnoreCase))
    .ToList();
if (scenarios.Count == 0)
{
    Console.Error.WriteLine($"No search named '{options.Only}'. Use easy, typical, or hard.");
    return 2;
}

var summaries = new List<string>();
foreach (var scenario in scenarios)
{
    Console.WriteLine($"== {scenario.Name}: {scenario.Description}");
    Console.WriteLine($"   target: {scenario.Target}");
    var runs = new List<RunResult>();
    for (var i = 1; i <= options.Runs; i++)
    {
        var run = RunOnce(scenario, save.Pals, db, options.Timeout);
        runs.Add(run);
        Console.WriteLine($"   run {i}: {run.Describe()}");

        // A run that hit the timeout will hit it again; don't spend another 10 minutes.
        if (run.TimedOut)
            break;
    }

    var finished = runs.Where(r => !r.TimedOut).ToList();
    summaries.Add(finished.Count == 0
        ? $"| {scenario.Name} | did not finish in {options.Timeout.TotalMinutes:F0} min | | | |"
        : $"| {scenario.Name} | {Median(finished.Select(r => r.Elapsed.TotalSeconds)):F2} s | {finished.Max(r => r.PeakWorkingSetBytes) / 1048576.0:N0} MB | {finished[^1].ResultCount} | {finished[^1].BestPath} |");
    Console.WriteLine();
}

Console.WriteLine("Summary (median time of finished runs, peak memory of the whole program):\n");
Console.WriteLine("| Search | Time | Peak memory | Paths found | Best path |");
Console.WriteLine("|---|---|---|---|---|");
foreach (var line in summaries)
    Console.WriteLine(line);

return 0;

static RunResult RunOnce(Scenario scenario, IReadOnlyList<PalInstance> pals, PalDB db, TimeSpan timeout)
{
    // Start each run from a clean heap so one search's garbage doesn't land on the next.
    GC.Collect();
    GC.WaitForPendingFinalizers();
    GC.Collect();

    var settings = SolverSettingsFactory.Create(
        db,
        pals,
        scenario.Limits,
        GameSettings.Defaults,
        scenario.Surgery(db));

    var solver = new BreedingSolver { StatusUpdateInterval = TimeSpan.FromMilliseconds(100) };
    long peak = Environment.WorkingSet;
    // Status arrives on solver threads; Interlocked keeps the max correct.
    solver.StatusUpdated += _ => InterlockedMax(ref peak, Environment.WorkingSet);

    using var cts = new CancellationTokenSource(timeout);
    var allocatedBefore = GC.GetTotalAllocatedBytes(precise: true);
    var timer = Stopwatch.StartNew();
    var result = solver.Solve(new BreedingSolverRequest(scenario.Target, settings), new SolverStateController(cts.Token));
    timer.Stop();
    InterlockedMax(ref peak, Environment.WorkingSet);

    var best = result.Results.MinBy(r => r.BreedingEffort);
    return new RunResult(
        timer.Elapsed,
        result.IsCanceled,
        Interlocked.Read(ref peak),
        GC.GetTotalAllocatedBytes(precise: true) - allocatedBefore,
        result.Results.Count,
        best is null ? "none" : $"{best.NumTotalBreedingSteps} steps, {best.NumTotalEggs} eggs, about {(int)best.BreedingEffort.TotalHours} h {best.BreedingEffort.Minutes} min");
}

static void InterlockedMax(ref long target, long value)
{
    var current = Interlocked.Read(ref target);
    while (value > current)
    {
        var seen = Interlocked.CompareExchange(ref target, value, current);
        if (seen == current)
            return;
        current = seen;
    }
}

static double Median(IEnumerable<double> values)
{
    var sorted = values.Order().ToList();
    var mid = sorted.Count / 2;
    return sorted.Count % 2 == 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

static string RuntimeInfo() =>
    $"{System.Runtime.InteropServices.RuntimeInformation.OSDescription.Trim()}, .NET {Environment.Version}";

internal sealed record RunResult(
    TimeSpan Elapsed,
    bool TimedOut,
    long PeakWorkingSetBytes,
    long AllocatedBytes,
    int ResultCount,
    string BestPath)
{
    public string Describe() => TimedOut
        ? $"stopped at the timeout after {Elapsed.TotalSeconds:F1} s"
        : $"{Elapsed.TotalSeconds:F2} s, peak {PeakWorkingSetBytes / 1048576.0:N0} MB, " +
          $"allocated {AllocatedBytes / 1048576.0:N0} MB, {ResultCount} paths, best: {BestPath}";
}

/// <summary>
/// One search, from quick to heavy, so the timings show where the solver actually struggles.
/// Anubis is the target because it has many breeding routes. Passives come from the save.
/// </summary>
internal sealed record Scenario(
    string Name,
    string Description,
    PalSpecifier Target,
    SolverSearchLimits Limits,
    Func<PalDB, SurgerySearchOptions> Surgery)
{
    private static SolverSearchLimits AppDefaults(int maxWildPals) => new(
        MaxBreedingSteps: SolverSettingsFactory.DefaultMaxBreedingSteps,
        MaxWildPals: maxWildPals,
        MaxThreads: 0,
        MaxEffort: SolverSettingsFactory.DefaultMaxEffort);

    private static SurgerySearchOptions NoSurgery(PalDB db) =>
        new(UseGenderReversers: false, MaxGoldCost: 0, SkipSurgerySearch: false, SurgeryPassiveDefaults.DefaultAllowed(db));

    private static PalSpecifier Anubis(PalDB db, IEnumerable<PassiveSkill> passives) =>
        new() { Pal = "Anubis".ToPal(db), RequiredPassives = passives.ToList() };

    public static IEnumerable<Scenario> All(PalDB db, IReadOnlyList<PassiveSkill> commonPassives) =>
    [
        new("easy",
            "no passives, up to 1 wild Pal",
            Anubis(db, []),
            AppDefaults(maxWildPals: 1),
            NoSurgery),

        new("typical",
            "the save's 2 most common passives, up to 2 wild Pals",
            Anubis(db, commonPassives.Take(2)),
            AppDefaults(maxWildPals: 2),
            NoSurgery),

        new("hard",
            "the save's 4 most common passives, up to 3 wild Pals, surgery up to 100,000 gold, Gender Reversers",
            Anubis(db, commonPassives.Take(4)),
            AppDefaults(maxWildPals: 3),
            db => new(UseGenderReversers: true, MaxGoldCost: 100_000, SkipSurgerySearch: false, SurgeryPassiveDefaults.DefaultAllowed(db))),
    ];
}

internal sealed record BenchmarkOptions(string SavePath, int Runs, TimeSpan Timeout, string? Only)
{
    public static BenchmarkOptions? Parse(string[] args)
    {
        string? path = null;
        var runs = 3;
        var timeoutMinutes = 10.0;
        string? only = null;

        for (var i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--runs" when i + 1 < args.Length && int.TryParse(args[i + 1], out var n) && n > 0:
                    runs = n;
                    i++;
                    break;
                case "--timeout-minutes" when i + 1 < args.Length
                    && double.TryParse(args[i + 1], NumberStyles.Float, CultureInfo.InvariantCulture, out var m) && m > 0:
                    timeoutMinutes = m;
                    i++;
                    break;
                case "--only" when i + 1 < args.Length:
                    only = args[++i];
                    break;
                default:
                    if (args[i].StartsWith("--", StringComparison.Ordinal) || path is not null)
                        return null;
                    path = args[i];
                    break;
            }
        }

        return path is null ? null : new BenchmarkOptions(path, runs, TimeSpan.FromMinutes(timeoutMinutes), only);
    }
}
