using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One Target Pals card's specifier, stored as game objects plus their
/// InternalName keys. Species, gender, passives, attacks, and min IVs are enough to
/// rebuild the Target form. The InternalName keys are what
/// <c>data/targets.json</c> stores.
/// </summary>
public sealed class TargetPalSnapshot
{
    public required string Id { get; init; }

    public Pal? Species { get; init; }

    public string? SpeciesInternalName { get; init; }

    public PalGender Gender { get; init; } = PalGender.WILDCARD;

    public IReadOnlyList<PassiveSkill> RequiredPassives { get; init; } = [];

    public IReadOnlyList<PassiveSkill> OptionalPassives { get; init; } = [];

    public IReadOnlyList<string> RequiredPassiveInternalNames { get; init; } = [];

    public IReadOnlyList<string> OptionalPassiveInternalNames { get; init; } = [];

    public IReadOnlyList<ActiveSkill> RequiredAttacks { get; init; } = [];

    public IReadOnlyList<string> RequiredAttackInternalNames { get; init; } = [];

    public int IvHp { get; init; }

    public int IvAttack { get; init; }

    public int IvDefense { get; init; }

    public bool HasSpecies => Species is not null || !string.IsNullOrWhiteSpace(SpeciesInternalName);
}
