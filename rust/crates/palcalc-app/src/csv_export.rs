//! "Export Save CSV": every Pal in a save as one spreadsheet row, as the original writes it
//! (PalCalc.UI `PalCSVExporter`, `CSVExporter`, and the location texts of
//! `PalRefLocationViewModel`). Checked against a copy of the original in
//! `tests/csv_export_parity.rs`.
//!
//! Columns: Pal, Gender, Level, Owner, Location, Map Coords, HP, ATK, DEF, then one
//! "Passive Skills" column per passive and one "Attack Skills" column per attack of the Pal
//! with the most (the rest of those headers are blank). Values are quoted; padding cells
//! are empty. Two differences: the original crashes on a save where no Pal has a passive
//! (or an attack), and Rusty PalCalc writes one empty column instead; and the original
//! separates values with the system's list separator, while Rusty PalCalc always uses a
//! comma (what the original writes in English).

use palcalc_data::{AttackRef, GameData, Gender, Localized, PassiveRef};
use palcalc_savegame::{ContainerKind, LocationType, PalInstance, WorldContents};

use crate::location::{Grids, format_tree_location};

/// The file name the save dialog suggests.
pub const DEFAULT_FILE_NAME: &str = "Pals.csv";

const HEADERS: [&str; 9] = [
    "Pal",
    "Gender",
    "Level",
    "Owner",
    "Location",
    "Map Coords",
    "HP",
    "ATK",
    "DEF",
];

/// The whole file. `newline` ends lines (the original uses the system's: "\r\n" on
/// Windows, "\n" elsewhere; see [`NEWLINE`]). No line break after the last row.
pub fn export(world: &WorldContents, db: &GameData, grids: &Grids, newline: &str) -> String {
    let rows: Vec<Row> = world
        .pals
        .iter()
        .map(|p| row(world, db, grids, p))
        .collect();
    let passive_cols = rows
        .iter()
        .map(|r| r.passives.len())
        .max()
        .unwrap_or(0)
        .max(1);
    let attack_cols = rows
        .iter()
        .map(|r| r.attacks.len())
        .max()
        .unwrap_or(0)
        .max(1);

    let mut header: Vec<String> = HEADERS.iter().map(|h| (*h).to_owned()).collect();
    header.push("Passive Skills".into());
    header.extend(std::iter::repeat_n(String::new(), passive_cols - 1));
    header.push("Attack Skills".into());
    header.extend(std::iter::repeat_n(String::new(), attack_cols - 1));

    let mut lines = vec![header.join(",")];
    for r in &rows {
        let mut cells: Vec<String> = r.simple.iter().map(|v| quote(v)).collect();
        padded(&mut cells, &r.passives, passive_cols);
        padded(&mut cells, &r.attacks, attack_cols);
        lines.push(cells.join(","));
    }
    lines.join(newline)
}

/// The note after a file was written. (The original says nothing.)
pub fn done_note(count: usize, path: &std::path::Path) -> String {
    let pals = if count == 1 { "Pal" } else { "Pals" };
    format!("Exported {count} {pals} to {}.", path.display())
}

/// The line break the original writes on this system (.NET `Environment.NewLine`).
pub const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

struct Row {
    /// Pal, Gender, Level, Owner, Location, Map Coords, HP, ATK, DEF.
    simple: [String; 9],
    passives: Vec<String>,
    attacks: Vec<String>,
}

fn padded(cells: &mut Vec<String>, values: &[String], width: usize) {
    cells.extend(values.iter().map(|v| quote(v)));
    cells.extend(std::iter::repeat_n(String::new(), width - values.len()));
}

/// A value in quotes, with quotes inside doubled.
fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn row(world: &WorldContents, db: &GameData, grids: &Grids, p: &PalInstance) -> Row {
    let info = db.pal(p.pal);
    Row {
        simple: [
            english(&info.localized_names, &info.name),
            gender_label(p.gender).to_owned(),
            p.level.to_string(),
            owner_text(world, p)
                .map(|o| format!("Owned by {o}"))
                .unwrap_or_default(),
            location_text(p, grids),
            map_coords(world, p).unwrap_or_default(),
            p.iv_hp.to_string(),
            p.iv_shot.to_string(),
            p.iv_defense.to_string(),
        ],
        passives: p.passives.iter().map(|s| passive_name(db, s)).collect(),
        attacks: available_attacks(db, p)
            .iter()
            .map(|a| attack_name(db, a))
            .collect(),
    }
}

/// The English name, else the data's name (C# `LocalizedNames.GetValueOrElse("en", Name)`).
fn english(names: &Option<Localized>, name: &str) -> String {
    names
        .as_ref()
        .and_then(|n| n.get("en"))
        .unwrap_or(name)
        .to_owned()
}

fn passive_name(db: &GameData, passive: &PassiveRef) -> String {
    match passive {
        PassiveRef::Known(i) => {
            let s = db.passive(*i);
            english(&s.localized_names, &s.name)
        }
        // C# LC_TRAIT_LABEL_UNRECOGNIZED and the random passive's label.
        PassiveRef::Unrecognized(name) => format!("{name} (Unrecognized)"),
        PassiveRef::Random => "(Random)".into(),
    }
}

fn attack_name(db: &GameData, attack: &AttackRef) -> String {
    match attack {
        AttackRef::Known(i) => {
            let a = db.attack(*i);
            english(&a.localized_names, &a.name)
        }
        // C# `UnrecognizedActiveSkill` and `RandomActiveSkill` names.
        AttackRef::Unrecognized(name) => format!("'{name}' (unrecognized)"),
        AttackRef::Random => "Any Attack".into(),
    }
}

/// C# `PalInstance.AvailableActiveSkills`: its attacks, then the ones its level has
/// learned, each once (`Union`).
fn available_attacks(db: &GameData, p: &PalInstance) -> Vec<AttackRef> {
    let mut list: Vec<AttackRef> = Vec::new();
    let leveled = db
        .pal(p.pal)
        .attack_leveling
        .iter()
        .filter(|e| e.level <= p.level)
        .map(|e| db.attack_by_internal_name(&e.attack_internal_id));
    for a in p.attacks.iter().cloned().chain(leveled) {
        if !list.contains(&a) {
            list.push(a);
        }
    }
    list
}

/// C# `PalGender.Label()` in English.
fn gender_label(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => "Male",
        Gender::Female => "Female",
        Gender::Wildcard => "Any Gender",
        Gender::OppositeWildcard => "Opposite Gender",
        Gender::None => "No Gender",
    }
}

/// C# `PalRefLocationViewModel.LocationCoordDescription`: the tree's wording, except for
/// custom containers.
fn location_text(p: &PalInstance, grids: &Grids) -> String {
    match p.location.location_type {
        LocationType::Custom => format!("{} (custom)", p.location.container_id),
        _ => format_tree_location(&p.location, grids),
    }
}

/// C# `PalRefLocationViewModel.LocationOwner`: who to name after "Owned by", or none (Global
/// Pal Storage and custom containers). In Dimensional Pal Storage it's whoever holds the
/// storage; at a base or viewing cage of a guild with more than one member, the guild.
fn owner_text(world: &WorldContents, p: &PalInstance) -> Option<String> {
    let kind = p.location.location_type;
    if matches!(kind, LocationType::Custom | LocationType::GlobalPalStorage) {
        return None;
    }
    let owner_id = p.owner_player_id.as_deref();
    let mut lookup_id = owner_id;
    if kind == LocationType::DimensionalPalStorage
        && let Some(holder) = world.containers.iter().find_map(|c| match &c.kind {
            ContainerKind::DimensionalPalStorage { player_id }
                if c.id == p.location.container_id =>
            {
                Some(player_id.as_str())
            }
            _ => None,
        })
    {
        lookup_id = Some(holder);
    }
    let owner_name = lookup_id
        .and_then(|id| world.players.iter().find(|pl| pl.player_id == id))
        .map(|pl| pl.name.clone())
        .unwrap_or_else(|| "Unknown Player".into());

    let guild = guild_of_container(world, &p.location.container_id)
        .or_else(|| owner_id.and_then(|id| guild_of_player(world, id)));
    let shared_place = matches!(kind, LocationType::Base | LocationType::ViewingCage);
    match guild {
        Some(g) if shared_place && g.member_ids.len() > 1 => {
            Some(g.name.clone().unwrap_or_else(|| "Unknown Guild".into()))
        }
        _ => Some(owner_name),
    }
}

/// C# `CachedSaveGame.GuildsByPlayerId`: the first guild listing the player, if the player
/// is in the save.
fn guild_of_player<'a>(
    world: &'a WorldContents,
    player_id: &str,
) -> Option<&'a palcalc_savegame::GuildInstance> {
    world.players.iter().find(|p| p.player_id == player_id)?;
    world
        .guilds
        .iter()
        .find(|g| g.member_ids.iter().any(|m| m == player_id))
}

/// C# `CachedSaveGame.GuildsByContainerId`: the guild of the container's player, or of its
/// base's owner guild. Global Pal Storage has none.
fn guild_of_container<'a>(
    world: &'a WorldContents,
    container_id: &str,
) -> Option<&'a palcalc_savegame::GuildInstance> {
    let container = world.containers.iter().find(|c| c.id == container_id)?;
    let base_guild = |base_id: Option<&str>| {
        let base = world.bases.iter().find(|b| b.id.as_deref() == base_id)?;
        world.guilds.iter().find(|g| g.id == base.owner_guild_id)
    };
    match &container.kind {
        ContainerKind::Palbox { player_id }
        | ContainerKind::PlayerParty { player_id }
        | ContainerKind::DimensionalPalStorage { player_id } => guild_of_player(world, player_id),
        ContainerKind::Base { base_id } => base_guild(base_id.as_deref()),
        ContainerKind::ViewingCage { base_id } => base_guild(Some(base_id)),
        ContainerKind::GlobalPalStorage { .. } => None,
    }
}

/// The map position of the Pal's base, for Pals at a base or in its viewing cage, as the
/// in-game map labels it (C# `MapCoord.UIFromWorldCoord`, `DisplayCoordsText`).
fn map_coords(world: &WorldContents, p: &PalInstance) -> Option<String> {
    let id = &p.location.container_id;
    let base = match p.location.location_type {
        LocationType::Base => world
            .bases
            .iter()
            .find(|b| b.container_id.as_ref() == Some(id)),
        LocationType::ViewingCage => world.bases.iter().find(|b| b.viewing_cage_ids.contains(id)),
        _ => None,
    }?;
    Some(map_coord_text(base.position.x, base.position.y))
}

/// "X, Y" on the in-game map for a world position, each as .NET `N0` writes it.
pub fn map_coord_text(world_x: f64, world_y: f64) -> String {
    let x = (world_y - 158000.0) / 459.0;
    let y = (world_x + 123888.0) / 459.0;
    format!("{}, {}", n0(x), n0(y))
}

/// .NET `ToString("N0")` in US English: rounded half to even (0.5 is "0", 2.5 is "2"),
/// commas between thousands, and "-0" for a small negative number.
fn n0(value: f64) -> String {
    let rounded = value.round_ties_even();
    let digits = format!("{}", rounded.abs() as u64);
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    if value < 0.0 {
        format!("-{grouped}")
    } else {
        grouped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_doubles_quotes() {
        assert_eq!(quote("Ace"), "\"Ace\"");
        assert_eq!(quote("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(quote(""), "\"\"");
    }

    #[test]
    fn done_note_counts_pals() {
        let path = std::path::Path::new("Pals.csv");
        assert_eq!(done_note(1, path), "Exported 1 Pal to Pals.csv.");
        assert_eq!(done_note(18, path), "Exported 18 Pals to Pals.csv.");
    }

    #[test]
    fn numbers_like_dotnet() {
        assert_eq!(n0(0.0), "0");
        assert_eq!(n0(0.5), "0");
        assert_eq!(n0(1.5), "2");
        assert_eq!(n0(2.5), "2");
        assert_eq!(n0(1234.5), "1,234");
        assert_eq!(n0(-1235.5), "-1,236");
        assert_eq!(n0(999.4), "999");
        assert_eq!(n0(-0.3), "-0");
        assert_eq!(n0(1_234_567.0), "1,234,567");
    }

    /// Gender, stats, passives, and unknown skills, which the made-up worlds of
    /// `tests/csv_export_parity.rs` don't have.
    #[test]
    fn a_row_with_passives_and_stats() {
        let db = GameData::embedded();
        let lamball = db.pal_by_internal_name("SheepBall").expect("Lamball");
        let legend = db.passive_by_internal_name("Legend").expect("Legend");
        let pal = PalInstance {
            pal: lamball,
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: palcalc_savegame::PalLocation {
                container_id: "box".into(),
                location_type: LocationType::Custom,
                index: 0,
            },
            gender: Gender::Female,
            passives: vec![
                PassiveRef::Known(legend),
                PassiveRef::Unrecognized("Odd".into()),
            ],
            rank: 1,
            attacks: vec![AttackRef::Unrecognized("Zap".into())],
            equipped_attacks: vec![],
            is_on_expedition: false,
            iv_hp: 70,
            iv_shot: 80,
            iv_defense: 90,
            iv_melee: 0,
        };
        let world = WorldContents {
            pals: vec![pal],
            ..Default::default()
        };
        let text = export(&world, db, &Grids::default(), "\n");
        let lines: Vec<&str> = text.lines().collect();
        let legend_name = english(
            &db.passive(legend).localized_names,
            &db.passive(legend).name,
        );
        let first = &lines[1];
        assert!(
            first.starts_with(&format!(
                "\"Lamball\",\"Female\",\"1\",\"\",\"box (custom)\",\"\",\"70\",\"80\",\"90\",\"{legend_name}\",\"Odd (Unrecognized)\",\"'Zap' (unrecognized)\""
            )),
            "{first}"
        );
        assert!(
            lines[0].contains(",Passive Skills,,Attack Skills"),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn an_empty_world_has_a_header_only() {
        let text = export(
            &WorldContents::default(),
            GameData::embedded(),
            &Grids::default(),
            "\n",
        );
        assert_eq!(
            text,
            "Pal,Gender,Level,Owner,Location,Map Coords,HP,ATK,DEF,Passive Skills,Attack Skills"
        );
    }
}
