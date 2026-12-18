using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the loaded-pal list. Strings are already formatted so the view doesn't need converters.
/// <see cref="Location"/> is the exception: it is rewritten when the Palbox tab size changes.
/// </summary>
public sealed partial class PalRowViewModel : ViewModelBase
{
    public required string Species { get; init; }
    public required string Nickname { get; init; }
    public required string Gender { get; init; }
    public int Level { get; init; }
    public required string Passives { get; init; }
    public int Hp { get; init; }
    public int Attack { get; init; }
    public int Defense { get; init; }
    public required string Owner { get; init; }

    /// <summary>
    /// The save pal this row was built from. The guild/player filter uses it
    /// to hide rows without dropping the pal from the loaded save.
    /// </summary>
    public PalInstance? SourcePal { get; init; }

    /// <summary>
    /// The save slot. Kept so a Palbox size change can renumber the label without reading the save again.
    /// </summary>
    public PalLocation? SourceLocation { get; init; }

    [ObservableProperty]
    public partial string Location { get; set; } = "";

    public static PalRowViewModel From(PalInstance pal, GameSettings? settings = null, LoadedSave? save = null)
    {
        ArgumentNullException.ThrowIfNull(pal);
        settings ??= GameSettings.Defaults;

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
            Owner = PalOwnerFormatter.Format(pal, save),
            SourcePal = pal,
            SourceLocation = pal.Location,
            Location = PalLocationFormatter.Format(pal.Location, settings),
        };
    }

    public void ApplyLocation(GameSettings settings)
    {
        ArgumentNullException.ThrowIfNull(settings);
        Location = PalLocationFormatter.Format(SourceLocation, settings);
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
            || Contains(Owner)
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
