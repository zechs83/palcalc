using PalCalc.Model;
using PalCalc.Solver.PalReference;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Detects a Gender Reverser on an owned pal or a wild catch. The solver never
/// inserts a reverser node: it rewrites the gender and, for a wild pal, leaves
/// <see cref="WildPalReference.CapturesRequiredForGender"/> at 1.
/// </summary>
public static class GenderReverser
{
    public static bool AppliesTo(IPalReference? pal, PalDB? database = null) => pal switch
    {
        OwnedPalReference owned => AppliesTo(owned),
        WildPalReference wild => AppliesTo(wild, database),
        _ => false,
    };

    // Owned pals keep the save gender on the instance. WithGuaranteedGender only
    // changes the reference, and it throws unless a Gender Reverser is allowed.
    public static bool AppliesTo(OwnedPalReference owned)
    {
        ArgumentNullException.ThrowIfNull(owned);

        var actual = owned.UnderlyingInstance?.Gender ?? PalGender.NONE;
        if (actual is PalGender.NONE or PalGender.WILDCARD)
            return false;

        return owned.Gender != actual;
    }

    // A wild pal has no reverser flag. Without one, a 50/50 species needs about
    // two catches for a chosen gender. CapturesRequiredForGender stays 1 when the
    // reverser made that gender free, which is how we tell the cases apart.
    public static bool AppliesTo(WildPalReference wild, PalDB? database)
    {
        ArgumentNullException.ThrowIfNull(wild);

        if (wild.Pal is null || database?.BreedingGenderProbability is null)
            return false;
        if (wild.Gender is not (PalGender.MALE or PalGender.FEMALE))
            return false;
        if (wild.CapturesRequiredForGender != 1)
            return false;
        if (!database.BreedingGenderProbability.TryGetValue(wild.Pal, out var probabilities))
            return false;
        if (!probabilities.TryGetValue(wild.Gender, out var probability) || probability <= 0)
            return false;

        var catchesWithout = (int)Math.Round(1d / probability);
        return catchesWithout > 1;
    }
}
