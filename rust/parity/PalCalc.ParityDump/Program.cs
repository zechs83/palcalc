// Writes what the C# engine reads, as plain JSON, for the Rust crates' comparison tests.
//
//   PalCalc.ParityDump game-data <out.json>
//   PalCalc.ParityDump save-hashes <folder> <out.json>
//   PalCalc.ParityDump gvas-events <folder or file> <out.json> [--lines]
//   PalCalc.ParityDump type-hints <out.json>
//   PalCalc.ParityDump save-parts <folder> <out.json>
//   PalCalc.ParityDump load-world <folder> <out.json>
//   PalCalc.ParityDump csharp-solve <scenarios.json> <out.json>
//   PalCalc.ParityDump skill-availability <scenarios.json> <out.json>
//   PalCalc.ParityDump fuzzy-scores <pairs.json> <out.json>
//   PalCalc.ParityDump passive-search <queries.json> <out.json>
//   PalCalc.ParityDump picker-search <queries.json> <out.json>
//   PalCalc.ParityDump csv-export <world-folder> <coords.json> <out.json>
//
// game-data: everything PalCalc.Model reads from db.json and breeding.json, plus the answers
// its lookups give (PalDB, PalBreedingDB, PalExtensions), in the same layout
// rust/crates/palcalc-data/tests/csharp_parity.rs builds from the Rust crate. Pals, passives,
// attacks, elements, and breeding rows are referred to by their position in the files.
// Floats are written as their bits so both sides compare exactly.
//
// save-hashes: every .sav file under the folder, unpacked by PalCalc.SaveReader's
// CompressedSAV (libooz for PlM saves, zlib for PlZ), as its length and a 64-bit FNV-1a hash
// of the unpacked bytes (or the error), sorted by path. rust/crates/palcalc-save's tests
// compare it with the Rust crate, without writing gigabytes of unpacked saves.
//
// gvas-events and type-hints: what the save reader reports inside each save, for
// rust/crates/palcalc-gvas (see GvasEvents.cs).
//
// save-parts: the players, world details, and Pals the SaveFile classes read from each file,
// for rust/crates/palcalc-savegame (see SaveParts.cs).
//
// load-world: each world folder under the folder, loaded whole as the app loads it, for
// rust/crates/palcalc-savegame (see WorldLoad.cs).
//
// csharp-solve: the C# solver's best path for each scenario, on one thread, for
// rust/crates/palcalc-solver and palcalc-app (see CsharpSolve.cs).
//
// skill-availability: which passives and attacks the Target tab marks as unavailable, and
// why, for rust/crates/palcalc-app (see SkillAvailability.cs).
//
// fuzzy-scores, passive-search, and picker-search: FuzzySharp's scores, what the
// original's Search Passive Skills window lists, and what its Target pickers list for a
// typed search, for rust/crates/palcalc-app (see FuzzyDump.cs).
//
// csv-export: the original's "Export Save CSV" text for a world, for
// rust/crates/palcalc-app (see CsvDump.cs).

using System.Text;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.SaveReader;

switch (args)
{
    case ["game-data", var outPath]:
        {
            var db = PalDB.LoadEmbedded();
            var breedingDb = PalBreedingDB.LoadEmbedded(db);

            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            GameDataDump.Write(w, db, breedingDb);
            return 0;
        }

    case ["save-hashes", var folder, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = true });
            SaveHashes.Write(w, folder);
            return 0;
        }

    case ["gvas-events", var folderOrFile, var outPath, .. var rest] when rest is [] or ["--lines"]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            GvasEvents.Write(w, folderOrFile, withLines: rest is ["--lines"]);
            return 0;
        }

    case ["type-hints", var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = true });
            GvasEvents.WriteTypeHints(w);
            return 0;
        }

    case ["save-parts", var folder, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            SaveParts.Write(w, folder);
            return 0;
        }

    case ["load-world", var folder, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            WorldLoad.Write(w, folder);
            return 0;
        }

    case ["csharp-solve", var scenarios, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            CsharpSolve.Write(w, scenarios);
            return 0;
        }

    case ["skill-availability", var scenarios, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            SkillAvailability.Write(w, scenarios);
            return 0;
        }

    case ["fuzzy-scores", var pairs, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            FuzzyDump.WriteScores(w, pairs);
            return 0;
        }

    case ["passive-search", var queries, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            FuzzyDump.WriteSearch(w, queries);
            return 0;
        }

    case ["picker-search", var queries, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            FuzzyDump.WritePickers(w, queries);
            return 0;
        }

    case ["csv-export", var worldFolder, var coords, var outPath]:
        {
            using var file = File.Create(outPath);
            using var w = new Utf8JsonWriter(file, new JsonWriterOptions { Indented = false });
            CsvDump.Write(w, worldFolder, coords);
            return 0;
        }

    default:
        Console.Error.WriteLine("usage: PalCalc.ParityDump game-data <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump save-hashes <folder> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump gvas-events <folder or file> <out.json> [--lines]");
        Console.Error.WriteLine("       PalCalc.ParityDump type-hints <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump save-parts <folder> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump load-world <folder> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump csharp-solve <scenarios.json> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump skill-availability <scenarios.json> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump fuzzy-scores <pairs.json> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump passive-search <queries.json> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump picker-search <queries.json> <out.json>");
        Console.Error.WriteLine("       PalCalc.ParityDump csv-export <world-folder> <coords.json> <out.json>");
        return 2;
}

static class SaveHashes
{
    public static void Write(Utf8JsonWriter w, string folder)
    {
        var root = Path.GetFullPath(folder);
        var files = Directory.EnumerateFiles(root, "*.sav", SearchOption.AllDirectories)
            .Select(f => (full: f, rel: Path.GetRelativePath(root, f).Replace('\\', '/')))
            .OrderBy(f => f.rel, StringComparer.Ordinal)
            .ToList();

        w.WriteStartArray();
        foreach (var (full, rel) in files)
        {
            w.WriteStartObject();
            w.WriteString("path", rel);
            try
            {
                long length = 0;
                ulong hash = 0xcbf29ce484222325;
                CompressedSAV.WithDecompressedSave(full, stream =>
                {
                    var buffer = new byte[1 << 16];
                    int n;
                    while ((n = stream.Read(buffer, 0, buffer.Length)) > 0)
                    {
                        length += n;
                        for (var i = 0; i < n; i++)
                        {
                            hash ^= buffer[i];
                            hash *= 0x100000001b3;
                        }
                    }
                });
                w.WriteNumber("length", length);
                w.WriteString("fnv1a64", hash.ToString("x16"));
            }
            catch (Exception e)
            {
                w.WriteString("error", e.Message);
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }
}

static class GameDataDump
{
    public static void Write(Utf8JsonWriter w, PalDB db, PalBreedingDB breedingDb)
    {
        var pals = db.Pals.ToList();
        var palIndex = pals.Select((p, i) => (p, i)).ToDictionary(x => x.p, x => x.i);
        var passiveIndex = new Dictionary<PassiveSkill, int>(ReferenceEqualityComparer.Instance);
        for (var i = 0; i < db.PassiveSkills.Count; i++) passiveIndex[db.PassiveSkills[i]] = i;
        var attackIndex = new Dictionary<ActiveSkill, int>(ReferenceEqualityComparer.Instance);
        for (var i = 0; i < db.ActiveSkills.Count; i++) attackIndex[db.ActiveSkills[i]] = i;
        var elementIndex = new Dictionary<PalElement, int>(ReferenceEqualityComparer.Instance);
        for (var i = 0; i < db.Elements.Count; i++) elementIndex[db.Elements[i]] = i;
        var rowIndex = new Dictionary<BreedingResult, int>(ReferenceEqualityComparer.Instance);
        for (var i = 0; i < breedingDb.Breeding.Count; i++) rowIndex[breedingDb.Breeding[i]] = i;

        void PassiveRef(PassiveSkill? p)
        {
            if (p is null) { w.WriteNullValue(); return; }
            w.WriteStartObject();
            switch (p)
            {
                case RandomPassiveSkill: w.WriteString("kind", "random"); break;
                case UnrecognizedPassiveSkill: w.WriteString("kind", "unrecognized"); w.WriteString("internalName", p.InternalName); break;
                default: w.WriteString("kind", "known"); w.WriteNumber("index", passiveIndex[p]); break;
            }
            w.WriteString("name", p.Name);
            w.WriteEndObject();
        }

        void AttackRef(ActiveSkill? a)
        {
            if (a is null) { w.WriteNullValue(); return; }
            w.WriteStartObject();
            switch (a)
            {
                case RandomActiveSkill: w.WriteString("kind", "random"); break;
                case UnrecognizedActiveSkill: w.WriteString("kind", "unrecognized"); w.WriteString("internalName", a.InternalName); break;
                default: w.WriteString("kind", "known"); w.WriteNumber("index", attackIndex[a]); break;
            }
            w.WriteString("name", a.Name);
            w.WriteEndObject();
        }

        void ElementRef(PalElement e)
        {
            w.WriteStartObject();
            if (e is UnrecognizedPalElement) { w.WriteString("kind", "unrecognized"); w.WriteString("internalName", e.InternalName); }
            else { w.WriteString("kind", "known"); w.WriteNumber("index", elementIndex[e]); }
            w.WriteString("name", e.Name);
            w.WriteEndObject();
        }

        // Sorted by language code: the C# dictionaries don't promise an order.
        void Localized(string name, Dictionary<string, string>? texts)
        {
            w.WritePropertyName(name);
            if (texts is null) { w.WriteNullValue(); return; }
            w.WriteStartArray();
            foreach (var (k, v) in texts.OrderBy(kv => kv.Key, StringComparer.Ordinal))
            {
                w.WriteStartArray(); w.WriteStringValue(k); w.WriteStringValue(v); w.WriteEndArray();
            }
            w.WriteEndArray();
        }

        void Bits(string name, float f) => w.WriteNumber(name, BitConverter.SingleToInt32Bits(f));

        void Gendered(GenderedPal g)
        {
            w.WriteStartArray(); w.WriteNumberValue(palIndex[g.Pal]); w.WriteStringValue(g.Gender.ToString()); w.WriteEndArray();
        }

        w.WriteStartObject();
        w.WriteString("version", db.Version);

        w.WriteStartArray("humans");
        foreach (var h in db.Humans) w.WriteStringValue(h.InternalName);
        w.WriteEndArray();

        w.WriteStartArray("pals");
        foreach (var p in pals)
        {
            w.WriteStartObject();
            w.WriteStartObject("id"); w.WriteNumber("dexNo", p.Id.PalDexNo); w.WriteBoolean("isVariant", p.Id.IsVariant); w.WriteEndObject();
            w.WriteString("idText", p.Id.ToString());
            w.WriteString("name", p.Name);
            Localized("localizedNames", p.LocalizedNames);
            w.WriteString("internalName", p.InternalName);
            w.WriteNumber("internalIndex", p.InternalIndex);
            w.WriteNumber("breedingPower", p.BreedingPower);
            w.WriteNumber("breedingPowerPriority", p.BreedingPowerPriority);
            w.WriteNumber("price", p.Price);
            if (p.MinWildLevel is int min) w.WriteNumber("minWildLevel", min); else w.WriteNull("minWildLevel");
            if (p.MaxWildLevel is int max) w.WriteNumber("maxWildLevel", max); else w.WriteNull("maxWildLevel");
            w.WriteStartArray("guaranteedPassives"); foreach (var g in p.GuaranteedPassiveSkills(db)) PassiveRef(g); w.WriteEndArray();
            w.WriteStartArray("attackLeveling");
            foreach (var (attack, level) in p.AttackLeveling(db)) { w.WriteStartArray(); AttackRef(attack); w.WriteNumberValue(level); w.WriteEndArray(); }
            w.WriteEndArray();
            w.WriteStartArray("level1Attacks"); foreach (var a in p.Level1ActiveSkills(db)) AttackRef(a); w.WriteEndArray();
            w.WriteStartArray("wildAttacks"); foreach (var a in p.WildActiveSkills(db)) AttackRef(a); w.WriteEndArray();
            w.WritePropertyName("partnerSkillPassives");
            if (p.PartnerSkill?.RankEffects is null) w.WriteNullValue();
            else
            {
                w.WriteStartArray();
                for (var rank = 1; rank <= p.PartnerSkill.RankEffects.Count; rank++)
                {
                    w.WriteStartArray();
                    foreach (var ps in p.PartnerSkillPassives(db, rank)) { if (ps is null) w.WriteNullValue(); else w.WriteNumberValue(passiveIndex[ps]); }
                    w.WriteEndArray();
                }
                w.WriteEndArray();
            }
            w.WriteNumber("rarity", p.Rarity);
            w.WriteString("eggSize", p.EggSize.ToString());
            w.WriteString("size", p.Size.ToString());
            w.WriteBoolean("nocturnal", p.Nocturnal);
            w.WriteNumber("craftSpeed", p.CraftSpeed);
            w.WriteNumber("hp", p.Hp);
            w.WriteNumber("defense", p.Defense);
            w.WriteNumber("attack", p.Attack);
            w.WriteNumber("walkSpeed", p.WalkSpeed);
            w.WriteNumber("runSpeed", p.RunSpeed);
            w.WriteNumber("rideSprintSpeed", p.RideSprintSpeed);
            w.WriteNumber("transportSpeed", p.TransportSpeed);
            w.WriteNumber("maxFullStomach", p.MaxFullStomach);
            w.WriteNumber("foodAmount", p.FoodAmount);
            w.WriteNumber("stamina", p.Stamina);
            w.WritePropertyName("workSuitability");
            if (p.WorkSuitability is null) w.WriteNullValue();
            else
            {
                w.WriteStartArray();
                foreach (var (k, v) in p.WorkSuitability) { w.WriteStartArray(); w.WriteStringValue(k.ToString()); w.WriteNumberValue(v); w.WriteEndArray(); }
                w.WriteEndArray();
            }
            if (db.BreedingGenderProbability.TryGetValue(p, out var odds))
            {
                w.WriteStartObject("genderOdds"); Bits("male", odds[PalGender.MALE]); Bits("female", odds[PalGender.FEMALE]); w.WriteEndObject();
                w.WriteString("mostLikelyGender", db.BreedingMostLikelyGender[p].ToString());
                w.WriteString("leastLikelyGender", db.BreedingLeastLikelyGender[p].ToString());
            }
            else
            {
                w.WriteNull("genderOdds"); w.WriteNull("mostLikelyGender"); w.WriteNull("leastLikelyGender");
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("passives");
        foreach (var p in db.PassiveSkills)
        {
            w.WriteStartObject();
            w.WriteString("name", p.Name);
            Localized("localizedNames", p.LocalizedNames);
            w.WriteString("internalName", p.InternalName);
            w.WriteNumber("rank", p.Rank);
            w.WriteNumber("surgeryCost", p.SurgeryCost);
            w.WriteString("surgeryRequiredItem", p.SurgeryRequiredItem);
            w.WriteBoolean("supportsSurgery", p.SupportsSurgery);
            w.WriteString("description", p.Description);
            Localized("localizedDescriptions", p.LocalizedDescriptions);
            w.WriteBoolean("isStandard", p.IsStandardPassiveSkill);
            w.WriteBoolean("randomInheritanceAllowed", p.RandomInheritanceAllowed);
            w.WriteNumber("randomInheritanceWeight", p.RandomInheritanceWeight);
            w.WriteStartArray("trackedEffects");
            foreach (var e in p.TrackedEffects) { w.WriteStartObject(); w.WriteString("internalName", e.InternalName); Bits("strength", e.EffectStrength); w.WriteEndObject(); }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteStartArray("standardPassives"); foreach (var p in db.StandardPassiveSkills) w.WriteNumberValue(passiveIndex[p]); w.WriteEndArray();
        w.WriteStartArray("surgeryPassives"); foreach (var p in db.SurgeryPassiveSkills) w.WriteNumberValue(passiveIndex[p]); w.WriteEndArray();

        w.WriteStartArray("attacks");
        foreach (var a in db.ActiveSkills)
        {
            w.WriteStartObject();
            w.WriteString("name", a.Name);
            Localized("localizedNames", a.LocalizedNames);
            w.WriteString("internalName", a.InternalName);
            if (a.Element is null) w.WriteNull("element"); else w.WriteNumber("element", elementIndex[a.Element]);
            w.WriteBoolean("canInherit", a.CanInherit);
            w.WriteBoolean("hasSkillFruit", a.HasSkillFruit);
            w.WriteNumber("power", a.Power);
            Bits("cooldownSeconds", a.CooldownSeconds);
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("elements");
        foreach (var e in db.Elements)
        {
            w.WriteStartObject();
            w.WriteString("name", e.Name);
            Localized("localizedNames", e.LocalizedNames);
            w.WriteString("internalName", e.InternalName);
            w.WriteEndObject();
        }
        w.WriteEndArray();

        // The weights as given; the solver crate already checks the odds derived from them.
        var m = db.BreedingMechanics;
        w.WriteStartObject("mechanics");
        w.WriteStartArray("ivInheritance"); foreach (var v in m.IVInheritanceWeights) w.WriteNumberValue(v); w.WriteEndArray();
        void Weights(string name, IReadOnlyDictionary<int, int> weights)
        {
            w.WriteStartArray(name);
            foreach (var (k, v) in weights) { w.WriteStartArray(); w.WriteNumberValue(k); w.WriteNumberValue(v); w.WriteEndArray(); }
            w.WriteEndArray();
        }
        Weights("passiveInheritance", m.PassiveInheritanceWeights);
        Weights("passiveRandom", m.PassiveRandomWeights);
        w.WriteEndObject();

        w.WriteStartArray("breeding");
        foreach (var r in breedingDb.Breeding)
        {
            w.WriteStartArray(); Gendered(r.Parent1); Gendered(r.Parent2); w.WriteNumberValue(palIndex[r.Child]); w.WriteEndArray();
        }
        w.WriteEndArray();

        // [a, b, [rows]] for every pair with rows, a then b in Pal order.
        w.WriteStartArray("breedingByParents");
        foreach (var a in pals)
        {
            if (!breedingDb.BreedingByParent.TryGetValue(a, out var byOther)) continue;
            foreach (var b in pals)
            {
                if (!byOther.TryGetValue(b, out var rows)) continue;
                w.WriteStartArray(); w.WriteNumberValue(palIndex[a]); w.WriteNumberValue(palIndex[b]);
                w.WriteStartArray(); foreach (var r in rows) w.WriteNumberValue(rowIndex[r]); w.WriteEndArray();
                w.WriteEndArray();
            }
        }
        w.WriteEndArray();

        // [child, [rows]] for every Pal.
        w.WriteStartArray("rowsByChild");
        foreach (var c in pals)
        {
            w.WriteStartArray(); w.WriteNumberValue(palIndex[c]);
            w.WriteStartArray(); foreach (var r in breedingDb.BreedingRowsByChild[c]) w.WriteNumberValue(rowIndex[r]); w.WriteEndArray();
            w.WriteEndArray();
        }
        w.WriteEndArray();

        // [child, [[parent, [others]]]] for every Pal, parents and others in C#'s order.
        w.WriteStartArray("parentsByChild");
        foreach (var c in pals)
        {
            w.WriteStartArray(); w.WriteNumberValue(palIndex[c]);
            w.WriteStartArray();
            if (breedingDb.BreedingByChild.TryGetValue(c, out var parents))
            {
                foreach (var (parent, others) in parents)
                {
                    w.WriteStartArray(); Gendered(parent);
                    w.WriteStartArray(); foreach (var o in others) Gendered(o); w.WriteEndArray();
                    w.WriteEndArray();
                }
            }
            w.WriteEndArray();
            w.WriteEndArray();
        }
        w.WriteEndArray();

        // [from, to, steps] for every pair, Pal order; steps null when the file leaves it out.
        w.WriteStartArray("minBreedingSteps");
        foreach (var a in pals)
            foreach (var b in pals)
            {
                w.WriteStartArray(); w.WriteNumberValue(palIndex[a]); w.WriteNumberValue(palIndex[b]);
                if (breedingDb.MinBreedingSteps.TryGetValue(a, out var row) && row.TryGetValue(b, out var n)) w.WriteNumberValue(n); else w.WriteNullValue();
                w.WriteEndArray();
            }
        w.WriteEndArray();

        // Lookups by name and ID, with the inputs, so the Rust test asks the same questions.
        // Each list covers every entry's own names in a few spellings, plus names that match
        // nothing. A lookup C# answers by throwing is written as null.
        w.WriteStartObject("lookups");

        static IEnumerable<string> Spellings(string s) => new[] { s, s.ToUpperInvariant(), s.ToLowerInvariant() }.Distinct();
        string[] nothing = ["", "Nope", "(Random)", "Any Attack", "__VIRT_RAND__", "Lamball "];

        w.WriteStartArray("palByInternalName");
        foreach (var input in pals.SelectMany(p => Spellings(p.InternalName)).Concat(nothing))
        {
            w.WriteStartArray(); w.WriteStringValue(input);
            Pal? found = null;
            try { found = input.InternalToPal(db); } catch (ArgumentException) { }
            if (found is null) w.WriteNullValue(); else w.WriteNumberValue(palIndex[found]);
            w.WriteEndArray();
        }
        w.WriteEndArray();

        w.WriteStartArray("palById");
        var ids = pals.SelectMany(p => new[] { p.Id, p.Id.InvertedVariant })
            .Concat([new PalId { PalDexNo = 0 }, new PalId { PalDexNo = 9999, IsVariant = true }]);
        foreach (var id in ids)
        {
            w.WriteStartArray(); w.WriteNumberValue(id.PalDexNo); w.WriteBooleanValue(id.IsVariant);
            Pal? found = null;
            try { found = id.ToPal(db); } catch (InvalidOperationException) { }
            if (found is null) w.WriteNullValue(); else w.WriteNumberValue(palIndex[found]);
            w.WriteEndArray();
        }
        w.WriteEndArray();

        void Lookups<T>(string name, IEnumerable<string> inputs, Func<string, T> lookup, Action<T> write)
        {
            w.WriteStartArray(name);
            foreach (var input in inputs.Concat(nothing))
            {
                w.WriteStartArray(); w.WriteStringValue(input); write(lookup(input)); w.WriteEndArray();
            }
            w.WriteEndArray();
        }

        Lookups("standardPassiveByName",
            db.PassiveSkills.SelectMany(p => Spellings(p.Name).Append(p.InternalName)),
            s => s.ToStandardPassive(db), PassiveRef);
        Lookups("standardPassiveByInternalName",
            db.PassiveSkills.SelectMany(p => Spellings(p.InternalName)),
            s => s.InternalToStandardPassive(db), PassiveRef);
        Lookups("attackByInternalName",
            db.ActiveSkills.SelectMany(a => Spellings(a.InternalName)),
            s => s.InternalToActive(db), AttackRef);
        Lookups("attackByName",
            db.ActiveSkills.SelectMany(a => Spellings(a.Name).Append(a.InternalName)),
            s => s.ToActive(db), AttackRef);
        Lookups("elementByInternalName",
            db.Elements.SelectMany(e => Spellings(e.InternalName)),
            s => s.ToElement(db), ElementRef);

        w.WriteEndObject();
        w.WriteEndObject();
    }
}
