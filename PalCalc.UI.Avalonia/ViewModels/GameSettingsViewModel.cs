using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// The timers and Palbox size from the WPF Game Settings panel. Text boxes stay
/// strings so a blank or half-typed value cannot throw while the solver is being built.
/// <see cref="ToModel"/> always returns the last numbers that parsed.
/// </summary>
public partial class GameSettingsViewModel : ViewModelBase
{
    public const int MinBreedingSeconds = 1;
    public const int MinIncubationMinutes = 0;
    public const int MinPalboxSize = 1;
    public const int MaxPalboxSize = 100;

    private int _breedingSeconds;
    private int _incubationMinutes;
    private int _palboxWidth;
    private int _palboxHeight;
    private bool _ready;
    private bool _rewriting;

    public GameSettingsViewModel()
    {
        var defaults = GameSettings.Defaults;
        _breedingSeconds = PositiveSeconds(defaults.BreedingTime);
        _incubationMinutes = NonNegativeMinutes(defaults.MassiveEggIncubationTime);
        _palboxWidth = ReadSize(defaults.LocationTypeGridWidths, LocationType.Palbox, 6);
        _palboxHeight = ReadHeight(defaults, 5);
        MultipleBreedingFarms = defaults.MultipleBreedingFarms;

        // Assign after the fields exist. The text setters no-op until _ready, so this
        // just fills the boxes with the same numbers ToModel already has.
        BreedingTimeSecondsText = _breedingSeconds.ToString(CultureInfo.InvariantCulture);
        MassiveEggIncubationMinutesText = _incubationMinutes.ToString(CultureInfo.InvariantCulture);
        PalboxTabWidthText = _palboxWidth.ToString(CultureInfo.InvariantCulture);
        PalboxTabHeightText = _palboxHeight.ToString(CultureInfo.InvariantCulture);
        _ready = true;
    }

    /// <summary>
    /// Raised when the numbers or the farms checkbox change. Listeners should call
    /// <see cref="ToModel"/> again. A failed parse still raises, with <see cref="IsValid"/> false.
    /// </summary>
    public event EventHandler? SettingsChanged;

    [ObservableProperty]
    public partial string BreedingTimeSecondsText { get; set; } = "";

    [ObservableProperty]
    public partial string MassiveEggIncubationMinutesText { get; set; } = "";

    [ObservableProperty]
    public partial bool MultipleBreedingFarms { get; set; }

    [ObservableProperty]
    public partial string PalboxTabWidthText { get; set; } = "";

    [ObservableProperty]
    public partial string PalboxTabHeightText { get; set; } = "";

    [ObservableProperty]
    public partial string ValidationMessage { get; private set; } = "";

    public bool IsValid { get; private set; } = true;

    public bool HasValidationMessage => ValidationMessage.Length > 0;

    public int BreedingTimeSeconds => _breedingSeconds;

    public int MassiveEggIncubationMinutes => _incubationMinutes;

    public int PalboxTabWidth => _palboxWidth;

    public int PalboxTabHeight => _palboxHeight;

    /// <summary>
    /// A new <see cref="GameSettings"/> using the last accepted numbers. Other location
    /// types keep the model defaults, which is what the WPF screen does too. The Palbox
    /// entry is the only size this screen edits.
    /// </summary>
    public GameSettings ToModel()
    {
        var defaults = GameSettings.Defaults;
        return new GameSettings
        {
            BreedingTime = TimeSpan.FromSeconds(_breedingSeconds),
            MassiveEggIncubationTime = TimeSpan.FromMinutes(_incubationMinutes),
            MultipleBreedingFarms = MultipleBreedingFarms,
            LocationTypeGridWidths = CopyWidths(defaults, _palboxWidth),
            LocationTypeGridHeights = CopyHeights(defaults, _palboxHeight),
        };
    }

    partial void OnBreedingTimeSecondsTextChanged(string value) => Recompute();

    partial void OnMassiveEggIncubationMinutesTextChanged(string value) => Recompute();

    partial void OnPalboxTabWidthTextChanged(string value) => Recompute();

    partial void OnPalboxTabHeightTextChanged(string value) => Recompute();

    partial void OnMultipleBreedingFarmsChanged(bool value)
    {
        if (_ready)
            Publish();
    }

    private void Recompute()
    {
        if (!_ready || _rewriting)
            return;

        var errors = new List<string>();
        Assign(
            BreedingTimeSecondsText,
            MinBreedingSeconds,
            int.MaxValue,
            ref _breedingSeconds,
            text => BreedingTimeSecondsText = text,
            "Breeding time needs a whole number of seconds, at least 1.",
            errors);
        Assign(
            MassiveEggIncubationMinutesText,
            MinIncubationMinutes,
            int.MaxValue,
            ref _incubationMinutes,
            text => MassiveEggIncubationMinutesText = text,
            "Massive egg incubation time needs a whole number of minutes, at least 0.",
            errors);
        Assign(
            PalboxTabWidthText,
            MinPalboxSize,
            MaxPalboxSize,
            ref _palboxWidth,
            text => PalboxTabWidthText = text,
            "Palbox width needs a whole number from 1 to 100.",
            errors);
        Assign(
            PalboxTabHeightText,
            MinPalboxSize,
            MaxPalboxSize,
            ref _palboxHeight,
            text => PalboxTabHeightText = text,
            "Palbox height needs a whole number from 1 to 100.",
            errors);

        IsValid = errors.Count == 0;
        ValidationMessage = string.Join(" ", errors);
        Publish();
    }

    private void Assign(
        string text,
        int min,
        int max,
        ref int stored,
        Action<string> writeText,
        string error,
        List<string> errors)
    {
        var read = WholeNumberReading.Read(text, min, max);
        if (!read.Parsed)
        {
            errors.Add(error);
            return;
        }

        stored = read.Value;
        if (!read.WasClamped)
            return;

        // Show the number we will actually use. Otherwise the box says 0 while the
        // search runs with 1, and the two disagree.
        var clamped = read.Value.ToString(CultureInfo.InvariantCulture);
        if (text == clamped)
            return;

        _rewriting = true;
        writeText(clamped);
        _rewriting = false;
    }

    private void Publish()
    {
        OnPropertyChanged(nameof(IsValid));
        OnPropertyChanged(nameof(HasValidationMessage));
        OnPropertyChanged(nameof(BreedingTimeSeconds));
        OnPropertyChanged(nameof(MassiveEggIncubationMinutes));
        OnPropertyChanged(nameof(PalboxTabWidth));
        OnPropertyChanged(nameof(PalboxTabHeight));
        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }

    private static Dictionary<LocationType, int> CopyWidths(GameSettings defaults, int palboxWidth)
    {
        var widths = defaults.LocationTypeGridWidths is null
            ? new Dictionary<LocationType, int>()
            : defaults.LocationTypeGridWidths.ToDictionary(pair => pair.Key, pair => pair.Value);
        widths[LocationType.Palbox] = palboxWidth;
        return widths;
    }

    private static Dictionary<LocationType, int?> CopyHeights(GameSettings defaults, int palboxHeight)
    {
        var heights = defaults.LocationTypeGridHeights is null
            ? new Dictionary<LocationType, int?>()
            : defaults.LocationTypeGridHeights.ToDictionary(pair => pair.Key, pair => pair.Value);
        heights[LocationType.Palbox] = palboxHeight;
        return heights;
    }

    private static int PositiveSeconds(TimeSpan time)
    {
        var seconds = (int)Math.Round(time.TotalSeconds);
        return seconds < MinBreedingSeconds ? MinBreedingSeconds : seconds;
    }

    private static int NonNegativeMinutes(TimeSpan time)
    {
        var minutes = (int)Math.Round(time.TotalMinutes);
        return minutes < MinIncubationMinutes ? MinIncubationMinutes : minutes;
    }

    private static int ReadSize(Dictionary<LocationType, int>? widths, LocationType type, int fallback)
    {
        if (widths is null || !widths.TryGetValue(type, out var size))
            size = fallback;
        return Math.Clamp(size, MinPalboxSize, MaxPalboxSize);
    }

    private static int ReadHeight(GameSettings defaults, int fallback)
    {
        if (defaults.LocationTypeGridHeights is null
            || !defaults.LocationTypeGridHeights.TryGetValue(LocationType.Palbox, out var height)
            || height is not int rows)
            rows = fallback;
        return Math.Clamp(rows, MinPalboxSize, MaxPalboxSize);
    }
}
