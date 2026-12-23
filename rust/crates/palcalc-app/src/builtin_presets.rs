//! The Passive Skill Presets a new copy of Rusty PalCalc starts with (the original ships
//! none). They are shown while `data/presets.json` doesn't exist yet
//! ([`crate::files::Store::load_presets_or_builtin`]); the first save, rename, or delete
//! writes them to that file, and from then on they are ordinary presets.
//!
//! Each is four required passives, a full set of passive slots, by internal name.

use crate::files::{PassivePresetRecord, PassivePresetsFile};

pub const BUILTIN_PRESETS: [(&str, [&str; 4]); 11] = [
    // Demon God, Musclehead, Legend, Ferocious.
    (
        "Combat Pal",
        ["PAL_ALLAttack_up3", "Noukin", "Legend", "PAL_ALLAttack_up2"],
    ),
    // Diamond Body, Burly Body, Heavyweight, Legend.
    (
        "Tank",
        ["Deffence_up3", "Deffence_up2", "Deffence_up2_2", "Legend"],
    ),
    // Remarkable Craftsmanship, Artisan, Work Slave, Lucky.
    (
        "Worker Pal",
        [
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_CorporateSlave",
            "Rare",
        ],
    ),
    // Remarkable Craftsmanship, Artisan, Heart of the Immovable King, Mastery of Fasting.
    (
        "Low-Upkeep Worker",
        [
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_Sanity_Down_3",
            "PAL_FullStomach_Down_3",
        ],
    ),
    // Remarkable Craftsmanship, Artisan, Work Slave, Vampiric.
    (
        "Night Shift Worker",
        [
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_CorporateSlave",
            "Vampire",
        ],
    ),
    // Swift, Legend, Runner, Eternal Engine.
    (
        "Mount",
        ["MoveSpeed_up_3", "Legend", "MoveSpeed_up_2", "Stamina_Up_3"],
    ),
    // Swift, Legend, Eternal Engine, Infinite Stamina.
    (
        "Flying Mount",
        ["MoveSpeed_up_3", "Legend", "Stamina_Up_3", "Stamina_Up_1"],
    ),
    // King of the Waves, Ace Swimmer, Sleek Stroke, Swift.
    (
        "Water Mount",
        [
            "SwimSpeed_up_3",
            "SwimSpeed_up_2",
            "SwimSpeed_up_1",
            "MoveSpeed_up_3",
        ],
    ),
    // Ranch Master, Farmhand, Remarkable Craftsmanship, Vampiric.
    (
        "Rancher",
        [
            "WorkSuitabilityAddRank_MonsterFarm_2",
            "WorkSuitabilityAddRank_MonsterFarm_1",
            "CraftSpeed_up3",
            "Vampire",
        ],
    ),
    // Vanguard, Stronghold Strategist, Motivational Leader, Healing Coach.
    (
        "Party Buddy",
        [
            "TrainerATK_UP_1",
            "TrainerDEF_UP_1",
            "TrainerWorkSpeed_UP_1",
            "AutoHPRegeneRate_Passive",
        ],
    ),
    // Mine Foreman, Logging Foreman, Motivational Leader, Wellness Watcher.
    (
        "Gathering Buddy",
        [
            "TrainerMining_up1",
            "TrainerLogging_up1",
            "TrainerWorkSpeed_UP_1",
            "PlayerSP_DecreaseRate_Passive",
        ],
    ),
];

/// The built-in presets as `presets.json` would hold them.
pub fn file() -> PassivePresetsFile {
    PassivePresetsFile {
        version: 1,
        presets: Some(
            BUILTIN_PRESETS
                .iter()
                .map(|(name, passives)| {
                    Some(PassivePresetRecord {
                        name: Some((*name).to_owned()),
                        required_passives: Some(
                            passives.iter().map(|p| Some((*p).to_owned())).collect(),
                        ),
                        optional_passives: Some(Vec::new()),
                    })
                })
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_data::GameData;

    /// Every passive is in the game data and pickable on the Target tab, and each preset
    /// fills four different slots. Catches a passive renamed by a game-data update.
    #[test]
    fn presets_name_real_passives() {
        let db = GameData::embedded();
        for (name, passives) in BUILTIN_PRESETS {
            for internal in passives {
                let i = db
                    .passive_by_internal_name(internal)
                    .unwrap_or_else(|| panic!("{name}: no passive {internal}"));
                assert!(
                    db.passive(i).is_standard,
                    "{name}: {internal} isn't a standard passive"
                );
            }
            let mut unique = passives.to_vec();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), 4, "{name}: four different passives");
        }
        let mut names: Vec<&str> = BUILTIN_PRESETS.iter().map(|(n, _)| *n).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), BUILTIN_PRESETS.len(), "names are unique");
    }

    /// Built-in presets only when presets.json is missing, and nothing is written.
    #[test]
    fn only_a_missing_file_gives_them() {
        use crate::files::{PRESETS_FILE, Store};
        let dir = std::env::temp_dir().join(format!("palcalc-builtin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let count = |dir: &std::path::Path| {
            let file = Store::new(dir).load_presets_or_builtin();
            file.presets.unwrap().len()
        };

        assert_eq!(count(&dir), BUILTIN_PRESETS.len());
        assert!(!dir.join(PRESETS_FILE).exists(), "nothing written");

        // Saved with no presets (all deleted): stays empty.
        Store::new(&dir).save_presets(&PassivePresetsFile::default());
        assert_eq!(count(&dir), 0);

        // A file that can't be read: no presets, as before.
        std::fs::write(dir.join(PRESETS_FILE), "not json").unwrap();
        assert_eq!(count(&dir), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
