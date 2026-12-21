//! Made-up world folders for `world_parity.rs`, as files ready to write (packed): each at
//! `<name>/world/` with its Global Pal Storage at `<name>/GlobalPalStorage.sav`.
//!
//! The `full` world has one of each thing C# puts together: listed and guessed containers
//! (a party, a Palbox, unknown bases), a base with a viewing cage, players only seen as owners
//! or guild members, a guild for players without one, Pals without an owner, records that are
//! skipped (unknown container, not in their container, two records with one key), map objects
//! of kinds that aren't kept (one with a broken model C# never reads), and the files around
//! it (an invalid player file, a player file without a Palbox). The others each change one
//! thing, and some fail in both.

use super::pack;
use super::samples::{Names, raw, save_data};
use super::writer::W;

/// An ID like a player's: `000000nn-0000-0000-0000-000000000000`.
pub fn gid(n: u8) -> [u8; 16] {
    let mut id = [0; 16];
    id[0] = n;
    id
}

/// A Pal record's values: species, container and slot, owner, earlier owners.
fn pal(w: &mut W, species: &str, container: u8, slot: i32, owner: Option<u8>, old: &[u8]) {
    w.name("CharacterID", species);
    w.byte("Level", 5 + container % 7);
    w.object("SlotID", "PalCharacterSlotId", |w| {
        w.object("ContainerId", "PalContainerId", |w| {
            w.guid_struct("ID", gid(container));
        });
        w.int("SlotIndex", slot);
    });
    if let Some(owner) = owner {
        w.guid_struct("OwnerPlayerUId", gid(owner));
    }
    if !old.is_empty() {
        w.object("OldOwnerPlayerUIds", "PalOldOwners", |w| {
            w.struct_array("OldOwnerPlayerUIds", "Guid", old.len() as u32, |w, i| {
                w.guid(gid(old[i as usize]));
            });
        });
    }
}

/// A character record: key (player, instance), then its values.
type Record = (u8, u8, Box<dyn Fn(&mut W)>);

fn player_record(player: u8, instance: u8, name: &'static str) -> Record {
    (
        player,
        instance,
        Box::new(move |w: &mut W| {
            w.text("NickName", name);
            w.byte("Level", 20 + player);
            w.boolean("IsPlayer", true);
        }),
    )
}

fn pal_record(
    species: &str,
    key: (u8, u8),
    container: u8,
    slot: i32,
    owner: Option<u8>,
    old: &'static [u8],
) -> Record {
    let species = species.to_owned();
    (
        key.0,
        key.1,
        Box::new(move |w: &mut W| pal(w, &species, container, slot, owner, old)),
    )
}

/// A container: ID, stored size (if any), and its slots: the Pal's key (none: an empty
/// slot) and stored index (if any).
type Container = (u8, Option<i32>, Vec<(Option<(u8, u8)>, Option<i32>)>);

/// A guild in the Feybreak layout: org type, admin, members.
fn guild_block(n: u8, org_type: u8, admin: u8, members: &[u8]) -> Vec<u8> {
    let mut w = W::new();
    w.guid(gid(n)).str("guild internal name");
    w.u32(0);
    w.u8(org_type).u32(1).guid(gid(160));
    w.i32(3).u32(1).guid(gid(161)).str("Made-up Guild");
    w.guid(gid(admin)).i64(-1).i64(-1);
    w.u32(members.len() as u32);
    for m in members {
        w.guid(gid(*m)).i64(100).str("member");
    }
    w.buf
}

fn transform(w: &mut W, seed: f64) {
    for i in 0..10 {
        w.f64(seed + i as f64 * 0.25);
    }
}

fn base_camp_block(id: u8, group: u8, map_object: u8) -> Vec<u8> {
    let mut w = W::new();
    w.guid(gid(id)).str("Base").u8(1);
    transform(&mut w, 10.0 + id as f64);
    w.f32(3500.0).guid(gid(group));
    transform(&mut w, 2.0);
    w.guid(gid(map_object));
    w.buf
}

fn worker_block(container: u8) -> Vec<u8> {
    let mut w = W::new();
    w.guid(gid(170));
    transform(&mut w, 3.0);
    w.u8(2).u8(1).guid(gid(container));
    w.buf
}

fn map_model_block(base: u8, builder: u8) -> Vec<u8> {
    let mut w = W::new();
    w.guid(gid(180))
        .guid(gid(181))
        .guid(gid(base))
        .guid(gid(160));
    w.i32(400).i32(1000);
    transform(&mut w, 4.0);
    w.guid(gid(182))
        .guid(gid(183))
        .guid(gid(184))
        .guid(gid(builder));
    w.u8(3).guid(gid(185)).u32(1).i64(-42);
    w.buf
}

/// A map object: its kind, whether its kind comes after its model, its model block, and
/// its modules (kind, bytes).
struct MapObject {
    kind: &'static str,
    kind_last: bool,
    model: Vec<u8>,
    modules: Vec<(&'static str, Vec<u8>)>,
}

/// Bytes for a container module: the container's ID and a few more.
fn container_module(container: u8) -> Vec<u8> {
    let mut b = gid(container).to_vec();
    b.extend_from_slice(&[1, 2, 3]);
    b
}

const CONTAINER_MODULE: &str = "EPalMapObjectConcreteModelModuleType::CharacterContainer";

/// Everything in a world (`Level.sav`).
struct World {
    records: Vec<Record>,
    containers: Vec<Container>,
    /// (group type, raw block)
    groups: Vec<(&'static str, Vec<u8>)>,
    /// (key, base camp block, worker director block)
    bases: Vec<(u8, Vec<u8>, Option<Vec<u8>>)>,
    map_objects: Vec<MapObject>,
}

impl World {
    fn level(&self) -> Vec<u8> {
        let mut w = W::new();
        w.header();
        w.object("worldSaveData", "PalWorldSaveData", |w| {
            w.map(
                "CharacterSaveParameterMap",
                "StructProperty",
                "StructProperty",
                self.records.len() as u32,
                |w| {
                    for (player, instance, props) in &self.records {
                        w.guid_struct("PlayerUId", gid(*player))
                            .guid_struct("InstanceId", gid(*instance))
                            .none();
                        w.byte_array("RawData", &raw(props)).none();
                    }
                },
            );
            w.map(
                "CharacterContainerSaveData",
                "StructProperty",
                "StructProperty",
                self.containers.len() as u32,
                |w| {
                    for (id, size, slots) in &self.containers {
                        w.guid_struct("ID", gid(*id)).none();
                        if let Some(size) = size {
                            w.int("SlotNum", *size);
                        }
                        w.struct_array(
                            "Slots",
                            "PalCharacterSlotSaveData",
                            slots.len() as u32,
                            |w, i| {
                                let (key, index) = &slots[i as usize];
                                if let Some(index) = index {
                                    w.int("SlotIndex", *index);
                                }
                                let block = match key {
                                    Some((p, n)) => {
                                        let mut b = W::new();
                                        b.guid(gid(*p)).guid(gid(*n)).u8(0);
                                        b.buf
                                    }
                                    None => Vec::new(),
                                };
                                w.byte_array("RawData", &block).none();
                            },
                        );
                        w.none();
                    }
                },
            );
            w.map(
                "GroupSaveDataMap",
                "StructProperty",
                "StructProperty",
                self.groups.len() as u32,
                |w| {
                    for (i, (group_type, block)) in self.groups.iter().enumerate() {
                        w.guid(gid(150 + i as u8));
                        w.enumeration("GroupType", "EPalGroupType", group_type);
                        w.byte_array("RawData", block).none();
                    }
                },
            );
            w.map(
                "BaseCampSaveData",
                "StructProperty",
                "StructProperty",
                self.bases.len() as u32,
                |w| {
                    for (key, camp, worker) in &self.bases {
                        w.guid(gid(*key));
                        w.byte_array("RawData", camp);
                        if let Some(worker) = worker {
                            w.object(
                                "WorkerDirector",
                                "PalBaseCampSaveData_WorkerDirector",
                                |w| {
                                    w.byte_array("RawData", worker);
                                },
                            );
                        }
                        w.none();
                    }
                },
            );
            w.struct_array(
                "MapObjectSaveData",
                "PalMapObjectSaveData",
                self.map_objects.len() as u32,
                |w, i| {
                    let m = &self.map_objects[i as usize];
                    if !m.kind_last {
                        w.name("MapObjectId", m.kind);
                    }
                    w.structure("WorldLocation", "Vector", |w| {
                        w.f64(1.5 + i as f64).f64(-2.25).f64(1e20);
                    });
                    w.guid_struct("MapObjectInstanceId", gid(190 + i as u8));
                    w.guid_struct("MapObjectConcreteModelInstanceId", gid(200 + i as u8));
                    w.object("Model", "PalMapObjectModelSaveData", |w| {
                        w.byte_array("RawData", &m.model);
                    });
                    w.object("ConcreteModel", "PalMapObjectConcreteModelSaveData", |w| {
                        w.map(
                            "ModuleMap",
                            "EnumProperty",
                            "StructProperty",
                            m.modules.len() as u32,
                            |w| {
                                for (kind, bytes) in &m.modules {
                                    w.str(kind);
                                    w.byte_array("RawData", bytes).none();
                                }
                            },
                        );
                    });
                    if m.kind_last {
                        w.name("MapObjectId", m.kind);
                    }
                    w.none();
                },
            );
        });
        w.none();
        w.buf
    }
}

fn storage(records: &[Record]) -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.struct_array(
        "SaveParameterArray",
        "PalCharacterStorageSaveData",
        records.len() as u32,
        |w, i| {
            let (player, instance, props) = &records[i as usize];
            w.object("InstanceId", "PalInstanceID", |w| {
                w.guid_struct("PlayerUId", gid(*player))
                    .guid_struct("InstanceId", gid(*instance));
            });
            w.object(
                "SaveParameter",
                "PalIndividualCharacterSaveParameter",
                |w| props(w),
            );
            w.none();
        },
    );
    w.none();
    w.buf
}

fn player_file(player: u8, party: u8, palbox: Option<u8>) -> Vec<u8> {
    save_data(|w| {
        w.object("IndividualId", "PalInstanceID", |w| {
            w.guid_struct("PlayerUId", gid(player))
                .guid_struct("InstanceId", gid(player + 100));
        });
        w.object("OtomoCharacterContainerId", "PalContainerId", |w| {
            w.guid_struct("ID", gid(party));
        });
        if let Some(palbox) = palbox {
            w.object("PalStorageContainerId", "PalContainerId", |w| {
                w.guid_struct("ID", gid(palbox));
            });
        }
    })
}

fn meta(name: &str) -> Vec<u8> {
    save_data(|w| {
        w.text("WorldName", name);
        w.text("HostPlayerName", "Host");
        w.int("HostPlayerLevel", 21);
        w.int("InGameDay", 9);
    })
}

/// The name of player `n`'s file.
fn player_name(n: u8) -> String {
    format!("Players/{n:032X}")
}

/// The `full` world.
fn full(n: &Names) -> World {
    let p = &n.pals;
    World {
        records: vec![
            player_record(1, 10, "Host"),
            pal_record(&p[0], (1, 11), 80, 0, Some(1), &[]),
            // No owner, no earlier owners: the save's own player's.
            pal_record(&p[1], (0, 12), 81, 0, None, &[]),
            // Only an earlier owner, who has no other record: an "Unknown" player.
            pal_record(&p[2], (0, 13), 81, 0, None, &[6]),
            player_record(3, 19, "Guest"),
            // The same player again: skipped with a warning.
            player_record(3, 20, "Guest again"),
            pal_record(&p[3], (3, 14), 84, 0, Some(3), &[]),
            // Unlisted containers, guessed by size: a party (3 slots), a Palbox (30) for the
            // player owning most of its Pals who has none, unknown bases (40 with only a
            // player who has a Palbox, 50 empty), a party with no stored size (2 slots).
            pal_record(&p[0], (0, 21), 70, 0, Some(5), &[]),
            pal_record(&p[1], (0, 22), 71, 0, Some(6), &[]),
            pal_record(&p[2], (0, 23), 71, 1, Some(6), &[]),
            pal_record(&p[3], (0, 24), 71, 2, Some(3), &[]),
            pal_record(&p[0], (0, 25), 72, 0, Some(3), &[]),
            pal_record(&p[1], (0, 26), 74, 0, Some(9), &[]),
            // As many Pals of each owner: the one seen first gets the Palbox.
            pal_record(&p[0], (0, 33), 75, 0, Some(5), &[]),
            pal_record(&p[1], (0, 34), 75, 1, Some(9), &[]),
            // A base's Pal and a viewing cage's.
            pal_record(&p[2], (0, 27), 60, 0, Some(1), &[]),
            pal_record(&p[3], (0, 28), 61, 0, Some(3), &[]),
            // In a container that isn't listed, and in one that doesn't list it: skipped.
            pal_record(&p[0], (0, 29), 99, 0, Some(1), &[]),
            pal_record(&p[1], (0, 30), 80, 1, Some(1), &[]),
            // Two records with one key: both skipped, their owner unseen.
            pal_record(&p[2], (0, 31), 81, 1, Some(8), &[]),
            pal_record(&p[3], (0, 31), 81, 1, Some(8), &[]),
            // A human: not a Pal.
            pal_record(&n.human, (0, 32), 80, 2, Some(1), &[]),
        ],
        containers: vec![
            (
                80,
                Some(5),
                vec![
                    (Some((1, 11)), Some(3)),
                    (None, None),
                    (Some((0, 32)), None),
                ],
            ),
            (
                81,
                Some(960),
                vec![
                    (Some((0, 12)), Some(0)),
                    (Some((0, 13)), Some(7)),
                    (Some((0, 31)), Some(8)),
                ],
            ),
            (84, Some(960), vec![(Some((3, 14)), Some(2))]),
            (70, Some(3), vec![(Some((0, 21)), Some(1))]),
            (
                71,
                Some(30),
                vec![
                    (Some((0, 22)), Some(0)),
                    (Some((0, 23)), Some(1)),
                    (Some((0, 24)), Some(2)),
                ],
            ),
            (72, Some(40), vec![(Some((0, 25)), Some(0))]),
            (73, Some(50), vec![]),
            (74, None, vec![(Some((0, 26)), None), (None, None)]),
            (
                75,
                Some(30),
                vec![(Some((0, 33)), Some(0)), (Some((0, 34)), Some(1))],
            ),
            (60, Some(20), vec![(Some((0, 27)), Some(4))]),
            (61, Some(1), vec![(Some((0, 28)), Some(0))]),
        ],
        groups: vec![
            ("EPalGroupType::Guild", guild_block(140, 0, 1, &[1, 3, 5])),
            ("EPalGroupType::Neutral", {
                let mut w = W::new();
                w.guid(gid(141)).str("wild").u32(0);
                w.buf
            }),
            // Another organization's guild: left out.
            ("EPalGroupType::Guild", guild_block(142, 1, 9, &[9])),
        ],
        bases: vec![
            (110, base_camp_block(110, 140, 190), Some(worker_block(60))),
            // No workers: no container.
            (111, base_camp_block(111, 140, 191), None),
        ],
        map_objects: vec![
            MapObject {
                kind: "PalBoxV2",
                kind_last: false,
                model: map_model_block(110, 1),
                modules: vec![],
            },
            // A viewing cage, with its container module before another module.
            MapObject {
                kind: "DisplayCharacter",
                kind_last: false,
                model: map_model_block(110, 3),
                modules: vec![
                    (CONTAINER_MODULE, container_module(61)),
                    (
                        "EPalMapObjectConcreteModelModuleType::ItemContainer",
                        container_module(62),
                    ),
                ],
            },
            // Not kept, and its model is broken: C# never reads it.
            MapObject {
                kind: "SomeTable",
                kind_last: false,
                model: vec![1, 2, 3],
                modules: vec![(CONTAINER_MODULE, container_module(63))],
            },
            // Not kept, but only known after its model was read.
            MapObject {
                kind: "SomeTable",
                kind_last: true,
                model: map_model_block(111, 1),
                modules: vec![],
            },
            // A cage whose container ID is too short: a warning, no container.
            MapObject {
                kind: "DisplayCharacter",
                kind_last: false,
                model: map_model_block(111, 1),
                modules: vec![(CONTAINER_MODULE, vec![4; 8])],
            },
            MapObject {
                kind: "GlobalPalStorage",
                kind_last: true,
                model: map_model_block(0, 1),
                modules: vec![(CONTAINER_MODULE, container_module(64))],
            },
        ],
    }
}

/// Storage records (Dimensional and Global Pal Storage).
fn storage_records(n: &Names, owner: Option<u8>) -> Vec<Record> {
    vec![
        pal_record(&n.pals[0], (1, 40), 0, 0, owner, &[]),
        pal_record(&n.pals[1], (1, 41), 0, 0, Some(1), &[]),
    ]
}

/// A world's files, unpacked, under `<name>/`.
type Files = Vec<(String, Vec<u8>)>;

fn full_files(name: &str, n: &Names) -> Files {
    let at = |p: &str| format!("{name}/{p}");
    vec![
        (at("world/Level.sav"), full(n).level()),
        (at("world/LevelMeta.sav"), meta("Made-up World")),
        (
            at(&format!("world/{}.sav", player_name(1))),
            player_file(1, 80, Some(81)),
        ),
        (
            at(&format!("world/{}_dps.sav", player_name(1))),
            storage(&storage_records(n, Some(1))),
        ),
        // Without a Palbox: no player.
        (
            at(&format!("world/{}.sav", player_name(2))),
            player_file(2, 82, None),
        ),
        (
            at(&format!("world/{}.sav", player_name(3))),
            player_file(3, 83, Some(84)),
        ),
        // In the folder above: its Pals' owners (11) aren't counted as players.
        (
            at("GlobalPalStorage.sav"),
            storage(&storage_records(n, Some(11))),
        ),
    ]
}

/// Every made-up world: (path, file bytes, packed unless noted).
pub fn files() -> Vec<(String, Vec<u8>)> {
    let n = &Names::new();
    let mut packed: Files = full_files("full", n);
    let mut as_is: Files = vec![
        // Not a save, and in the Players folder: skipped as invalid.
        (
            format!("full/world/Players/{}.sav", "SaveSync"),
            b"not a save".to_vec(),
        ),
        ("full/world/Players/notes.txt".into(), b"notes".to_vec()),
    ];

    // Level.sav in three parts; each later part starts with 12 bytes C# reads as a header.
    let level = pack(&full(n).level());
    let (a, rest) = level.split_at(400);
    let (b, c) = rest.split_at(rest.len() / 2);
    let part = |head: &[u8; 12], body: &[u8]| [head.as_slice(), body].concat();
    as_is.push(("split/world/Level.sav".into(), a.to_vec()));
    as_is.push(("split/world/Level-1.sav".into(), part(b"12345678abcd", b)));
    as_is.push((
        "split/world/Level-2.sav".into(),
        part(b"\0\0\0\0\0\0\0\0PlZ9", c),
    ));
    packed.push(("split/world/LevelMeta.sav".into(), meta("Split World")));

    // Only Level.sav: no players' files, no world details (the folder's name is used).
    let small = World {
        records: vec![
            pal_record(&n.pals[0], (0, 11), 70, 0, None, &[]),
            player_record(4, 10, "Only"),
        ],
        containers: vec![(70, Some(960), vec![(Some((0, 11)), Some(0))])],
        groups: vec![],
        bases: vec![],
        map_objects: vec![],
    };
    packed.push(("level-only/Some World/Level.sav".into(), small.level()));
    // World details that can't be read, or with a blank name.
    packed.push(("broken-meta/world/Level.sav".into(), small.level()));
    as_is.push((
        "broken-meta/world/LevelMeta.sav".into(),
        pack(b"GVAS but cut short"),
    ));
    packed.push(("blank-name/world/Level.sav".into(), small.level()));
    packed.push(("blank-name/world/LevelMeta.sav".into(), meta("   ")));

    // --- These fail in both. ---
    // No players at all: the Pal's owner is "<NO-ID>", too short to name.
    let no_players = World {
        records: vec![pal_record(&n.pals[0], (0, 11), 70, 0, None, &[])],
        ..small_parts()
    };
    packed.push(("edge-no-players/world/Level.sav".into(), no_players.level()));
    // Two containers with one ID.
    let mut twice = small_parts();
    twice.containers = vec![(70, Some(3), vec![]), (70, Some(3), vec![])];
    twice.records = vec![player_record(4, 10, "Only")];
    packed.push(("edge-same-container/world/Level.sav".into(), twice.level()));
    // Two player files for one player, both with Dimensional Pal Storage.
    packed.push(("edge-same-player/world/Level.sav".into(), small.level()));
    for file in ["A", "B"] {
        packed.push((
            format!("edge-same-player/world/Players/{file}.sav"),
            player_file(4, 80, Some(81)),
        ));
        packed.push((
            format!("edge-same-player/world/Players/{file}_dps.sav"),
            storage(&storage_records(n, Some(4))),
        ));
    }
    // A Dimensional Pal Storage Pal without an owner.
    packed.push((
        "edge-storage-no-owner/world/Level.sav".into(),
        small.level(),
    ));
    packed.push((
        format!("edge-storage-no-owner/world/{}.sav", player_name(4)),
        player_file(4, 80, Some(81)),
    ));
    packed.push((
        format!("edge-storage-no-owner/world/{}_dps.sav", player_name(4)),
        storage(&storage_records(n, None)),
    ));
    // Level.sav that isn't a save, or isn't packed (valid, but C# only reads packed ones).
    as_is.push(("edge-not-a-save/world/Level.sav".into(), b"hello".to_vec()));
    as_is.push(("edge-not-packed/world/Level.sav".into(), small.level()));

    let mut all: Files = packed
        .into_iter()
        .map(|(p, d)| (p, pack(&d)))
        .chain(as_is)
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn small_parts() -> World {
    World {
        records: vec![],
        containers: vec![(70, Some(960), vec![(Some((0, 11)), Some(0))])],
        groups: vec![],
        bases: vec![],
        map_objects: vec![],
    }
}

/// `count` copies of the `full` world at `damaged/<n>/`, each with one file damaged (mostly
/// `Level.sav`): a few bytes changed before packing, sometimes cut short.
pub fn damaged(count: usize, seed: u64) -> Vec<(String, Vec<u8>)> {
    let n = &Names::new();
    let mut state = seed;
    let mut next = move || {
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    let mut out = Vec::new();
    for i in 0..count {
        let name = format!("damaged/{i:03}");
        let mut files = full_files(&name, n);
        let which = if next() % 4 == 0 {
            (next() % files.len() as u64) as usize
        } else {
            0
        };
        let data = &mut files[which].1;
        for _ in 0..1 + next() % 3 {
            let at = (next() % data.len() as u64) as usize;
            data[at] = match next() % 4 {
                0 => 0,
                1 => 0xff,
                _ => next() as u8,
            };
        }
        if next() % 8 == 0 {
            let len = (next() % data.len() as u64) as usize;
            data.truncate(len);
        }
        out.extend(files.into_iter().map(|(p, d)| (p, pack(&d))));
    }
    out
}
