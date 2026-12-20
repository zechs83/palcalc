using System.Text.Json.Serialization;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Everything written to <c>data/settings.json</c> beside the app. Text fields keep
/// what the user typed, so a restored box shows the same value. Each section is
/// nullable: a missing section (an older file, or one the user trimmed by hand)
/// keeps that screen's defaults.
/// </summary>
public sealed class PortableSettings
{
    public const int CurrentVersion = 1;

    public int Version { get; set; } = CurrentVersion;

    /// <summary>World folder from the last successful load. Shown in the save box at startup.</summary>
    public string? LastSavePath { get; set; }

    /// <summary>Newest first, capped at <see cref="RecentSaveList.MaxEntries"/>.</summary>
    public List<RecentSaveEntry> RecentSaves { get; set; } = [];

    public GameSettingsState? GameSettings { get; set; }

    public SolverSettingsState? Solver { get; set; }

    public SurgerySettingsState? Surgery { get; set; }

    public FiltersState? Filters { get; set; }

    /// <summary>"Start here next time": at launch, load <see cref="LastSavePath"/> and open
    /// Breeding Dashboard &amp; Tree.</summary>
    public bool? StartOnDashboard { get; set; }
}

/// <summary>One save the user opened before. The label is captured at load time so the
/// dropdown can show the world name without reading the save again.</summary>
public sealed class RecentSaveEntry
{
    public string Path { get; set; } = "";

    public string Label { get; set; } = "";

    public DateTime LastOpenedUtc { get; set; }
}

public sealed class GameSettingsState
{
    public string? BreedingTimeSeconds { get; set; }

    public string? MassiveEggIncubationMinutes { get; set; }

    public bool? MultipleBreedingFarms { get; set; }

    public string? PalboxTabWidth { get; set; }

    public string? PalboxTabHeight { get; set; }
}

public sealed class SolverSettingsState
{
    public string? MaxBreedingSteps { get; set; }

    public string? MaxWildPals { get; set; }

    public string? MaxSolverIterations { get; set; }

    public string? MaxThreads { get; set; }

    public string? MaxEffortDays { get; set; }

    public string? MaxInputIrrelevantPassives { get; set; }

    public string? MaxBredIrrelevantPassives { get; set; }

    public bool? AllowSpecialCakesForPassives { get; set; }

    // RUST-SOLVER: "Rust" or "CSharp"; missing or anything else means Rust. Remove with the C# bridge (see rust/README.md).
    public string? Solver { get; set; }
}

public sealed class SurgerySettingsState
{
    public bool? UseGenderReversers { get; set; }

    public bool? SimplifySurgerySearch { get; set; }

    public string? MaxGoldCost { get; set; }

    /// <summary>Passive InternalNames that were checked and unchecked. A passive in
    /// neither list (new game data) keeps its default.</summary>
    public AllowListState? Passives { get; set; }
}

public sealed class FiltersState
{
    /// <summary>Container key (palbox, party, base, …) to whether it is included.</summary>
    public Dictionary<string, bool> Containers { get; set; } = [];

    public AllowListState? WildPals { get; set; }

    public AllowListState? BredPals { get; set; }

    /// <summary>Checked players per world folder, newest first. Guild and player ids
    /// only mean something inside one world, so another save starts unchecked.</summary>
    public List<WorldPlayerSelection> PlayersByWorld { get; set; } = [];
}

public sealed class AllowListState
{
    public List<string> Allowed { get; set; } = [];

    public List<string> Blocked { get; set; } = [];
}

public sealed class WorldPlayerSelection
{
    public string WorldFolder { get; set; } = "";

    public List<string> PlayerIds { get; set; } = [];
}

/// <summary>
/// <c>data/targets.json</c>: the dashboard's Target Pals list. Species and passives are
/// stored by InternalName so the file survives a game-data update that renames a display
/// name. Which card was selected is not stored: the Target tab starts empty every launch.
/// </summary>
public sealed class TargetPalsFile
{
    public const int CurrentVersion = 1;

    public int Version { get; set; } = CurrentVersion;

    public List<TargetPalRecord> Targets { get; set; } = [];
}

public sealed class TargetPalRecord
{
    public string Id { get; set; } = "";

    public string? Species { get; set; }

    /// <summary>MALE, FEMALE, or WILDCARD (any).</summary>
    public string? Gender { get; set; }

    public List<string> RequiredPassives { get; set; } = [];

    public List<string> OptionalPassives { get; set; } = [];

    /// <summary>Required attack skills by InternalName. Missing in files from before attacks existed.</summary>
    public List<string> RequiredAttacks { get; set; } = [];

    public int IvHp { get; set; }

    public int IvAttack { get; set; }

    public int IvDefense { get; set; }
}

/// <summary>
/// Source-generated JSON metadata, so reading and writing settings needs no reflection.
/// </summary>
/// <summary>
/// <c>data/presets.json</c>: the Passive Skill Presets. Each one is a name plus up to
/// four required and four optional passives, stored by InternalName.
/// </summary>
public sealed class PassivePresetsFile
{
    public int Version { get; set; } = 1;

    public List<PassivePresetRecord> Presets { get; set; } = [];
}

public sealed class PassivePresetRecord
{
    public string Name { get; set; } = "";

    public List<string> RequiredPassives { get; set; } = [];

    public List<string> OptionalPassives { get; set; } = [];
}

[JsonSourceGenerationOptions(
    WriteIndented = true,
    PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    ReadCommentHandling = System.Text.Json.JsonCommentHandling.Skip,
    AllowTrailingCommas = true)]
[JsonSerializable(typeof(PortableSettings))]
[JsonSerializable(typeof(TargetPalsFile))]
[JsonSerializable(typeof(PassivePresetsFile))]
internal sealed partial class PortableSettingsJsonContext : JsonSerializerContext
{
}
