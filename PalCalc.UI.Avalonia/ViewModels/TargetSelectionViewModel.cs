using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// The breeding target the user is describing. <see cref="BuildPalSpecifier"/> turns the
/// form into the object <see cref="BreedingSolver"/> will take on the next screen.
/// </summary>
public partial class TargetSelectionViewModel : ViewModelBase
{
    private readonly PalDB _db;
    private readonly List<PalSpeciesOption> _species;
    private readonly List<PassiveSkillOption> _passives;
    private readonly List<AttackSkillOption> _attacks;
    private FiltersViewModel? _filters;
    private SurgerySettingsViewModel? _surgery;
    private SolverSettingsViewModel? _settings;
    private int _hp;
    private int _attack;
    private int _defense;
    // ApplySnapshot writes several fields. Each setter would Recompute and
    // notify PalSpecifier; the list waits until the whole specifier is in.
    private bool _applying;
    private bool _syncingSlots;

    public TargetSelectionViewModel(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);
        _db = db;

        // PalsById is null on an empty database. Values is a special collection, so
        // fall back to an empty sequence instead of using ??.
        IEnumerable<Pal> pals = db.PalsById == null ? [] : db.PalsById.Values;
        _species = pals
            .Where(pal => pal is not null)
            .Select(pal => new PalSpeciesOption(pal))
            .OrderBy(pal => pal.Pal.Id?.PalDexNo ?? int.MaxValue)
            .ThenBy(pal => pal.Pal.Id?.IsVariant ?? false)
            .ThenBy(pal => pal.Name, StringComparer.OrdinalIgnoreCase)
            .ToList();

        // Standard passives are the traits on a pal. The rest are partner skills and
        // other effects, which this form doesn't ask for.
        IEnumerable<PassiveSkill> skills = db.PassiveSkills == null ? [] : db.PassiveSkills;
        _passives = skills
            .Where(skill => skill is { IsStandardPassiveSkill: true })
            .Select(skill => new PassiveSkillOption(skill, AddFromList))
            .OrderBy(skill => skill.Name, StringComparer.OrdinalIgnoreCase)
            .ThenBy(skill => skill.Skill.InternalName, StringComparer.Ordinal)
            .ToList();

        for (var i = 0; i < GameConstants.MaxTotalPassives; i++)
        {
            RequiredSlots.Add(new PassiveSlotViewModel(_passives, required: true, OnSlotChanged));
            OptionalSlots.Add(new PassiveSlotViewModel(_passives, required: false, OnSlotChanged));
        }

        // Only attacks that breeding can pass down, as in the original app.
        IEnumerable<ActiveSkill> attacks = db.ActiveSkills == null ? [] : db.ActiveSkills;
        _attacks = attacks
            .Where(skill => skill is { CanInherit: true })
            .Select(skill => new AttackSkillOption(skill))
            .OrderBy(skill => skill.Name, StringComparer.OrdinalIgnoreCase)
            .ThenBy(skill => skill.Skill.InternalName, StringComparer.Ordinal)
            .ToList();
        for (var i = 0; i < PalSpecifier.MaxRequiredAttacks; i++)
            AttackSlots.Add(new AttackSlotViewModel(_attacks, OnAttackSlotChanged));

        Presets = new PassivePresetListViewModel(this);

        SelectedGender = GenderChoice.Any;
        RefreshSpecies();
        RefreshPassives();
        RefreshPassiveFlags();
        Recompute();
    }

    public IReadOnlyList<GenderChoice> Genders { get; } = GenderChoice.All;

    public IReadOnlyList<PalSpeciesOption> AllSpecies => _species;

    public IReadOnlyList<PassiveSkillOption> AllPassives => _passives;

    public ObservableCollection<PalSpeciesOption> FilteredSpecies { get; } = [];

    public ObservableCollection<PassiveSkillOption> FilteredPassives { get; } = [];

    public ObservableCollection<SelectedPassiveViewModel> SelectedPassives { get; } = [];

    public ObservableCollection<PassiveSlotViewModel> RequiredSlots { get; } = [];

    public ObservableCollection<PassiveSlotViewModel> OptionalSlots { get; } = [];

    /// <summary>The Presets menu beside the passive tabs. The list itself is saved; the editor is not.</summary>
    public PassivePresetListViewModel Presets { get; }

    /// <summary>The Required slots' passives, in slot order, without blanks.</summary>
    public IReadOnlyList<PassiveSkill> CurrentRequiredPassives =>
        RequiredSlots.Select(slot => slot.Skill).OfType<PassiveSkill>().ToList();

    /// <summary>The Optional slots' passives, in slot order, without blanks.</summary>
    public IReadOnlyList<PassiveSkill> CurrentOptionalPassives =>
        OptionalSlots.Select(slot => slot.Skill).OfType<PassiveSkill>().ToList();

    /// <summary>
    /// Replaces the Required and Optional passives, as applying a preset does.
    /// Species, gender, IVs, and attacks are left alone. A passive in both lists
    /// stays required only.
    /// </summary>
    public void ApplyPassives(IEnumerable<PassiveSkill> required, IEnumerable<PassiveSkill> optional)
    {
        var requiredList = required.Where(skill => skill is not null).Distinct().ToList();
        var optionalList = optional.Where(skill => skill is not null && !requiredList.Contains(skill)).Distinct().ToList();

        ClearSlotsQuietly();
        FillSlots(RequiredSlots, requiredList);
        FillSlots(OptionalSlots, optionalList);
        RebuildSelectedFromSlots();
        PassiveMessage = "";
        RefreshPassiveFlags();
        Recompute();
    }

    public IReadOnlyList<AttackSkillOption> AllAttacks => _attacks;

    /// <summary>Six Attack Skills pickers. Every attack chosen must be on the result.</summary>
    public ObservableCollection<AttackSlotViewModel> AttackSlots { get; } = [];

    /// <summary>The attacks in the slots, in slot order, without blanks.</summary>
    public IReadOnlyList<ActiveSkill> SelectedAttacks =>
        AttackSlots.Select(slot => slot.Skill).OfType<ActiveSkill>().ToList();

    public string AttackHelp =>
        $"Up to {PalSpecifier.MaxRequiredAttacks}. Every attack chosen here must be on the bred pal. Only attacks that can be passed down by breeding are listed.";

    /// <summary>
    /// Lets the form warn when a chosen passive is not on an included source pal,
    /// an allowed wild pal, or an allowed surgery option.
    /// </summary>
    public void AttachAvailability(
        FiltersViewModel filters,
        SurgerySettingsViewModel surgery,
        SolverSettingsViewModel settings)
    {
        ArgumentNullException.ThrowIfNull(filters);
        ArgumentNullException.ThrowIfNull(surgery);
        ArgumentNullException.ThrowIfNull(settings);

        if (_filters is not null)
            _filters.SettingsChanged -= OnAvailabilitySourceChanged;
        if (_surgery is not null)
            _surgery.SettingsChanged -= OnAvailabilitySourceChanged;
        if (_settings is not null)
            _settings.SettingsChanged -= OnAvailabilitySourceChanged;

        _filters = filters;
        _surgery = surgery;
        _settings = settings;
        _filters.SettingsChanged += OnAvailabilitySourceChanged;
        _surgery.SettingsChanged += OnAvailabilitySourceChanged;
        _settings.SettingsChanged += OnAvailabilitySourceChanged;
        RefreshPassiveAvailability();
    }

    public void RefreshPassiveAvailability()
    {
        if (_passives is null)
            return;

        RefreshAttackAvailability();

        var available = CollectAvailablePassives();
        foreach (var option in _passives)
        {
            var ok = available.Contains(option.Skill.InternalName ?? "");
            option.RefreshAvailability(
                ok,
                ok ? "" : "This passive is not on any included source pal, allowed wild pal, or surgery option.");
        }
    }

    private void RefreshAttackAvailability()
    {
        if (_attacks is null)
            return;

        var available = CollectAvailableAttacks();
        foreach (var option in _attacks)
        {
            var ok = available is null || available.Contains(option.Skill.InternalName ?? "");
            option.RefreshAvailability(
                ok,
                ok ? "" : "No included source pal or allowed wild pal knows or can learn this attack.");
        }
    }

    /// <summary>
    /// Attacks an included source pal has or can learn by leveling, plus the attacks
    /// allowed wild pals learn, when wild pals are allowed. Null before a save loads,
    /// so the Target tab does not paint warnings on an empty window.
    /// </summary>
    private HashSet<string>? CollectAvailableAttacks()
    {
        if (_filters is null || !_filters.HasSave)
            return null;

        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Add(ActiveSkill? skill)
        {
            if (!string.IsNullOrWhiteSpace(skill?.InternalName))
                names.Add(skill.InternalName);
        }

        foreach (var pal in _filters.SourcePals)
        {
            foreach (var skill in pal.ActiveSkills ?? [])
                Add(skill);
            foreach (var (skill, _) in pal.Pal?.AttackLeveling(_db) ?? [])
                Add(skill);
        }

        var wildAllowed = _settings is not null
            && _settings.TryReadLimits(out var limits, out _)
            && limits.MaxWildPals > 0;
        if (wildAllowed)
        {
            foreach (var pal in _filters.WildPals.AllowedPals)
            {
                foreach (var (skill, _) in pal.AttackLeveling(_db))
                    Add(skill);
            }
        }

        return names;
    }

    public int PassiveSlotCount => GameConstants.MaxTotalPassives;

    /// <summary>
    /// Every Required and Optional slot together. A pal holds 4 passives, but the
    /// target can list 4 required plus 4 optional, the same as the original window:
    /// the solver only tries optionals in the slots the required ones leave free.
    /// </summary>
    public int MaxSelectedPassives => GameConstants.MaxTotalPassives * 2;

    public string PassiveHelp =>
        $"Up to {GameConstants.MaxTotalPassives} required and {GameConstants.MaxTotalPassives} optional. Required skills must land on the result. Optional skills are used when they fit.";

    [ObservableProperty]
    public partial string SpeciesQuery { get; set; } = "";

    /// <summary>
    /// Text in the Pal picker. Typing filters the dropdown without clearing
    /// <see cref="SelectedSpecies"/> until the box is emptied or a new pal is picked.
    /// </summary>
    [ObservableProperty]
    public partial string SpeciesSearchText { get; set; } = "";

    [ObservableProperty]
    public partial PalSpeciesOption? ListedSpecies { get; set; }

    [ObservableProperty]
    public partial PalSpeciesOption? SelectedSpecies { get; set; }

    [ObservableProperty]
    public partial string PassiveQuery { get; set; } = "";

    [ObservableProperty]
    public partial GenderChoice? SelectedGender { get; set; }

    [ObservableProperty]
    public partial string MinHpText { get; set; } = "";

    [ObservableProperty]
    public partial string MinAttackText { get; set; } = "";

    [ObservableProperty]
    public partial string MinDefenseText { get; set; } = "";

    [ObservableProperty]
    public partial string SpeciesStatus { get; private set; } = "";

    [ObservableProperty]
    public partial string PassiveStatus { get; private set; } = "";

    [ObservableProperty]
    public partial string PassiveMessage { get; private set; } = "";

    /// <summary>Shown under the Attack Skills slots, for example when an attack is picked twice.</summary>
    [ObservableProperty]
    public partial string AttackMessage { get; private set; } = "";

    public bool HasAttackMessage => AttackMessage.Length > 0;

    [ObservableProperty]
    public partial string SelectedPassiveLabel { get; private set; } = "";

    [ObservableProperty]
    public partial string SelectedSpeciesDisplay { get; private set; } = "";

    [ObservableProperty]
    public partial string Summary { get; private set; } = "";

    [ObservableProperty]
    public partial string ValidationMessage { get; private set; } = "";

    [ObservableProperty]
    public partial string ReadinessLabel { get; private set; } = "";

    [ObservableProperty]
    public partial string SpecifierDetails { get; private set; } = "";

    [ObservableProperty]
    public partial string HpHint { get; private set; } = "Any";

    [ObservableProperty]
    public partial string AttackHint { get; private set; } = "Any";

    [ObservableProperty]
    public partial string DefenseHint { get; private set; } = "Any";

    [ObservableProperty]
    public partial bool IsValid { get; private set; }

    [ObservableProperty]
    public partial bool HasSpecies { get; private set; }

    /// <summary>
    /// True when a species is chosen but the current search is hiding its row.
    /// The list highlight can't show it, so the form draws a chip instead.
    /// </summary>
    [ObservableProperty]
    public partial bool ShowOffListSelection { get; private set; }

    [ObservableProperty]
    public partial bool HasValidationMessage { get; private set; }

    [ObservableProperty]
    public partial bool HasPassiveMessage { get; private set; }

    [ObservableProperty]
    public partial bool HasSelectedPassives { get; private set; }

    [ObservableProperty]
    public partial bool HpIsValid { get; private set; } = true;

    [ObservableProperty]
    public partial bool AttackIsValid { get; private set; } = true;

    [ObservableProperty]
    public partial bool DefenseIsValid { get; private set; } = true;

    /// <summary>
    /// The current target, or null when the form isn't valid yet.
    /// Each read builds a new <see cref="PalSpecifier"/> so a caller can edit one
    /// result without changing the form or the next read.
    /// </summary>
    public PalSpecifier? PalSpecifier => BuildPalSpecifier();

    /// <summary>
    /// Copies the current form into a snapshot the Target Pals list can keep.
    /// Invalid IV text is stored as 0, the same "any" value a blank box uses.
    /// </summary>
    public TargetPalSnapshot CaptureSnapshot(string id)
    {
        var required = SelectedPassives.Where(row => row.IsRequired).Select(row => row.Skill).ToList();
        var optional = SelectedPassives.Where(row => !row.IsRequired).Select(row => row.Skill).ToList();
        return new TargetPalSnapshot
        {
            Id = id,
            Species = SelectedSpecies?.Pal,
            SpeciesInternalName = SelectedSpecies?.Pal.InternalName,
            Gender = SelectedGender?.Value ?? PalGender.WILDCARD,
            RequiredPassives = required,
            OptionalPassives = optional,
            RequiredPassiveInternalNames = required.Select(skill => skill.InternalName ?? "").ToList(),
            OptionalPassiveInternalNames = optional.Select(skill => skill.InternalName ?? "").ToList(),
            RequiredAttacks = SelectedAttacks,
            RequiredAttackInternalNames = SelectedAttacks.Select(skill => skill.InternalName ?? "").ToList(),
            IvHp = _hp,
            IvAttack = _attack,
            IvDefense = _defense,
        };
    }

    /// <summary>
    /// Loads a saved specifier into this form. Search boxes are cleared so the
    /// chosen species and passives are visible again.
    /// </summary>
    public void ApplySnapshot(TargetPalSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);

        _applying = true;
        try
        {
            SpeciesQuery = "";
            SpeciesSearchText = "";
            PassiveQuery = "";
            SelectedGender = GenderChoice.All.FirstOrDefault(choice => choice.Value == snapshot.Gender)
                ?? GenderChoice.Any;
            MinHpText = IvText(snapshot.IvHp);
            MinAttackText = IvText(snapshot.IvAttack);
            MinDefenseText = IvText(snapshot.IvDefense);
            PassiveMessage = "";
            ClearSlotsQuietly();
            FillSlots(RequiredSlots, snapshot.RequiredPassives);
            FillSlots(OptionalSlots, snapshot.OptionalPassives);
            AttackMessage = "";
            FillAttackSlots(snapshot.RequiredAttacks);
            RebuildSelectedFromSlots();
            RefreshPassiveFlags();
            SelectedSpecies = FindSpecies(snapshot);
        }
        finally
        {
            _applying = false;
        }

        // Query setters skipped the list refresh while we were applying.
        RefreshSpecies();
        RefreshPassives();
        Recompute();
    }

    /// <summary>
    /// Builds the solver target from the current form, or returns null when a species
    /// is missing or a field is invalid.
    /// </summary>
    public PalSpecifier? BuildPalSpecifier()
    {
        if (!IsValid || SelectedSpecies is null || SelectedGender is null)
            return null;

        var spec = new PalSpecifier
        {
            Pal = SelectedSpecies.Pal,
            RequiredGender = SelectedGender.Value,
            RequiredPassives = SelectedPassives.Where(row => row.IsRequired).Select(row => row.Skill).ToList(),
            OptionalPassives = SelectedPassives.Where(row => !row.IsRequired).Select(row => row.Skill).ToList(),
            // Empty means the solver won't require any attacks.
            RequiredAttacks = SelectedAttacks.ToList(),
            // PalSpecifier treats 0 as "no minimum", which is our empty box and an entered 0.
            IV_HP = _hp,
            IV_Attack = _attack,
            IV_Defense = _defense,
        };

        // Drops a duplicate and any optional that is also required. The buttons already
        // prevent both; Normalize is what BreedingSolverRequest does with the target.
        spec.Normalize();
        return spec;
    }

    public bool TryAddPassive(PassiveSkill? skill)
    {
        if (_passives is null)
            return false;

        if (skill is null)
        {
            PassiveMessage = "Choose a passive skill first.";
            return false;
        }

        var catalog = _passives.FirstOrDefault(option => option.Skill.Equals(skill));
        if (catalog is null)
        {
            PassiveMessage = "That skill isn't in the passive list.";
            return false;
        }

        if (SelectedPassives.Any(row => row.Skill.Equals(catalog.Skill)))
        {
            PassiveMessage = $"{catalog.Name} is already on this target.";
            return false;
        }

        if (SelectedPassives.Count >= MaxSelectedPassives)
        {
            PassiveMessage = $"All {GameConstants.MaxTotalPassives} Required and {GameConstants.MaxTotalPassives} Optional slots are full. Remove one to add another.";
            return false;
        }

        var slot = RequiredSlots.FirstOrDefault(item => item.Selected is null)
            ?? OptionalSlots.FirstOrDefault(item => item.Selected is null);
        if (slot is null)
            return false;

        slot.SetSkillQuietly(catalog.Skill);
        RebuildSelectedFromSlots();
        PassiveMessage = "";
        RefreshPassiveFlags();
        Recompute();
        return true;
    }

    public void RemovePassive(SelectedPassiveViewModel? row)
    {
        if (row is null)
            return;

        var slot = AllSlots().FirstOrDefault(item => item.Skill is not null && item.Skill.Equals(row.Skill));
        if (slot is null)
            return;

        slot.SetSkillQuietly(null);
        RebuildSelectedFromSlots();
        PassiveMessage = "";
        RefreshPassiveFlags();
        Recompute();
    }

    [RelayCommand]
    private void ClearSpecies()
    {
        SelectedSpecies = null;
    }

    [RelayCommand]
    private void ClearPassives()
    {
        if (SelectedPassives.Count == 0)
            return;

        ClearSlotsQuietly();
        RebuildSelectedFromSlots();
        PassiveMessage = "";
        RefreshPassiveFlags();
        Recompute();
    }

    [RelayCommand]
    private void ClearIvs()
    {
        MinHpText = "";
        MinAttackText = "";
        MinDefenseText = "";
    }

    [RelayCommand]
    private void ResetTarget()
    {
        // Search boxes are filters, not part of the specifier, but a reset should
        // bring the lists back too so the form looks like it just opened.
        SpeciesQuery = "";
        SpeciesSearchText = "";
        PassiveQuery = "";
        SelectedGender = GenderChoice.Any;
        MinHpText = "";
        MinAttackText = "";
        MinDefenseText = "";
        ClearSlotsQuietly();
        RebuildSelectedFromSlots();
        PassiveMessage = "";
        AttackMessage = "";
        FillAttackSlots([]);
        RefreshPassiveFlags();
        SelectedSpecies = null;
        Recompute();
    }

    // The generated setter can run while field initializers are still going.
    partial void OnSpeciesQueryChanged(string value)
    {
        if (_species is null || FilteredSpecies is null || _applying)
            return;

        RefreshSpecies();
    }

    partial void OnPassiveQueryChanged(string value)
    {
        if (_passives is null || FilteredPassives is null || _applying)
            return;

        RefreshPassives();
    }

    partial void OnListedSpeciesChanged(PalSpeciesOption? value)
    {
        // A null list selection means the filter hid the row. Keep the chosen species.
        if (value is null || ReferenceEquals(SelectedSpecies, value))
            return;

        SelectedSpecies = value;
    }

    partial void OnSpeciesSearchTextChanged(string value)
    {
        if (_applying)
            return;

        if (string.IsNullOrWhiteSpace(value))
        {
            if (SelectedSpecies is not null)
                SelectedSpecies = null;
            return;
        }

        var typed = value.Trim();
        var exact = _species?.FirstOrDefault(option =>
            string.Equals(option.Display, typed, StringComparison.OrdinalIgnoreCase)
            || string.Equals(option.Name, typed, StringComparison.OrdinalIgnoreCase));
        if (exact is not null && !ReferenceEquals(SelectedSpecies, exact))
            SelectedSpecies = exact;
    }

    partial void OnSelectedSpeciesChanged(PalSpeciesOption? oldValue, PalSpeciesOption? newValue)
    {
        if (FilteredSpecies is not null)
        {
            var listed = newValue is not null && FilteredSpecies.Contains(newValue) ? newValue : null;
            if (!ReferenceEquals(ListedSpecies, listed))
                ListedSpecies = listed;
        }

        // The picker writes null while the user is only filtering. Keep the
        // chosen pal until the box is cleared or another pal is picked.
        if (newValue is null
            && oldValue is not null
            && !_applying
            && !string.IsNullOrWhiteSpace(SpeciesSearchText)
            && !string.Equals(SpeciesSearchText.Trim(), oldValue.Display, StringComparison.OrdinalIgnoreCase)
            && !string.Equals(SpeciesSearchText.Trim(), oldValue.Name, StringComparison.OrdinalIgnoreCase))
        {
            SelectedSpecies = oldValue;
            return;
        }

        if (newValue is not null
            && !string.Equals(SpeciesSearchText, newValue.Display, StringComparison.Ordinal))
        {
            SpeciesSearchText = newValue.Display;
        }

        if (!_applying)
            Recompute();
    }

    partial void OnSelectedGenderChanged(GenderChoice? value)
    {
        if (!_applying)
            Recompute();
    }

    partial void OnMinHpTextChanged(string value)
    {
        if (!_applying)
            Recompute();
    }

    partial void OnMinAttackTextChanged(string value)
    {
        if (!_applying)
            Recompute();
    }

    partial void OnMinDefenseTextChanged(string value)
    {
        if (!_applying)
            Recompute();
    }

    partial void OnPassiveMessageChanged(string value) =>
        HasPassiveMessage = !string.IsNullOrEmpty(value);

    partial void OnAttackMessageChanged(string value) => OnPropertyChanged(nameof(HasAttackMessage));

    [RelayCommand]
    private void ClearAttacks()
    {
        if (SelectedAttacks.Count == 0)
            return;

        AttackMessage = "";
        FillAttackSlots([]);
        Recompute();
    }

    private void OnAttackSlotChanged(AttackSlotViewModel slot)
    {
        if (_applying)
            return;

        if (slot.Selected is not null
            && AttackSlots.Any(other =>
                !ReferenceEquals(other, slot)
                && other.Skill is not null
                && other.Skill.Equals(slot.Selected.Skill)))
        {
            AttackMessage = $"{slot.Selected.Name} is already on this target.";
            slot.SetSkillQuietly(null);
            return;
        }

        AttackMessage = "";
        Recompute();
    }

    private void FillAttackSlots(IEnumerable<ActiveSkill> skills)
    {
        var list = skills.Take(AttackSlots.Count).ToList();
        for (var i = 0; i < AttackSlots.Count; i++)
            AttackSlots[i].SetSkillQuietly(i < list.Count ? list[i] : null);
    }

    private void AddFromList(PassiveSkillOption option) => TryAddPassive(option.Skill);

    private PalSpeciesOption? FindSpecies(TargetPalSnapshot snapshot)
    {
        if (snapshot.Species is not null)
        {
            var byPal = _species.FirstOrDefault(option => ReferenceEquals(option.Pal, snapshot.Species)
                || option.Pal.Equals(snapshot.Species));
            if (byPal is not null)
                return byPal;
        }

        var name = snapshot.SpeciesInternalName ?? snapshot.Species?.InternalName;
        if (string.IsNullOrWhiteSpace(name))
            return null;

        return _species.FirstOrDefault(option =>
            string.Equals(option.Pal.InternalName, name, StringComparison.OrdinalIgnoreCase));
    }

    private void OnSlotChanged(PassiveSlotViewModel slot)
    {
        if (_applying || _syncingSlots)
            return;

        if (slot.Selected is not null
            && AllSlots().Any(other =>
                !ReferenceEquals(other, slot)
                && other.Skill is not null
                && other.Skill.Equals(slot.Selected.Skill)))
        {
            PassiveMessage = $"{slot.Selected.Name} is already on this target.";
            slot.SetSkillQuietly(null);
            return;
        }

        PassiveMessage = "";
        RebuildSelectedFromSlots();
        RefreshPassiveFlags();
        Recompute();
    }

    private void RebuildSelectedFromSlots()
    {
        _syncingSlots = true;
        try
        {
            SelectedPassives.Clear();
            foreach (var slot in RequiredSlots.Concat(OptionalSlots))
            {
                if (slot.Selected is null)
                    continue;

                var row = new SelectedPassiveViewModel(slot.Selected.Skill, OnSelectedPassiveEdited, RemovePassive);
                if (!slot.IsRequired)
                    row.ToggleRequiredCommand.Execute(null);
                SelectedPassives.Add(row);
            }
        }
        finally
        {
            _syncingSlots = false;
        }
    }

    private void OnSelectedPassiveEdited()
    {
        if (_applying || _syncingSlots)
            return;

        // The old Target list toggles Required/Optional. Move that skill into the
        // matching slot group so the Breeding Dashboard & Tree editor stays in sync.
        ClearSlotsQuietly();
        FillSlots(RequiredSlots, SelectedPassives.Where(row => row.IsRequired).Select(row => row.Skill));
        FillSlots(OptionalSlots, SelectedPassives.Where(row => !row.IsRequired).Select(row => row.Skill));
        Recompute();
    }

    private void ClearSlotsQuietly()
    {
        foreach (var slot in AllSlots())
            slot.SetSkillQuietly(null);
    }

    private void FillSlots(IReadOnlyList<PassiveSlotViewModel> slots, IEnumerable<PassiveSkill> skills)
    {
        var index = 0;
        foreach (var skill in skills)
        {
            if (index >= slots.Count)
                break;
            slots[index].SetSkillQuietly(skill);
            index++;
        }
    }

    private IEnumerable<PassiveSlotViewModel> AllSlots() => RequiredSlots.Concat(OptionalSlots);

    private void OnAvailabilitySourceChanged(object? sender, EventArgs args) => RefreshPassiveAvailability();

    private HashSet<string> CollectAvailablePassives()
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        if (_filters is not null)
        {
            foreach (var pal in _filters.SourcePals)
            {
                foreach (var skill in pal.PassiveSkills ?? [])
                {
                    if (!string.IsNullOrWhiteSpace(skill?.InternalName))
                        names.Add(skill.InternalName);
                }
            }

            var wildAllowed = _settings is not null
                && _settings.TryReadLimits(out var limits, out _)
                && limits.MaxWildPals > 0;
            if (wildAllowed)
            {
                foreach (var pal in _filters.WildPals.AllowedPals)
                {
                    foreach (var skill in pal.GuaranteedPassiveSkills(_db))
                    {
                        if (!string.IsNullOrWhiteSpace(skill?.InternalName))
                            names.Add(skill.InternalName);
                    }
                }
            }
        }

        if (_surgery is not null)
        {
            foreach (var skill in _surgery.AllowedPassives)
            {
                if (!string.IsNullOrWhiteSpace(skill.InternalName))
                    names.Add(skill.InternalName);
            }
        }

        // Before a save loads, every catalog skill is treated as available so the
        // Target tab does not paint warnings on an empty window.
        if (_filters is null || !_filters.HasSave)
        {
            foreach (var option in _passives)
                names.Add(option.Skill.InternalName ?? "");
        }

        return names;
    }

    private static string IvText(int value) =>
        value <= 0 ? "" : value.ToString(CultureInfo.InvariantCulture);

    private void RefreshSpecies()
    {
        if (_species is null || FilteredSpecies is null)
            return;

        var query = SpeciesQuery?.Trim() ?? "";
        FilteredSpecies.Clear();
        foreach (var species in _species)
        {
            if (species.Matches(query))
                FilteredSpecies.Add(species);
        }

        SpeciesStatus = query.Length == 0
            ? $"{_species.Count} species"
            : FilteredSpecies.Count == 0
                ? $"No species match \"{query}\"."
                : $"{FilteredSpecies.Count} {(FilteredSpecies.Count == 1 ? "match" : "matches")} \"{query}\"";

        var listed = SelectedSpecies is not null && FilteredSpecies.Contains(SelectedSpecies)
            ? SelectedSpecies
            : null;
        if (!ReferenceEquals(ListedSpecies, listed))
            ListedSpecies = listed;

        ShowOffListSelection = SelectedSpecies is not null && listed is null;
    }

    private void RefreshPassives()
    {
        if (_passives is null || FilteredPassives is null)
            return;

        var query = PassiveQuery?.Trim() ?? "";
        FilteredPassives.Clear();
        foreach (var skill in _passives)
        {
            if (skill.Matches(query))
                FilteredPassives.Add(skill);
        }

        PassiveStatus = query.Length == 0
            ? $"{_passives.Count} passive {(_passives.Count == 1 ? "skill" : "skills")}"
            : FilteredPassives.Count == 0
                ? $"No skills match \"{query}\"."
                : $"{FilteredPassives.Count} {(FilteredPassives.Count == 1 ? "match" : "matches")} \"{query}\"";
    }

    private void RefreshPassiveFlags()
    {
        if (_passives is null)
            return;

        var full = SelectedPassives.Count >= MaxSelectedPassives;
        var taken = SelectedPassives
            .Select(row => row.Skill.InternalName ?? "")
            .ToHashSet(StringComparer.Ordinal);
        foreach (var option in _passives)
            option.Refresh(taken.Contains(option.Skill.InternalName ?? ""), full);
    }

    private void Recompute()
    {
        if (SelectedPassives is null || _applying)
            return;

        var errors = new List<string>();
        if (SelectedGender is null || !Genders.Contains(SelectedGender))
            errors.Add("Choose Any, Male, or Female.");

        var hp = ReadIv(MinHpText, "Minimum HP");
        var attack = ReadIv(MinAttackText, "Minimum Attack");
        var defense = ReadIv(MinDefenseText, "Minimum Defense");
        if (!hp.IsValid)
            errors.Add(hp.Hint);
        if (!attack.IsValid)
            errors.Add(attack.Hint);
        if (!defense.IsValid)
            errors.Add(defense.Hint);

        // Each list holds at most 4. Required and Optional together can go past 4.
        var requiredCount = SelectedPassives.Count(row => row.IsRequired);
        var optionalCount = SelectedPassives.Count - requiredCount;
        if (requiredCount > GameConstants.MaxTotalPassives)
            errors.Add($"Pick at most {GameConstants.MaxTotalPassives} required passive skills.");
        if (optionalCount > GameConstants.MaxTotalPassives)
            errors.Add($"Pick at most {GameConstants.MaxTotalPassives} optional passive skills.");

        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var row in SelectedPassives)
        {
            if (!seen.Add(row.Skill.InternalName))
                errors.Add($"{row.Name} is listed more than once.");
        }

        _hp = hp.Value;
        _attack = attack.Value;
        _defense = defense.Value;

        HpHint = hp.Hint;
        AttackHint = attack.Hint;
        DefenseHint = defense.Hint;
        HpIsValid = hp.IsValid;
        AttackIsValid = attack.IsValid;
        DefenseIsValid = defense.IsValid;

        HasSpecies = SelectedSpecies is not null;
        SelectedSpeciesDisplay = SelectedSpecies?.Display ?? "";
        ShowOffListSelection = HasSpecies && ListedSpecies is null;
        HasSelectedPassives = SelectedPassives.Count > 0;
        SelectedPassiveLabel = $"{SelectedPassives.Count} of {MaxSelectedPassives} selected";
        HasPassiveMessage = !string.IsNullOrEmpty(PassiveMessage);

        // Missing species is the empty state, not a field error. The summary says what to do.
        var ivsReady = hp.IsValid && attack.IsValid && defense.IsValid;
        IsValid = HasSpecies && errors.Count == 0;
        ValidationMessage = string.Join(" ", errors);
        HasValidationMessage = ValidationMessage.Length > 0;
        ReadinessLabel = IsValid ? "Ready for the solver." : "Not ready yet.";
        Summary = DescribeSummary(ivsReady);
        SpecifierDetails = IsValid ? DescribeSpecifier() : "Choose a Pal to see what the solver will search for.";
        OnPropertyChanged(nameof(PalSpecifier));
    }

    private string DescribeSummary(bool ivsReady)
    {
        if (SelectedSpecies is null)
            return "No target yet. Choose a Pal species to start.";

        var who = SelectedGender?.Value switch
        {
            PalGender.MALE => $"a male {SpeciesLabel(SelectedSpecies)}",
            PalGender.FEMALE => $"a female {SpeciesLabel(SelectedSpecies)}",
            _ => $"{EnglishText.WithArticle(SpeciesLabel(SelectedSpecies))} of any gender",
        };

        var required = SelectedPassives.Where(row => row.IsRequired).Select(row => row.Name).ToList();
        var optional = SelectedPassives.Where(row => !row.IsRequired).Select(row => row.Name).ToList();
        var passives = (required.Count, optional.Count) switch
        {
            (0, 0) => "with no passive skills",
            (> 0, 0) => $"with {JoinNames(required)} required",
            (0, > 0) => $"with {JoinNames(optional)} optional",
            _ => $"with {JoinNames(required)} required and {JoinNames(optional)} optional",
        };

        var ivs = ivsReady
            ? DescribeIvs(_hp, _attack, _defense)
            : "Minimum IVs need a whole number from 0 to 100.";

        var attacks = SelectedAttacks.Select(AttackName).ToList();
        var attackText = attacks.Count == 0 ? "" : $" It must know {JoinNames(attacks)}.";

        return $"Looking for {who} {passives}. {ivs}{attackText}";
    }

    private string DescribeSpecifier()
    {
        var required = SelectedPassives.Where(row => row.IsRequired).Select(row => row.Name).ToList();
        var optional = SelectedPassives.Where(row => !row.IsRequired).Select(row => row.Name).ToList();

        return string.Join(Environment.NewLine,
        [
            $"Pal: {SelectedSpecies!.Name}",
            $"Gender: {SelectedGender!.Label}",
            $"Required passives: {(required.Count == 0 ? "none" : string.Join(", ", required))}",
            $"Optional passives: {(optional.Count == 0 ? "none" : string.Join(", ", optional))}",
            $"Minimum HP: {IvDetail(_hp)}",
            $"Minimum Attack: {IvDetail(_attack)}",
            $"Minimum Defense: {IvDetail(_defense)}",
            $"Attacks: {(SelectedAttacks.Count == 0 ? "none" : string.Join(", ", SelectedAttacks.Select(AttackName)))}",
        ]);
    }

    private static string AttackName(ActiveSkill skill) =>
        string.IsNullOrWhiteSpace(skill.Name) ? skill.InternalName ?? "" : skill.Name;

    private static string SpeciesLabel(PalSpeciesOption species) =>
        species.Dex.Length == 0 ? species.Name : $"{species.Name} (#{species.Dex})";

    private static string DescribeIvs(int hp, int attack, int defense)
    {
        var set = new List<string>();
        var open = new List<string>();
        if (hp > 0) set.Add($"HP at least {hp}"); else open.Add("HP");
        if (attack > 0) set.Add($"Attack at least {attack}"); else open.Add("Attack");
        if (defense > 0) set.Add($"Defense at least {defense}"); else open.Add("Defense");

        if (set.Count == 0)
            return "IVs can be anything.";
        if (open.Count == 0)
            return $"{JoinNames(set)}.";

        return $"{JoinNames(set)}. {JoinNames(open)} can be anything.";
    }

    private static string IvDetail(int value) => value == 0 ? "any" : value.ToString(CultureInfo.InvariantCulture);

    private static string JoinNames(IReadOnlyList<string> names) => names.Count switch
    {
        0 => "",
        1 => names[0],
        2 => $"{names[0]} and {names[1]}",
        _ => string.Join(", ", names.Take(names.Count - 1)) + ", and " + names[^1],
    };

    /// <summary>
    /// Empty and 0 both mean "any", because <see cref="PalSpecifier"/> ignores a 0 IV.
    /// Anything outside 0–100, or text that isn't a whole number, is rejected.
    /// </summary>
    private static IvField ReadIv(string? text, string label)
    {
        if (string.IsNullOrWhiteSpace(text))
            return new IvField(0, true, "Any");

        if (!int.TryParse(text.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out var value))
            return new IvField(0, false, $"{label} must be a whole number from 0 to 100.");

        if (value < 0 || value > 100)
            return new IvField(value, false, $"{label} must be from 0 to 100. 0 means any.");

        return new IvField(value, true, value == 0 ? "Any" : $"At least {value}");
    }

    private readonly record struct IvField(int Value, bool IsValid, string Hint);
}
