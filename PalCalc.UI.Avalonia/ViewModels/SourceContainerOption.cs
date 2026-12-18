using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One source-container checkbox. Palbox, party, and Dimensional Pal Storage
/// start on because WPF always includes them; the rest match PalSourceViewModel.
/// </summary>
public partial class SourceContainerOption : ViewModelBase
{
    private readonly Action _onChanged;
    private bool _ready;

    public SourceContainerOption(
        string key,
        string label,
        string hint,
        bool includedByDefault,
        LocationType? locationType,
        Action onChanged)
    {
        ArgumentNullException.ThrowIfNull(onChanged);

        Key = key;
        Label = label;
        Hint = hint;
        IsDefaultIncluded = includedByDefault;
        LocationType = locationType;
        _onChanged = onChanged;
        IsIncluded = includedByDefault;
        _ready = true;
    }

    public string Key { get; }

    public string Label { get; }

    public string Hint { get; }

    public bool IsDefaultIncluded { get; }

    /// <summary>
    /// Null for Expedition, which is a flag on the pal rather than a container type.
    /// </summary>
    public LocationType? LocationType { get; }

    [ObservableProperty]
    public partial bool IsIncluded { get; set; }

    [ObservableProperty]
    public partial int PalCount { get; set; }

    public string CountLabel => PalCount == 1 ? "1 pal" : $"{PalCount} pals";

    partial void OnIsIncludedChanged(bool value)
    {
        if (_ready)
            _onChanged();
    }

    partial void OnPalCountChanged(int value) => OnPropertyChanged(nameof(CountLabel));
}
