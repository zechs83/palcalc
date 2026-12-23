// csv-export <world-folder> <coords.json> <out.json>, for
// rust/crates/palcalc-app/tests/csv_export_parity.rs.
//
// Writes {"csv": the original's "Export Save CSV" text for the world, "coords": [...]}.
// The export is copied from PalCalc.UI (which doesn't build on Linux): PalCSVExporter's
// columns, CSVExporter's layout, PalRefLocationViewModel's owner and location texts,
// CachedSaveGame's guild lookups, and MapCoordViewModel.DisplayCoordsText, all in English
// (en-US, whose list separator is a comma), with GameSettings.Defaults as the grid sizes.
// "coords" is DisplayCoordsText for each [x, y] world position in coords.json, to check
// the number formatting beyond the made-up worlds' few bases.
using System.Globalization;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.SaveReader.SaveFile;

static class CsvDump
{
    public static void Write(Utf8JsonWriter w, string worldFolder, string coordsPath)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        var db = PalDB.LoadEmbedded();
        var data = WorldLoad.Data(worldFolder, db);

        w.WriteStartObject();
        w.WriteString("csv", Export(data, db, GameSettings.Defaults));
        w.WriteStartArray("coords");
        using var coords = JsonDocument.Parse(File.ReadAllBytes(coordsPath));
        foreach (var c in coords.RootElement.EnumerateArray())
            w.WriteStringValue(CoordsText(new WorldCoord { X = c[0].GetDouble(), Y = c[1].GetDouble() }));
        w.WriteEndArray();
        w.WriteEndObject();
    }

    // MapCoordViewModel.DisplayCoordsText.
    static string CoordsText(WorldCoord coord)
    {
        var display = MapCoord.UIFromWorldCoord(coord);
        return $"{display.X:N0}, {display.Y:N0}";
    }

    static string Export(LevelSaveData data, PalDB db, GameSettings settings)
    {
        // CachedSaveGame.PlayersById, GuildsByPlayerId, GuildsByContainerId.
        var playersById = data.Players.ToDictionary(p => p.PlayerId);
        var guildsByPlayerId = data.Players.ToDictionary(p => p.PlayerId, p => data.Guilds.FirstOrDefault(g => g.MemberIds.Contains(p.PlayerId)));
        var guildsByContainerId = data.PalContainers?.ToDictionary(
            c => c.Id,
            c => c switch
            {
                PalboxPalContainer pbc => guildsByPlayerId.GetValueOrDefault(pbc.PlayerId),
                PlayerPartyContainer ppc => guildsByPlayerId.GetValueOrDefault(ppc.PlayerId),
                BasePalContainer bpc => data.Guilds.FirstOrDefault(g => g.Id == data.Bases.FirstOrDefault(b => b.Id == bpc.BaseId)?.OwnerGuildId),
                ViewingCageContainer vcc => data.Guilds.FirstOrDefault(g => g.Id == data.Bases.FirstOrDefault(b => b.Id == vcc.BaseId)?.OwnerGuildId),
                DimensionalPalStorageContainer dpsc => guildsByPlayerId.GetValueOrDefault(dpsc.PlayerId),
                _ => null
            }
        );

        // PalRefLocationViewModel: LocationOwner (null for none) and LocationCoordDescription.
        string? Owner(PalInstance pal)
        {
            var loc = pal.Location;
            if (loc.Type == LocationType.Custom || loc.Type == LocationType.GlobalPalStorage) return null;
            var ownerLookupId = pal.OwnerPlayerId;
            if (loc.Type == LocationType.DimensionalPalStorage)
            {
                var holderId = data.PalContainers
                    ?.OfType<DimensionalPalStorageContainer>()
                    .FirstOrDefault(c => c.Id == loc.ContainerId)?.PlayerId;
                if (holderId != null) ownerLookupId = holderId;
            }
            var ownerName = playersById.GetValueOrDefault(ownerLookupId)?.Name ?? "Unknown Player";
            var guildFromDirect = loc.ContainerId == null ? null : guildsByContainerId?.GetValueOrDefault(loc.ContainerId);
            var guildFromPlayer = guildsByPlayerId.GetValueOrDefault(pal.OwnerPlayerId);
            var ownerGuild = guildFromDirect ?? guildFromPlayer;
            var isGuildOwner = (loc.Type == LocationType.Base || loc.Type == LocationType.ViewingCage) && ownerGuild?.MemberIds?.Count > 1;
            if (isGuildOwner) return ownerGuild!.Name ?? "Unknown Guild";
            return ownerName;
        }

        string Location(PalInstance pal)
        {
            var loc = pal.Location;
            var c = loc.Type == LocationType.Custom ? null : PalDisplayCoord.FromLocation(settings, loc);
            return loc.Type switch
            {
                LocationType.PlayerParty => $"Party, slot {loc.Index + 1}",
                LocationType.Custom => $"{loc.ContainerId} (custom)",
                LocationType.Base => $"A base, slot ({c!.X},{c.Y})",
                LocationType.Palbox => $"Palbox, tab {c!.Tab!.Value} at ({c.X},{c.Y})",
                LocationType.ViewingCage => $"Viewing cage at ({c!.X},{c.Y})",
                LocationType.DimensionalPalStorage => $"Dim. storage, tab {c!.Tab} at ({c.X},{c.Y})",
                LocationType.GlobalPalStorage => $"Global palbox, tab {c!.Tab} at ({c.X},{c.Y})",
                _ => throw new NotImplementedException(),
            };
        }

        string? MapCoords(PalInstance pal)
        {
            var loc = pal.Location;
            BaseInstance? sourceBase = loc.Type switch
            {
                LocationType.Base => data.Bases?.FirstOrDefault(b => b.Container?.Id == loc.ContainerId),
                LocationType.ViewingCage => data.Bases?.FirstOrDefault(b => b.ViewingCages.Any(c => c.Id == loc.ContainerId)),
                _ => null,
            };
            return sourceBase?.Position == null ? null : CoordsText(sourceBase.Position);
        }

        string Gender(PalGender g) => g switch
        {
            PalGender.FEMALE => "Female",
            PalGender.MALE => "Male",
            PalGender.WILDCARD => "Any Gender",
            PalGender.OPPOSITE_WILDCARD => "Opposite Gender",
            PalGender.NONE => "No Gender",
            _ => throw new NotImplementedException()
        };

        // PassiveSkillViewModel and ActiveSkillViewModel names in English.
        string PassiveName(PassiveSkill p) => p switch
        {
            RandomPassiveSkill => "(Random)",
            UnrecognizedPassiveSkill => $"{p.InternalName} (Unrecognized)",
            _ => p.LocalizedNames?.GetValueOrElse("en", p.Name) ?? p.InternalName,
        };
        string AttackName(ActiveSkill a) => a is UnrecognizedActiveSkill or RandomActiveSkill
            ? a.Name
            : a.LocalizedNames.GetValueOrElse("en", a.Name);

        var rows = data.Pals.Select(pal => (
            Simple: new[]
            {
                pal.Pal.LocalizedNames.GetValueOrElse("en", pal.Pal.Name),
                Gender(pal.Gender),
                pal.Level.ToString(),
                Owner(pal) is string o ? $"Owned by {o}" : "",
                Location(pal),
                MapCoords(pal) ?? "",
                pal.IV_HP.ToString(),
                pal.IV_Shot.ToString(),
                pal.IV_Defense.ToString(),
            },
            Passives: pal.PassiveSkills.Select(PassiveName).ToList(),
            Attacks: pal.AvailableActiveSkills(db).Select(AttackName).ToList()
        )).ToList();

        // CSVExporter.Export. The original throws when no Pal has a passive (or an attack);
        // like the Rust side, this keeps one column then.
        var maxPassives = Math.Max(1, rows.Select(r => r.Passives.Count).DefaultIfEmpty(0).Max());
        var maxAttacks = Math.Max(1, rows.Select(r => r.Attacks.Count).DefaultIfEmpty(0).Max());
        var separator = CultureInfo.CurrentUICulture.TextInfo.ListSeparator.Trim();
        var header = new List<string> { "Pal", "Gender", "Level", "Owner", "Location", "Map Coords", "HP", "ATK", "DEF", "Passive Skills" };
        header.AddRange(Enumerable.Repeat("", maxPassives - 1));
        header.Add("Attack Skills");
        header.AddRange(Enumerable.Repeat("", maxAttacks - 1));
        var lines = new List<string> { string.Join(separator, header) };

        static string Quote(string p) => $"\"{p.Replace("\"", "\"\"")}\"";
        foreach (var r in rows)
        {
            var parts = new List<string>();
            parts.AddRange(r.Simple.Select(Quote));
            parts.AddRange(r.Passives.Select(Quote));
            parts.AddRange(Enumerable.Repeat("", maxPassives - r.Passives.Count));
            parts.AddRange(r.Attacks.Select(Quote));
            parts.AddRange(Enumerable.Repeat("", maxAttacks - r.Attacks.Count));
            lines.Add(string.Join(separator, parts));
        }
        return string.Join(Environment.NewLine, lines);
    }
}
