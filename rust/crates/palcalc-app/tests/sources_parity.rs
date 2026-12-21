//! Checks the Filters rules and the owner names against the C# Avalonia app's own code
//! (`rust/parity/PalCalc.AppParityDump sources`). For each world and each set of Filters
//! choices, Rust and C# must let the same Pals through, show the same counts beside each
//! container box, match the same Pals by guild and player, and name the same owner for
//! every Pal.
//!
//! Worlds: random made-up ones (players, guilds, bases with cages, containers, and Pals
//! pointing at them, with IDs in mixed case, blank, or unknown), the made-up world
//! folders from palcalc-savegame's tests (loaded by both apps), no world at all, and,
//! with `PALCALC_TEST_SAVES=<folder>`, the first few real worlds there.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};

use common::{Rng, app_dump, skip};
use palcalc_app::sources::{
    SourceFilter, count_expedition, count_in, format_owner, included_pals, matches_guild_or_player,
};
use palcalc_data::{GameData, Gender, PalIdx};
use palcalc_gvas::Vector;
use palcalc_savegame::{
    BaseInstance, ContainerKind, GuildInstance, LocationType, PalContainer, PalInstance,
    PalLocation, PlayerInstance, WorldContents,
};
use serde_json::{Value, json};

/// In the order the C# dump counts them.
const TYPES: [LocationType; 7] = [
    LocationType::PlayerParty,
    LocationType::Palbox,
    LocationType::Base,
    LocationType::ViewingCage,
    LocationType::Custom,
    LocationType::DimensionalPalStorage,
    LocationType::GlobalPalStorage,
];

/// An ID from a small pool, sometimes in other case, blank, or unknown.
fn id(rng: &mut Rng, prefix: &str, count: usize) -> String {
    match rng.below(14) {
        0 => " ".into(),
        1 => String::new(),
        2 => format!("{prefix}-unknown"),
        3 => format!("{prefix}-{}", rng.below(count)).to_uppercase(),
        _ => format!("{prefix}-{}", rng.below(count)),
    }
}

fn opt_id(rng: &mut Rng, prefix: &str, count: usize) -> Option<String> {
    (!rng.chance(15)).then(|| id(rng, prefix, count))
}

fn random_world(rng: &mut Rng) -> WorldContents {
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

fn pal(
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
fn world_json(w: &WorldContents) -> Value {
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

/// Random Filters choices, using the world's own player and guild IDs (in mixed case)
/// most of the time.
fn random_filters(rng: &mut Rng, w: Option<&WorldContents>) -> Vec<SourceFilter> {
    let players: Vec<String> = w.map_or(Vec::new(), |w| {
        w.players.iter().map(|p| p.player_id.clone()).collect()
    });
    let guilds: Vec<String> = w.map_or(Vec::new(), |w| {
        w.guilds.iter().map(|g| g.id.clone()).collect()
    });
    let pick_ids = |rng: &mut Rng, pool: &[String], prefix: &str| -> Vec<String> {
        (0..rng.below(4))
            .map(|_| {
                if !pool.is_empty() && rng.chance(75) {
                    let id = rng.pick(pool).clone();
                    if rng.chance(30) {
                        id.to_uppercase()
                    } else {
                        id
                    }
                } else {
                    id(rng, prefix, 5)
                }
            })
            .collect()
    };
    let mut out = vec![SourceFilter::default()];
    for _ in 0..8 {
        let boxes: Vec<bool> = (0..8).map(|_| rng.chance(75)).collect();
        out.push(SourceFilter {
            include_all_players: rng.chance(20),
            selected_player_ids: pick_ids(rng, &players, "p"),
            fully_selected_guild_ids: pick_ids(rng, &guilds, "g"),
            palbox: boxes[0],
            party: boxes[1],
            base: boxes[2],
            cages: boxes[3],
            dimensional_storage: boxes[4],
            global_storage: boxes[5],
            custom: boxes[6],
            expedition: boxes[7],
        });
    }
    out
}

fn filter_json(f: &SourceFilter) -> Value {
    json!({
        "all": f.include_all_players,
        "players": f.selected_player_ids,
        "guilds": f.fully_selected_guild_ids,
        "boxes": [f.palbox, f.party, f.base, f.cages, f.dimensional_storage,
                  f.global_storage, f.custom, f.expedition],
    })
}

fn rust_side(w: Option<&WorldContents>, filters: &[SourceFilter]) -> Value {
    let pals: &[PalInstance] = w.map_or(&[], |w| &w.pals);
    json!({
        "owners": pals.iter().map(|p| format_owner(p, w)).collect::<Vec<_>>(),
        "filters": filters.iter().map(|f| json!({
            "included": included_pals(w, f),
            "counts": TYPES.iter().map(|&t| count_in(w, f, t)).collect::<Vec<_>>(),
            "expedition": count_expedition(w, f),
            "guildOrPlayer": pals.iter().map(|p| matches_guild_or_player(w, p, f)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// A world the test reads from a folder, or `None` when it doesn't load.
fn load(folder: &Path, db: &GameData) -> Option<WorldContents> {
    palcalc_savegame::load_world(folder, db)
        .ok()
        .map(|w| w.contents)
}

/// World folders (with a `Level.sav`) under `root`, sorted.
fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if e.file_name() == "Level.sav" {
                out.push(dir.clone());
            }
        }
    }
    out.sort();
    out
}

/// Runs the cases both ways and compares; returns (worlds, filters) checked.
fn check(name: &str, worlds: Vec<(Value, Option<WorldContents>)>, rng: &mut Rng) -> (usize, usize) {
    let mut cases = Vec::new();
    let mut filters = Vec::new();
    for (source, world) in &worlds {
        let f = random_filters(rng, world.as_ref());
        let mut case = source.clone();
        case["filters"] = json!(f.iter().map(filter_json).collect::<Vec<_>>());
        cases.push(case);
        filters.push(f);
    }
    let cwd = std::env::current_dir().unwrap();
    let csharp = app_dump("sources", name, &cases, &cwd);
    let mut checked = (0, 0);
    for (i, (((source, world), f), c)) in worlds.iter().zip(&filters).zip(&csharp).enumerate() {
        if c.get("error").is_some() {
            assert!(
                world.is_none(),
                "{name} {i}: C# couldn't load {source} but Rust could"
            );
            continue;
        }
        let world = world.as_ref();
        if source.get("folder").is_some() {
            assert!(
                world.is_some(),
                "{name} {i}: Rust couldn't load {source} but C# could"
            );
        }
        let rust = rust_side(world, f);
        assert_eq!(rust["owners"], c["owners"], "{name} {i}: owners differ");
        for (j, (r, c)) in rust["filters"]
            .as_array()
            .unwrap()
            .iter()
            .zip(c["filters"].as_array().unwrap())
            .enumerate()
        {
            assert_eq!(r, c, "{name} {i}: filter {} differs", filter_json(&f[j]));
        }
        checked.0 += 1;
        checked.1 += f.len();
    }
    checked
}

#[test]
fn filters_and_owners_match_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let mut rng = Rng(0x4B50CE);
    let mut worlds: Vec<(Value, Option<WorldContents>)> = vec![(json!({}), None)];
    for _ in 0..300 {
        let w = random_world(&mut rng);
        worlds.push((json!({ "world": world_json(&w) }), Some(w)));
    }
    // The made-up world folders, loaded by both apps.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sources-worlds");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    for folder in world_folders(&root) {
        let w = load(&folder, db);
        worlds.push((json!({ "folder": folder }), w));
    }
    let (w, f) = check("made-up", worlds, &mut rng);
    eprintln!("{w} worlds × {f} Filters choices: same Pals, counts, and owners");
    assert!(w > 300);
}

#[test]
fn real_worlds_match_csharp() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let mut rng = Rng(0x4B5EA1);
    // A few worlds keep the run short.
    let worlds: Vec<(Value, Option<WorldContents>)> = world_folders(Path::new(&folder))
        .into_iter()
        .take(4)
        .map(|f| {
            let w = load(&f, db);
            (json!({ "folder": f }), w)
        })
        .collect();
    let (w, f) = check("real", worlds, &mut rng);
    eprintln!("{w} real worlds × {f} Filters choices: same Pals, counts, and owners");
}
