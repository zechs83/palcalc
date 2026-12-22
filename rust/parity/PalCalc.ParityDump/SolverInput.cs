// Builds a C# BreedingSolverRequest from a scenario, for csharp-solve. A scenario names
// everything by internal name:
//   { "target": { "pal", "gender", "requiredPassives", "optionalPassives", "requiredAttacks",
//                 "ivHp", "ivAttack", "ivDefense" },
//     "settings": { the solver settings, times as ticks, Pals and
//                   passives by internal name, "gameSettings" flattened in },
//     "pals": [ { "pal", "gender", "passives", "attacks", "location", "owner", "level",
//                 "ivHp", "ivShot", "ivDefense", optional "slot" and "nickname" } ]
//       or   "world": "<world folder>",
//     "statusIntervalMs": N }
// Passives are looked up like a save's (InternalToStandardPassive), attacks like InternalToActive.
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.ResultPruning;

static class SolverInput
{
    internal static BreedingSolverRequest Request(JsonElement scenario, PalDB db, PalBreedingDB breedingDb, Dictionary<string, List<PalInstance>> worlds)
    {
        var t = scenario.GetProperty("target");
        var target = new PalSpecifier
        {
            Pal = t.GetProperty("pal").GetString()!.InternalToPal(db),
            RequiredGender = Enum.Parse<PalGender>(t.GetProperty("gender").GetString()!),
            RequiredPassives = Passives(t.GetProperty("requiredPassives"), db),
            OptionalPassives = Passives(t.GetProperty("optionalPassives"), db),
            RequiredAttacks = Attacks(t.GetProperty("requiredAttacks"), db),
            IV_HP = t.GetProperty("ivHp").GetInt32(),
            IV_Attack = t.GetProperty("ivAttack").GetInt32(),
            IV_Defense = t.GetProperty("ivDefense").GetInt32(),
        };

        List<PalInstance> pals;
        if (scenario.TryGetProperty("world", out var world))
        {
            var folder = world.GetString()!;
            if (!worlds.TryGetValue(folder, out pals!))
                worlds[folder] = pals = WorldLoad.Pals(folder, db);
        }
        else
        {
            pals = scenario.GetProperty("pals").EnumerateArray().Select(p => new PalInstance
            {
                Pal = p.GetProperty("pal").GetString()!.InternalToPal(db),
                Gender = Enum.Parse<PalGender>(p.GetProperty("gender").GetString()!),
                PassiveSkills = Passives(p.GetProperty("passives"), db),
                ActiveSkills = Attacks(p.GetProperty("attacks"), db),
                Location = new PalLocation
                {
                    Type = Enum.Parse<LocationType>(p.GetProperty("location").GetString()!),
                    Index = p.TryGetProperty("slot", out var slot) ? slot.GetInt32() : 0,
                },
                NickName = p.TryGetProperty("nickname", out var nickname) ? nickname.GetString() : null,
                OwnerPlayerId = p.GetProperty("owner").GetString(),
                Level = p.GetProperty("level").GetInt32(),
                IV_HP = p.GetProperty("ivHp").GetInt32(),
                IV_Shot = p.GetProperty("ivShot").GetInt32(),
                IV_Defense = p.GetProperty("ivDefense").GetInt32(),
            }).ToList();
        }

        var s = scenario.GetProperty("settings");
        var settings = new BreedingSolverSettings(
            db: db,
            breedingDB: breedingDb,
            gameSettings: new GameSettings
            {
                BreedingTime = TimeSpan.FromTicks(s.GetProperty("breedingTimeTicks").GetInt64()),
                MultipleBreedingFarms = s.GetProperty("multipleBreedingFarms").GetBoolean(),
                MassiveEggIncubationTime = TimeSpan.FromTicks(s.GetProperty("massiveEggIncubationTimeTicks").GetInt64()),
                MultipleIncubators = s.GetProperty("multipleIncubators").GetBoolean(),
            },
            ownedPals: pals,
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: s.GetProperty("maxBreedingSteps").GetInt32(),
            maxSolverIterations: s.GetProperty("maxSolverIterations").GetInt32(),
            maxWildPals: s.GetProperty("maxWildPals").GetInt32(),
            allowedWildPals: PalList(s.GetProperty("allowedWildPals"), db),
            bannedBredPals: PalList(s.GetProperty("bannedBredPals"), db),
            maxInputIrrelevantPassives: s.GetProperty("maxInputIrrelevantPassives").GetInt32(),
            maxBredIrrelevantPassives: s.GetProperty("maxBredIrrelevantPassives").GetInt32(),
            maxEffort: TimeSpan.FromTicks(s.GetProperty("maxEffortTicks").GetInt64()),
            maxThreads: s.GetProperty("maxThreads").GetInt32(),
            maxSurgeryCost: s.GetProperty("maxSurgeryCost").GetInt32(),
            allowedSurgeryPassives: Passives(s.GetProperty("surgeryPassives"), db),
            skipSurgeryPassivesDuringSearch: s.GetProperty("skipSurgeryPassivesDuringSearch").GetBoolean(),
            useGenderReversers: s.GetProperty("useGenderReversers").GetBoolean(),
            specialCakePolicy: Enum.Parse<SpecialCakePolicy>(s.GetProperty("specialCakePolicy").GetString()!, ignoreCase: true),
            trainPals: s.GetProperty("trainPals").GetBoolean());

        return new BreedingSolverRequest(target, settings);
    }

    static List<PassiveSkill> Passives(JsonElement list, PalDB db) =>
        list.EnumerateArray().Select(e => e.GetString()!.InternalToStandardPassive(db)).ToList();

    static List<ActiveSkill> Attacks(JsonElement list, PalDB db) =>
        list.EnumerateArray().Select(e => e.GetString()!.InternalToActive(db)).ToList();

    static List<Pal> PalList(JsonElement list, PalDB db) =>
        list.EnumerateArray().Select(e => e.GetString()!.InternalToPal(db)).ToList();
}
