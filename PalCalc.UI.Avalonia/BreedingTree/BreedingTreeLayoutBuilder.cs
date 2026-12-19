using System.Globalization;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Turns any <see cref="IPalReference"/> into a left-to-right diagram.
/// Shared pals are drawn once (reference equality), which is what a breeding
/// plan actually is: a DAG, not a tree that repeats a parent.
/// Columns are packed so cards never overlap. We don't try to center a child
/// on its parents after a collision, because a guaranteed gap matters more
/// than a pretty midpoint on a 6-step plan.
/// </summary>
public static class BreedingTreeLayoutBuilder
{
    public static BreedingTreeLayout Build(
        IPalReference root,
        GameSettings? settings = null,
        PalDB? database = null,
        IEnumerable<PassiveSkill>? requiredPassives = null,
        IEnumerable<PassiveSkill>? optionalPassives = null,
        IReadOnlySet<string>? iconFiles = null,
        IReadOnlyDictionary<string, string>? ownerNames = null,
        IEnumerable<ActiveSkill>? requiredAttacks = null)
    {
        ArgumentNullException.ThrowIfNull(root);

        var context = new DescribeContext(
            settings ?? GameSettings.Defaults,
            database,
            Names(requiredPassives),
            Names(optionalPassives),
            iconFiles ?? PalIconCatalog.FileNames,
            ownerNames ?? new Dictionary<string, string>());

        var drafts = new Dictionary<IPalReference, Draft>(ReferenceEqualityComparer.Instance);
        var order = 0;
        Walk(root, drafts, ref order);
        AssignDepths(drafts);
        var equipped = EquippedAttacks(root, drafts.Keys, requiredAttacks);
        foreach (var draft in drafts.Values)
        {
            var isTarget = ReferenceEquals(draft.Reference, root);
            equipped.TryGetValue(draft.Reference, out var attacks);
            draft.Content = Describe(draft.Reference, context, isTarget, AttacksLine(attacks, isTarget));
        }

        Place(drafts.Values);
        return Emit(root, drafts);
    }

    /// <summary>
    /// Attack loadouts, as the original app shows them. Only filled when the target
    /// requires attacks: the target shows those attacks, and each bred pal's parents
    /// show the attacks to equip before breeding it.
    /// </summary>
    private static Dictionary<IPalReference, IReadOnlyList<ActiveSkill>> EquippedAttacks(
        IPalReference root,
        IEnumerable<IPalReference> pals,
        IEnumerable<ActiveSkill>? requiredAttacks)
    {
        var result = new Dictionary<IPalReference, IReadOnlyList<ActiveSkill>>(ReferenceEqualityComparer.Instance);
        var required = requiredAttacks?.Where(attack => attack is not null).ToList() ?? [];
        if (required.Count == 0)
            return result;

        result[root] = required;
        foreach (var pal in pals)
        {
            if (pal is not BredPalReference { MaterializedAttackInheritance: { } inheritance } bred)
                continue;
            if (bred.Parent1 is not null)
                result[bred.Parent1] = inheritance.Parent1Loadout;
            if (bred.Parent2 is not null)
                result[bred.Parent2] = inheritance.Parent2Loadout;
        }

        return result;
    }

    private static string AttacksLine(IReadOnlyList<ActiveSkill>? attacks, bool isTarget)
    {
        var names = (attacks ?? [])
            .Select(attack => string.IsNullOrWhiteSpace(attack.Name) ? attack.InternalName ?? "" : attack.Name)
            .Where(name => name.Length > 0)
            .ToList();
        if (names.Count == 0)
            return "";

        return (isTarget ? "Attacks: " : "Equip: ") + string.Join(", ", names);
    }

    private static void Walk(IPalReference? pal, Dictionary<IPalReference, Draft> drafts, ref int order)
    {
        if (pal is null || drafts.ContainsKey(pal))
            return;

        var draft = new Draft(pal);
        drafts.Add(pal, draft);
        foreach (var input in InputsOf(pal))
        {
            if (input is null)
                continue;

            Walk(input, drafts, ref order);
            // The same pal can be passed as both parents. One card, one connector.
            if (drafts.TryGetValue(input, out var parent) && !draft.Inputs.Contains(parent))
                draft.Inputs.Add(parent);
        }

        draft.Order = order++;
    }

    private static IEnumerable<IPalReference?> InputsOf(IPalReference pal) => pal switch
    {
        BredPalReference bred => [bred.Parent1, bred.Parent2],
        SurgeryTablePalReference surgery => [surgery.Input],
        // The composite is the pair. Show both owned pals to its left so each
        // box, base, or party slot stays visible.
        CompositeOwnedPalReference composite => [composite.Male, composite.Female],
        _ => [],
    };

    private static void AssignDepths(Dictionary<IPalReference, Draft> drafts)
    {
        var visiting = new HashSet<Draft>(ReferenceEqualityComparer.Instance);
        foreach (var draft in drafts.Values)
            DepthOf(draft, visiting);
    }

    private static int DepthOf(Draft draft, HashSet<Draft> visiting)
    {
        if (draft.DepthReady)
            return draft.Depth;
        if (!visiting.Add(draft))
            return 0;

        var depth = 0;
        foreach (var input in draft.Inputs)
            depth = Math.Max(depth, DepthOf(input, visiting) + 1);

        visiting.Remove(draft);
        draft.Depth = depth;
        draft.DepthReady = true;
        return depth;
    }

    private static void Place(IEnumerable<Draft> drafts)
    {
        var columns = drafts.GroupBy(draft => draft.Depth).OrderBy(group => group.Key).ToList();
        foreach (var column in columns)
        {
            var rows = column.OrderBy(draft => draft.Order).ToList();
            if (column.Key == 0)
            {
                var y = BreedingTreeMetrics.Margin;
                foreach (var draft in rows)
                {
                    draft.Y = y;
                    y += draft.Content.Height + BreedingTreeMetrics.RowGap;
                }

                continue;
            }

            var desired = rows.Select(draft =>
            {
                var placed = draft.Inputs.Where(input => input.Depth < draft.Depth).ToList();
                if (placed.Count == 0)
                    return BreedingTreeMetrics.Margin;

                var center = placed.Average(input => input.Y + input.Content.Height / 2);
                return center - draft.Content.Height / 2;
            }).ToList();

            var packed = rows
                .Select((draft, index) => (draft, want: desired[index]))
                .OrderBy(pair => pair.want)
                .ThenBy(pair => pair.draft.Order)
                .ToList();

            var cursor = BreedingTreeMetrics.Margin;
            foreach (var (draft, want) in packed)
            {
                var top = Math.Max(cursor, want);
                draft.Y = top;
                cursor = top + draft.Content.Height + BreedingTreeMetrics.RowGap;
            }
        }
    }

    private static BreedingTreeLayout Emit(IPalReference root, Dictionary<IPalReference, Draft> drafts)
    {
        var nodes = new List<BreedingTreeNode>(drafts.Count);
        var byDraft = new Dictionary<Draft, BreedingTreeNode>(ReferenceEqualityComparer.Instance);
        var id = 0;
        foreach (var draft in drafts.Values.OrderBy(draft => draft.Depth).ThenBy(draft => draft.Y).ThenBy(draft => draft.Order))
        {
            var node = draft.Content.Node with
            {
                Id = id++,
                X = BreedingTreeMetrics.Margin + draft.Depth * (BreedingTreeMetrics.NodeWidth + BreedingTreeMetrics.ColumnGap),
                Y = draft.Y,
                Width = BreedingTreeMetrics.NodeWidth,
                Height = draft.Content.Height,
            };
            nodes.Add(node);
            byDraft.Add(draft, node);
        }

        var edges = new List<BreedingTreeEdge>();
        foreach (var draft in drafts.Values)
        {
            var child = byDraft[draft];
            foreach (var input in draft.Inputs)
            {
                var parent = byDraft[input];
                edges.Add(Connect(parent, child));
            }
        }

        var width = nodes.Count == 0
            ? 0
            : nodes.Max(node => node.X + node.Width) + BreedingTreeMetrics.Margin;
        var height = nodes.Count == 0
            ? 0
            : nodes.Max(node => node.Y + node.Height) + BreedingTreeMetrics.Margin;

        return new BreedingTreeLayout
        {
            Root = root,
            Nodes = nodes,
            Edges = edges,
            Width = width,
            Height = height,
        };
    }

    private static BreedingTreeEdge Connect(BreedingTreeNode parent, BreedingTreeNode child)
    {
        var startX = parent.OutputX;
        var startY = parent.OutputY;
        var endX = child.InputX;
        var endY = child.InputY;
        var midX = (startX + endX) / 2;
        return new BreedingTreeEdge
        {
            StartX = startX,
            StartY = startY,
            EndX = endX,
            EndY = endY,
            Control1X = midX,
            Control1Y = startY,
            Control2X = midX,
            Control2Y = endY,
        };
    }

    private static Described Describe(IPalReference pal, DescribeContext context, bool isTarget, string attacksText)
    {
        var species = NameOf(pal.Pal);
        var internalName = Clean(pal.Pal?.InternalName);
        var icon = PalIconLookup.Match(internalName, species, context.IconFiles);
        var passives = PassivesOf(pal, context);
        var reverser = GenderReverser.AppliesTo(pal, context.Database);
        var (source, label, location, detail, gold) = KindOf(pal, context, reverser);
        // Every card shows the IV grid. Unknown values are a dash, same as the WPF tree.
        const bool showIvs = true;
        var nickname = NicknameOf(pal);
        var owner = OwnerOf(pal, context);
        var (ivHp, ivAttack, ivDefense) = IvParts(pal);
        var ivs = $"HP {ivHp}, ATK {ivAttack}, DEF {ivDefense}";
        var height = BreedingTreeMetrics.CardHeight(owner, location, detail, passives.Count, showIvs, attacksText);

        var node = new BreedingTreeNode
        {
            Id = 0,
            X = 0,
            Y = 0,
            Width = BreedingTreeMetrics.NodeWidth,
            Height = height,
            Source = source,
            SourceLabel = label,
            SpeciesName = species,
            InternalName = internalName,
            GenderLabel = GenderLabel(pal, source),
            GenderSymbol = GenderSymbol(pal),
            UsesGenderReverser = reverser,
            ReverserSymbol = reverser ? "⇄" : "",
            TitleText = nickname.Length > 0 ? nickname : species,
            Nickname = nickname,
            OwnerText = owner,
            LocationText = location,
            DetailText = detail,
            IvsText = ivs,
            IvHp = ivHp,
            IvAttack = ivAttack,
            IvDefense = ivDefense,
            ShowIvs = showIvs,
            Passives = passives,
            AttacksText = attacksText,
            Initials = icon.Initials,
            HasIcon = icon.HasIcon,
            IconUri = icon.ResourceUri,
            IsTarget = isTarget,
            GoldCost = gold,
        };

        return new Described(node, height);
    }

    private static (BreedingTreeSource Source, string Label, string Location, string Detail, int Gold) KindOf(
        IPalReference pal,
        DescribeContext context,
        bool reverser) => pal switch
    {
        OwnedPalReference owned => (
            BreedingTreeSource.Owned,
            "Owned",
            Where(owned, context),
            reverser
                ? $"Save gender: {GenderWord(owned.UnderlyingInstance?.Gender ?? PalGender.NONE)}."
                : "",
            0),
        WildPalReference wild => (
            BreedingTreeSource.Wild,
            "Wild",
            "Wild catch",
            WildDetail(wild, reverser),
            0),
        BredPalReference bred => (
            BreedingTreeSource.Bred,
            "Bred",
            "Breeding farm",
            BredDetail(bred),
            0),
        SurgeryTablePalReference surgery => (
            BreedingTreeSource.Surgery,
            "Surgery",
            "Surgery Table",
            SurgeryDetail(surgery),
            surgery.TotalCost),
        CompositeOwnedPalReference composite => (
            BreedingTreeSource.Composite,
            "Owned",
            CompositeLocation(composite, context),
            "Use whichever owned pal has the gender this child needs.",
            0),
        _ => (
            BreedingTreeSource.Other,
            "Pal",
            "",
            "",
            pal.TotalCost),
    };

    private static string WildDetail(WildPalReference wild, bool reverser)
    {
        var attempts = Math.Max(1, wild.CapturesRequiredForGender);
        var line = $"{attempts.ToString(CultureInfo.InvariantCulture)} attempts - {Clock(wild.BreedingEffort)}";
        if (!reverser)
            return line;

        return line + $" · reverser for {GenderWord(wild.Gender)}";
    }

    private static string BredDetail(BredPalReference bred)
    {
        // Same clock as the WPF tree: minutes rounded, then HH:MM:SS. The total
        // sits in parentheses when this step is not the whole plan.
        var line = $"{bred.AvgRequiredBreedings.ToString(CultureInfo.InvariantCulture)} attempts - {Clock(bred.SelfBreedingEffort)}";
        if (bred.BreedingEffort != bred.SelfBreedingEffort)
            line += $" ({Clock(bred.BreedingEffort)})";

        return line;
    }

    private static string SurgeryDetail(SurgeryTablePalReference surgery)
    {
        var gold = surgery.TotalCost <= 0
            ? "0g"
            : $"{surgery.TotalCost.ToString("N0", CultureInfo.InvariantCulture)}g";
        if (surgery.Operations is null || surgery.Operations.Count == 0)
            return $"Surgery • {gold}";

        var changes = surgery.Operations.Select(DescribeOperation);
        return $"Surgery • {gold}: {string.Join("; ", changes)}";
    }

    private static string DescribeOperation(ISurgeryOperation? operation) => operation switch
    {
        AddPassiveSurgeryOperation add => $"+ {PassiveName(add.AddedPassive)}",
        ReplacePassiveSurgeryOperation replace => $"{PassiveName(replace.RemovedPassive)} → {PassiveName(replace.AddedPassive)}",
        _ => "passive change",
    };

    // WPF rounds the estimate to whole minutes and prints a clock, so a card
    // reads "4 attempts - 00:40:00" instead of "about 40 minutes".
    private static string Clock(TimeSpan time)
    {
        if (time < TimeSpan.Zero)
            time = TimeSpan.Zero;

        return TimeSpan.FromMinutes(Math.Round(time.TotalMinutes)).ToString();
    }

    private static string CompositeLocation(CompositeOwnedPalReference composite, DescribeContext context)
    {
        var male = composite.Male is null ? "Male: missing." : "Male: " + Where(composite.Male, context);
        var female = composite.Female is null ? "Female: missing." : "Female: " + Where(composite.Female, context);
        return male + "\n" + female;
    }

    private static string Where(OwnedPalReference owned, DescribeContext context)
    {
        var location = owned.UnderlyingInstance?.Location;
        return BreedingTreeLocation.Format(location, context.Settings);
    }

    private static List<BreedingTreePassive> PassivesOf(IPalReference pal, DescribeContext context)
    {
        IEnumerable<PassiveSkill>? skills = pal switch
        {
            OwnedPalReference owned => owned.ActualPassives ?? owned.EffectivePassives,
            CompositeOwnedPalReference composite => composite.ActualPassives ?? composite.EffectivePassives,
            _ => pal.EffectivePassives ?? pal.ActualPassives,
        };

        var chips = new List<BreedingTreePassive>();
        if (skills is null)
            return chips;

        foreach (var skill in skills)
        {
            if (skill is null)
                continue;
            if (skill is RandomPassiveSkill)
            {
                chips.Add(new BreedingTreePassive(
                    "(Random)",
                    BreedingTreePassiveRole.Random,
                    0,
                    PassiveTier.Random,
                    PassiveTierClassifier.ChevronCount(0, random: true),
                    PointsDown: false));
                continue;
            }

            var role = BreedingTreePassiveRole.Normal;
            var key = skill.InternalName ?? "";
            if (key.Length > 0 && context.Required.Contains(key))
                role = BreedingTreePassiveRole.Required;
            else if (key.Length > 0 && context.Optional.Contains(key))
                role = BreedingTreePassiveRole.Optional;

            chips.Add(new BreedingTreePassive(
                PassiveName(skill),
                role,
                skill.Rank,
                PassiveTierClassifier.Classify(skill),
                PassiveTierClassifier.ChevronCount(skill.Rank, random: false),
                skill.Rank < 0));
        }

        return chips;
    }

    private static (string Hp, string Attack, string Defense) IvParts(IPalReference pal)
    {
        if (pal is OwnedPalReference owned && owned.UnderlyingInstance is { } instance)
        {
            return (
                instance.IV_HP.ToString(CultureInfo.InvariantCulture),
                instance.IV_Shot.ToString(CultureInfo.InvariantCulture),
                instance.IV_Defense.ToString(CultureInfo.InvariantCulture));
        }

        return (IvText(pal.IVs.HP), IvText(pal.IVs.Attack), IvText(pal.IVs.Defense));
    }

    private static string IvText(IV_Value iv)
    {
        if (iv == IV_Value.Random || (!iv.IsRelevant && iv.Min < 0))
            return "-";
        if (iv.Min == iv.Max)
            return iv.Min.ToString(CultureInfo.InvariantCulture);

        var low = Math.Min(iv.Min, iv.Max);
        var high = Math.Max(iv.Min, iv.Max);
        return $"{low.ToString(CultureInfo.InvariantCulture)}–{high.ToString(CultureInfo.InvariantCulture)}";
    }

    private static string NicknameOf(IPalReference pal) => pal switch
    {
        OwnedPalReference owned => Clean(owned.UnderlyingInstance?.NickName),
        _ => "",
    };

    private static string OwnerOf(IPalReference pal, DescribeContext context)
    {
        if (pal is not OwnedPalReference owned)
            return "";

        var id = owned.UnderlyingInstance?.OwnerPlayerId;
        if (string.IsNullOrWhiteSpace(id))
            return "";
        if (!context.Owners.TryGetValue(id, out var name) || string.IsNullOrWhiteSpace(name))
            return "";

        return "Owned by " + name.Trim();
    }

    private static string GenderSymbol(IPalReference pal) => pal.Gender switch
    {
        PalGender.MALE => "♂",
        PalGender.FEMALE => "♀",
        _ => "⚤",
    };

    private static string GenderLabel(IPalReference pal, BreedingTreeSource source)
    {
        if (source == BreedingTreeSource.Wild && pal.Gender is not (PalGender.MALE or PalGender.FEMALE))
            return "Wild";

        return pal.Gender switch
        {
            PalGender.MALE => "Male",
            PalGender.FEMALE => "Female",
            _ => "Any",
        };
    }

    private static string GenderWord(PalGender gender) => gender switch
    {
        PalGender.MALE => "male",
        PalGender.FEMALE => "female",
        PalGender.WILDCARD => "either gender",
        _ => "unknown",
    };

    private static string NameOf(Pal? pal)
    {
        if (pal is null)
            return "Unknown pal";

        var name = Clean(pal.Name);
        if (name.Length > 0)
            return name;

        name = Clean(pal.InternalName);
        return name.Length == 0 ? "Unknown pal" : name;
    }

    private static string PassiveName(PassiveSkill? skill)
    {
        var name = Clean(skill?.Name);
        if (name.Length > 0 && name != "(Random)")
            return name;

        name = Clean(skill?.InternalName);
        return name.Length == 0 ? "Passive" : name;
    }

    private static string Clean(string? text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return "";

        return string.Join(" ", text.Split([' ', '\r', '\n', '\t'], StringSplitOptions.RemoveEmptyEntries));
    }

    private static HashSet<string> Names(IEnumerable<PassiveSkill>? skills)
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        if (skills is null)
            return names;

        foreach (var skill in skills)
        {
            if (skill is null or RandomPassiveSkill)
                continue;
            if (!string.IsNullOrWhiteSpace(skill.InternalName))
                names.Add(skill.InternalName.Trim());
        }

        return names;
    }

    private sealed class Draft(IPalReference reference)
    {
        public IPalReference Reference { get; } = reference;

        public List<Draft> Inputs { get; } = [];

        public int Order { get; set; }

        public int Depth { get; set; }

        public bool DepthReady { get; set; }

        public double Y { get; set; }

        public Described Content { get; set; }
    }

    private readonly record struct Described(BreedingTreeNode Node, double Height);

    private readonly record struct DescribeContext(
        GameSettings Settings,
        PalDB? Database,
        HashSet<string> Required,
        HashSet<string> Optional,
        IReadOnlySet<string> IconFiles,
        IReadOnlyDictionary<string, string> Owners);
}
