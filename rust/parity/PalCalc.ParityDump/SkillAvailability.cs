// skill-availability <scenarios.json> <out>: which passives and attacks the Target tab marks
// as unavailable, and why, for rust/crates/palcalc-app/tests/skill_availability_parity.rs.
//
// The checks live in the WPF app (PalCalc.UI), which doesn't build on Linux, so the methods
// below are copied from it as of upstream dc2f7c59: PassiveSkillSourceViewModel.CollectPassives,
// AttackSkillSourceViewModel.CollectAttacks, SkillAvailabilityInfo.cs, and the OwnedWarning /
// WildWarning / SurgeryWarning methods of AvailablePassiveSkillViewModel and
// AvailableAttackSkillViewModel. Only the inputs changed: plain values instead of view models,
// and localization codes instead of translated text. Keep them in step with upstream.
//
// Each scenario names everything by internal name:
//   { "target": "<pal>" or null, "maxBreedingSteps", "maxWildPals", "bannedWildPals",
//     "maxGoldCost", "bannedSurgeryPassives",
//     "pals": [ { "pal", "level", "passives", "attacks" } ] }
// Each answer lists only the unavailable skills:
//   { "passives": { "<internal name>": [ "<LC_ code>", ... ] }, "attacks": { ... } }
using System.Text.Json;
using PalCalc.Model;

static class SkillAvailability
{
    public static void Write(Utf8JsonWriter w, string scenariosPath)
    {
        var db = PalDB.LoadEmbedded();
        var breedingDB = PalBreedingDB.LoadEmbedded(db);

        using var scenarios = JsonDocument.Parse(File.ReadAllBytes(scenariosPath));
        w.WriteStartArray();
        foreach (var s in scenarios.RootElement.EnumerateArray())
        {
            var targetName = s.GetProperty("target");
            var settings = new Settings(
                Target: targetName.ValueKind == JsonValueKind.Null ? null : targetName.GetString()!.InternalToPal(db),
                MaxBreedingSteps: s.GetProperty("maxBreedingSteps").GetInt32(),
                MaxWildPals: s.GetProperty("maxWildPals").GetInt32(),
                BannedWildPals: s.GetProperty("bannedWildPals").EnumerateArray().Select(e => e.GetString()!.InternalToPal(db)).ToList(),
                MaxGoldCost: s.GetProperty("maxGoldCost").GetInt32(),
                BannedSurgeryPassives: s.GetProperty("bannedSurgeryPassives").EnumerateArray().Select(e => e.GetString()!.InternalToStandardPassive(db)).ToList()
            );
            var pals = s.GetProperty("pals").EnumerateArray().Select(p => new PalInstance
            {
                Pal = p.GetProperty("pal").GetString()!.InternalToPal(db),
                Level = p.GetProperty("level").GetInt32(),
                PassiveSkills = p.GetProperty("passives").EnumerateArray().Select(e => e.GetString()!.InternalToStandardPassive(db)).ToList(),
                ActiveSkills = p.GetProperty("attacks").EnumerateArray().Select(e => e.GetString()!.InternalToActive(db)).ToList(),
            }).ToList();

            w.WriteStartObject();
            w.WriteStartObject("passives");
            foreach (var (passive, info) in CollectPassives(db, breedingDB, pals, settings))
            {
                if (info.IsAvailable) continue;
                w.WriteStartArray(passive.InternalName);
                foreach (var code in new[] { OwnedWarning(info.Owned, "PASSIVE"), WildWarning(info.Wild, "PASSIVE"), SurgeryWarning(info.Surgery) }.Where(c => c != null))
                    w.WriteStringValue(code);
                w.WriteEndArray();
            }
            w.WriteEndObject();
            w.WriteStartObject("attacks");
            foreach (var (attack, info) in CollectAttacks(db, breedingDB, pals, settings))
            {
                if (info.IsAvailable) continue;
                w.WriteStartArray(attack.InternalName);
                var codes = !info.CanInherit
                    ? ["LC_ATTACK_SKILL_NOT_INHERITABLE"]
                    : new[] { OwnedWarning(info.Owned, "ATTACK"), WildWarning(info.Wild, "ATTACK") }.Where(c => c != null);
                foreach (var code in codes)
                    w.WriteStringValue(code);
                w.WriteEndArray();
            }
            w.WriteEndObject();
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    record Settings(Pal? Target, int MaxBreedingSteps, int MaxWildPals, List<Pal> BannedWildPals, int MaxGoldCost, List<PassiveSkill> BannedSurgeryPassives);

    // --- SkillAvailabilityInfo.cs ---

    record OwnedSkillAvailabilityInfo(bool HasCarrier, bool HasCompatibleCarrier, bool IsWithinBreedingLimit, bool TargetRequiresSameType)
    {
        public bool IsAvailable => HasCarrier && HasCompatibleCarrier && IsWithinBreedingLimit;

        public bool RequiresSameTypeWarning => !IsAvailable
            && (TargetRequiresSameType || HasCarrier && !HasCompatibleCarrier);

        public static OwnedSkillAvailabilityInfo FromCarriers(IEnumerable<Pal>? carriers, Func<Pal, int> breedingSteps, int maxBreedingSteps, bool targetRequiresSameType)
        {
            var carrierSteps = carriers?.Select(breedingSteps).ToList() ?? [];
            var hasCarrier = carrierSteps.Count > 0;
            var minSteps = hasCarrier ? carrierSteps.Min() : PalBreedingDB.NotReachableBreedingSteps;
            var hasCompatibleCarrier = minSteps < PalBreedingDB.NotReachableBreedingSteps;
            return new(hasCarrier, hasCompatibleCarrier, hasCompatibleCarrier && minSteps <= maxBreedingSteps, targetRequiresSameType);
        }
    }

    record WildSkillAvailabilityInfo(bool HasCarrier, bool IsEnabled)
    {
        public bool IsAvailable => HasCarrier && IsEnabled;
    }

    record SurgeryPassiveAvailabilityInfo(bool IsEnabled, bool IsAffordable)
    {
        public bool IsAvailable => IsEnabled && IsAffordable;
    }

    record AttackSkillAvailabilityInfo(bool CanInherit, OwnedSkillAvailabilityInfo Owned, WildSkillAvailabilityInfo Wild)
    {
        public bool IsAvailable => CanInherit && (Owned.IsAvailable || Wild.IsAvailable);
    }

    record PassiveSkillAvailabilityInfo(OwnedSkillAvailabilityInfo Owned, WildSkillAvailabilityInfo? Wild, SurgeryPassiveAvailabilityInfo? Surgery)
    {
        public bool IsAvailable => Owned.IsAvailable || Wild?.IsAvailable == true || Surgery?.IsAvailable == true;
    }

    // --- PassiveSkillSourceViewModel.CollectPassives ---

    static List<(PassiveSkill, PassiveSkillAvailabilityInfo)> CollectPassives(PalDB db, PalBreedingDB breedingDB, List<PalInstance> availablePals, Settings solverControls)
    {
        var target = solverControls.Target;
        var ownedPals = availablePals.Where(pal => pal?.Pal != null && pal.PassiveSkills != null).ToList();
        var ownedPalsByPassive = new Dictionary<PassiveSkill, HashSet<Pal>>();
        foreach (var pal in ownedPals)
        {
            foreach (var passive in pal.PassiveSkills ?? [])
            {
                if (!ownedPalsByPassive.TryGetValue(passive, out var carriers))
                    ownedPalsByPassive.Add(passive, carriers = []);
                carriers.Add(pal.Pal);
            }
        }

        int BreedingSteps(Pal pal)
        {
            if (target == null)
                return 0;

            return breedingDB.MinBreedingSteps.TryGetValue(pal, out var toTarget)
                && toTarget.TryGetValue(target, out var steps)
                    ? steps
                    : PalBreedingDB.NotReachableBreedingSteps;
        }

        var targetRequiresSameType = target != null && db.Pals
            .Where(pal => pal != target)
            .All(pal => BreedingSteps(pal) == PalBreedingDB.NotReachableBreedingSteps);

        var reachableWildPassives = db.Pals
            .Where(pal => pal != target
                && !solverControls.BannedWildPals.Contains(pal)
                && BreedingSteps(pal) <= solverControls.MaxBreedingSteps)
            .SelectMany(pal => pal.GuaranteedPassiveSkills(db))
            .Where(passive => passive is not (null or IUnknownPassive))
            .ToHashSet();

        return db.StandardPassiveSkills.Select(model =>
        {
            ownedPalsByPassive.TryGetValue(model, out var ownedCarriers);
            var owned = OwnedSkillAvailabilityInfo.FromCarriers(ownedCarriers, BreedingSteps, solverControls.MaxBreedingSteps, targetRequiresSameType);

            var recognized = model is not UnrecognizedPassiveSkill;
            var wild = recognized
                ? new WildSkillAvailabilityInfo(reachableWildPassives.Contains(model), solverControls.MaxWildPals > 0)
                : null;

            var surgery = recognized && model.SupportsSurgery
                ? new SurgeryPassiveAvailabilityInfo(!solverControls.BannedSurgeryPassives.Contains(model), model.SurgeryCost <= solverControls.MaxGoldCost)
                : null;

            return (model, new PassiveSkillAvailabilityInfo(owned, wild, surgery));
        }).ToList();
    }

    // --- AttackSkillSourceViewModel.CollectAttacks ---

    static List<(ActiveSkill, AttackSkillAvailabilityInfo)> CollectAttacks(PalDB db, PalBreedingDB breedingDB, List<PalInstance> availablePals, Settings solverControls)
    {
        var target = solverControls.Target;
        var ownedPals = availablePals.Where(pal => pal?.Pal != null).ToList();
        var ownedSpecies = ownedPals.Select(pal => pal.Pal).ToHashSet();
        var carriersByAttack = ownedPals
            .SelectMany(pal => pal.AvailableActiveSkills(db).Concat(
                pal.Pal
                    .AttackLeveling(db)
                    .Where(entry => entry.Level > pal.Level)
                    .Select(entry => entry.Attack))
                    .Select(attack => (Attack: attack, pal.Pal))
            )
            .GroupBy(pair => pair.Attack)
            .ToDictionary(group => group.Key, group => group.Select(pair => pair.Pal).ToHashSet());

        int BreedingSteps(Pal pal)
        {
            if (target == null)
                return 0;

            return breedingDB.MinBreedingSteps.TryGetValue(pal, out var toTarget)
                && toTarget.TryGetValue(target, out var steps)
                    ? steps
                    : PalBreedingDB.NotReachableBreedingSteps;
        }

        var targetRequiresSameType = target != null && db.Pals
            .Where(pal => pal != target)
            .All(pal => BreedingSteps(pal) == PalBreedingDB.NotReachableBreedingSteps);

        var reachableWildAttacks = db.Pals
            .Where(pal => pal != target
                && !ownedSpecies.Contains(pal)
                && !solverControls.BannedWildPals.Contains(pal)
                && BreedingSteps(pal) <= solverControls.MaxBreedingSteps)
            .SelectMany(pal => pal.WildActiveSkills(db).Concat(
                pal.AttackLeveling(db).Where(entry => entry.Level > (pal.MinWildLevel ?? 1)).Select(entry => entry.Attack)))
            .ToHashSet();

        return db.ActiveSkills.Select(attack =>
        {
            carriersByAttack.TryGetValue(attack, out var carriers);
            return (attack, new AttackSkillAvailabilityInfo(
                attack.CanInherit,
                OwnedSkillAvailabilityInfo.FromCarriers(carriers, BreedingSteps, solverControls.MaxBreedingSteps, targetRequiresSameType),
                new WildSkillAvailabilityInfo(reachableWildAttacks.Contains(attack), solverControls.MaxWildPals > 0)));
        }).ToList();
    }

    // --- Available{Passive,Attack}SkillViewModel warnings, as codes ---

    static string? OwnedWarning(OwnedSkillAvailabilityInfo availability, string kind)
    {
        if (availability.RequiresSameTypeWarning)
            return $"LC_{kind}_SKILL_REQUIRES_SAME_TYPE";
        if (!availability.HasCarrier)
            return $"LC_{kind}_SKILL_NOT_KNOWN";
        if (!availability.IsWithinBreedingLimit)
            return $"LC_{kind}_SKILL_NOT_REACHABLE";
        return null;
    }

    static string? WildWarning(WildSkillAvailabilityInfo? availability, string kind)
    {
        if (availability == null || availability.IsAvailable)
            return null;
        if (!availability.HasCarrier)
            return $"LC_{kind}_SKILL_WILD_NOT_KNOWN";
        return $"LC_{kind}_SKILL_WILD_DISABLED";
    }

    static string? SurgeryWarning(SurgeryPassiveAvailabilityInfo? availability)
    {
        if (availability == null || availability.IsAvailable)
            return null;
        if (!availability.IsEnabled)
            return "LC_PASSIVE_SKILL_SURGERY_DISABLED";
        return "LC_PASSIVE_SKILL_SURGERY_UNAFFORDABLE";
    }
}
