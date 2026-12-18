using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.ResultPruning;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// The four knobs the Solve screen shows above the surgery group. Other solver
/// options stay at the beginner defaults from the WPF window and the CLI.
/// </summary>
public readonly record struct SolverSearchLimits(
    int MaxBreedingSteps,
    int MaxWildPals,
    int MaxThreads,
    TimeSpan MaxEffort);

/// <summary>
/// Gender Reversers and the Surgery Table. <see cref="AllowedSurgeryPassives"/> is
/// the checked list, which a new window fills from <see cref="SurgeryPassiveDefaults"/>.
/// </summary>
public readonly record struct SurgerySearchOptions(
    bool UseGenderReversers,
    int MaxGoldCost,
    bool SkipSurgerySearch,
    IReadOnlyList<PassiveSkill> AllowedSurgeryPassives);

/// <summary>
/// Builds a <see cref="BreedingSolverSettings"/> the same way a new PalCalc window does,
/// plus the CLI's 7-day effort cap when the caller asks for it. Game timers come from
/// the Load save tab. Surgery and Gender Reversers come from the Solve tab.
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

    public static BreedingSolverSettings Create(
        PalDB db,
        IEnumerable<PalInstance> ownedPals,
        SolverSearchLimits limits,
        GameSettings gameSettings,
        SurgerySearchOptions surgery)
    {
        ArgumentNullException.ThrowIfNull(db);
        ArgumentNullException.ThrowIfNull(ownedPals);
        ArgumentNullException.ThrowIfNull(gameSettings);
        ArgumentNullException.ThrowIfNull(surgery.AllowedSurgeryPassives);

        var catalog = db.PalsById is null ? [] : db.Pals.Where(pal => pal is not null).ToList();
        var bannedWild = new HashSet<string>(BannedWildInternalNames, StringComparer.OrdinalIgnoreCase);

        return new BreedingSolverSettings(
            db: db,
            breedingDB: PalBreedingDB.LoadEmbedded(db),
            // The Load save tab builds a new GameSettings on each read. This search
            // keeps the copy it was given, so later edits don't move the timers mid-run.
            gameSettings: gameSettings,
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
            // Gold is clamped again here so a caller can't sneak a negative cap past the text box.
            maxSurgeryCost: Math.Clamp(surgery.MaxGoldCost, SurgeryPassiveDefaults.MinGoldCost, SurgeryPassiveDefaults.MaxGoldCost),
            allowedSurgeryPassives: surgery.AllowedSurgeryPassives.Where(skill => skill is not null),
            skipSurgeryPassivesDuringSearch: surgery.SkipSurgerySearch,
            useGenderReversers: surgery.UseGenderReversers,
            // Cakes are only for inheriting several attacks. The Target screen doesn't
            // ask for attacks, so this matches the WPF and CLI default of "cakes off".
            specialCakePolicy: SpecialCakePolicy.AttackInheritanceOnly,
            trainPals: true);
    }
}
