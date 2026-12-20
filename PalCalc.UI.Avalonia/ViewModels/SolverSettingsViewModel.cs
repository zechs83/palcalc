using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Solver knobs shared by the Solve tab and the all-in-one Breeding Dashboard &amp; Tree
/// workspace. Defaults match a new WPF window except max wild pals: 6 breeding
/// steps, 0 wild pals, 2 input irrelevant passives, 1 bred irrelevant passive,
/// 0 threads, cakes off. Max solver steps defaults to 20, the value a new WPF
/// settings file stores. The solver itself defaults to the Rust one.
/// </summary>
public partial class SolverSettingsViewModel : ViewModelBase
{
    public const int MinBreedingSteps = 1;
    public const int MaxBreedingStepsLimit = 20;
    public const int MinWildPals = 0;
    public const int MaxWildPalsLimit = 15;
    public const int MinSolverIterations = 1;
    public const int MaxSolverIterationsLimit = 99;
    public const int MinIrrelevantPassives = 0;
    public const int MaxIrrelevantPassives = 4;
    public const int MinEffortDays = 1;
    public const int MaxEffortDaysLimit = 60;

    private readonly string _settingsHelp;
    private SolverSearchLimits _limits;
    private bool _ready;
    private bool _rewriting;

    public SolverSettingsViewModel()
    {
        ProcessorCount = Math.Max(1, Environment.ProcessorCount);
        _settingsHelp =
            $"Breeding steps is how deep the family tree can get ({MinBreedingSteps} to {MaxBreedingStepsLimit}). " +
            $"Wild pals are catches, not pals you own (up to {MaxWildPalsLimit}). " +
            $"Solver steps is how many search passes to run ({MinSolverIterations} to {MaxSolverIterationsLimit}); keep it at least as high as breeding steps. " +
            $"Threads 0 uses every core on this computer ({ProcessorCount}). " +
            $"Irrelevant passives are extras the target didn't ask for (0 to {MaxIrrelevantPassives}). " +
            $"Days drops any path slower than that. Higher steps or more wild pals make the search much slower.";

        MaxBreedingStepsText = SolverSettingsFactory.DefaultMaxBreedingSteps.ToString(CultureInfo.InvariantCulture);
        MaxWildPalsText = SolverSettingsFactory.DefaultMaxWildPals.ToString(CultureInfo.InvariantCulture);
        MaxSolverIterationsText = SolverSettingsFactory.DefaultMaxSolverIterations.ToString(CultureInfo.InvariantCulture);
        MaxThreadsText = "0";
        MaxEffortDaysText = SolverSettingsFactory.DefaultMaxEffort.TotalDays.ToString("0", CultureInfo.InvariantCulture);
        MaxInputIrrelevantPassivesText = SolverSettingsFactory.DefaultMaxInputIrrelevantPassives.ToString(CultureInfo.InvariantCulture);
        MaxBredIrrelevantPassivesText = SolverSettingsFactory.DefaultMaxBredIrrelevantPassives.ToString(CultureInfo.InvariantCulture);

        _ready = true;
        Recompute();
    }

    /// <summary>
    /// Raised when a knob changes, including a rejected value that disables Run.
    /// </summary>
    public event EventHandler? SettingsChanged;

    public int ProcessorCount { get; }

    public SolverSearchLimits Limits => _limits;

    [ObservableProperty]
    public partial bool IsEditingEnabled { get; set; } = true;

    [ObservableProperty]
    public partial string MaxBreedingStepsText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxWildPalsText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxSolverIterationsText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxThreadsText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxEffortDaysText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxInputIrrelevantPassivesText { get; set; } = "";

    [ObservableProperty]
    public partial string MaxBredIrrelevantPassivesText { get; set; } = "";

    [ObservableProperty]
    public partial bool AllowSpecialCakesForPassives { get; set; }

    // RUST-SOLVER: the Solver choice. Remove with rust-solver/ (see rust-solver/README.md).
    public const int RustSolverIndex = 0;
    public const int CSharpSolverIndex = 1;

    /// <summary>The Solver dropdown's choices, in index order.</summary>
    public IReadOnlyList<string> SolverChoices { get; } = ["Rust (faster)", "C# (original)"];

    /// <summary><see cref="RustSolverIndex"/> or <see cref="CSharpSolverIndex"/>.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(UseRustSolver))]
    public partial int SolverIndex { get; set; } = RustSolverIndex;

    public bool UseRustSolver => SolverIndex != CSharpSolverIndex;
    // RUST-SOLVER end.

    [ObservableProperty]
    public partial bool SettingsAreValid { get; private set; } = true;

    [ObservableProperty]
    public partial string SettingsHelp { get; private set; } = "";

    public bool TryReadLimits(out SolverSearchLimits limits, out string error)
    {
        limits = _limits;
        if (!TryReadInt(MaxBreedingStepsText, MinBreedingSteps, MaxBreedingStepsLimit, "Breeding steps", out var steps, out error))
            return false;
        if (!TryReadInt(MaxWildPalsText, MinWildPals, MaxWildPalsLimit, "Wild pals", out var wild, out error))
            return false;
        if (!TryReadInt(MaxSolverIterationsText, MinSolverIterations, MaxSolverIterationsLimit, "Solver steps", out var iterations, out error))
            return false;
        if (!TryReadInt(MaxThreadsText, 0, ProcessorCount, "Threads", out var threads, out error))
            return false;
        if (!TryReadInt(MaxInputIrrelevantPassivesText, MinIrrelevantPassives, MaxIrrelevantPassives, "Input irrelevant passives", out var inputIrrelevant, out error))
            return false;
        if (!TryReadInt(MaxBredIrrelevantPassivesText, MinIrrelevantPassives, MaxIrrelevantPassives, "Bred irrelevant passives", out var bredIrrelevant, out error))
            return false;
        if (!TryReadInt(MaxEffortDaysText, MinEffortDays, MaxEffortDaysLimit, "Max days", out var days, out error))
            return false;

        limits = new SolverSearchLimits(
            steps,
            wild,
            threads,
            TimeSpan.FromDays(days),
            iterations,
            inputIrrelevant,
            bredIrrelevant,
            AllowSpecialCakesForPassives);
        error = "";
        return true;
    }

    public string Stamp() =>
        string.Join(
            "|",
            MaxBreedingStepsText,
            MaxWildPalsText,
            MaxSolverIterationsText,
            MaxThreadsText,
            MaxEffortDaysText,
            MaxInputIrrelevantPassivesText,
            MaxBredIrrelevantPassivesText,
            AllowSpecialCakesForPassives,
            UseRustSolver); // RUST-SOLVER

    partial void OnMaxBreedingStepsTextChanged(string value)
    {
        if (!_ready || _rewriting)
            return;

        // WPF raises solver steps when breeding steps would otherwise be unreachable.
        if (TryReadInt(value, MinBreedingSteps, MaxBreedingStepsLimit, "Breeding steps", out var steps, out _)
            && TryReadInt(MaxSolverIterationsText, MinSolverIterations, MaxSolverIterationsLimit, "Solver steps", out var iterations, out _)
            && iterations < steps)
        {
            _rewriting = true;
            MaxSolverIterationsText = steps.ToString(CultureInfo.InvariantCulture);
            _rewriting = false;
        }

        Recompute();
    }

    partial void OnMaxWildPalsTextChanged(string value) => OnTextChanged();

    partial void OnMaxSolverIterationsTextChanged(string value) => OnTextChanged();

    partial void OnMaxThreadsTextChanged(string value) => OnTextChanged();

    partial void OnMaxEffortDaysTextChanged(string value) => OnTextChanged();

    partial void OnMaxInputIrrelevantPassivesTextChanged(string value) => OnTextChanged();

    partial void OnMaxBredIrrelevantPassivesTextChanged(string value) => OnTextChanged();

    partial void OnAllowSpecialCakesForPassivesChanged(bool value)
    {
        if (_ready)
            Recompute();
    }

    // RUST-SOLVER: out-of-range indexes (a cleared dropdown) mean Rust.
    partial void OnSolverIndexChanged(int value)
    {
        if (value is not (RustSolverIndex or CSharpSolverIndex))
        {
            SolverIndex = RustSolverIndex;
            return;
        }

        if (_ready)
            Recompute();
    }

    private void OnTextChanged()
    {
        if (_ready && !_rewriting)
            Recompute();
    }

    private void Recompute()
    {
        SettingsAreValid = TryReadLimits(out _limits, out var error);
        SettingsHelp = SettingsAreValid ? _settingsHelp : error;
        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }

    private static bool TryReadInt(string? text, int min, int max, string label, out int value, out string error)
    {
        value = 0;
        error = $"{label} needs a whole number from {min.ToString(CultureInfo.InvariantCulture)} to {max.ToString(CultureInfo.InvariantCulture)}.";
        if (string.IsNullOrWhiteSpace(text))
            return false;
        if (!int.TryParse(text.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out value))
            return false;
        if (value < min || value > max)
            return false;

        error = "";
        return true;
    }
}
