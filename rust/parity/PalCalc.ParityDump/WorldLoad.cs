// load-world: every world folder under a folder (each folder with a Level.sav, or a Level.sav
// in parts), loaded with the same folder rules the save reader uses: Level.sav must be
// valid, LevelMeta.sav is read if it can be, the world's name falls back to the folder's,
// the players' files and Global Pal Storage (in the folder above) go to
// LevelSaveFile.ReadCharacterData with GameSettings.Defaults. For
// rust/crates/palcalc-savegame/tests/world_parity.rs, which builds the same JSON from the
// Rust crate.
//
// Each world also gets "raw": the containers, bases, and map objects as stored
// (ReadRawCharacterData), and "ms": how long the load took. A world that throws writes its
// error instead ("invalid" when Level.sav isn't valid). Floats are written as their bits,
// times as 100 ns steps since 1970 (UTC).
using System.Diagnostics;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.SaveReader;
using PalCalc.SaveReader.SaveFile;
using PalCalc.SaveReader.SaveFile.Support.Level;

static class WorldLoad
{
    public static void Write(Utf8JsonWriter w, string folder)
    {
        var root = Path.GetFullPath(folder);
        var worlds = Directory.EnumerateDirectories(root, "*", SearchOption.AllDirectories)
            .Prepend(root)
            .Where(d => Directory.EnumerateFiles(d).Any(f => IsLevelPart(Path.GetFileName(f))))
            .Select(d => (full: d, rel: d == root ? "." : Path.GetRelativePath(root, d).Replace('\\', '/')))
            .OrderBy(d => d.rel, StringComparer.Ordinal)
            .ToList();
        var db = PalDB.LoadEmbedded();
        w.WriteStartArray();
        foreach (var (full, rel) in worlds)
        {
            using var buffer = new MemoryStream();
            string? error = null;
            var clock = Stopwatch.StartNew();
            using (var fw = new Utf8JsonWriter(buffer))
            {
                try
                {
                    Load(fw, full, db, clock);
                }
                catch (Exception e)
                {
                    error = e is InvalidWorld ? "invalid" : $"{e.GetType().Name}: {e.Message}";
                }
            }
            w.WriteStartObject();
            w.WriteString("path", rel);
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

    class InvalidWorld : Exception { }

    // StandardSaveGame.MatchesPath for "Level.sav".
    static bool IsLevelPart(string name) =>
        name.StartsWith("Level") && Path.GetExtension(name) == ".sav" &&
        (Path.GetFileNameWithoutExtension(name) == "Level" ||
         "-_0123456789".Contains(Path.GetFileNameWithoutExtension(name)["Level".Length]));

    /// <summary>The Pals of one world folder, loaded as the app loads them (for SolverInput).</summary>
    public static List<PalInstance> Pals(string worldFolder, PalDB db)
    {
        using var game = new StandardSaveGame(worldFolder);
        if (!game.IsValid) throw new InvalidOperationException($"{worldFolder} isn't a valid world.");
        return ReadData(game, worldFolder, db).Pals;
    }

    /// <summary>Everything one world folder holds, loaded as the app loads it (for CsvDump).</summary>
    public static LevelSaveData Data(string worldFolder, PalDB db)
    {
        using var game = new StandardSaveGame(worldFolder);
        if (!game.IsValid) throw new InvalidOperationException($"{worldFolder} isn't a valid world.");
        return ReadData(game, worldFolder, db);
    }

    // The players' files and Global Pal Storage (in the folder above) go to ReadCharacterData.
    static LevelSaveData ReadData(StandardSaveGame game, string worldFolder, PalDB db)
    {
        var parent = Path.GetDirectoryName(worldFolder);
        GlobalPalStorageSaveFile? globalPalbox = null;
        if (!string.IsNullOrEmpty(parent))
        {
            var gpsPath = Path.Combine(parent, "GlobalPalStorage.sav");
            if (File.Exists(gpsPath))
                globalPalbox = new GlobalPalStorageSaveFile(new SingleFileSource(gpsPath));
        }
        return game.Level.ReadCharacterData(db, GameSettings.Defaults, game.Players, globalPalbox);
    }

    static void Load(Utf8JsonWriter w, string worldFolder, PalDB db, Stopwatch clock)
    {
        // As SaveLoadService.Load.
        using var game = new StandardSaveGame(worldFolder);
        if (!game.IsValid) throw new InvalidWorld();

        GameMeta? meta = null;
        if (game.LevelMeta.Exists)
        {
            try { meta = game.LevelMeta.ReadGameOptions(); }
            catch (Exception) { }
        }

        var data = ReadData(game, worldFolder, db);
        var worldName = string.IsNullOrWhiteSpace(meta?.WorldName) ? Path.GetFileName(worldFolder) : meta.WorldName;
        var lastModified = game.LastModified;
        var ms = clock.Elapsed.TotalMilliseconds;
        var raw = game.Level.ReadRawCharacterData();

        w.WriteStartObject();
        w.WriteString("worldName", worldName);
        w.WriteString("hostPlayerName", meta?.PlayerName);
        if (meta?.PlayerLevel is int level) w.WriteNumber("hostPlayerLevel", level);
        else w.WriteNull("hostPlayerLevel");
        if (meta is null) w.WriteNull("inGameDay");
        else w.WriteNumber("inGameDay", meta.InGameDay);
        w.WriteBoolean("isServerSave", meta?.IsServerSave ?? false);
        w.WriteNumber("lastModified", lastModified.ToUniversalTime().Ticks - DateTime.UnixEpoch.Ticks);

        w.WriteStartArray("players");
        foreach (var p in data.Players)
        {
            w.WriteStartObject();
            w.WriteString("playerId", p.PlayerId);
            w.WriteString("instanceId", p.InstanceId);
            w.WriteString("name", p.Name);
            w.WriteNumber("level", p.Level);
            w.WriteString("party", p.PartyContainerId);
            w.WriteString("palbox", p.PalboxContainerId);
            w.WriteString("dps", p.DimensionalPalStorageContainerId);
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("guilds");
        foreach (var g in data.Guilds)
        {
            w.WriteStartObject();
            w.WriteString("id", g.Id);
            w.WriteString("internalName", g.InternalName);
            w.WriteString("name", g.Name);
            w.WriteString("owner", g.OwnerId);
            w.WriteStartArray("members");
            foreach (var m in g.MemberIds) w.WriteStringValue(m);
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("pals");
        foreach (var p in data.Pals) SaveParts.WritePal(w, p);
        w.WriteEndArray();

        w.WriteStartArray("bases");
        foreach (var b in data.Bases)
        {
            w.WriteStartObject();
            w.WriteString("id", b.Id);
            w.WriteString("guild", b.OwnerGuildId);
            w.WriteString("container", b.Container?.Id);
            w.WriteStartArray("cages");
            foreach (var c in b.ViewingCages) w.WriteStringValue(c.Id);
            w.WriteEndArray();
            WriteVector(w, "position", b.Position.X, b.Position.Y, b.Position.Z);
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartArray("containers");
        foreach (var c in data.PalContainers)
        {
            w.WriteStartObject();
            w.WriteString("id", c.Id);
            w.WriteString("type", c.Type.ToString());
            w.WriteString("owner", c switch
            {
                PalboxPalContainer x => x.PlayerId,
                PlayerPartyContainer x => x.PlayerId,
                DimensionalPalStorageContainer x => x.PlayerId,
                GlobalPalStorageContainer x => x.PlayerId,
                BasePalContainer x => x.BaseId,
                ViewingCageContainer x => x.BaseId,
                _ => throw new InvalidOperationException(c.GetType().Name),
            });
            w.WriteEndObject();
        }
        w.WriteEndArray();

        w.WriteStartObject("raw");
        w.WriteNumber("characters", raw.Characters.Count);
        w.WriteStartArray("containers");
        foreach (var c in raw.ContainerContents)
        {
            w.WriteStartObject();
            w.WriteString("id", c.Id);
            w.WriteNumber("max", c.MaxEntries);
            w.WriteStartArray("slots");
            foreach (var s in c.Slots)
            {
                w.WriteStartArray();
                w.WriteStringValue(s.PalInstanceId is PalInstanceId id ? $"{id.PlayerUId}/{id.InstanceId}" : null);
                w.WriteNumberValue(s.SlotIndex);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteStartArray("bases");
        foreach (var b in raw.Bases)
        {
            w.WriteStartObject();
            w.WriteString("id", b.Id);
            WriteVector(w, "position", b.Position.x, b.Position.y, b.Position.z);
            w.WriteNumber("state", b.State);
            w.WriteString("group", b.OwnerGroupId.ToString());
            w.WriteString("mapObject", b.OwnerMapObjectInstanceId.ToString());
            w.WriteNumber("order", b.CurrentOrderType);
            w.WriteString("container", b.ContainerId.ToString());
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteStartArray("mapObjects");
        foreach (var m in raw.MapObjects)
        {
            w.WriteStartObject();
            w.WriteString("objectId", m.ObjectId);
            WriteVector(w, "location", m.WorldLocation.x, m.WorldLocation.y, m.WorldLocation.z);
            w.WriteString("instance", m.InstanceId.ToString());
            w.WriteString("concrete", m.ConcreteModelInstanceId.ToString());
            w.WriteString("base", m.OwnerBaseId.ToString());
            w.WriteString("group", m.OwnerGroupId.ToString());
            w.WriteString("builder", m.BuilderPlayerId.ToString());
            w.WriteNumber("hp", m.CurrentHP);
            w.WriteNumber("maxHp", m.MaxHP);
            w.WriteString("container", m.PalContainerId?.ToString());
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteEndObject();

        w.WriteNumber("ms", ms);
        w.WriteEndObject();
    }

    static void WriteVector(Utf8JsonWriter w, string name, double x, double y, double z)
    {
        w.WriteStartArray(name);
        w.WriteNumberValue(BitConverter.DoubleToInt64Bits(x));
        w.WriteNumberValue(BitConverter.DoubleToInt64Bits(y));
        w.WriteNumberValue(BitConverter.DoubleToInt64Bits(z));
        w.WriteEndArray();
    }
}
