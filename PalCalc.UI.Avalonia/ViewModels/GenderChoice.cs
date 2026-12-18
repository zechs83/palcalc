using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// A gender the user can ask the solver for. These three match the choices on the
/// WPF target form: Any is <see cref="PalGender.WILDCARD"/>, not a fourth in-game sex.
/// </summary>
public sealed class GenderChoice
{
    private GenderChoice(string label, PalGender value)
    {
        Label = label;
        Value = value;
    }

    public string Label { get; }

    public PalGender Value { get; }

    public static GenderChoice Any { get; } = new("Any", PalGender.WILDCARD);

    public static GenderChoice Male { get; } = new("Male", PalGender.MALE);

    public static GenderChoice Female { get; } = new("Female", PalGender.FEMALE);

    public static IReadOnlyList<GenderChoice> All { get; } = [Any, Male, Female];

    public override string ToString() => Label;
}
