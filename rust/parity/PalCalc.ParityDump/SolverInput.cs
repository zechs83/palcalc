// solver-game-data and solver-requests: what the solver bridge (rust/bridge/PalCalc.Solver.Rust,
// compiled into this tool) sends the Rust solver, for
// rust/crates/palcalc-solver/tests/native_parity.rs, which builds the same input in Rust
// (palcalc_solver::native).
//
// solver-game-data <out>: the game data JSON RustGameData builds (PROTOCOL.md).
//
// solver-requests <scenarios.json> <out>: each scenario becomes a BreedingSolverRequest, as
// the app builds one, then the request JSON SolveRequestWriter writes, or the error either
// throws. A scenario names everything by internal name:
//   { "target": { "pal", "gender", "requiredPassives", "optionalPassives", "requiredAttacks",
//                 "ivHp", "ivAttack", "ivDefense" },
//     "settings": { the fields of PROTOCOL.md's "settings", times as ticks, Pals and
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
using PalCalc.Solver.Rust;

static class SolverInput
{
    public static void WriteGameData(string outPath)
    {
        var db = PalDB.LoadEmbedded();
        RustGameData.Prepare(db, PalBreedingDB.LoadEmbedded(db), out var json);
        File.WriteAllBytes(outPath, json);
    }

    public static void WriteRequests(Utf8JsonWriter w, string scenariosPath)
    {
        var db = PalDB.LoadEmbedded();
        var breedingDb = PalBreedingDB.LoadEmbedded(db);
        var data = RustGameData.Prepare(db, breedingDb, out _);
        var worlds = new Dictionary<string, List<PalInstance>>();

        using var scenarios = JsonDocument.Parse(File.ReadAllBytes(scenariosPath));
        w.WriteStartArray();
        foreach (var scenario in scenarios.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            try
            {
                var request = Request(scenario, db, breedingDb, worlds);
                var interval = TimeSpan.FromMilliseconds(scenario.GetProperty("statusIntervalMs").GetInt64());
                var json = SolveRequestWriter.Write(request, data, interval);
                w.WritePropertyName("request");
                using var doc = JsonDocument.Parse(json);
                doc.RootElement.WriteTo(w);
            }
            catch (Exception e)
            {
                w.WriteString("error", $"{e.GetType().Name}: {e.Message}");
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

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
