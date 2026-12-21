//! Random made-up worlds (players, guilds, bases with cages, containers, and Pals pointing
//! at them, with IDs in mixed case, blank, or unknown), and the same world in the shape
//! the C# dump reads (`Sources.MakeWorld`).

use palcalc_data::{Gender, PalIdx};
use palcalc_gvas::Vector;
use palcalc_savegame::{
    BaseInstance, ContainerKind, GuildInstance, LocationType, PalContainer, PalInstance,
    PalLocation, PlayerInstance, WorldContents,
};
use serde_json::{Value, json};

use super::Rng;

/// In the order the C# dump counts them.
pub const TYPES: [LocationType; 7] = [
    LocationType::PlayerParty,
    LocationType::Palbox,
    LocationType::Base,
    LocationType::ViewingCage,
    LocationType::Custom,
    LocationType::DimensionalPalStorage,
    LocationType::GlobalPalStorage,
];

/// An ID from a small pool, sometimes in other case, blank, or unknown.
pub fn id(rng: &mut Rng, prefix: &str, count: usize) -> String {
    match rng.below(14) {
        0 => " ".into(),
        1 => String::new(),
        2 => format!("{prefix}-unknown"),
        3 => format!("{prefix}-{}", rng.below(count)).to_uppercase(),
        _ => format!("{prefix}-{}", rng.below(count)),
    }
}

pub fn opt_id(rng: &mut Rng, prefix: &str, count: usize) -> Option<String> {
    (!rng.chance(15)).then(|| id(rng, prefix, count))
}

pub fn random_world(rng: &mut Rng) -> WorldContents {
    let players: Vec<PlayerInstance> = (0..rng.below(5))
        .map(|i| PlayerInstance {
            player_id: if rng.chance(90) {
                format!("p-{i}")
            } else {
                id(rng, "p", 5)
            },
            instance_id: format!("i-{i}"),
            name: rng.pick(&["Alice", " Bob ", "", " ", "Ünï"]).to_string(),
            level: 1,
            party_container_id: None,
            palbox_container_id: None,
            dimensional_pal_storage_container_id: opt_id(rng, "dps", 4),
        })
        .collect();
    let guilds: Vec<GuildInstance> = (0..rng.below(4))
        .map(|i| GuildInstance {
            id: match rng.below(10) {
                0 => "__UNKNOWN_ID__".into(),
                1 => id(rng, "g", 3),
                _ => format!("g-{i}"),
            },
            internal_name: rng.pick(&["Guild", "__NO_GUILD__", "", " "]).to_string(),
            name: rng
                .chance(70)
                .then(|| rng.pick(&["Wolves", " Cats ", "", " "]).to_string()),
            owner_id: String::new(),
            member_ids: (0..rng.below(4)).map(|_| id(rng, "p", 5)).collect(),
        })
        .collect();
    let bases: Vec<BaseInstance> = (0..rng.below(5))
        .map(|i| BaseInstance {
            id: if rng.chance(80) {
                Some(format!("b-{i}"))
            } else {
                opt_id(rng, "b", 5)
            },
            owner_guild_id: id(rng, "g", 3),
            container_id: opt_id(rng, "bc", 5),
            viewing_cage_ids: (0..rng.below(3)).map(|_| id(rng, "vc", 5)).collect(),
            position: Vector {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        })
        .collect();
    let containers: Vec<PalContainer> = (0..rng.below(6))
        .map(|_| {
            let kind = match rng.below(4) {
                0 | 1 => ContainerKind::ViewingCage {
                    base_id: id(rng, "b", 5),
                },
                2 => ContainerKind::Base {
                    base_id: Some(id(rng, "b", 5)),
                },
                _ => ContainerKind::Palbox {
                    player_id: id(rng, "p", 5),
                },
            };
            PalContainer {
                id: id(rng, "vc", 5),
                kind,
            }
        })
        .collect();
    let pals: Vec<PalInstance> = (0..rng.below(25))
        .map(|_| {
            let location_type = *rng.pick(&TYPES);
            let container_id = match location_type {
                LocationType::Base => id(rng, "bc", 5),
                LocationType::ViewingCage => id(rng, "vc", 5),
                LocationType::DimensionalPalStorage => id(rng, "dps", 4),
                _ => id(rng, "c", 3),
            };
            pal(
                location_type,
                container_id,
                opt_id(rng, "p", 5),
                rng.chance(20),
            )
        })
        .collect();
    WorldContents {
        pals,
        players,
        guilds,
        bases,
        containers,
    }
}

pub fn pal(
    t: LocationType,
    container_id: String,
    owner: Option<String>,
    expedition: bool,
) -> PalInstance {
    PalInstance {
        pal: PalIdx(0),
        instance_id: None,
        external_container_id: None,
        nickname: None,
        level: 1,
        owner_player_id: owner,
        location: PalLocation {
            container_id,
            location_type: t,
            index: 0,
        },
        gender: Gender::Male,
        passives: Vec::new(),
        rank: 1,
        attacks: Vec::new(),
        equipped_attacks: Vec::new(),
        is_on_expedition: expedition,
        iv_hp: 0,
        iv_shot: 0,
        iv_defense: 0,
        iv_melee: 0,
    }
}

/// The made-up world in the C# dump's shape.
pub fn world_json(w: &WorldContents) -> Value {
    json!({
        "players": w.players.iter().map(|p| json!({
            "playerId": p.player_id,
            "name": p.name,
            "dps": p.dimensional_pal_storage_container_id,
        })).collect::<Vec<_>>(),
        "guilds": w.guilds.iter().map(|g| json!({
            "id": g.id,
            "internalName": g.internal_name,
            "name": g.name,
            "members": g.member_ids,
        })).collect::<Vec<_>>(),
        "bases": w.bases.iter().map(|b| json!({
            "id": b.id,
            "ownerGuildId": b.owner_guild_id,
            "container": b.container_id,
            "cages": b.viewing_cage_ids,
        })).collect::<Vec<_>>(),
        "containers": w.containers.iter().map(|c| {
            let (kind, owner) = match &c.kind {
                ContainerKind::ViewingCage { base_id } => ("ViewingCage", Some(base_id.clone())),
                ContainerKind::Base { base_id } => ("Base", base_id.clone()),
                ContainerKind::Palbox { player_id } => ("Palbox", Some(player_id.clone())),
                ContainerKind::PlayerParty { player_id } => ("PlayerParty", Some(player_id.clone())),
                ContainerKind::DimensionalPalStorage { player_id } => {
                    ("DimensionalPalStorage", Some(player_id.clone()))
                }
                ContainerKind::GlobalPalStorage { player_id } => {
                    ("GlobalPalStorage", Some(player_id.clone()))
                }
            };
            json!({ "kind": kind, "id": c.id, "owner": owner })
        }).collect::<Vec<_>>(),
        "pals": w.pals.iter().map(|p| json!({
            "type": p.location.location_type.code(),
            "container": p.location.container_id,
            "owner": p.owner_player_id,
            "expedition": p.is_on_expedition,
        })).collect::<Vec<_>>(),
    })
}
