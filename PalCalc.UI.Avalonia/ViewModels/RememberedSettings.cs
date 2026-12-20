using System.ComponentModel;
using Avalonia.Threading;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Copies settings between the shared view models and the files in <c>data/</c>:
/// <c>settings.json</c> for settings, filters, recent saves, and Start here next
/// time, <c>targets.json</c> for the dashboard's Target Pals list, and
/// <c>presets.json</c> for the Passive Skill Presets. The Target
/// editor itself is never saved and no card is selected at launch, so the Target
/// tab starts empty every time.
/// </summary>
/// <remarks>
/// <see cref="Restore"/> runs once at startup, before the window shows. After that every
/// change event schedules a write. Writes wait <c>delay</c> after the last change so typing
/// in a box doesn't hit the disk on every key; a zero delay writes at once (tests use that).
/// <see cref="Flush"/> writes anything still waiting, and runs when the window closes.
/// Because the stepped tabs and the Breeding Dashboard &amp; Tree bind the same objects, one listener per
/// object covers both views.
/// </remarks>
public sealed class RememberedSettings
{
    public static readonly TimeSpan DefaultDelay = TimeSpan.FromMilliseconds(500);

    private readonly MainWindowViewModel _window;
    private readonly ISettingsStore _store;
    private readonly PalDB _db;
    private readonly TimeSpan _delay;
    private DispatcherTimer? _timer;
    private bool _restoring;
    private bool _settingsDirty;
    private bool _targetsDirty;
    private bool _attached;

    public RememberedSettings(MainWindowViewModel window, ISettingsStore store, PalDB db, TimeSpan? delay = null)
    {
        ArgumentNullException.ThrowIfNull(window);
        ArgumentNullException.ThrowIfNull(store);
        ArgumentNullException.ThrowIfNull(db);

        _window = window;
        _store = store;
        _db = db;
        _delay = delay ?? DefaultDelay;
    }

    /// <summary>
    /// Reads both files and applies them, then starts listening for changes.
    /// A missing or unreadable file leaves that part at its defaults.
    /// </summary>
    public void Restore()
    {
        _restoring = true;
        try
        {
            Apply(_store.LoadSettings());
            Apply(_store.LoadTargets());
            Apply(_store.LoadPresets());
        }
        finally
        {
            _restoring = false;
        }

        ShowNotice();
        Attach();
    }

    /// <summary>Writes any change that is still waiting for the delay.</summary>
    public void Flush()
    {
        _timer?.Stop();
        if (_settingsDirty)
        {
            _settingsDirty = false;
            _store.SaveSettings(Capture());
        }

        if (_targetsDirty)
        {
            _targetsDirty = false;
            _store.SaveTargets(CaptureTargets());
        }

        ShowNotice();
    }

    /// <summary>Settings as they stand now, in file form.</summary>
    public PortableSettings Capture()
    {
        var load = _window.LoadSave;
        var game = load.GameSettings;
        var solver = _window.Solve.Settings;
        var surgery = _window.Solve.Surgery;
        var filters = _window.Filters;

        return new PortableSettings
        {
            LastSavePath = string.IsNullOrWhiteSpace(load.WorldFolder)
                ? load.RecentSaves.FirstOrDefault()?.Path
                : load.WorldFolder,
            RecentSaves = load.RecentSaves.ToList(),
            StartOnDashboard = load.StartOnDashboard,
            GameSettings = new GameSettingsState
            {
                BreedingTimeSeconds = game.BreedingTimeSecondsText,
                MassiveEggIncubationMinutes = game.MassiveEggIncubationMinutesText,
                MultipleBreedingFarms = game.MultipleBreedingFarms,
                PalboxTabWidth = game.PalboxTabWidthText,
                PalboxTabHeight = game.PalboxTabHeightText,
            },
            Solver = new SolverSettingsState
            {
                MaxBreedingSteps = solver.MaxBreedingStepsText,
                MaxWildPals = solver.MaxWildPalsText,
                MaxSolverIterations = solver.MaxSolverIterationsText,
                MaxThreads = solver.MaxThreadsText,
                MaxEffortDays = solver.MaxEffortDaysText,
                MaxInputIrrelevantPassives = solver.MaxInputIrrelevantPassivesText,
                MaxBredIrrelevantPassives = solver.MaxBredIrrelevantPassivesText,
                AllowSpecialCakesForPassives = solver.AllowSpecialCakesForPassives,
                Solver = solver.UseRustSolver ? "Rust" : "CSharp", // RUST-SOLVER
            },
            Surgery = new SurgerySettingsState
            {
                UseGenderReversers = surgery.UseGenderReversers,
                SimplifySurgerySearch = surgery.SkipSurgerySearch,
                MaxGoldCost = surgery.MaxGoldCostText,
                Passives = AllowList(surgery.Passives.Select(option => (option.Skill.InternalName, option.IsAllowed))),
            },
            Filters = new FiltersState
            {
                Containers = filters.Containers.ToDictionary(option => option.Key, option => option.IsIncluded),
                WildPals = AllowList(filters.WildPals.Pals.Select(option => (option.Pal.InternalName, option.IsAllowed))),
                BredPals = AllowList(filters.BredPals.Pals.Select(option => (option.Pal.InternalName, option.IsAllowed))),
                PlayersByWorld = filters.PlayersByWorld
                    .Select(item => new WorldPlayerSelection { WorldFolder = item.WorldFolder, PlayerIds = item.PlayerIds.ToList() })
                    .ToList(),
            },
        };
    }

    /// <summary>The dashboard's Target Pals list as it stands now, in file form.</summary>
    public TargetPalsFile CaptureTargets() => new()
    {
        Targets = _window.TargetPals.Targets
            .Select(card => card.Snapshot)
            .Where(snapshot => snapshot.HasSpecies)
            .Select(snapshot => new TargetPalRecord
            {
                Id = snapshot.Id,
                Species = snapshot.SpeciesInternalName ?? snapshot.Species?.InternalName,
                Gender = snapshot.Gender.ToString(),
                RequiredPassives = NamesOf(snapshot.RequiredPassiveInternalNames, snapshot.RequiredPassives),
                OptionalPassives = NamesOf(snapshot.OptionalPassiveInternalNames, snapshot.OptionalPassives),
                RequiredAttacks = snapshot.RequiredAttacks
                    .Select(skill => skill.InternalName ?? "")
                    .Where(name => name.Length > 0)
                    .ToList(),
                IvHp = snapshot.IvHp,
                IvAttack = snapshot.IvAttack,
                IvDefense = snapshot.IvDefense,
            })
            .ToList(),
    };

    private void Apply(PortableSettings settings)
    {
        var load = _window.LoadSave;
        if (settings.StartOnDashboard is bool startOnDashboard)
            load.StartOnDashboard = startOnDashboard;

        if (settings.GameSettings is { } game)
        {
            var target = load.GameSettings;
            SetText(game.BreedingTimeSeconds, text => target.BreedingTimeSecondsText = text);
            SetText(game.MassiveEggIncubationMinutes, text => target.MassiveEggIncubationMinutesText = text);
            if (game.MultipleBreedingFarms is bool farms)
                target.MultipleBreedingFarms = farms;
            SetText(game.PalboxTabWidth, text => target.PalboxTabWidthText = text);
            SetText(game.PalboxTabHeight, text => target.PalboxTabHeightText = text);
        }

        if (settings.Solver is { } solver)
        {
            var target = _window.Solve.Settings;
            // Breeding steps before solver steps: setting breeding steps can raise
            // solver steps, so the saved solver value goes in second and wins over that bump.
            SetText(solver.MaxBreedingSteps, text => target.MaxBreedingStepsText = text);
            SetText(solver.MaxSolverIterations, text => target.MaxSolverIterationsText = text);
            SetText(solver.MaxWildPals, text => target.MaxWildPalsText = text);
            SetText(solver.MaxThreads, text => target.MaxThreadsText = text);
            SetText(solver.MaxEffortDays, text => target.MaxEffortDaysText = text);
            SetText(solver.MaxInputIrrelevantPassives, text => target.MaxInputIrrelevantPassivesText = text);
            SetText(solver.MaxBredIrrelevantPassives, text => target.MaxBredIrrelevantPassivesText = text);
            if (solver.AllowSpecialCakesForPassives is bool cakes)
                target.AllowSpecialCakesForPassives = cakes;
            // RUST-SOLVER: remove with the C# bridge (see rust/README.md).
            if (solver.Solver is { } solverName)
            {
                target.SolverIndex = string.Equals(solverName, "CSharp", StringComparison.OrdinalIgnoreCase)
                    ? SolverSettingsViewModel.CSharpSolverIndex
                    : SolverSettingsViewModel.RustSolverIndex;
            }
        }

        if (settings.Surgery is { } surgery)
        {
            var target = _window.Solve.Surgery;
            if (surgery.UseGenderReversers is bool reversers)
                target.UseGenderReversers = reversers;
            if (surgery.SimplifySurgerySearch is bool simplify)
                target.SkipSurgerySearch = simplify;
            SetText(surgery.MaxGoldCost, text => target.MaxGoldCostText = text);
            ApplyAllowList(surgery.Passives, target.Passives, option => option.Skill.InternalName, (option, allowed) => option.IsAllowed = allowed);
        }

        if (settings.Filters is { } filters)
        {
            var target = _window.Filters;
            foreach (var option in target.Containers)
            {
                if (filters.Containers is not null && filters.Containers.TryGetValue(option.Key, out var included))
                    option.IsIncluded = included;
            }

            ApplyAllowList(filters.WildPals, target.WildPals.Pals, option => option.Pal.InternalName, (option, allowed) => option.IsAllowed = allowed);
            ApplyAllowList(filters.BredPals, target.BredPals.Pals, option => option.Pal.InternalName, (option, allowed) => option.IsAllowed = allowed);
            target.RestorePlayersByWorld(filters.PlayersByWorld);
        }

        load.RestoreRemembered(settings.LastSavePath, settings.RecentSaves);
    }

    private void Apply(TargetPalsFile file)
    {
        var snapshots = (file.Targets ?? [])
            .Where(record => record is not null && !string.IsNullOrWhiteSpace(record.Id))
            .Select(ToSnapshot)
            .Where(snapshot => snapshot is not null)
            .Select(snapshot => snapshot!)
            .ToList();
        if (snapshots.Count > 0)
            _window.TargetPals.Restore(snapshots);
    }

    /// <summary>
    /// Turns a saved record back into game objects. A species that no longer exists drops
    /// the card; an unknown passive is skipped and the rest of the card is kept.
    /// </summary>
    private TargetPalSnapshot? ToSnapshot(TargetPalRecord record)
    {
        var pal = _db.Pals.FirstOrDefault(candidate =>
            string.Equals(candidate.InternalName, record.Species, StringComparison.OrdinalIgnoreCase));
        if (pal is null)
            return null;

        var required = Passives(record.RequiredPassives);
        var optional = Passives(record.OptionalPassives).Where(skill => !required.Contains(skill)).ToList();
        var attacks = Attacks(record.RequiredAttacks);
        var gender = Enum.TryParse<PalGender>(record.Gender, ignoreCase: true, out var parsed)
            && parsed is PalGender.MALE or PalGender.FEMALE or PalGender.WILDCARD
            ? parsed
            : PalGender.WILDCARD;

        return new TargetPalSnapshot
        {
            Id = record.Id,
            Species = pal,
            SpeciesInternalName = pal.InternalName,
            Gender = gender,
            RequiredPassives = required,
            OptionalPassives = optional,
            RequiredPassiveInternalNames = required.Select(skill => skill.InternalName ?? "").ToList(),
            OptionalPassiveInternalNames = optional.Select(skill => skill.InternalName ?? "").ToList(),
            RequiredAttacks = attacks,
            RequiredAttackInternalNames = attacks.Select(skill => skill.InternalName ?? "").ToList(),
            IvHp = Math.Clamp(record.IvHp, 0, 100),
            IvAttack = Math.Clamp(record.IvAttack, 0, 100),
            IvDefense = Math.Clamp(record.IvDefense, 0, 100),
        };
    }

    private List<PassiveSkill> Passives(IEnumerable<string>? names) =>
        (names ?? [])
            .Select(name => _db.PassiveSkills.FirstOrDefault(skill =>
                string.Equals(skill.InternalName, name, StringComparison.OrdinalIgnoreCase)))
            .Where(skill => skill is not null)
            .Select(skill => skill!)
            .Distinct()
            .Take(4)
            .ToList();

    // Unknown or non-inheritable attacks are skipped, like unknown passives.
    private List<ActiveSkill> Attacks(IEnumerable<string>? names) =>
        (names ?? [])
            .Select(name => (_db.ActiveSkills ?? []).FirstOrDefault(skill =>
                skill.CanInherit && string.Equals(skill.InternalName, name, StringComparison.OrdinalIgnoreCase)))
            .Where(skill => skill is not null)
            .Select(skill => skill!)
            .Distinct()
            .Take(PalSpecifier.MaxRequiredAttacks)
            .ToList();

    private static List<string> NamesOf(IReadOnlyList<string> names, IReadOnlyList<PassiveSkill> skills)
    {
        var fromNames = (names ?? []).Where(name => !string.IsNullOrWhiteSpace(name)).ToList();
        return fromNames.Count > 0
            ? fromNames
            : (skills ?? []).Select(skill => skill.InternalName ?? "").Where(name => name.Length > 0).ToList();
    }

    private void Attach()
    {
        if (_attached)
            return;
        _attached = true;

        _window.LoadSave.GameSettings.SettingsChanged += (_, _) => MarkSettings();
        _window.LoadSave.RememberedSavesChanged += (_, _) => MarkSettings();
        _window.Solve.Settings.SettingsChanged += (_, _) => MarkSettings();
        _window.Solve.Surgery.SettingsChanged += (_, _) => MarkSettings();
        _window.Filters.SettingsChanged += (_, _) => MarkSettings();
        _window.LoadSave.PropertyChanged += OnLoadSaveChanged;
        _window.TargetPals.CardsChanged += (_, _) => MarkTargets();
        // Presets change only on an explicit menu action, so they're written right away.
        _window.Target.Presets.PresetsChanged += (_, _) => _store.SavePresets(CapturePresets());
    }

    /// <summary>The Passive Skill Presets as they stand now, in file form.</summary>
    public PassivePresetsFile CapturePresets() => new()
    {
        Presets = _window.Target.Presets.Presets
            .Select(preset => new PassivePresetRecord
            {
                Name = preset.Name,
                RequiredPassives = preset.Required.Select(skill => skill.InternalName ?? "").Where(name => name.Length > 0).ToList(),
                OptionalPassives = preset.Optional.Select(skill => skill.InternalName ?? "").Where(name => name.Length > 0).ToList(),
            })
            .ToList(),
    };

    // Unknown passives are skipped and the rest of the preset is kept.
    private void Apply(PassivePresetsFile file) =>
        _window.Target.Presets.Restore((file.Presets ?? [])
            .Where(record => record is not null)
            .Select(record => (
                record.Name ?? "",
                (IReadOnlyList<PassiveSkill>)Passives(record.RequiredPassives),
                (IReadOnlyList<PassiveSkill>)Passives(record.OptionalPassives))));

    private void MarkSettings()
    {
        if (_restoring)
            return;
        _settingsDirty = true;
        Schedule();
    }

    private void OnLoadSaveChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName == nameof(LoadSaveViewModel.StartOnDashboard))
            MarkSettings();
    }

    private void MarkTargets()
    {
        if (_restoring)
            return;
        _targetsDirty = true;
        Schedule();
    }

    private void Schedule()
    {
        if (_delay <= TimeSpan.Zero)
        {
            Flush();
            return;
        }

        if (_timer is null)
        {
            _timer = new DispatcherTimer { Interval = _delay };
            _timer.Tick += (_, _) => Flush();
        }

        // Restart, so the write happens once the user stops changing things.
        _timer.Stop();
        _timer.Start();
    }

    private void ShowNotice() => _window.LoadSave.SettingsNotice = _store.Notice;

    private static void SetText(string? value, Action<string> write)
    {
        if (value is not null)
            write(value);
    }

    private static AllowListState AllowList(IEnumerable<(string Name, bool Allowed)> options)
    {
        var state = new AllowListState();
        foreach (var (name, allowed) in options)
        {
            if (string.IsNullOrWhiteSpace(name))
                continue;
            (allowed ? state.Allowed : state.Blocked).Add(name);
        }

        return state;
    }

    private static void ApplyAllowList<T>(
        AllowListState? state,
        IEnumerable<T> options,
        Func<T, string?> nameOf,
        Action<T, bool> write)
    {
        if (state is null)
            return;

        var allowed = (state.Allowed ?? []).ToHashSet(StringComparer.OrdinalIgnoreCase);
        var blocked = (state.Blocked ?? []).ToHashSet(StringComparer.OrdinalIgnoreCase);
        foreach (var option in options)
        {
            var name = nameOf(option);
            if (string.IsNullOrWhiteSpace(name))
                continue;
            if (allowed.Contains(name))
                write(option, true);
            else if (blocked.Contains(name))
                write(option, false);
        }
    }
}
