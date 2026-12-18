using System.Globalization;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Turns a solver pal into plain-English lines: who the parents are, where an owned
/// pal is standing, and how many eggs the step should take.
/// </summary>
public static class BreedingPathFormatter
{
    public static string Format(IPalReference pal)
    {
        ArgumentNullException.ThrowIfNull(pal);

        var lines = new List<string>
        {
            $"Overall: {FormatTotalEffort(pal.BreedingEffort, pal.NumTotalBreedingSteps)}. {FormatSteps(pal.NumTotalBreedingSteps)}. {FormatWildPals(pal.NumTotalWildPals)}.",
        };

        var steps = NumberSteps(pal);
        if (steps.Count == 0)
        {
            lines.Add(LeafSentence(pal));
            lines.AddRange(LeafExtraLines(pal));
            return string.Join(Environment.NewLine, lines);
        }

        lines.Add("");
        foreach (var pair in steps.OrderBy(pair => pair.Value))
        {
            switch (pair.Key)
            {
                case BredPalReference bred:
                    AppendBred(lines, bred, steps);
                    break;
                case SurgeryTablePalReference surgery:
                    AppendSurgery(lines, surgery, steps);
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
            }
        }
    }

    private static void AppendBred(
        List<string> lines,
        BredPalReference bred,
        Dictionary<IPalReference, int> steps)
    {
        var step = steps[bred];
        lines.Add($"Step {step.ToString(CultureInfo.InvariantCulture)}. Breed {ShortParent(bred.Parent1, steps)} with {ShortParent(bred.Parent2, steps)}.");
        lines.Add($"    The child is {AGender(bred.Gender, NameOf(bred.Pal))}.");
        lines.Add($"    This step takes {FormatEggs(bred.AvgRequiredBreedings)} and {FormatDuration(bred.SelfBreedingEffort)}.");
        lines.Add($"    Expected passives: {FormatPassives(bred.EffectivePassives)}.");
        lines.Add($"    Expected IVs: {FormatIvs(bred.IVs)}.");
        AppendParentDetail(lines, 1, bred.Parent1, steps);
        AppendParentDetail(lines, 2, bred.Parent2, steps);
    }

    private static void AppendSurgery(
        List<string> lines,
        SurgeryTablePalReference surgery,
        Dictionary<IPalReference, int> steps)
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

        lines.Add($"    Passives afterward: {FormatPassives(surgery.EffectivePassives)}.");
        lines.Add($"    IVs stay {FormatIvs(surgery.IVs)}.");
        lines.Add("    Surgery doesn't add breeding time.");

        if (surgery.Input is not null && !steps.ContainsKey(surgery.Input))
        {
            lines.Add($"    Starting pal: {LeafSentence(surgery.Input)}");
            foreach (var extra in LeafExtraLines(surgery.Input))
                lines.Add($"    {extra}");
        }
    }

    private static void AppendParentDetail(
        List<string> lines,
        int parentNumber,
        IPalReference? parent,
        Dictionary<IPalReference, int> steps)
    {
        if (parent is not null && steps.TryGetValue(parent, out var step))
        {
            lines.Add($"    Parent {parentNumber.ToString(CultureInfo.InvariantCulture)} is the {NameOf(parent.Pal)} from step {step.ToString(CultureInfo.InvariantCulture)}.");
            return;
        }

        lines.Add($"    Parent {parentNumber.ToString(CultureInfo.InvariantCulture)}: {LeafSentence(parent)}");
        if (parent is null)
            return;

        foreach (var extra in LeafExtraLines(parent))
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

    private static string LeafSentence(IPalReference? pal) => pal switch
    {
        null => "an unknown pal.",
        OwnedPalReference owned => DescribeOwned(owned),
        WildPalReference wild => DescribeWild(wild),
        CompositeOwnedPalReference composite => DescribeComposite(composite),
        BredPalReference bred => $"the bred {NameOf(bred.Pal)}.",
        SurgeryTablePalReference surgery => $"the {NameOf(surgery.Pal)} after surgery.",
        _ => $"{NameOf(pal.Pal)} ({pal.GetType().Name}).",
    };

    private static IEnumerable<string> LeafExtraLines(IPalReference pal)
    {
        if (pal is not CompositeOwnedPalReference composite)
            yield break;

        yield return GenderLine("Male", composite.Male);
        yield return GenderLine("Female", composite.Female);
    }

    private static string DescribeOwned(OwnedPalReference owned)
    {
        var instance = owned.UnderlyingInstance;
        var where = instance?.Location is null ? "an unknown place" : instance.Location.ToString();
        // The instance IVs are the numbers in the save. The reference IVs are only
        // the ones the search cared about, which is what we show on the child.
        var ivs = instance is null
            ? FormatIvs(owned.IVs)
            : $"HP {instance.IV_HP.ToString(CultureInfo.InvariantCulture)}, Attack {instance.IV_Shot.ToString(CultureInfo.InvariantCulture)}, Defense {instance.IV_Defense.ToString(CultureInfo.InvariantCulture)}";
        var passives = FormatPassives(owned.ActualPassives ?? owned.EffectivePassives);
        return $"owned {OwnedWithNickname(owned)} in {where}. Passives: {passives}. IVs: {ivs}.";
    }

    private static string DescribeWild(WildPalReference wild)
    {
        // BreedingEffort already stretches one catch by the odds of rolling few enough
        // random passives. Say that, so a 4 minute catch isn't a promise.
        return $"{WildShort(wild)}. Catching it takes {FormatDuration(wild.BreedingEffort)}, including the odds of a useful passive roll. Passives: {FormatPassives(wild.EffectivePassives)}. IVs: any.";
    }

    private static string DescribeComposite(CompositeOwnedPalReference composite) =>
        $"owned {NameOf(composite.Pal)} pals of both genders, so the farm can use either.";

    private static string GenderLine(string label, OwnedPalReference? owned)
    {
        if (owned is null || owned.UnderlyingInstance is not { } instance)
            return $"{label}: missing.";

        var nickname = Clean(instance.NickName);
        var name = nickname.Length == 0 ? "" : $" \"{nickname}\"";
        var where = instance.Location is null ? "an unknown place" : instance.Location.ToString();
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
        AddPassiveSurgeryOperation add => $"Add {Clean(add.AddedPassive?.Name)} for {FormatGold(add.GoldCost)}.",
        ReplacePassiveSurgeryOperation replace => $"Replace {Clean(replace.RemovedPassive?.Name)} with {Clean(replace.AddedPassive?.Name)} for {FormatGold(replace.GoldCost)}.",
        null => "Do a surgery step.",
        _ => "Do a surgery step.",
    };

    private static string FormatGold(int gold) =>
        gold <= 0 ? "no gold" : $"{gold.ToString("N0", CultureInfo.InvariantCulture)} gold";

    private static string FormatEggs(int eggs)
    {
        if (eggs <= 0)
            return "no eggs";
        if (eggs >= 1_000_000)
            return "a very large number of eggs";

        var text = eggs.ToString("N0", CultureInfo.InvariantCulture);
        return eggs == 1 ? "about 1 egg" : $"about {text} eggs";
    }

    private static string FormatDuration(TimeSpan time)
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
        PalGender.WILDCARD => $"a {name} of either gender",
        PalGender.OPPOSITE_WILDCARD => $"a {name} of the other gender",
        _ => $"a {name}",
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
}
