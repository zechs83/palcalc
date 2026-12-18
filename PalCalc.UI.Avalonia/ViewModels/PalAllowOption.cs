using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One pal in the allowed-wild or allowed-bred checklist. Search matches the
/// English name, InternalName, Paldex number, and the Flower Gumoss / Gold
/// Chikipi hint, because those variants share a name with the ordinary pal.
/// </summary>
public partial class PalAllowOption : ViewModelBase
{
    private readonly Func<bool> _canEdit;
    private readonly Action _onChanged;
    private bool _committed;
    private bool _ready;

    public PalAllowOption(Pal pal, bool allowedByDefault, Func<bool> canEdit, Action onChanged)
    {
        ArgumentNullException.ThrowIfNull(pal);
        ArgumentNullException.ThrowIfNull(canEdit);
        ArgumentNullException.ThrowIfNull(onChanged);

        Pal = pal;
        IsDefaultAllowed = allowedByDefault;
        _canEdit = canEdit;
        _onChanged = onChanged;
        _committed = allowedByDefault;

        var name = string.IsNullOrWhiteSpace(pal.Name) ? pal.InternalName : pal.Name;
        Name = string.IsNullOrWhiteSpace(name) ? "Unknown pal" : name.Trim();
        Dex = pal.Id?.ToString() ?? "";
        VariantHint = PalAllowDefaults.VariantHint(pal);
        Display = Dex.Length == 0 ? Name : $"#{Dex}  {Name}";
        Detail = BuildDetail(pal, allowedByDefault, VariantHint);

        IsAllowed = allowedByDefault;
        _ready = true;
    }

    public Pal Pal { get; }

    public string Name { get; }

    public string Dex { get; }

    public string Display { get; }

    public string Detail { get; }

    public string VariantHint { get; }

    public bool IsDefaultAllowed { get; }

    [ObservableProperty]
    public partial bool IsAllowed { get; set; }

    public bool Matches(string? query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        var text = query.Trim();
        if (Name.Contains(text, StringComparison.OrdinalIgnoreCase))
            return true;
        if (Display.Contains(text, StringComparison.OrdinalIgnoreCase))
            return true;
        if (VariantHint.Length > 0 && VariantHint.Contains(text, StringComparison.OrdinalIgnoreCase))
            return true;
        if (Pal.InternalName is not null && Pal.InternalName.Contains(text, StringComparison.OrdinalIgnoreCase))
            return true;

        var typed = text.StartsWith('#') ? text[1..] : text;
        return Dex.Length > 0 && typed.Length > 0 && Dex.StartsWith(typed, StringComparison.Ordinal);
    }

    partial void OnIsAllowedChanged(bool value)
    {
        if (!_ready)
            return;

        if (!_canEdit())
        {
            if (value == _committed)
                return;

            _ready = false;
            IsAllowed = _committed;
            _ready = true;
            return;
        }

        if (value == _committed)
            return;

        _committed = value;
        _onChanged();
    }

    private static string BuildDetail(Pal pal, bool allowedByDefault, string variantHint)
    {
        var parts = new List<string>();
        if (!string.IsNullOrWhiteSpace(pal.InternalName))
            parts.Add(pal.InternalName);
        if (variantHint.Length > 0)
            parts.Add(variantHint);
        if (!allowedByDefault)
            parts.Add("off as a wild parent by default");
        return string.Join(" · ", parts);
    }
}
