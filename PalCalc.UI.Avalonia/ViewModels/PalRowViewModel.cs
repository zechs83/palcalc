using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the loaded-pal list. Strings are already formatted so the view doesn't need converters.
/// </summary>
public sealed class PalRowViewModel
{
    public required string Species { get; init; }
    public required string Nickname { get; init; }
    public required string Gender { get; init; }
    public int Level { get; init; }
    public required string Passives { get; init; }
    public int Hp { get; init; }
    public int Attack { get; init; }
    public int Defense { get; init; }
    public required string Location { get; init; }

    public static PalRowViewModel From(PalInstance pal)
    {
        return new PalRowViewModel
        {
            Species = string.IsNullOrWhiteSpace(pal.Pal?.Name) ? "Unknown pal" : pal.Pal.Name,
            Nickname = string.IsNullOrWhiteSpace(pal.NickName) ? "—" : pal.NickName,
            Gender = FormatGender(pal.Gender),
            Level = pal.Level,
            Passives = FormatPassives(pal.PassiveSkills),
            // The save stores ranged attack as IV_Shot. The game calls that stat Attack.
            Hp = pal.IV_HP,
            Attack = pal.IV_Shot,
            Defense = pal.IV_Defense,
            Location = pal.Location?.ToString() ?? "Unknown",
        };
    }

    /// <summary>
    /// Case-insensitive match across the columns. Gender uses a prefix so "male" doesn't also hit "Female".
    /// </summary>
    public bool Matches(string query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        query = query.Trim();
        return Contains(Species)
            || Contains(Nickname)
            || Contains(Passives)
            || Contains(Location)
            || Contains(Level.ToString())
            || Contains(Hp.ToString())
            || Contains(Attack.ToString())
            || Contains(Defense.ToString())
            || Gender.StartsWith(query, StringComparison.OrdinalIgnoreCase);

        bool Contains(string? value) =>
            value is not null
            && value != "—"
            && value.Contains(query, StringComparison.OrdinalIgnoreCase);
    }

    private static string FormatGender(PalGender gender) => gender switch
    {
        PalGender.MALE => "Male",
        PalGender.FEMALE => "Female",
        PalGender.NONE => "Unknown",
        _ => gender.ToString(),
    };

    private static string FormatPassives(IEnumerable<PassiveSkill>? skills)
    {
        if (skills is null)
            return "—";

        var names = skills.Select(skill => skill.Name).Where(name => !string.IsNullOrWhiteSpace(name)).ToList();
        return names.Count == 0 ? "—" : string.Join(", ", names);
    }
}
