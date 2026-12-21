// sources <cases.json> <out.json>: the Filters rules (SourcePalFilter) and the owner shown
// beside each Pal (PalOwnerFormatter), for rust/crates/palcalc-app/tests/sources_parity.rs.
//
// Each case gives a world, one of:
//   "folder": a world folder, loaded as the app loads it (SaveLoadService);
//   "world":  { players, guilds, bases, containers, pals } made up by the test;
//   neither:  no save loaded;
// and "filters": [{ "all", "players", "guilds", "boxes": [palbox, party, base, cages,
// dps, gps, custom, expedition] }]. For each case this writes "owners" (one per Pal) and,
// for each filter, "included" (places in the Pal list), "counts" (per location type),
// "expedition", and "guildOrPlayer" (one per Pal); or "error" when the world won't load.
using System.Text.Json;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

static class Sources
{
    static readonly LocationType[] Types =
    [
        LocationType.PlayerParty, LocationType.Palbox, LocationType.Base, LocationType.ViewingCage,
        LocationType.Custom, LocationType.DimensionalPalStorage, LocationType.GlobalPalStorage,
    ];

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        var db = PalDB.LoadEmbedded();
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            w.WriteStartObject();
            LoadedSave? save = null;
            if (c.TryGetProperty("folder", out var folder))
            {
                try
                {
                    save = new SaveLoadService().Load(folder.GetString()!);
                }
                catch (Exception ex)
                {
                    w.WriteString("error", ex.GetType().Name);
                    w.WriteEndObject();
                    continue;
                }
            }
            else if (c.TryGetProperty("world", out var world))
            {
                save = MakeWorld(world, db);
            }

            var pals = save?.Pals ?? [];
            w.WriteStartArray("owners");
            foreach (var pal in pals)
                w.WriteStringValue(PalOwnerFormatter.Format(pal, save));
            w.WriteEndArray();

            w.WriteStartArray("filters");
            foreach (var f in c.GetProperty("filters").EnumerateArray())
            {
                var selection = Selection(f);
                w.WriteStartObject();
                var included = SourcePalFilter.Apply(save, selection);
                w.WriteStartArray("included");
                foreach (var pal in included)
                    w.WriteNumberValue(IndexOf(pals, pal));
                w.WriteEndArray();
                w.WriteStartArray("counts");
                foreach (var type in Types)
                    w.WriteNumberValue(SourcePalFilter.CountIn(save, selection, type));
                w.WriteEndArray();
                w.WriteNumber("expedition", SourcePalFilter.CountExpedition(save, selection));
                w.WriteStartArray("guildOrPlayer");
                foreach (var pal in pals)
                    w.WriteBooleanValue(SourcePalFilter.MatchesGuildOrPlayer(save, pal, selection));
                w.WriteEndArray();
                w.WriteEndObject();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static int IndexOf(IReadOnlyList<PalInstance> pals, PalInstance pal)
    {
        for (var i = 0; i < pals.Count; i++)
        {
            if (ReferenceEquals(pals[i], pal))
                return i;
        }
        return -1;
    }

    static SourceFilterSelection Selection(JsonElement f)
    {
        var boxes = f.GetProperty("boxes").EnumerateArray().Select(b => b.GetBoolean()).ToArray();
        return new SourceFilterSelection
        {
            IncludeAllPlayers = f.GetProperty("all").GetBoolean(),
            SelectedPlayerIds = Strings(f.GetProperty("players")),
            FullySelectedGuildIds = Strings(f.GetProperty("guilds")),
            IncludePalboxPals = boxes[0],
            IncludePartyPals = boxes[1],
            IncludeBasePals = boxes[2],
            IncludeCagedPals = boxes[3],
            IncludeDimensionalStoragePals = boxes[4],
            IncludeGlobalStoragePals = boxes[5],
            IncludeCustomPals = boxes[6],
            IncludeExpeditionPals = boxes[7],
        };
    }

    static List<string> Strings(JsonElement list) =>
        list.EnumerateArray().Select(s => s.GetString()!).ToList();

    static string? Text(JsonElement e, string name) =>
        e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

    internal static LoadedSave MakeWorld(JsonElement world, PalDB db, string folder = "made-up") => new()
    {
        WorldFolder = folder,
        WorldName = "Made up",
        Players = world.GetProperty("players").EnumerateArray().Select(p => new PlayerInstance
        {
            PlayerId = Text(p, "playerId")!,
            InstanceId = Text(p, "playerId")!,
            Name = Text(p, "name")!,
            DimensionalPalStorageContainerId = Text(p, "dps"),
        }).ToList(),
        Guilds = world.GetProperty("guilds").EnumerateArray().Select(g => new GuildInstance
        {
            Id = Text(g, "id")!,
            InternalName = Text(g, "internalName")!,
            Name = Text(g, "name"),
            OwnerId = "",
            MemberIds = Strings(g.GetProperty("members")),
        }).ToList(),
        Bases = world.GetProperty("bases").EnumerateArray().Select(b => new BaseInstance
        {
            Id = Text(b, "id")!,
            OwnerGuildId = Text(b, "ownerGuildId")!,
            Container = Text(b, "container") is string id ? new BasePalContainer { Id = id, BaseId = Text(b, "id")! } : null!,
            ViewingCages = Strings(b.GetProperty("cages"))
                .Select(id => new ViewingCageContainer { Id = id, BaseId = Text(b, "id")! })
                .ToList(),
        }).ToList(),
        PalContainers = world.GetProperty("containers").EnumerateArray().Select(Container).ToList(),
        Pals = world.GetProperty("pals").EnumerateArray().Select(p => new PalInstance
        {
            Pal = db.Pals.First(),
            Gender = PalGender.MALE,
            PassiveSkills = [],
            ActiveSkills = [],
            EquippedActiveSkills = [],
            OwnerPlayerId = Text(p, "owner"),
            IsOnExpedition = p.GetProperty("expedition").GetBoolean(),
            Location = new PalLocation
            {
                Type = Enum.Parse<LocationType>(Text(p, "type")!),
                ContainerId = Text(p, "container")!,
            },
        }).ToList(),
    };

    static IPalContainer Container(JsonElement c)
    {
        var id = Text(c, "id")!;
        var owner = Text(c, "owner")!;
        return Text(c, "kind") switch
        {
            "Base" => new BasePalContainer { Id = id, BaseId = owner },
            "ViewingCage" => new ViewingCageContainer { Id = id, BaseId = owner },
            "PlayerParty" => new PlayerPartyContainer { Id = id, PlayerId = owner },
            "Palbox" => new PalboxPalContainer { Id = id, PlayerId = owner },
            "DimensionalPalStorage" => new DimensionalPalStorageContainer { Id = id, PlayerId = owner },
            _ => new GlobalPalStorageContainer { Id = id, PlayerId = owner },
        };
    }
}
