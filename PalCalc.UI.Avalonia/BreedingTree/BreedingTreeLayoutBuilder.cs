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
        IReadOnlySet<string>? iconFiles = null)
    {
        ArgumentNullException.ThrowIfNull(root);

        var context = new DescribeContext(
            settings ?? GameSettings.Defaults,
            database,
            Names(requiredPassives),
            Names(optionalPassives),
            iconFiles ?? PalIconCatalog.FileNames);

        var drafts = new Dictionary<IPalReference, Draft>(ReferenceEqualityComparer.Instance);
        var order = 0;
        Walk(root, drafts, ref order);
        AssignDepths(drafts);
        foreach (var draft in drafts.Values)
            draft.Content = Describe(draft.Reference, context, ReferenceEquals(draft.Reference, root));

        Place(drafts.Values);
        return Emit(root, drafts);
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

    private static Described Describe(IPalReference pal, DescribeContext context, bool isTarget)
    {
        var species = NameOf(pal.Pal);
        var internalName = Clean(pal.Pal?.InternalName);
        var icon = PalIconLookup.Match(internalName, species, context.IconFiles);
        var passives = PassivesOf(pal, context);
        var reverser = GenderReverser.AppliesTo(pal, context.Database);
        var (source, label, location, detail, gold) = KindOf(pal, context, reverser);
        var showIvs = ShouldShowIvs(pal);
        var nickname = NicknameOf(pal);
        var ivs = showIvs ? "IVs: " + IvsOf(pal) : "";
        var height = BreedingTreeMetrics.CardHeight(nickname, location, detail, passives.Count, showIvs);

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
            UsesGenderReverser = reverser,
            Nickname = nickname,
            LocationText = location,
            DetailText = detail,
            IvsText = ivs,
            ShowIvs = showIvs,
            Passives = passives,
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
                ? $"The save has this pal as {GenderWord(owned.UnderlyingInstance?.Gender ?? PalGender.NONE)}."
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
        var time = BreedingPathFormatter.FormatDuration(wild.BreedingEffort);
        var line = $"Catching it takes {time}.";
        if (!reverser)
            return line;

        return line + $" A Gender Reverser makes this catch count as {GenderWord(wild.Gender)}.";
    }

    private static string BredDetail(BredPalReference bred)
    {
        var eggs = BreedingPathFormatter.FormatEggs(bred.AvgRequiredBreedings);
        var time = BreedingPathFormatter.FormatDuration(bred.SelfBreedingEffort);
        var probability = bred.PassivesProbability;
        if (probability > 0 && probability < 1)
        {
            var percent = Math.Round(probability * 100).ToString("0", CultureInfo.InvariantCulture);
            return $"{eggs} ({percent}% passives) · {time}";
        }

        return $"{eggs} · {time}";
    }

    private static string SurgeryDetail(SurgeryTablePalReference surgery)
    {
        var lines = new List<string>();
        if (surgery.Operations is null || surgery.Operations.Count == 0)
            lines.Add("No surgery operations were recorded.");
        else
        {
            foreach (var operation in surgery.Operations)
                lines.Add(DescribeOperation(operation));
        }

        lines.Add(surgery.TotalCost <= 0
            ? "No gold."
            : $"{surgery.TotalCost.ToString("N0", CultureInfo.InvariantCulture)} gold.");
        return string.Join("\n", lines);
    }

    private static string DescribeOperation(ISurgeryOperation? operation) => operation switch
    {
        AddPassiveSurgeryOperation add => $"Add {PassiveName(add.AddedPassive)}.",
        ReplacePassiveSurgeryOperation replace => $"Replace {PassiveName(replace.RemovedPassive)} with {PassiveName(replace.AddedPassive)}.",
        null => "Surgery step.",
        _ => "Surgery step.",
    };

    private static string CompositeLocation(CompositeOwnedPalReference composite, DescribeContext context)
    {
        var male = composite.Male is null ? "Male: missing." : "Male: " + Where(composite.Male, context);
        var female = composite.Female is null ? "Female: missing." : "Female: " + Where(composite.Female, context);
        return male + "\n" + female;
    }

    private static string Where(OwnedPalReference owned, DescribeContext context)
    {
        var location = owned.UnderlyingInstance?.Location;
        return location is null ? "Unknown place" : PalLocationFormatter.Format(location, context.Settings);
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
                chips.Add(new BreedingTreePassive("Random", BreedingTreePassiveRole.Random));
                continue;
            }

            var role = BreedingTreePassiveRole.Normal;
            var key = skill.InternalName ?? "";
            if (key.Length > 0 && context.Required.Contains(key))
                role = BreedingTreePassiveRole.Required;
            else if (key.Length > 0 && context.Optional.Contains(key))
                role = BreedingTreePassiveRole.Optional;

            chips.Add(new BreedingTreePassive(PassiveName(skill), role));
        }

        return chips;
    }

    private static bool ShouldShowIvs(IPalReference pal)
    {
        if (pal is OwnedPalReference or CompositeOwnedPalReference)
            return true;

        var ivs = pal.IVs;
        return !IsAny(ivs.HP) || !IsAny(ivs.Attack) || !IsAny(ivs.Defense);
    }

    private static bool IsAny(IV_Value iv) =>
        iv == IV_Value.Random || (!iv.IsRelevant && iv.Min < 0);

    private static string IvsOf(IPalReference pal)
    {
        if (pal is OwnedPalReference owned && owned.UnderlyingInstance is { } instance)
        {
            return $"HP {instance.IV_HP.ToString(CultureInfo.InvariantCulture)}, Attack {instance.IV_Shot.ToString(CultureInfo.InvariantCulture)}, Defense {instance.IV_Defense.ToString(CultureInfo.InvariantCulture)}";
        }

        if (pal is CompositeOwnedPalReference composite)
            return BreedingPathFormatter.FormatIvs(composite.IVs);

        return BreedingPathFormatter.FormatIvs(pal.IVs);
    }

    private static string NicknameOf(IPalReference pal)
    {
        var nickname = pal switch
        {
            OwnedPalReference owned => Clean(owned.UnderlyingInstance?.NickName),
            _ => "",
        };

        return nickname.Length == 0 ? "" : $"\"{nickname}\"";
    }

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
        IReadOnlySet<string> IconFiles);
}
