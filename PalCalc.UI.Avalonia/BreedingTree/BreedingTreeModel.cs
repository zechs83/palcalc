using PalCalc.Solver.PalReference;

namespace PalCalc.UI.Avalonia.BreedingTree;

public enum BreedingTreeSource
{
    Owned,
    Wild,
    Bred,
    Surgery,
    Composite,
    Other,
}

public enum BreedingTreePassiveRole
{
    Normal,
    Required,
    Optional,
    Random,
}

/// <summary>
/// One passive pill on a node card. Required and optional match the Target tab
/// when that screen has a specifier. Rank and Tier pick the Palworld colors.
/// </summary>
public sealed record BreedingTreePassive(
    string Name,
    BreedingTreePassiveRole Role,
    int Rank,
    PassiveTier Tier,
    int ChevronCount,
    bool PointsDown)
{
    public bool IsRequired => Role == BreedingTreePassiveRole.Required;

    public bool IsOptional => Role == BreedingTreePassiveRole.Optional;
}

/// <summary>
/// A positioned card. X grows to the right: leaves have the small X values and
/// the target pal is the rightmost card. Width and Height are the hit box the
/// layout promises will not overlap another card.
/// </summary>
public sealed record BreedingTreeNode
{
    public required int Id { get; init; }

    public required double X { get; init; }

    public required double Y { get; init; }

    public required double Width { get; init; }

    public required double Height { get; init; }

    public required BreedingTreeSource Source { get; init; }

    public required string SourceLabel { get; init; }

    public required string SpeciesName { get; init; }

    public required string InternalName { get; init; }

    /// <summary>Male, Female, Wild, or Any.</summary>
    public required string GenderLabel { get; init; }

    /// <summary>♂, ♀, or ⚤.</summary>
    public required string GenderSymbol { get; init; }

    public required bool UsesGenderReverser { get; init; }

    /// <summary>⇄ when this card used a Gender Reverser, otherwise empty.</summary>
    public required string ReverserSymbol { get; init; }

    /// <summary>Nickname when the save has one, otherwise the species name.</summary>
    public required string TitleText { get; init; }

    public required string Nickname { get; init; }

    /// <summary>"Owned by …" when the save named the owner. Empty otherwise.</summary>
    public required string OwnerText { get; init; }

    public required string LocationText { get; init; }

    public required string DetailText { get; init; }

    public required string IvsText { get; init; }

    public required string IvHp { get; init; }

    public required string IvAttack { get; init; }

    public required string IvDefense { get; init; }

    public required bool ShowIvs { get; init; }

    public required IReadOnlyList<BreedingTreePassive> Passives { get; init; }

    /// <summary>
    /// "Equip: …" on a parent, or "Attacks: …" on the target, when the search required
    /// attacks. Empty otherwise.
    /// </summary>
    public string AttacksText { get; init; } = "";

    public bool HasAttacks => AttacksText.Length > 0;

    public required string Initials { get; init; }

    public required bool HasIcon { get; init; }

    public required string? IconUri { get; init; }

    public required bool IsTarget { get; init; }

    /// <summary>Gold spent on this node itself. Owned and wild cards stay at 0.</summary>
    public required int GoldCost { get; init; }

    public bool HasNickname => Nickname.Length > 0;

    public bool HasOwner => OwnerText.Length > 0;

    public bool HasLocation => LocationText.Length > 0;

    public bool HasDetail => DetailText.Length > 0;

    public bool HasPassives => Passives.Count > 0;

    public double InputX => X;

    public double InputY => Y + Height / 2;

    public double OutputX => X + Width;

    public double OutputY => Y + Height / 2;
}

/// <summary>
/// A connector from a parent's output point to a child's input point.
/// The cubic controls bow horizontally so the line reads left to right.
/// </summary>
public sealed record BreedingTreeEdge
{
    public required double StartX { get; init; }

    public required double StartY { get; init; }

    public required double EndX { get; init; }

    public required double EndY { get; init; }

    public required double Control1X { get; init; }

    public required double Control1Y { get; init; }

    public required double Control2X { get; init; }

    public required double Control2Y { get; init; }
}

/// <summary>
/// One solved path turned into cards and connectors. Width and Height include
/// the outer margin, which is what the pan/zoom canvas sizes itself to.
/// </summary>
public sealed class BreedingTreeLayout
{
    public required IPalReference Root { get; init; }

    public required IReadOnlyList<BreedingTreeNode> Nodes { get; init; }

    public required IReadOnlyList<BreedingTreeEdge> Edges { get; init; }

    public required double Width { get; init; }

    public required double Height { get; init; }
}
