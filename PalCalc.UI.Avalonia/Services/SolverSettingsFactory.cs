using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.ResultPruning;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Solver knobs the Solve screen edits. Threads of 0 means every core once
/// <see cref="BreedingSolverSettings"/> sees it. Cakes-for-passives maps to
/// <see cref="SpecialCakePolicy.AttacksAndPassives"/>; off keeps cakes for
/// attack inheritance only, matching a new WPF window.
/// </summary>
public readonly record struct SolverSearchLimits(
    int MaxBreedingSteps,
    int MaxWildPals,
    int MaxThreads,
    TimeSpan MaxEffort,
    int MaxSolverIterations = SolverSettingsFactory.DefaultMaxSolverIterations,
    int MaxInputIrrelevantPassives = SolverSettingsFactory.DefaultMaxInputIrrelevantPassives,
    int MaxBredIrrelevantPassives = SolverSettingsFactory.DefaultMaxBredIrrelevantPassives,
    bool AllowSpecialCakesForPassives = false);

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
/// Wild catches and bred parents the solver may use. A new window allows every
/// bred pal and every wild pal except Flower Gumoss and Gold Chikipi.
/// </summary>
public readonly record struct ParentAllowLists(
    IReadOnlyList<Pal> AllowedWildPals,
    IReadOnlyList<Pal> BannedBredPals);

/// <summary>
/// Builds a <see cref="BreedingSolverSettings"/> the same way a new PalCalc window does,
/// plus the CLI's 7-day effort cap when the caller asks for it. Game timers come from
/// the Load save tab. Surgery and Gender Reversers come from the Solve tab.
/// Allowed wild and bred pals come from the Filters tab.
/// </summary>
public static class SolverSettingsFactory
{
    // A fresh WPF SolverControlsViewModel starts here. Threads of 0 means "all cores"
    // once BreedingSolverSettings sees it, which is also what the CLI passes.
    public const int DefaultMaxBreedingSteps = 6;
    // WPF SolverControlsViewModel starts at 1. This window starts at 0 so a first
    // search uses only pals already in the save.
    public const int DefaultMaxWildPals = 0;
    public const int DefaultMaxInputIrrelevantPassives = 2;
    public const int DefaultMaxBredIrrelevantPassives = 1;
    // SerializableSolverSettings stores 20. A new WPF window copies that file.
    public const int DefaultMaxSolverIterations = 20;

    // PalCalc.Solver.CLI refuses paths slower than a week. That keeps a short UI
    // search from offering a plan that would take the whole season.
    public static readonly TimeSpan DefaultMaxEffort = TimeSpan.FromDays(7);

    public static ParentAllowLists DefaultParents(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);
        var catalog = PalAllowDefaults.Catalog(db);
        return new ParentAllowLists(
            catalog.Where(PalAllowDefaults.IsWildAllowedByDefault).ToList(),
            []);
    }

    public static BreedingSolverSettings Create(
        PalDB db,
        IEnumerable<PalInstance> ownedPals,
        SolverSearchLimits limits,
        GameSettings gameSettings,
        SurgerySearchOptions surgery,
        ParentAllowLists? parents = null)
    {
        ArgumentNullException.ThrowIfNull(db);
        ArgumentNullException.ThrowIfNull(ownedPals);
        ArgumentNullException.ThrowIfNull(gameSettings);
        ArgumentNullException.ThrowIfNull(surgery.AllowedSurgeryPassives);

        var lists = parents ?? DefaultParents(db);

        return new BreedingSolverSettings(
            db: db,
            breedingDB: PalBreedingDB.LoadEmbedded(db),
            // The Load save tab builds a new GameSettings on each read. This search
            // keeps the copy it was given, so later edits don't move the timers mid-run.
            gameSettings: gameSettings,
            ownedPals: ownedPals.Where(pal => pal is not null),
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: limits.MaxBreedingSteps,
            maxSolverIterations: limits.MaxSolverIterations,
            maxWildPals: limits.MaxWildPals,
            allowedWildPals: lists.AllowedWildPals.Where(pal => pal is not null),
            bannedBredPals: lists.BannedBredPals.Where(pal => pal is not null),
            maxInputIrrelevantPassives: limits.MaxInputIrrelevantPassives,
            maxBredIrrelevantPassives: limits.MaxBredIrrelevantPassives,
            maxEffort: limits.MaxEffort,
            maxThreads: limits.MaxThreads,
            // Gold is clamped again here so a caller can't sneak a negative cap past the text box.
            maxSurgeryCost: Math.Clamp(surgery.MaxGoldCost, SurgeryPassiveDefaults.MinGoldCost, SurgeryPassiveDefaults.MaxGoldCost),
            allowedSurgeryPassives: surgery.AllowedSurgeryPassives.Where(skill => skill is not null),
            skipSurgeryPassivesDuringSearch: surgery.SkipSurgerySearch,
            useGenderReversers: surgery.UseGenderReversers,
            specialCakePolicy: limits.AllowSpecialCakesForPassives
                ? SpecialCakePolicy.AttacksAndPassives
                : SpecialCakePolicy.AttackInheritanceOnly,
            trainPals: true);
    }
}
