// save-parts: what PalCalc.SaveReader's SaveFile classes read from each .sav file under a
// folder, for rust/crates/palcalc-savegame/tests/csharp_parity.rs, which builds the same
// JSON from the Rust crate. Files are picked by name:
//
//   LevelMeta.sav           LevelMetaSaveFile.ReadGameOptions
//   GlobalPalStorage.sav    GlobalPalStorageSaveFile: the raw characters and ReadPals
//   Players/*_dps.sav       PlayersDpsSaveFile: the raw characters and ReadPals
//   Players/*.sav           PlayersSaveFile.ReadPlayerContent
//   Level.sav               the world's raw characters (only the character visitor, so a
//                           problem elsewhere in the world doesn't hide them), and each
//                           non-player one as a Palbox Pal (ToPalInstance)
//
// Other files are left out. A file that throws writes its error instead. IDs are written like
// Guid.ToString(), passives and attacks by internal name ("?" in front for unrecognized
// ones), Pals by internal name.

using System.Text.Json;
using PalCalc.Model;
using PalCalc.SaveReader;
using PalCalc.SaveReader.FArchive;
using PalCalc.SaveReader.SaveFile;
using PalCalc.SaveReader.SaveFile.Support.Level;

static class SaveParts
{
    // Containers IDs given to the storage files, the same in the Rust test.
    const string DpsContainer = "DPS-CONTAINER";
    const string GpsContainer = "GPS-CONTAINER";

    public static void Write(Utf8JsonWriter w, string folder)
    {
        var root = Path.GetFullPath(folder);
        var files = Directory.EnumerateFiles(root, "*.sav", SearchOption.AllDirectories)
            .Select(f => (full: f, rel: Path.GetRelativePath(root, f).Replace('\\', '/')))
            .Where(f => Kind(f.rel) != null)
            .OrderBy(f => f.rel, StringComparer.Ordinal)
            .ToList();
        var db = PalDB.LoadEmbedded();

        w.WriteStartArray();
        foreach (var (full, rel) in files)
        {
            var kind = Kind(rel)!;
            // Each file is read whole before writing, so a failure doesn't leave half an
            // object behind.
            using var buffer = new MemoryStream();
            string? error = null;
            using (var fw = new Utf8JsonWriter(buffer))
            {
                try
                {
                    WriteFile(fw, kind, full, db);
                }
                catch (Exception e)
                {
                    error = $"{e.GetType().Name}: {e.Message}";
                }
            }

            w.WriteStartObject();
            w.WriteString("path", rel);
            w.WriteString("kind", kind);
            if (error != null)
            {
                w.WriteString("error", error);
            }
            else
            {
                w.WritePropertyName("value");
                using var doc = JsonDocument.Parse(buffer.ToArray());
                doc.RootElement.WriteTo(w);
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static string? Kind(string rel)
    {
        var name = rel.Split('/').Last();
        var inPlayers = rel.Split('/').Reverse().Skip(1).FirstOrDefault() == "Players";
        if (name == "LevelMeta.sav") return "level-meta";
        if (name == "GlobalPalStorage.sav") return "global-storage";
        if (inPlayers && name.EndsWith("_dps.sav")) return "dps";
        if (inPlayers) return "player";
        if (name == "Level.sav") return "world";
        return null;
    }

    static void WriteFile(Utf8JsonWriter w, string kind, string full, PalDB db)
    {
        var source = new SingleFileSource(full);
        switch (kind)
        {
            case "level-meta":
                {
                    var meta = new LevelMetaSaveFile(source).ReadGameOptions();
                    w.WriteStartObject();
                    w.WriteString("worldName", meta.WorldName);
                    w.WriteNumber("inGameDay", meta.InGameDay);
                    w.WriteBoolean("isServerSave", meta.IsServerSave);
                    w.WriteString("playerName", meta.PlayerName);
                    if (meta.PlayerLevel is int level) w.WriteNumber("playerLevel", level);
                    else w.WriteNull("playerLevel");
                    w.WriteEndObject();
                    break;
                }

            case "player":
                {
                    var player = new PlayersSaveFile(source, null).ReadPlayerContent();
                    if (player == null)
                    {
                        w.WriteNullValue();
                        break;
                    }
                    w.WriteStartObject();
                    w.WriteString("playerId", player.PlayerId);
                    w.WriteString("instanceId", player.InstanceId);
                    w.WriteString("partyContainerId", player.PartyContainerId);
                    w.WriteString("palboxContainerId", player.PalboxContainerId);
                    w.WriteEndObject();
                    break;
                }

            case "dps":
                {
                    var file = new PlayersDpsSaveFile(source);
                    var raw = file.ReadRawCharacters();
                    var pals = file.ReadPals(DpsContainer).Pals;
                    WriteStorage(w, raw, pals);
                    break;
                }

            case "global-storage":
                {
                    var file = new GlobalPalStorageSaveFile(source);
                    var raw = file.ReadRawCharacters();
                    var pals = file.ReadPals(GpsContainer).Pals;
                    WriteStorage(w, raw, pals);
                    break;
                }

            case "world":
                {
                    // WorldSaveData_CharacterInstanceVisitor is internal to PalCalc.SaveReader.
                    var type = typeof(LevelSaveFile).Assembly.GetType(
                        "PalCalc.SaveReader.SaveFile.Support.Level.WorldSaveData_CharacterInstanceVisitor", throwOnError: true)!;
                    var visitor = (IVisitor)Activator.CreateInstance(type, nonPublic: true)!;
                    new LevelSaveFile(source).ParseGvas(visitor);
                    var raw = (List<GvasCharacterInstance>)type.GetField("Result")!.GetValue(visitor)!;

                    w.WriteStartObject();
                    w.WriteStartArray("characters");
                    foreach (var c in raw) WriteRaw(w, c);
                    w.WriteEndArray();
                    w.WriteStartArray("pals");
                    foreach (var c in raw.Where(c => !c.IsPlayer))
                    {
                        var pal = c.ToPalInstance(db, LocationType.Palbox);
                        if (pal == null) w.WriteNullValue();
                        else WritePal(w, pal);
                    }
                    w.WriteEndArray();
                    w.WriteEndObject();
                    break;
                }
        }
    }

    static void WriteStorage(Utf8JsonWriter w, List<GvasCharacterInstance> raw, List<PalInstance> pals)
    {
        w.WriteStartObject();
        w.WriteStartArray("characters");
        foreach (var c in raw) WriteRaw(w, c);
        w.WriteEndArray();
        w.WriteStartArray("pals");
        foreach (var p in pals) WritePal(w, p);
        w.WriteEndArray();
        w.WriteEndObject();
    }

    static void WriteNumberOrNull(Utf8JsonWriter w, string name, int? value)
    {
        if (value is int v) w.WriteNumber(name, v);
        else w.WriteNull(name);
    }

    static void WriteStrings(Utf8JsonWriter w, string name, IEnumerable<string>? values)
    {
        if (values == null)
        {
            w.WriteNull(name);
            return;
        }
        w.WriteStartArray(name);
        foreach (var v in values) w.WriteStringValue(v);
        w.WriteEndArray();
    }

    static void WriteRaw(Utf8JsonWriter w, GvasCharacterInstance c)
    {
        w.WriteStartObject();
        w.WriteString("id", $"{c.PalInstanceId.PlayerUId}/{c.PalInstanceId.InstanceId}");
        w.WriteString("nickname", c.NickName);
        w.WriteNumber("level", c.Level);
        w.WriteBoolean("isPlayer", c.IsPlayer);
        w.WriteString("owner", c.OwnerPlayerId?.ToString());
        WriteStrings(w, "oldOwners", c.OldOwnerPlayerIds?.Select(g => g.ToString()));
        w.WriteString("characterId", c.CharacterId);
        w.WriteString("container", c.ContainerId?.ToString());
        w.WriteNumber("slot", c.SlotIndex);
        w.WriteString("gender", c.Gender);
        WriteNumberOrNull(w, "talentHp", c.TalentHp);
        WriteNumberOrNull(w, "talentShot", c.TalentShot);
        WriteNumberOrNull(w, "talentMelee", c.TalentMelee);
        WriteNumberOrNull(w, "talentDefense", c.TalentDefense);
        w.WriteBoolean("expedition", c.ExpeditionMapObjectId != null);
        WriteNumberOrNull(w, "rank", c.Rank);
        WriteStrings(w, "passives", c.PassiveSkills);
        WriteStrings(w, "attacks", c.ActiveSkills);
        WriteStrings(w, "equipped", c.EquippedActiveSkills);
        w.WriteEndObject();
    }

    static string Passive(PassiveSkill p) => p is UnrecognizedPassiveSkill ? "?" + p.InternalName : p.InternalName;
    static string Attack(ActiveSkill a) => a is UnrecognizedActiveSkill ? "?" + a.InternalName : a.InternalName;

    internal static void WritePal(Utf8JsonWriter w, PalInstance p)
    {
        w.WriteStartObject();
        w.WriteString("id", p.PalInstanceId is PalInstanceId id ? $"{id.PlayerUId}/{id.InstanceId}" : null);
        w.WriteString("external", p.ExternalStorageContainerId);
        w.WriteString("nickname", p.NickName);
        w.WriteNumber("level", p.Level);
        w.WriteString("owner", p.OwnerPlayerId);
        w.WriteString("pal", p.Pal.InternalName);
        w.WriteStartArray("location");
        w.WriteStringValue(p.Location.ContainerId);
        w.WriteStringValue(p.Location.Type.ToString());
        w.WriteNumberValue(p.Location.Index);
        w.WriteEndArray();
        w.WriteString("gender", p.Gender.ToString());
        WriteStrings(w, "passives", p.PassiveSkills.Select(Passive));
        w.WriteNumber("rank", p.Rank);
        WriteStrings(w, "attacks", p.ActiveSkills.Select(Attack));
        WriteStrings(w, "equipped", p.EquippedActiveSkills.Select(Attack));
        w.WriteBoolean("expedition", p.IsOnExpedition);
        w.WriteStartArray("ivs");
        w.WriteNumberValue(p.IV_HP);
        w.WriteNumberValue(p.IV_Shot);
        w.WriteNumberValue(p.IV_Defense);
        w.WriteNumberValue(p.IV_Melee);
        w.WriteEndArray();
        w.WriteEndObject();
    }
}
