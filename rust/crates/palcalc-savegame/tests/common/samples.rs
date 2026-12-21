//! Made-up save files (unpacked), each at the path `SaveParts.cs` picks it up by: a world
//! with every kind of character record, players, both storage files, world details, and small
//! files that each break one rule. Names of Pals, passives, and attacks come from the game
//! data, so the samples follow upstream's data files.

use palcalc_data::GameData;

use super::writer::{W, id};

/// An `ArrayProperty` of names or enum values.
pub fn names(w: &mut W, name: &str, array_type: &str, values: &[&str]) {
    w.prop(
        name,
        "ArrayProperty",
        |w| {
            w.str(array_type).opt_guid(None);
        },
        |w| {
            w.u32(values.len() as u32);
            for v in values {
                w.str(v);
            }
        },
    );
}

/// A property with no header but its optional ID (`IntProperty`, `FloatProperty`, ...).
pub fn simple(w: &mut W, name: &str, type_name: &str, value: impl FnOnce(&mut W)) {
    w.prop(
        name,
        type_name,
        |w| {
            w.opt_guid(None);
        },
        value,
    );
}

fn slot(w: &mut W, container: u8, index: i32) {
    w.object("SlotID", "PalCharacterSlotId", |w| {
        w.object("ContainerId", "PalContainerId", |w| {
            w.guid_struct("ID", id(container));
        });
        w.int("SlotIndex", index);
    });
}

pub fn old_owners(w: &mut W, owners: &[u8]) {
    w.object("OldOwnerPlayerUIds", "PalOldOwners", |w| {
        w.struct_array("OldOwnerPlayerUIds", "Guid", owners.len() as u32, |w, i| {
            w.guid(id(owners[i as usize]));
        });
    });
}

/// A character's `RawData` block: its values, then the bytes after them.
pub fn raw(props: impl FnOnce(&mut W)) -> Vec<u8> {
    let mut c = W::new();
    c.object(
        "SaveParameter",
        "PalIndividualCharacterSaveParameter",
        props,
    );
    c.none().bytes(&[0, 0, 0, 0]).guid(id(250));
    c.buf
}

/// One record of the world's character map: its key (`player` left out when `None`), then
/// its data.
fn world_entry(w: &mut W, player: Option<u8>, instance: u8, props: impl FnOnce(&mut W)) {
    if let Some(p) = player {
        w.guid_struct("PlayerUId", id(p));
    }
    w.guid_struct("InstanceId", id(instance)).none();
    w.byte_array("RawData", &raw(props)).none();
}

type Entry<'a> = Box<dyn FnOnce(&mut W) + 'a>;

/// A world (`Level.sav`) with these records.
fn world(entries: Vec<(Option<u8>, u8, Entry<'_>)>) -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.object("worldSaveData", "PalWorldSaveData", |w| {
        w.map(
            "CharacterSaveParameterMap",
            "StructProperty",
            "StructProperty",
            entries.len() as u32,
            |w| {
                for (player, instance, props) in entries {
                    world_entry(w, player, instance, props);
                }
            },
        );
    });
    w.none();
    w.buf
}

/// A storage file (`*_dps.sav`, `GlobalPalStorage.sav`) with these records.
fn storage(entries: Vec<(u8, u8, Entry<'_>)>) -> Vec<u8> {
    let mut w = W::new();
    w.header();
    let count = entries.len() as u32;
    let mut entries = entries.into_iter();
    w.struct_array(
        "SaveParameterArray",
        "PalCharacterStorageSaveData",
        count,
        |w, _| {
            let (player, instance, props) = entries.next().expect("an entry");
            w.object("InstanceId", "PalInstanceID", |w| {
                w.guid_struct("PlayerUId", id(player))
                    .guid_struct("InstanceId", id(instance));
            });
            w.object(
                "SaveParameter",
                "PalIndividualCharacterSaveParameter",
                props,
            );
            w.none();
        },
    );
    w.none();
    w.buf
}

/// A `.SaveData` structure with these values (world details and player files).
pub fn save_data(props: impl FnOnce(&mut W)) -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.object("SaveData", "PalSaveData", props);
    w.none();
    w.buf
}

/// Names from the game data: a few Pals, known and unknown passives, attacks, a human.
pub struct Names {
    pub pals: Vec<String>,
    passive: String,
    non_standard_passive: String,
    attacks: Vec<String>,
    pub human: String,
}

impl Names {
    pub fn new() -> Self {
        let db = GameData::embedded();
        let passive = db.standard_passives().next().expect("a passive");
        let non_standard = db
            .passives
            .iter()
            .find(|p| !p.is_standard)
            .expect("a passive that isn't standard");
        Names {
            pals: db
                .pals
                .iter()
                .take(4)
                .map(|p| p.internal_name.clone())
                .collect(),
            passive: db.passive(passive).internal_name.clone(),
            non_standard_passive: non_standard.internal_name.clone(),
            attacks: db
                .attacks
                .iter()
                .take(3)
                .map(|a| format!("EPalWazaID::{}", a.internal_name))
                .collect(),
            human: db.humans.first().expect("a human").clone(),
        }
    }
}

/// A Pal with every value set.
fn full_pal(n: &Names, w: &mut W) {
    w.text("NickName", "Fluffy \u{1f411}");
    w.byte("Level", 23);
    w.name("CharacterID", &n.pals[0]);
    w.enumeration("Gender", "EPalGenderType", "EPalGenderType::Female");
    slot(w, 90, 4);
    w.guid_struct("OwnerPlayerUId", id(1));
    old_owners(w, &[2, 3]);
    w.byte("Talent_HP", 70);
    w.byte("Talent_Shot", 55);
    w.byte("Talent_Melee", 10);
    w.byte("Talent_Defense", 100);
    w.int("Rank", 4);
    names(
        w,
        "PassiveSkillList",
        "NameProperty",
        &[&n.passive, &n.non_standard_passive],
    );
    names(
        w,
        "MasteredWaza",
        "EnumProperty",
        &[&n.attacks[0], &n.attacks[1], &n.attacks[0]],
    );
    names(
        w,
        "EquipWaza",
        "EnumProperty",
        &[&n.attacks[2], &n.attacks[1]],
    );
    w.guid_struct("MapObjectConcreteInstanceIdAssignedToExpedition", id(77));
}

/// The made-up world's records: one of each kind.
fn world_records(n: &Names) -> Vec<(Option<u8>, u8, Entry<'_>)> {
    vec![
        // The host player.
        (
            Some(1),
            10,
            Box::new(|w: &mut W| {
                w.text("NickName", "Host");
                w.byte("Level", 30);
                w.boolean("IsPlayer", true);
            }),
        ),
        (Some(1), 11, Box::new(|w: &mut W| full_pal(n, w))),
        // A boss with an unknown passive and attack, no gender, level, or IVs, and only
        // earlier owners.
        (
            Some(1),
            12,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &format!("BOSS_{}", n.pals[1]));
                slot(w, 90, 5);
                old_owners(w, &[4]);
                names(w, "PassiveSkillList", "NameProperty", &["NotAPassive"]);
                names(
                    w,
                    "MasteredWaza",
                    "EnumProperty",
                    &["EPalWazaID::NotAnAttack"],
                );
            }),
        ),
        // A human, an empty record, and a species the data doesn't know.
        (
            Some(4),
            13,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &n.human);
                slot(w, 91, 0);
            }),
        ),
        (
            Some(4),
            14,
            Box::new(|w: &mut W| {
                w.name("CharacterID", "None");
                slot(w, 91, 1);
            }),
        ),
        (
            Some(2),
            15,
            Box::new(|w: &mut W| {
                w.name("CharacterID", "NotAPal");
                slot(w, 91, 2);
            }),
        ),
        // No slot: skipped with a warning.
        (
            Some(2),
            16,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &n.pals[2]);
            }),
        ),
        // Values of other types: converted as C#'s Convert.ToInt32 and ToString do. Names in
        // other cases still match; a value given twice keeps the later one.
        (
            Some(2),
            17,
            Box::new(|w: &mut W| {
                w.name("characterid", &n.pals[3]);
                w.text("LEVEL", " 7 ");
                w.int("level", 8);
                simple(w, "NickName", "IntProperty", |w| {
                    w.i32(5);
                });
                w.enumeration("Gender", "EPalGenderType", "EPalGenderType::Male");
                slot(w, 92, 3);
                simple(w, "Talent_HP", "FloatProperty", |w| {
                    w.f32(2.5);
                });
                simple(w, "Talent_Shot", "FloatProperty", |w| {
                    w.f32(3.5);
                });
                simple(w, "Talent_Melee", "Int64Property", |w| {
                    w.i64(-4);
                });
                simple(w, "Talent_Defense", "UInt16Property", |w| {
                    w.u16(9);
                });
                simple(w, "Rank", "UInt32Property", |w| {
                    w.u32(3);
                });
                w.boolean("IsPlayer", false);
                // Attacks without the usual prefix, and a passive given as a number.
                names(w, "MasteredWaza", "EnumProperty", &[&n.attacks[1][12..]]);
                w.int("PassiveSkillList", 5);
            }),
        ),
        // An expedition ID on a Pal: the world's Pals are read as Palbox Pals here, so it
        // counts.
        (
            Some(3),
            18,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &n.pals[0]);
                slot(w, 93, 0);
                w.guid_struct("MapObjectConcreteInstanceIdAssignedToExpedition", id(78));
                simple(w, "Level", "FixedPoint64Property", |w| {
                    w.i32(41);
                });
            }),
        ),
        // A second player.
        (
            Some(3),
            19,
            Box::new(|w: &mut W| {
                w.text("NickName", "Guest");
                w.boolean("IsPlayer", true);
            }),
        ),
    ]
}

/// Storage records: Pals, plus records that aren't (they still take a slot number).
fn storage_records(n: &Names) -> Vec<(u8, u8, Entry<'_>)> {
    vec![
        (1, 30, Box::new(|w: &mut W| full_pal(n, w))),
        (
            1,
            31,
            Box::new(|w: &mut W| {
                w.name("CharacterID", "None");
                slot(w, 0, 0);
            }),
        ),
        (
            1,
            32,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &n.pals[1]);
            }),
        ),
        (
            0,
            33,
            Box::new(|w: &mut W| {
                w.name("CharacterID", &format!("Boss_{}", n.pals[2]));
                w.enumeration("Gender", "EPalGenderType", "EPalGenderType::Male");
                slot(w, 0, 40);
                w.guid_struct("MapObjectConcreteInstanceIdAssignedToExpedition", id(79));
            }),
        ),
    ]
}

fn player(props: impl FnOnce(&mut W)) -> Vec<u8> {
    save_data(props)
}

fn ids(w: &mut W, player: u8) {
    w.object("IndividualId", "PalInstanceID", |w| {
        w.guid_struct("PlayerUId", id(player))
            .guid_struct("InstanceId", id(player + 100));
    });
}

fn containers(w: &mut W, party: u8, palbox: Option<u8>) {
    w.object("OtomoCharacterContainerId", "PalContainerId", |w| {
        w.guid_struct("ID", id(party));
    });
    if let Some(palbox) = palbox {
        w.object("PalStorageContainerId", "PalContainerId", |w| {
            w.guid_struct("ID", id(palbox));
        });
    }
}

fn meta(props: impl FnOnce(&mut W)) -> Vec<u8> {
    save_data(props)
}

/// Every made-up file: (path, unpacked data). The ones under `edge/` each break one rule.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let n = &Names::new();
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("Level.sav", world(world_records(n))),
        (
            "LevelMeta.sav",
            meta(|w| {
                w.text("WorldName", "Made-up World");
                w.text("HostPlayerName", "Host");
                w.int("HostPlayerLevel", 30);
                w.int("InGameDay", 12);
            }),
        ),
        (
            "Players/00000000000000000000000000000001.sav",
            player(|w| {
                ids(w, 1);
                containers(w, 80, Some(81));
            }),
        ),
        // Missing the Palbox: no player.
        (
            "Players/00000000000000000000000000000002.sav",
            player(|w| {
                ids(w, 2);
                containers(w, 82, None);
            }),
        ),
        // Names in another case, and a number where an ID goes (written as text).
        (
            "Players/00000000000000000000000000000003.sav",
            player(|w| {
                w.object("individualid", "PalInstanceID", |w| {
                    w.int("PlayerUId", 3).guid_struct("instanceid", id(103));
                });
                containers(w, 83, Some(84));
            }),
        ),
        (
            "Players/00000000000000000000000000000001_dps.sav",
            storage(storage_records(n)),
        ),
        ("GlobalPalStorage.sav", storage(storage_records(n))),
        // A server's world, without a day.
        (
            "server/LevelMeta.sav",
            meta(|w| {
                w.text("WorldName", "Server World");
            }),
        ),
        // The host's level as a fixed-point number, which C# hands on as an `int`.
        (
            "fixed-level/LevelMeta.sav",
            meta(|w| {
                w.text("WorldName", "W");
                w.text("HostPlayerName", "H");
                simple(w, "HostPlayerLevel", "FixedPoint64Property", |w| {
                    w.i32(5);
                });
            }),
        ),
        // An empty list of names where the storage list goes.
        ("edge/empty-name-list/Players/x_dps.sav", {
            let mut w = W::new();
            w.header();
            names(&mut w, "SaveParameterArray", "NameProperty", &[]);
            w.none();
            w.buf
        }),
        // --- Each of these fails in both. ---
        // The day as a byte (C# only takes an `int`).
        (
            "edge/day-byte/LevelMeta.sav",
            meta(|w| {
                w.text("WorldName", "W");
                w.byte("InGameDay", 3);
            }),
        ),
        // A host without a level, a world without a name, a name in the wrong case, a
        // number for the name.
        (
            "edge/host-no-level/LevelMeta.sav",
            meta(|w| {
                w.text("WorldName", "W");
                w.text("HostPlayerName", "H");
            }),
        ),
        (
            "edge/no-name/LevelMeta.sav",
            meta(|w| {
                w.int("InGameDay", 2);
            }),
        ),
        (
            "edge/name-case/LevelMeta.sav",
            meta(|w| {
                w.text("worldname", "W");
            }),
        ),
        (
            "edge/name-int/LevelMeta.sav",
            meta(|w| {
                w.int("WorldName", 1);
            }),
        ),
        // A list of names with entries where the storage list goes (C# ends an entry it
        // never started).
        ("edge/name-list/Players/x_dps.sav", {
            let mut w = W::new();
            w.header();
            names(&mut w, "SaveParameterArray", "NameProperty", &["a"]);
            w.none();
            w.buf
        }),
        // A player's record in storage (no species to look up).
        (
            "edge/player-in-storage/Players/x_dps.sav",
            storage(vec![(
                1,
                1,
                Box::new(|w: &mut W| {
                    w.text("NickName", "P");
                    w.boolean("IsPlayer", true);
                }),
            )]),
        ),
        // A record whose key has no player part.
        (
            "edge/no-player-uid/Level.sav",
            world(vec![(
                None,
                1,
                Box::new(|w: &mut W| {
                    w.name("CharacterID", &n.pals[0]);
                    slot(w, 1, 0);
                }),
            )]),
        ),
        // A player without a name, `IsPlayer` as a number, a level that isn't a number or
        // is too big, an earlier owner that isn't an ID, a container that isn't an ID.
        (
            "edge/player-no-name/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    w.boolean("IsPlayer", true);
                }),
            )]),
        ),
        (
            "edge/is-player-int/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    w.int("IsPlayer", 1);
                }),
            )]),
        ),
        (
            "edge/level-text/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    w.text("Level", "twelve");
                }),
            )]),
        ),
        (
            "edge/level-too-big/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    simple(w, "Level", "UInt32Property", |w| {
                        w.u32(4_000_000_000);
                    });
                }),
            )]),
        ),
        (
            "edge/old-owner-int/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    w.object("OldOwnerPlayerUIds", "PalOldOwners", |w| {
                        w.int("OldOwnerPlayerUIds", 5);
                    });
                }),
            )]),
        ),
        (
            "edge/container-int/Level.sav",
            world(vec![(
                Some(1),
                1,
                Box::new(|w: &mut W| {
                    w.name("CharacterID", &n.pals[0]);
                    w.object("SlotID", "PalCharacterSlotId", |w| {
                        w.object("ContainerId", "PalContainerId", |w| {
                            w.int("ID", 4);
                        });
                        w.int("SlotIndex", 0);
                    });
                }),
            )]),
        ),
    ];
    files.sort_by(|a, b| a.0.cmp(b.0));
    files.into_iter().map(|(p, d)| (p.to_owned(), d)).collect()
}

/// `count` damaged copies of the made-up files (not the edge ones), each at
/// `damaged/<n>/<its path>`: a few bytes changed, some cut short.
pub fn damaged(count: usize, seed: u64) -> Vec<(String, Vec<u8>)> {
    let originals: Vec<(String, Vec<u8>)> = files()
        .into_iter()
        .filter(|(p, _)| !p.starts_with("edge/"))
        .collect();
    let mut state = seed;
    let mut next = move || {
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    (0..count)
        .map(|i| {
            let (path, original) = &originals[i % originals.len()];
            let mut data = original.clone();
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
            (format!("damaged/{i:03}/{path}"), data)
        })
        .collect()
}
