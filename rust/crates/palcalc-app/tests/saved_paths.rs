//! `data/paths.json`: each card's saved breeding paths read back the same, keep only the
//! paths the window shows, and a broken file or one from other game data is set aside.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use palcalc_app::Grids;
use palcalc_app::files::Store;
use palcalc_app::saved_paths::{FORMAT, PATHS_FILE, PathsFile, SavedPaths, compact};
use palcalc_data::{AttackRef, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, PalInstanceId, PalLocation};
use palcalc_solver::attacks::Method;
use palcalc_solver::native::{BredStep, IvRange, OwnedStep, Solution, Step, StepKind, SurgeryOp};
use palcalc_solver::ticks::Ticks;

fn pal(slot: i32, species: u32) -> PalInstance {
    PalInstance {
        pal: PalIdx(species),
        instance_id: Some(PalInstanceId {
            player_uid: palcalc_gvas::Guid([1; 16]),
            instance_id: palcalc_gvas::Guid([slot as u8; 16]),
        }),
        external_container_id: None,
        nickname: Some(format!("Pal {slot}")),
        level: 10 + slot,
        owner_player_id: Some("owner".into()),
        location: PalLocation {
            container_id: "box".into(),
            location_type: LocationType::Palbox,
            index: slot,
        },
        gender: Gender::Female,
        passives: vec![
            PassiveRef::Known(PassiveIdx(3)),
            PassiveRef::Unrecognized("Odd".into()),
        ],
        rank: 1,
        attacks: vec![AttackRef::Random],
        equipped_attacks: Vec::new(),
        is_on_expedition: false,
        iv_hp: 50,
        iv_shot: 60,
        iv_defense: 70,
        iv_melee: 0,
    }
}

fn step(species: u32, kind: StepKind) -> Step {
    let iv = IvRange {
        relevant: true,
        min: 10,
        max: 90,
    };
    Step {
        pal: PalIdx(species),
        gender: Gender::Wildcard,
        kind,
        passives: vec![PassiveRef::Known(PassiveIdx(3)), PassiveRef::Random],
        actual_passives: vec![PassiveRef::Known(PassiveIdx(3))],
        ivs: [iv; 3],
        effort: Ticks(1_000 + i64::from(species)),
        self_effort: Ticks(100),
        total_steps: 1,
        total_wild: 0,
        total_eggs: 2,
        gold: 0,
        expected_cakes: 0,
    }
}

fn owned(source: usize) -> StepKind {
    StepKind::Owned(OwnedStep {
        source,
        attacks: None,
        training: None,
        reversed: false,
    })
}

fn bred(parent1: usize, parent2: usize) -> StepKind {
    StepKind::Bred(Box::new(BredStep {
        parent1,
        parent2,
        eggs: 3,
        passives_probability: 0.123_456_7,
        ivs_probability: 1.0,
        method: Method::Ordinary,
        attacks: None,
        inheritance: None,
    }))
}

/// Two paths: 7 (step 6, bred from steps 1 and 2, then surgery) and 5 (bred from step 0
/// and the wild step 4). Step 3, and so owned Pal 3, isn't used; nor is owned Pal 2.
fn solution() -> Solution {
    Solution {
        steps: vec![
            step(1, owned(4)),
            step(2, owned(1)),
            step(3, owned(0)),
            step(4, owned(3)),
            step(
                5,
                StepKind::Wild {
                    random_passives: 1,
                    captures: 2,
                    attacks: None,
                    training: None,
                },
            ),
            step(6, bred(0, 4)),
            step(7, bred(1, 2)),
            step(
                8,
                StepKind::Surgery {
                    input: 6,
                    operations: vec![SurgeryOp {
                        removed: None,
                        added: PassiveRef::Known(PassiveIdx(9)),
                        gold: 500,
                    }],
                },
            ),
        ],
        paths: vec![7, 5],
        is_canceled: false,
    }
}

fn pals() -> Vec<PalInstance> {
    (0..5).map(|i| pal(i, 20 + i as u32)).collect()
}

fn folder(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-paths-rust"));
    let _ = std::fs::remove_dir_all(&root);
    root
}

#[test]
fn only_the_shown_paths_and_their_pals_are_kept() {
    let (solution, pals) = (solution(), pals());
    // Both paths: every step but step 3, and none of Pals 2 and 3.
    let (both, kept) = compact(&solution, &pals, &[7, 5]);
    assert_eq!(both.steps.len(), 7);
    assert_eq!(
        kept,
        vec![pals[0].clone(), pals[1].clone(), pals[4].clone()]
    );
    // Each owned step still points at its own Pal, though Pal 4 moved to place 2.
    for (step, before) in both.steps.iter().zip(&solution.steps) {
        if let (StepKind::Owned(now), StepKind::Owned(was)) = (&step.kind, &before.kind) {
            assert_eq!(kept[now.source], pals[was.source]);
        }
    }
    assert_eq!(
        both.paths
            .iter()
            .map(|&p| both.steps[p].pal)
            .collect::<Vec<_>>(),
        vec![PalIdx(8), PalIdx(6)],
        "best first, as before"
    );

    // Just path 7: Pal steps 1 and 2, the bred Pal, and the surgery.
    let (one, kept) = compact(&solution, &pals, &[7]);
    assert_eq!(one.paths.len(), 1);
    assert_eq!(
        one.steps.iter().map(|s| s.pal.0).collect::<Vec<_>>(),
        vec![2, 3, 7, 8]
    );
    assert_eq!(kept, vec![pals[0].clone(), pals[1].clone()]);
    let StepKind::Surgery { input, .. } = &one.steps[3].kind else {
        panic!("the surgery stays last");
    };
    assert_eq!(*input, 2);
    let StepKind::Bred(b) = &one.steps[2].kind else {
        panic!("then the bred Pal");
    };
    assert_eq!((b.parent1, b.parent2), (0, 1));
    // Each owned step still points at its own Pal.
    for (step, before) in one.steps[..2].iter().zip([1, 0]) {
        let StepKind::Owned(o) = &step.kind else {
            panic!()
        };
        assert_eq!(kept[o.source], pals[before]);
    }
}

#[test]
fn paths_read_back_the_same() {
    let data = folder("round-trip");
    let mut cards = BTreeMap::new();
    cards.insert(
        "a1".to_owned(),
        SavedPaths {
            world_folder: "/saves/w".into(),
            save_modified_ms: 1_700_000_000_123,
            selected: 1,
            outcome: "Found 2 paths.".into(),
            status: "Finished.".into(),
            elapsed: "0:03".into(),
            grids: Grids::default(),
            solution: solution(),
            pals: pals(),
        },
    );
    let file = PathsFile {
        cards,
        ..PathsFile::default()
    };
    let mut store = Store::new(&data);
    store.save_paths(&file);
    assert_eq!(store.notice(), "");
    assert!(data.join(PATHS_FILE).is_file());
    assert!(!data.join(format!("{PATHS_FILE}.tmp")).exists());
    assert_eq!(Store::new(&data).load_paths(), file);

    // Forgetting a deleted card.
    let mut kept = file.clone();
    kept.keep_cards(&["b2"]);
    assert!(kept.cards.is_empty());
}

#[test]
fn a_broken_file_is_set_aside() {
    let data = folder("broken");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join(PATHS_FILE), "{ not json").unwrap();
    let mut store = Store::new(&data);
    assert_eq!(store.load_paths(), PathsFile::default());
    assert_eq!(
        std::fs::read_to_string(data.join("paths.bad.json")).unwrap(),
        "{ not json"
    );
    assert!(
        store.notice().contains("paths.bad.json"),
        "{}",
        store.notice()
    );
}

#[test]
fn paths_from_other_game_data_are_dropped() {
    let data = folder("other-data");
    let mut file = PathsFile::default();
    file.cards.insert(
        "a1".into(),
        SavedPaths {
            world_folder: "/saves/w".into(),
            save_modified_ms: 0,
            selected: 0,
            outcome: String::new(),
            status: String::new(),
            elapsed: String::new(),
            grids: Grids::default(),
            solution: solution(),
            pals: pals(),
        },
    );
    for changed in [
        PathsFile {
            game_data: "0000000000000000".into(),
            ..file.clone()
        },
        PathsFile {
            format: FORMAT + 1,
            ..file.clone()
        },
    ] {
        let mut store = Store::new(&data);
        store.save_paths(&changed);
        let mut store = Store::new(&data);
        assert!(store.load_paths().cards.is_empty());
        assert_eq!(store.notice(), "", "not a broken file");
        assert!(!data.join("paths.bad.json").exists());
    }
}
