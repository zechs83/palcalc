using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.ResultPruning;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// The four knobs the Solve screen shows. Other solver options stay at the
/// beginner defaults from the WPF window and the CLI.
/// </summary>
public readonly record struct SolverSearchLimits(
    int MaxBreedingSteps,
    int MaxWildPals,
    int MaxThreads,
    TimeSpan MaxEffort);

/// <summary>
/// Builds a <see cref="BreedingSolverSettings"/> the same way a new PalCalc window does,
/// plus the CLI's 7-day effort cap when the caller asks for it.
/// </summary>
public static class SolverSettingsFactory
{
    // A fresh WPF SolverControlsViewModel starts here. Threads of 0 means "all cores"
    // once BreedingSolverSettings sees it, which is also what the CLI passes.
    public const int DefaultMaxBreedingSteps = 6;
    public const int DefaultMaxWildPals = 1;
    public const int DefaultMaxInputIrrelevantPassives = 2;
    public const int DefaultMaxBredIrrelevantPassives = 1;

    // PalCalc.Solver.CLI refuses paths slower than a week. That keeps a short UI
    // search from offering a plan that would take the whole season.
    public static readonly TimeSpan DefaultMaxEffort = TimeSpan.FromDays(7);

    // The WPF app bans these as wild parents. Flower Gumoss and Gold Chikipi are
    // special variants, and a normal save can't catch them.
    private static readonly string[] BannedWildInternalNames =
    [
        "PlantSlime_Flower",
        "ChickenPal_Gold",
    ];

    public static BreedingSolverSettings Create(PalDB db, IEnumerable<PalInstance> ownedPals, SolverSearchLimits limits)
    {
        ArgumentNullException.ThrowIfNull(db);
        ArgumentNullException.ThrowIfNull(ownedPals);

        var catalog = db.PalsById is null ? [] : db.Pals.Where(pal => pal is not null).ToList();
        var bannedWild = new HashSet<string>(BannedWildInternalNames, StringComparer.OrdinalIgnoreCase);

        return new BreedingSolverSettings(
            db: db,
            breedingDB: PalBreedingDB.LoadEmbedded(db),
            // A private copy so a later edit to GameSettings.Defaults can't change this run.
            gameSettings: new GameSettings(),
            ownedPals: ownedPals.Where(pal => pal is not null),
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: limits.MaxBreedingSteps,
            // The search loop stops after this many passes. Keeping it equal to the
            // breeding-step box means the progress text's "of N" matches the setting.
            maxSolverIterations: limits.MaxBreedingSteps,
            maxWildPals: limits.MaxWildPals,
            allowedWildPals: catalog.Where(pal => pal.InternalName is null || !bannedWild.Contains(pal.InternalName)),
            bannedBredPals: [],
            maxInputIrrelevantPassives: DefaultMaxInputIrrelevantPassives,
            maxBredIrrelevantPassives: DefaultMaxBredIrrelevantPassives,
            maxEffort: limits.MaxEffort,
            maxThreads: limits.MaxThreads,
            // Surgery and gender reversers stay off, matching a new WPF window
            // (gold cap 0, reversers unchecked). This screen doesn't ask about them yet.
            maxSurgeryCost: 0,
            allowedSurgeryPassives: [],
            skipSurgeryPassivesDuringSearch: false,
            useGenderReversers: false,
            // Cakes are only for inheriting several attacks. The Target screen doesn't
            // ask for attacks, so this matches the WPF and CLI default of "cakes off".
            specialCakePolicy: SpecialCakePolicy.AttackInheritanceOnly,
            trainPals: true);
    }
}
