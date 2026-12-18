using PalCalc.Model;

namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// How a passive pill is painted. The ranks follow PalCalc.UI's PassiveSkillView:
/// below 0 is red, 0 and 1 are silver, 2 and 3 are gold, and 4 or higher is the
/// rainbow tier. Rank 2 is gold in that view even though it is still a small bonus.
/// </summary>
public enum PassiveTier
{
    Silver,
    Gold,
    Rainbow,
    Negative,
    Random,
}

public static class PassiveTierClassifier
{
    public static PassiveTier Classify(PassiveSkill? skill)
    {
        if (skill is null or RandomPassiveSkill)
            return PassiveTier.Random;

        return Classify(skill.Rank);
    }

    public static PassiveTier Classify(int rank) => rank switch
    {
        < 0 => PassiveTier.Negative,
        >= 4 => PassiveTier.Rainbow,
        >= 2 => PassiveTier.Gold,
        _ => PassiveTier.Silver,
    };

    /// <summary>
    /// How many chevrons the rank icon shows. Rank 0 still gets one, matching
    /// the WPF icon table, which reuses the rank-1 mark for rank 0.
    /// </summary>
    public static int ChevronCount(int rank, bool random)
    {
        if (random)
            return 1;

        var count = Math.Abs(rank);
        if (count == 0)
            return 1;

        return Math.Min(count, 5);
    }
}
