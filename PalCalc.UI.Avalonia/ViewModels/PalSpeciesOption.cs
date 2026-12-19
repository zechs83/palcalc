using System.Globalization;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One species in the target picker. The number is the Paldex id (<see cref="PalId"/>),
/// not <see cref="Pal.InternalIndex"/>, which is a different ordering inside the game files.
/// </summary>
public sealed class PalSpeciesOption
{
    public PalSpeciesOption(Pal pal)
    {
        ArgumentNullException.ThrowIfNull(pal);

        Pal = pal;
        Name = string.IsNullOrWhiteSpace(pal.Name) ? pal.InternalName ?? "Unknown pal" : pal.Name;
        // PalId prints "15" for a base pal and "15.1" for its variant.
        Dex = pal.Id?.ToString() ?? "";
        Display = Dex.Length == 0 ? Name : $"#{Dex}  {Name}";
    }

    public Pal Pal { get; }

    /// <summary>English name from the game data. Search uses this, not a translation.</summary>
    public string Name { get; }

    public string Dex { get; }

    public string Display { get; }

    public override string ToString() => Display;

    public bool Matches(string? query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        var text = query.Trim();
        if (Name.Contains(text, StringComparison.OrdinalIgnoreCase))
            return true;

        if (Dex.Length == 0 || Pal.Id is null)
            return false;

        var typed = text.StartsWith('#') ? text[1..] : text;
        if (typed.Length == 0)
            return false;

        // Prefix so "1" finds #1 while the user is on the way to #15 or #15.1.
        if (Dex.StartsWith(typed, StringComparison.Ordinal))
            return true;

        // "015" and "015.1" still mean Paldex 15. A suffix other than the variant ".1" does not.
        var dot = typed.IndexOf('.');
        var headText = dot < 0 ? typed : typed[..dot];
        var suffix = dot < 0 ? null : typed[(dot + 1)..];
        if (!int.TryParse(headText, NumberStyles.None, CultureInfo.InvariantCulture, out var number))
            return false;
        if (number != Pal.Id.PalDexNo)
            return false;
        if (suffix is null)
            return true;

        return suffix == "1" && Pal.Id.IsVariant;
    }
}
