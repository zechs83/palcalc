using System.Globalization;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Turns a solver pal into plain-English lines: who the parents are, where an owned
/// pal is standing, how many eggs the step should take, and any Surgery Table or
/// Gender Reverser step along the way.
/// </summary>
public static class BreedingPathFormatter
{
    public static string Format(IPalReference pal, GameSettings? settings = null, PalDB? database = null)
    {
        ArgumentNullException.ThrowIfNull(pal);

        var context = new FormatContext(settings ?? GameSettings.Defaults, database);
        var steps = NumberSteps(pal);
        var lines = new List<string>
        {
            OverallLine(pal, steps),
        };

        if (steps.Count == 0)
        {
            lines.Add(LeafSentence(pal, context));
            lines.AddRange(LeafExtraLines(pal, context));
            return string.Join(Environment.NewLine, lines);
        }

        lines.Add("");
        foreach (var pair in steps.OrderBy(pair => pair.Value))
        {
            switch (pair.Key)
            {
                case BredPalReference bred:
                    AppendBred(lines, bred, steps, context);
                    break;
                case SurgeryTablePalReference surgery:
                    AppendSurgery(lines, surgery, steps, context);
                    break;
                case OwnedPalReference owned:
                    AppendGenderReverser(lines, owned, steps, context);
                    break;
            }

            lines.Add("");
        }

        // The last Append call leaves a blank line so steps don't run together.
        while (lines.Count > 0 && lines[^1].Length == 0)
            lines.RemoveAt(lines.Count - 1);

        return string.Join(Environment.NewLine, lines);
    }

    public static string FormatTotalEffort(TimeSpan effort, int breedingSteps)
    {
        if (effort <= TimeSpan.Zero)
            return breedingSteps == 0 ? "Already owned" : "No extra time";

        return FormatDuration(effort);
    }

    public static string FormatSteps(int steps) => steps switch
    {
        <= 0 => "No breeding steps",
        1 => "1 breeding step",
        _ => $"{steps.ToString(CultureInfo.InvariantCulture)} breeding steps",
    };

    public static string FormatWildPals(int count) => count switch
    {
        <= 0 => "No wild pals",
        1 => "1 wild pal",
        _ => $"{count.ToString(CultureInfo.InvariantCulture)} wild pals",
    };

    public static string FormatPassives(IEnumerable<PassiveSkill>? skills)
    {
        if (skills is null)
            return "none";

        var named = new List<string>();
        var random = 0;
        foreach (var skill in skills)
        {
            switch (skill)
            {
                case null:
                    break;
                case RandomPassiveSkill:
                    random++;
                    break;
                default:
                    var name = Clean(skill.Name);
                    named.Add(name.Length == 0 ? Clean(skill.InternalName) : name);
                    break;
            }
        }

        if (random == 1)
            named.Add("a random passive");
        else if (random > 1)
            named.Add($"{random.ToString(CultureInfo.InvariantCulture)} random passives");

        named.RemoveAll(name => name.Length == 0);
        return named.Count == 0 ? "none" : string.Join(", ", named);
    }

    public static string FormatIvs(IV_Set ivs) =>
        $"HP {FormatIv(ivs.HP)}, Attack {FormatIv(ivs.Attack)}, Defense {FormatIv(ivs.Defense)}";

    private static Dictionary<IPalReference, int> NumberSteps(IPalReference root)
    {
        // Reference equality, not IPalReference.Equals. Two similar owned pals are
        // still different boxes, and a shared parent should keep one step number.
        var steps = new Dictionary<IPalReference, int>(ReferenceEqualityComparer.Instance);
        var next = 1;
        Visit(root);
        return steps;

        void Visit(IPalReference? pal)
        {
            switch (pal)
            {
                case null:
                    return;
                case BredPalReference bred:
                    Visit(bred.Parent1);
                    Visit(bred.Parent2);
                    if (!steps.ContainsKey(bred))
                        steps.Add(bred, next++);
                    break;
                case SurgeryTablePalReference surgery:
                    Visit(surgery.Input);
                    if (!steps.ContainsKey(surgery))
                        steps.Add(surgery, next++);
                    break;
                case OwnedPalReference owned when GenderReverser.AppliesTo(owned):
                    // The solver doesn't add a node for the item. It just rewrites the
                    // owned pal's gender, so the step list has to notice the mismatch.
                    if (!steps.ContainsKey(owned))
                        steps.Add(owned, next++);
                    break;
            }
        }
    }

    private static void AppendBred(
        List<string> lines,
        BredPalReference bred,
        Dictionary<IPalReference, int> steps,
        FormatContext context)
    {
        var step = steps[bred];
        lines.Add($"Step {step.ToString(CultureInfo.InvariantCulture)}. Breed {ShortParent(bred.Parent1, steps)} with {ShortParent(bred.Parent2, steps)}.");
        lines.Add($"    The child is {AGender(bred.Gender, NameOf(bred.Pal))}.");
        lines.Add($"    This step takes {FormatEggs(bred.AvgRequiredBreedings)} and {FormatDuration(bred.SelfBreedingEffort)}.");
        lines.Add($"    Expected passives: {FormatPassives(bred.EffectivePassives)}.");
        lines.Add($"    Expected IVs: {FormatIvs(bred.IVs)}.");
        AppendAttacks(lines, bred);
        AppendParentDetail(lines, 1, bred.Parent1, steps, context);
        AppendParentDetail(lines, 2, bred.Parent2, steps, context);
    }

    /// <summary>
    /// Attack lines appear only when the search required attacks, so the solver
    /// recorded which attacks each parent should have equipped.
    /// </summary>
    private static void AppendAttacks(List<string> lines, BredPalReference bred)
    {
        if (bred.MaterializedAttackInheritance is not { } inheritance)
            return;

        var parent1 = AttackNames(inheritance.Parent1Loadout);
        var parent2 = AttackNames(inheritance.Parent2Loadout);
        var child = AttackNames(inheritance.InheritedAttacks.Concat(inheritance.ChildLearnedAttacks).Distinct());
        if (parent1.Length == 0 && parent2.Length == 0 && child.Length == 0)
            return;

        if (parent1.Length > 0)
            lines.Add($"    Before breeding, equip on parent 1 ({NameOf(bred.Parent1?.Pal)}): {parent1}.");
        if (parent2.Length > 0)
            lines.Add($"    Before breeding, equip on parent 2 ({NameOf(bred.Parent2?.Pal)}): {parent2}.");
        if (child.Length > 0)
            lines.Add($"    The child's attacks: {child}.");
    }

    private static string AttackNames(IEnumerable<ActiveSkill>? attacks) => string.Join(", ",
        (attacks ?? [])
            .Select(attack => string.IsNullOrWhiteSpace(attack.Name) ? attack.InternalName ?? "" : attack.Name)
            .Where(name => name.Length > 0));

    private static void AppendSurgery(
        List<string> lines,
        SurgeryTablePalReference surgery,
        Dictionary<IPalReference, int> steps,
        FormatContext context)
    {
        var step = steps[surgery];
        var from = surgery.Input is not null && steps.TryGetValue(surgery.Input, out var inputStep)
            ? $"the {NameOf(surgery.Input.Pal)} from step {inputStep.ToString(CultureInfo.InvariantCulture)}"
            : ShortParent(surgery.Input, steps);
        lines.Add($"Step {step.ToString(CultureInfo.InvariantCulture)}. Take {from} to the surgery table.");

        if (surgery.Operations is null || surgery.Operations.Count == 0)
            lines.Add("    No surgery operations were recorded.");
        else
        {
            foreach (var operation in surgery.Operations)
                lines.Add($"    {DescribeOperation(operation)}");
        }

        // TotalCost is the gold on this node, including every operation already folded in.
        lines.Add($"    {FormatSurgeryBill(surgery.TotalCost)}");
        lines.Add($"    Passives afterward: {FormatPassives(surgery.EffectivePassives)}.");
        lines.Add($"    IVs stay {FormatIvs(surgery.IVs)}.");
        lines.Add("    Surgery doesn't add breeding time.");

        if (surgery.Input is not null && !steps.ContainsKey(surgery.Input))
        {
            lines.Add($"    Starting pal: {LeafSentence(surgery.Input, context)}");
            foreach (var extra in LeafExtraLines(surgery.Input, context))
                lines.Add($"    {extra}");
        }
    }

    private static void AppendGenderReverser(
        List<string> lines,
        OwnedPalReference owned,
        Dictionary<IPalReference, int> steps,
        FormatContext context)
    {
        var step = steps[owned];
        var actual = owned.UnderlyingInstance?.Gender ?? PalGender.NONE;
        lines.Add($"Step {step.ToString(CultureInfo.InvariantCulture)}. Use a Gender Reverser on the owned {GenderWord(actual)} {OwnedNickname(owned)} so it counts as {GenderWord(owned.Gender)}.");
        lines.Add($"    The save has this pal as {GenderWord(actual)}. After the reverser it counts as {GenderWord(owned.Gender)}.");
        lines.Add($"    It stays in {Where(owned, context)}. Passives: {FormatPassives(owned.ActualPassives ?? owned.EffectivePassives)}. IVs: {InstanceIvs(owned)}.");
        lines.Add("    A Gender Reverser doesn't add breeding time.");
    }

    private static void AppendParentDetail(
        List<string> lines,
        int parentNumber,
        IPalReference? parent,
        Dictionary<IPalReference, int> steps,
        FormatContext context)
    {
        if (parent is not null && steps.TryGetValue(parent, out var step))
        {
            lines.Add($"    Parent {parentNumber.ToString(CultureInfo.InvariantCulture)} is the {NameOf(parent.Pal)} from step {step.ToString(CultureInfo.InvariantCulture)}.");
            return;
        }

        lines.Add($"    Parent {parentNumber.ToString(CultureInfo.InvariantCulture)}: {LeafSentence(parent, context)}");
        if (parent is null)
            return;

        foreach (var extra in LeafExtraLines(parent, context))
            lines.Add($"    {extra}");
    }

    private static string ShortParent(IPalReference? parent, Dictionary<IPalReference, int> steps)
    {
        if (parent is null)
            return "an unknown parent";

        if (steps.TryGetValue(parent, out var step))
            return $"the pal from step {step.ToString(CultureInfo.InvariantCulture)}";

        return parent switch
        {
            OwnedPalReference owned => $"the owned {OwnedWithNickname(owned)}",
            WildPalReference wild => $"the {WildShort(wild)}",
            CompositeOwnedPalReference composite => $"one of your {NameOf(composite.Pal)} pals",
            _ => NameOf(parent.Pal),
        };
    }

    private static string LeafSentence(IPalReference? pal, FormatContext context) => pal switch
    {
        null => "an unknown pal.",
        OwnedPalReference owned => DescribeOwned(owned, context),
        WildPalReference wild => DescribeWild(wild, context),
        CompositeOwnedPalReference composite => DescribeComposite(composite),
        BredPalReference bred => $"the bred {NameOf(bred.Pal)}.",
        SurgeryTablePalReference surgery => $"the {NameOf(surgery.Pal)} after surgery.",
        _ => $"{NameOf(pal.Pal)} ({pal.GetType().Name}).",
    };

    private static IEnumerable<string> LeafExtraLines(IPalReference pal, FormatContext context)
    {
        if (pal is not CompositeOwnedPalReference composite)
            yield break;

        yield return GenderLine("Male", composite.Male, context);
        yield return GenderLine("Female", composite.Female, context);
    }

    private static string DescribeOwned(OwnedPalReference owned, FormatContext context)
    {
        var passives = FormatPassives(owned.ActualPassives ?? owned.EffectivePassives);
        return $"owned {OwnedWithNickname(owned)} in {Where(owned, context)}. Passives: {passives}. IVs: {InstanceIvs(owned)}.";
    }

    private static string DescribeWild(WildPalReference wild, FormatContext context)
    {
        // BreedingEffort already stretches one catch by the odds of rolling few enough
        // random passives. Say that, so a 4 minute catch isn't a promise.
        var body = $"{WildShort(wild)}. Catching it takes {FormatDuration(wild.BreedingEffort)}, including the odds of a useful passive roll. Passives: {FormatPassives(wild.EffectivePassives)}. IVs: any.";
        var reverser = GenderReverserSentence(wild, context.Database);
        return reverser.Length == 0 ? body : $"{body} {reverser}";
    }

    private static string DescribeComposite(CompositeOwnedPalReference composite) =>
        $"owned {NameOf(composite.Pal)} pals of both genders, so the farm can use either.";

    private static string GenderLine(string label, OwnedPalReference? owned, FormatContext context)
    {
        if (owned is null || owned.UnderlyingInstance is not { } instance)
            return $"{label}: missing.";

        var nickname = Clean(instance.NickName);
        var name = nickname.Length == 0 ? "" : $" \"{nickname}\"";
        var where = PalLocationFormatter.Format(instance.Location, context.Settings);
        var ivs = $"HP {instance.IV_HP.ToString(CultureInfo.InvariantCulture)}, Attack {instance.IV_Shot.ToString(CultureInfo.InvariantCulture)}, Defense {instance.IV_Defense.ToString(CultureInfo.InvariantCulture)}";
        return $"{label}{name}: {where}. Passives: {FormatPassives(owned.ActualPassives ?? owned.EffectivePassives)}. IVs: {ivs}.";
    }

    private static string OwnedShort(OwnedPalReference owned) =>
        $"{GenderWord(owned.Gender)} {NameOf(owned.Pal)}";

    private static string OwnedWithNickname(OwnedPalReference owned)
    {
        var nickname = Clean(owned.UnderlyingInstance?.NickName);
        return nickname.Length == 0 ? OwnedShort(owned) : $"{OwnedShort(owned)} \"{nickname}\"";
    }

    private static string WildShort(WildPalReference wild)
    {
        var gender = wild.Gender is PalGender.MALE or PalGender.FEMALE
            ? GenderWord(wild.Gender) + " "
            : "";
        return $"wild {gender}{NameOf(wild.Pal)}";
    }

    private static string DescribeOperation(ISurgeryOperation? operation) => operation switch
    {
        AddPassiveSurgeryOperation add => $"Add {PassiveName(add.AddedPassive)} for {FormatGold(add.GoldCost)}.",
        ReplacePassiveSurgeryOperation replace => $"Replace {PassiveName(replace.RemovedPassive)} with {PassiveName(replace.AddedPassive)} for {FormatGold(replace.GoldCost)}.",
        null => "Do a surgery step.",
        _ => operation.GoldCost > 0
            ? $"Do a surgery step for {FormatGold(operation.GoldCost)}."
            : "Do a surgery step.",
    };

    // Public so the breeding-tree cards can reuse the same gold phrase as the text steps.
    public static string FormatGold(int gold) =>
        gold <= 0 ? "no gold" : $"{gold.ToString("N0", CultureInfo.InvariantCulture)} gold";

    // Public so a bred node can say "about 4 eggs" the same way the step list does.
    public static string FormatEggs(int eggs)
    {
        if (eggs <= 0)
            return "no eggs";
        if (eggs >= 1_000_000)
            return "a very large number of eggs";

        var text = eggs.ToString("N0", CultureInfo.InvariantCulture);
        return eggs == 1 ? "about 1 egg" : $"about {text} eggs";
    }

    // Public so a node card and the path summary share one duration phrase.
    public static string FormatDuration(TimeSpan time)
    {
        if (time <= TimeSpan.Zero)
            return "no extra time";
        if (time.TotalSeconds < 45)
            return "under a minute";

        var minutes = (int)Math.Round(time.TotalMinutes);
        if (minutes < 60)
            return $"about {minutes.ToString(CultureInfo.InvariantCulture)} {Plural(minutes, "minute")}";

        // Past a day and a half, hours stop being the useful unit.
        if (time.TotalHours < 36)
        {
            var hours = minutes / 60;
            var rest = minutes % 60;
            if (rest == 0)
                return $"about {hours.ToString(CultureInfo.InvariantCulture)} {Plural(hours, "hour")}";
            return $"about {hours.ToString(CultureInfo.InvariantCulture)} {Plural(hours, "hour")} {rest.ToString(CultureInfo.InvariantCulture)} {Plural(rest, "minute")}";
        }

        var days = Math.Max(2, (int)Math.Round(time.TotalDays));
        return $"about {days.ToString(CultureInfo.InvariantCulture)} days";
    }

    private static string FormatIv(IV_Value iv)
    {
        if (iv == IV_Value.Random || (!iv.IsRelevant && iv.Min < 0))
            return "any";
        if (iv.Min == iv.Max)
            return iv.Min.ToString(CultureInfo.InvariantCulture);

        var low = Math.Min(iv.Min, iv.Max);
        var high = Math.Max(iv.Min, iv.Max);
        return $"{low.ToString(CultureInfo.InvariantCulture)}-{high.ToString(CultureInfo.InvariantCulture)}";
    }

    private static string AGender(PalGender gender, string name) => gender switch
    {
        PalGender.MALE => $"a male {name}",
        PalGender.FEMALE => $"a female {name}",
        PalGender.WILDCARD => $"{EnglishText.WithArticle(name)} of either gender",
        PalGender.OPPOSITE_WILDCARD => $"{EnglishText.WithArticle(name)} of the other gender",
        _ => EnglishText.WithArticle(name),
    };

    private static string GenderWord(PalGender gender) => gender switch
    {
        PalGender.MALE => "male",
        PalGender.FEMALE => "female",
        PalGender.WILDCARD => "either-gender",
        PalGender.OPPOSITE_WILDCARD => "other-gender",
        _ => "genderless",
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

    private static string Clean(string? text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return "";

        return string.Join(" ", text.Split([' ', '\r', '\n', '\t'], StringSplitOptions.RemoveEmptyEntries));
    }

    private static string Plural(int count, string word) => count == 1 ? word : word + "s";

    private static string OverallLine(IPalReference pal, Dictionary<IPalReference, int> steps)
    {
        var line = $"Overall: {FormatTotalEffort(pal.BreedingEffort, pal.NumTotalBreedingSteps)}. {FormatSteps(pal.NumTotalBreedingSteps)}. {FormatWildPals(pal.NumTotalWildPals)}.";
        var notes = new List<string>();
        var surgeries = steps.Keys.OfType<SurgeryTablePalReference>().Count();
        var reversers = steps.Keys.OfType<OwnedPalReference>().Count(GenderReverser.AppliesTo);
        if (surgeries == 1)
            notes.Add("1 surgery visit");
        else if (surgeries > 1)
            notes.Add($"{surgeries.ToString(CultureInfo.InvariantCulture)} surgery visits");
        if (reversers == 1)
            notes.Add("1 Gender Reverser");
        else if (reversers > 1)
            notes.Add($"{reversers.ToString(CultureInfo.InvariantCulture)} Gender Reversers");

        if (notes.Count > 0)
            line += " Includes " + string.Join(" and ", notes) + ".";
        if (pal.TotalCost > 0)
            line += $" Gold spent: {pal.TotalCost.ToString("N0", CultureInfo.InvariantCulture)}.";
        return line;
    }

    // The tree and this text share GenderReverser.AppliesTo. The sentence stays here
    // because only the step list spells the catch out in a full line.
    private static string GenderReverserSentence(WildPalReference wild, PalDB? database)
    {
        if (!GenderReverser.AppliesTo(wild, database))
            return "";

        return $"Use a Gender Reverser so this catch counts as {GenderWord(wild.Gender)} without extra catches.";
    }

    private static string Where(OwnedPalReference owned, FormatContext context)
    {
        var location = owned.UnderlyingInstance?.Location;
        return location is null ? "an unknown place" : PalLocationFormatter.Format(location, context.Settings);
    }

    private static string InstanceIvs(OwnedPalReference owned)
    {
        // The instance IVs are the numbers in the save. The reference IVs are only
        // the ones the search cared about, which is what we show on the child.
        var instance = owned.UnderlyingInstance;
        return instance is null
            ? FormatIvs(owned.IVs)
            : $"HP {instance.IV_HP.ToString(CultureInfo.InvariantCulture)}, Attack {instance.IV_Shot.ToString(CultureInfo.InvariantCulture)}, Defense {instance.IV_Defense.ToString(CultureInfo.InvariantCulture)}";
    }

    private static string OwnedNickname(OwnedPalReference owned)
    {
        var nickname = Clean(owned.UnderlyingInstance?.NickName);
        return nickname.Length == 0 ? NameOf(owned.Pal) : $"{NameOf(owned.Pal)} \"{nickname}\"";
    }

    private static string PassiveName(PassiveSkill? skill)
    {
        var name = Clean(skill?.Name);
        if (name.Length > 0)
            return name;

        name = Clean(skill?.InternalName);
        return name.Length == 0 ? "a passive" : name;
    }

    private static string FormatSurgeryBill(int gold) =>
        gold <= 0
            ? "Total gold cost: none."
            : $"Total gold cost: {gold.ToString("N0", CultureInfo.InvariantCulture)}.";

    private readonly record struct FormatContext(GameSettings Settings, PalDB? Database);
}
