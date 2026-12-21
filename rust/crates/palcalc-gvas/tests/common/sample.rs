//! Made-up saves for the tests: a world with every kind of value and all six blocks (the
//! guild block in each of its four layouts), a LevelMeta save, and small saves that each
//! break one rule.

use super::writer::{W, id};

fn handles(w: &mut W) {
    w.u32(2).guid(id(10)).guid(id(11)).guid(id(12)).guid(id(13));
}

fn group_start(w: &mut W, n: u8, name: &str) {
    w.guid(id(n)).str(name);
    handles(w);
}

/// Each guild layout, as raw bytes.
pub fn guild_v4() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 20, "Guild Four");
    w.u8(1).bytes(&[9, 9, 9, 9]);
    w.u32(1).guid(id(21)).i32(0).i32(5).u32(1).guid(id(22));
    w.str("Café Guild").guid(id(23));
    w.u32(1).bytes(&[0x5a; 60]);
    w.u32(2).u8(1).u8(2).u32(0).guid(id(24));
    w.u32(2);
    w.guid(id(25)).i64(638_000_000_000).str("Ana").u8(1);
    w.guid(id(26)).i64(0).str("Bo\tTab").u8(0);
    w.u32(1).u8(3).u32(2).u8(7).u8(8);
    w.buf
}

pub fn independent_v4() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 30, "Solo");
    w.u8(2).i32(3).u32(1).guid(id(31)).str("Solo Guild");
    w.guid(id(32)).str("Solo Guild 2").i64(5).str("Solo Player");
    w.buf
}

pub fn organization() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 40, "Org");
    w.u8(4).u32(1).guid(id(41));
    w.buf
}

pub fn neutral() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 45, "Wild");
    w.buf
}

pub fn guild_v1() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 50, "Guild One");
    w.u8(1)
        .u32(1)
        .guid(id(51))
        .i32(7)
        .u32(1)
        .guid(id(52))
        .str("Old Guild");
    w.guid(id(53)).u32(1).guid(id(54)).i64(12).str("One");
    w.buf
}

pub fn guild_v2() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 60, "Guild Two");
    w.u8(1)
        .u32(1)
        .guid(id(61))
        .i32(8)
        .u32(1)
        .guid(id(62))
        .str("Feybreak Guild");
    w.guid(id(63))
        .i64(-1)
        .i64(-1)
        .u32(1)
        .guid(id(64))
        .i64(13)
        .str("Two");
    w.buf
}

pub fn guild_v3() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 70, "Guild Three");
    w.i32(-7).u8(1).u32(1).guid(id(71));
    w.i32(-7).i32(9).u32(1).guid(id(72)).str("Terraria Guild");
    w.guid(id(73))
        .i64(-1)
        .i64(-1)
        .i32(-7)
        .u32(1)
        .guid(id(74))
        .i64(14)
        .str("Three");
    w.buf
}

pub fn independent_v3() -> Vec<u8> {
    let mut w = W::new();
    group_start(&mut w, 80, "Solo Three");
    w.i32(-9).u8(2).u32(1).guid(id(81));
    w.i32(-9).i32(4).u32(1).guid(id(82)).str("Solo Guild 3");
    w.guid(id(83)).str("Solo 3").i64(-5).str("Player 3");
    w.buf
}

/// The groups in the made-up world: (enum value, raw bytes).
pub fn groups() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("EPalGroupType::Guild", guild_v4()),
        ("EPalGroupType::IndependentGuild", independent_v4()),
        ("EPalGroupType::Organization", organization()),
        ("EPalGroupType::Neutral", neutral()),
        ("EPalGroupType::SomethingNew", neutral()),
        ("EPalGroupType::Guild", guild_v1()),
        ("EPalGroupType::Guild", guild_v2()),
        ("EPalGroupType::Guild", guild_v3()),
        ("EPalGroupType::IndependentGuild", independent_v3()),
    ]
}

fn character_block(n: u8, nick: &str) -> Vec<u8> {
    let mut c = W::new();
    c.object(
        "SaveParameter",
        "PalIndividualCharacterSaveParameter",
        |w| {
            w.name("CharacterID", "SheepBall");
            w.byte("Level", 12 + n);
            w.enumeration("Gender", "EPalGenderType", "EPalGenderType::Female");
            w.prop(
                "PassiveSkillList",
                "ArrayProperty",
                |w| {
                    w.str("NameProperty").opt_guid(None);
                },
                |w| {
                    w.u32(2).str("Rare").str("PAL_ALLAttack_up1");
                },
            );
            w.text("NickName", nick);
            w.boolean("IsPlayer", n == 0);
            w.byte("Talent_HP", 70);
            w.int("Rank", 2);
            w.guid_struct("OwnerPlayerUId", id(5));
        },
    );
    c.none().bytes(&[0, 0, 0, 0]).guid(id(9 + n));
    c.buf
}

fn container_block(n: u8) -> Vec<u8> {
    let mut c = W::new();
    c.guid(id(90 + n)).guid(id(95 + n)).u8(n);
    c.buf
}

fn base_camp_block() -> Vec<u8> {
    let mut c = W::new();
    c.guid(id(100))
        .str("Base Ü")
        .u8(1)
        .transform(1.0)
        .f32(3500.5);
    c.guid(id(101)).transform(2.0).guid(id(102));
    c.buf
}

fn worker_block() -> Vec<u8> {
    let mut c = W::new();
    c.guid(id(103)).transform(3.0).u8(1).u8(2).guid(id(104));
    c.buf
}

fn map_model_block(n: u8) -> Vec<u8> {
    let mut c = W::new();
    c.guid(id(110 + n))
        .guid(id(111))
        .guid(id(112))
        .guid(id(113));
    c.i32(500).i32(1000).transform(4.0 + n as f64);
    c.guid(id(114))
        .guid(id(115))
        .guid(id(116))
        .guid(id(117))
        .u8(3);
    c.guid(id(118)).u32(1).i64(-42);
    c.buf
}

/// The `worldSaveData` structure's properties.
fn world_props(w: &mut W) {
    w.map(
        "CharacterSaveParameterMap",
        "StructProperty",
        "StructProperty",
        2,
        |w| {
            for (n, nick) in [(0u8, "Player"), (1, "Fluffy \u{1f411}")] {
                w.guid_struct("PlayerUId", id(1 + n))
                    .guid_struct("InstanceId", id(3 + n));
                w.none();
                w.byte_array("RawData", &character_block(n, nick)).none();
            }
        },
    );
    w.map(
        "CharacterContainerSaveData",
        "StructProperty",
        "StructProperty",
        1,
        |w| {
            w.guid_struct("ID", id(88)).none();
            w.struct_array("Slots", "PalCharacterSlotSaveData", 3, |w, i| {
                w.int("SlotIndex", i as i32);
                let block = if i == 1 {
                    Vec::new()
                } else {
                    container_block(i as u8)
                };
                w.byte_array("RawData", &block).none();
            });
            w.none();
        },
    );
    let groups = groups();
    w.map(
        "GroupSaveDataMap",
        "StructProperty",
        "StructProperty",
        groups.len() as u32,
        |w| {
            for (i, (group_type, raw)) in groups.iter().enumerate() {
                w.guid(id(150 + i as u8));
                w.enumeration("GroupType", "EPalGroupType", group_type);
                w.byte_array("RawData", raw).none();
            }
        },
    );
    w.map(
        "BaseCampSaveData",
        "StructProperty",
        "StructProperty",
        1,
        |w| {
            w.guid(id(100));
            w.byte_array("RawData", &base_camp_block());
            w.object(
                "WorkerDirector",
                "PalBaseCampSaveData_WorkerDirector",
                |w| {
                    w.byte_array("RawData", &worker_block());
                },
            );
            w.map("ModuleMap", "EnumProperty", "StructProperty", 1, |w| {
                w.str("EPalBaseCampModuleType::Energy")
                    .int("Power", 3)
                    .none();
            });
            w.none();
        },
    );
    w.struct_array("MapObjectSaveData", "PalMapObjectSaveData", 2, |w, i| {
        w.name(
            "MapObjectId",
            if i == 0 {
                "PalBoxV2"
            } else {
                "DisplayCharacter"
            },
        );
        w.object("Model", "PalMapObjectModelSaveData", |w| {
            w.byte_array("RawData", &map_model_block(i as u8));
        });
        w.none();
    });
    w.object(
        "InvaderDeclarationSaveData",
        "PalInvaderDeclarationSaveData",
        |w| {
            w.set("ValidatedStartPointIds", "StructProperty", 2, |w| {
                w.guid(id(120)).guid(id(121));
            });
        },
    );
    w.object("Misc", "MadeUp", misc_props);
}

/// Every other kind of value.
fn misc_props(w: &mut W) {
    w.prop(
        "WithId",
        "IntProperty",
        |w| {
            w.opt_guid(Some(id(130)));
        },
        |w| {
            w.i32(-5);
        },
    );
    w.prop(
        "Small",
        "UInt16Property",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.u16(65535);
        },
    );
    w.prop(
        "Medium",
        "UInt32Property",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.u32(4_000_000_000);
        },
    );
    w.prop(
        "Big",
        "Int64Property",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.i64(i64::MIN);
        },
    );
    w.prop(
        "Bigger",
        "UInt64Property",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.u64(u64::MAX);
        },
    );
    w.prop(
        "Fixed",
        "FixedPoint64Property",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.i32(123_456);
        },
    );
    w.prop(
        "Ratio",
        "FloatProperty",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.f32(-0.0);
        },
    );
    w.prop(
        "NotANumber",
        "FloatProperty",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.f32(f32::from_bits(0x7fc0_1234));
        },
    );
    w.text("Empty", "");
    w.text("Escapes", "a\\b\tc\nd\re");
    w.text("Wide", "Ελληνικά");
    w.prop(
        "HighBytes",
        "StrProperty",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.raw_str(b"caf\xe9");
        },
    );
    w.prop(
        "LoneSurrogate",
        "StrProperty",
        |w| {
            w.opt_guid(None);
        },
        |w| {
            w.i32(-3).u16(0x41).u16(0xdc00).u16(0);
        },
    );
    w.boolean("Yes", true).boolean("No", false);
    w.prop(
        "FlagWithId",
        "BoolProperty",
        |w| {
            w.u8(2).opt_guid(Some(id(131)));
        },
        |_| {},
    );
    w.prop(
        "Mood",
        "EnumProperty",
        |w| {
            w.str("EMood").opt_guid(Some(id(132)));
        },
        |w| {
            w.str("EMood::Happy");
        },
    );
    w.prop(
        "Labelled",
        "ByteProperty",
        |w| {
            w.str("EPalWorkSuitability").opt_guid(None);
        },
        |w| {
            w.str("EPalWorkSuitability::Mining");
        },
    );
    w.structure("When", "DateTime", |w| {
        w.u64(638_400_000_000_000_000);
    });
    w.structure("Where", "Vector", |w| {
        w.f64(1.5).f64(-2.25).f64(1e300);
    });
    w.structure("Turn", "Quat", |w| {
        w.f64(0.0).f64(0.5).f64(-0.5).f64(1.0);
    });
    w.structure("Tint", "LinearColor", |w| {
        w.f32(0.1).f32(0.2).f32(0.3).f32(1.0);
    });
    w.structure("Paint", "Color", |w| {
        w.u8(1).u8(2).u8(3).u8(255);
    });
    w.prop(
        "IdWithId",
        "StructProperty",
        |w| {
            w.str("Guid").guid(id(133)).opt_guid(Some(id(134)));
        },
        |w| {
            w.guid(id(135));
        },
    );
    w.prop(
        "Moods",
        "ArrayProperty",
        |w| {
            w.str("EnumProperty").opt_guid(Some(id(136)));
        },
        |w| {
            w.u32(2).str("EMood::Sad").str("EMood::Calm");
        },
    );
    w.prop(
        "NoNames",
        "ArrayProperty",
        |w| {
            w.str("NameProperty").opt_guid(None);
        },
        |w| {
            w.u32(0);
        },
    );
    w.prop(
        "IdList",
        "ArrayProperty",
        |w| {
            w.str("Guid").opt_guid(None);
        },
        |w| {
            w.u32(2).guid(id(137)).guid(id(138));
        },
    );
    w.byte_array("NoBytes", &[]);
    w.struct_array("Points", "Vector", 2, |w, i| {
        w.f64(i as f64).f64(0.0).f64(-1.0);
    });
    w.struct_array("Entries", "MadeUpEntry", 1, |w, _| {
        w.int("Inside", 1).none();
    });
    w.map("Numbers", "IntProperty", "FloatProperty", 2, |w| {
        w.i32(1).f32(1.0).i32(-2).f32(2.5);
    });
    w.map("Flags", "NameProperty", "BoolProperty", 1, |w| {
        w.str("Flag").u8(1);
    });
    w.map("Counts", "EnumProperty", "UInt16Property", 1, |w| {
        w.str("EMood::Happy").u16(9);
    });
    w.map("Sizes", "StructProperty", "UInt32Property", 1, |w| {
        // No hint for this key: a Guid.
        w.guid(id(139)).u32(7);
    });
    w.map("Totals", "StructProperty", "Int64Property", 1, |w| {
        w.guid(id(140)).i64(-8);
    });
    w.map("Things", "StructProperty", "StructProperty", 1, |w| {
        // No hint for this value: a property list.
        w.guid(id(141)).int("Count", 4).none();
    });
    w.set("Tags", "IntProperty", 2, |w| {
        // Sets that aren't structures are read as property lists.
        w.int("A", 1).none().none();
    });
    w.set("Shapes", "StructProperty", 1, |w| {
        w.int("Corners", 4).none();
    });
}

/// A made-up `Level.sav` (unpacked).
pub fn world() -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.int("Version", 100);
    w.structure("Timestamp", "DateTime", |w| {
        w.u64(1);
    });
    w.object("worldSaveData", "PalWorldSaveData", world_props);
    w.none().u32(0);
    w.buf
}

/// A made-up `LevelMeta.sav` (unpacked).
pub fn meta() -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.object("SaveData", "PalMetaSaveData", |w| {
        w.text("WorldName", "Made-up World");
        w.text("HostPlayerName", "Host");
        w.int("HostPlayerLevel", 30);
        w.int("InGameDay", 12);
    });
    w.none();
    w.buf
}

/// A world with only `props` inside `worldSaveData`.
fn small(props: impl FnOnce(&mut W)) -> Vec<u8> {
    let mut w = W::new();
    w.header();
    w.object("worldSaveData", "PalWorldSaveData", props);
    w.none();
    w.buf
}

fn one_group(props: impl FnOnce(&mut W)) -> Vec<u8> {
    small(|w| {
        w.map(
            "GroupSaveDataMap",
            "StructProperty",
            "StructProperty",
            1,
            |w| {
                w.guid(id(1));
                props(w);
                w.none();
            },
        );
    })
}

/// Small saves that each break one rule (or test an edge), by name.
pub fn edge_cases() -> Vec<(&'static str, Vec<u8>)> {
    let mut wrong_magic = world();
    wrong_magic[0] = b'X';
    let mut wrong_version = world();
    wrong_version[4] = 2;
    let mut cut = world();
    cut.truncate(cut.len() / 2);
    // The final `None` without its last 0 byte: both readers still accept it.
    let mut no_last_zero = small(|w| {
        w.int("A", 1);
    });
    no_last_zero.pop();
    vec![
        ("wrong-magic", wrong_magic),
        ("wrong-version", wrong_version),
        ("cut-in-half", cut),
        ("no-last-zero", no_last_zero),
        (
            "unknown-type",
            small(|w| {
                w.prop(
                    "X",
                    "FooProperty",
                    |w| {
                        w.opt_guid(None);
                    },
                    |w| {
                        w.i32(1);
                    },
                );
            }),
        ),
        (
            "byte-list-wrong-size",
            small(|w| {
                w.prop(
                    "X",
                    "ArrayProperty",
                    |w| {
                        w.str("ByteProperty").opt_guid(None);
                    },
                    |w| {
                        w.u32(3).bytes(&[1, 2, 3, 4]);
                    },
                );
            }),
        ),
        (
            "unknown-list",
            small(|w| {
                w.prop(
                    "X",
                    "ArrayProperty",
                    |w| {
                        w.str("IntProperty").opt_guid(None);
                    },
                    |w| {
                        w.u32(1).i32(5);
                    },
                );
            }),
        ),
        (
            "unknown-map-value",
            small(|w| {
                w.map("X", "IntProperty", "StrProperty", 1, |w| {
                    w.i32(1).str("x");
                });
            }),
        ),
        (
            "character-not-bytes",
            small(|w| {
                w.map(
                    "CharacterSaveParameterMap",
                    "StructProperty",
                    "StructProperty",
                    1,
                    |w| {
                        w.none().int("RawData", 3).none();
                    },
                );
            }),
        ),
        (
            "huge-count",
            small(|w| {
                w.map("X", "IntProperty", "IntProperty", u32::MAX, |w| {
                    w.i32(1).i32(2);
                });
            }),
        ),
        (
            "group-type-not-enum",
            one_group(|w| {
                w.name("GroupType", "EPalGroupType::Neutral");
                w.byte_array("RawData", &neutral());
            }),
        ),
        (
            "group-without-raw-data",
            one_group(|w| {
                w.enumeration("GroupType", "EPalGroupType", "EPalGroupType::Neutral");
            }),
        ),
        (
            "group-property-twice",
            one_group(|w| {
                w.enumeration("GroupType", "EPalGroupType", "EPalGroupType::Neutral");
                w.byte_array("RawData", &neutral());
                w.int("RawData", 1);
            }),
        ),
        (
            "group-no-layout-fits",
            one_group(|w| {
                w.enumeration("GroupType", "EPalGroupType", "EPalGroupType::Guild");
                w.byte_array("RawData", &[1, 2, 3]);
            }),
        ),
        (
            "guild-level-too-high",
            one_group(|w| {
                let mut g = guild_v4();
                // The base level is after the start, org type, 4 bytes, one base ID, and a
                // number: put 101 there. Older layouts then read it in their own way.
                let at = 16 + 4 + "Guild Four".len() + 1 + 4 + 64 + 1 + 4 + 4 + 16 + 4;
                g[at..at + 4].copy_from_slice(&101i32.to_le_bytes());
                w.enumeration("GroupType", "EPalGroupType", "EPalGroupType::Guild");
                w.byte_array("RawData", &g);
            }),
        ),
    ]
}

/// A small, repeatable random number source.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// `count` damaged copies of the made-up saves: a few bytes changed, some cut short.
pub fn damaged(count: usize, seed: u64) -> Vec<Vec<u8>> {
    let originals = [world(), meta()];
    let mut rng = Rng(seed);
    (0..count)
        .map(|i| {
            let mut data = originals[i % originals.len()].clone();
            for _ in 0..1 + rng.below(3) {
                let at = rng.below(data.len());
                data[at] = match rng.below(4) {
                    0 => 0,
                    1 => 0xff,
                    _ => rng.next() as u8,
                };
            }
            if rng.below(8) == 0 {
                let len = rng.below(data.len());
                data.truncate(len);
            }
            data
        })
        .collect()
}
