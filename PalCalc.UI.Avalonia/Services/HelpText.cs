namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Hover text for settings shared by Load save, Solve, and the Breeding Dashboard &amp; Tree workspace.
/// Views bind these with <c>{x:Static}</c> so every copy of a control says the same thing.
/// </summary>
/// <remarks>
/// The wording comes from the English strings of the original Windows app
/// (<c>PalCalc.UI/Localization/Localizations/en.resx</c>). Two are adjusted where this
/// app behaves differently: Gender Reversers are listed in the breeding steps here, and a
/// Palbox size change renumbers locations right away, without a restart.
/// </remarks>
public static class HelpText
{
    public const string BreedingTime =
        "The average time it takes to produce an egg. Used to estimate how long it will take to produce a pal with specific properties.\n" +
        "This value is doubled internally to account for pal inactivity at night.";

    public const string MassiveEggIncubation =
        "How long it takes to incubate a massive egg without any bonuses (temperature modifiers).";

    public const string MultipleBreedingFarms =
        "Whether multiple breeding farms will be used.\n" +
        "If enabled, the time to breed a pal from two other bred pals is based on the longest breeding time between the parents.\n" +
        "If disabled, the time to breed a pal is always based on the sum of the time required for the parents.";

    public const string PalboxTabSize =
        "The size of a tab in your Palbox. This is used when displaying the locations of Pals in your Palbox.\n\n" +
        "The default is 6x5. This shouldn't be changed unless you use a mod which changes the size of a Palbox tab.";

    public const string MaxBreedingSteps =
        "The maximum number of breeding steps to reach the target pal.\n\n" +
        "(This value should typically be smaller than \"Max Solver Steps\".)\n\n" +
        "Higher values cause PalCalc to consider more options, and linearly affects computation time.";

    public const string MaxWildPals =
        "The maximum number of wild pals to allow in a breeding path.\n\n" +
        "Higher values linearly affect time required, depending on how many types of pals are owned.";

    public const string MaxSolverSteps =
        "The maximum number of times the breeding solver will run. Larger values may allow PalCalc to find more options when searching for the optimal breeding path.\n\n" +
        "(PalCalc will detect if additional breeding attempts are needed and may stop before reaching this limit.)\n\n" +
        "(This value should typically be the same as, or bigger than, \"Max Breeding Steps\".)\n\n" +
        "Higher values linearly affect computation time.";

    public const string MaxCpus =
        "The number of CPUs the solver is allowed to use. If zero, all CPUs will be used.";

    public const string MaxInputIrrelevantPassives =
        "The maximum number of irrelevant passive skills allowed for any owned pal used as a parent.\n\n" +
        "Lower values can somewhat reduce processing at risk of missing some useful paths.\n\n" +
        "Higher values linearly affect computation time.";

    public const string MaxBredIrrelevantPassives =
        "Limits the extra irrelevant-passive variants explored for ordinary breeding. Passives required by Special Cakes are included regardless of this limit.\n\n" +
        "Values higher than '1' will typically add shorter breeding paths if there are unused passive skill slots in the final pal.\n\n" +
        "Higher values *exponentially* affect time required.";

    public const string AllowSpecialCakesForPassives =
        "When disabled, Special Cakes are only used as needed for attack inheritance steps.\n\n" +
        "If enabled, Special Cakes will also be considered for passive inheritance, and ensures 4 passives will be added to the child. This can more-than-double the amount of breeding pairs checked by the solver.";

    // RUST-SOLVER: remove with the C# bridge (see rust/README.md).
    public const string SolverChoice =
        "Which search engine finds the breeding paths. Rust is several times faster and finds the same best paths as the original C# solver. " +
        "If Rust can't run on this computer, or hits an error, the search runs in C# instead.";

    public const string UseGenderReversers =
        "Whether to assume the use of Gender Reversers for breeding effort calculations. This prevents PalCalc from including gender probabilities, and allows PalCalc to force-breed pals with incompatible genders.\n\n" +
        "Each Gender Reverser is named in the breeding steps.";

    public const string MaxGoldCost =
        "The maximum total gold cost for breeding paths which use the Surgery Table to add or replace passives.\n\n" +
        "Set this to 0 to prevent using the Surgery Table for passive skills.\n\n" +
        "Higher values have minimal effect on time required.";

    public const string SimplifySurgerySearch =
        "If enabled, passive skills from surgery will be skipped during normal searches and only apply at the end.\n\n" +
        "This improves performance by ignoring surgery passives until the solver is done.\n\n" +
        "This may give less efficient breeding paths if a surgery passive was already available on a nearby Pal.";
}
