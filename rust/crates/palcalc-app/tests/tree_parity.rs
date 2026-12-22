//! Checks the breeding tree ([`palcalc_app::tree`]) against the C# Avalonia app's
//! layout builder and zoom math (through `rust/parity/PalCalc.AppParityDump tree`).
//! Each sample graph is rebuilt from the dump, laid out, and compared card by card:
//! position, labels, passives, and connectors. Zoom, Fit, pan, and the wheel factor
//! are compared too.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

use std::path::Path;

use common::{app_dump, skip};
use palcalc_app::Context;
use palcalc_app::location::Grids;
use palcalc_app::tree::{
    PassiveRole, PassiveTier, TreeInput, TreeSource, ViewState, layout, zoom_label,
};
use palcalc_data::{AttackRef, GameData, Gender, PassiveRef, RANDOM_INTERNAL_NAME};
use palcalc_savegame::{LocationType, PalInstance, PalLocation};
use palcalc_solver::attacks::{Method, Mode};
use palcalc_solver::native::{
    BredStep, Inheritance, IvRange, Loadout, OwnedStep, Solution, Step, StepKind, SurgeryOp,
};
use palcalc_solver::ticks::Ticks;
use serde_json::{Value, json};

const SAMPLES: &[&str] = &[
    "owned",
    "owned-party",
    "owned-base",
    "owned-palbox-size",
    "owned-reverser",
    "wild",
    "wild-reverser",
    "wild-any",
    "bred",
    "surgery",
    "surgery-add",
    "composite",
    "shared",
    "same-parent",
    "chain",
    "attacks",
];

#[test]
fn tree_samples_match_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let cases: Vec<Value> = SAMPLES.iter().map(|name| json!({ "name": name })).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dumped = app_dump("tree", "tree", &cases, root);
    assert_eq!(dumped.len(), cases.len());

    let view = dumped[0]["view"].as_array().expect("view cases");
    check_view(view);

    for (case, dump) in cases.iter().zip(&dumped) {
        let name = case["name"].as_str().unwrap();
        let built = rebuild(db, dump);
        let ctx = Context {
            db,
            pals: &built.pals,
            grids: &built.grids,
        };
        let owners: Vec<(String, String)> = dump["ownerNames"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_owned()))
            .collect();
        let layout = layout(&TreeInput {
            solution: &built.solution,
            root: built.root,
            ctx: &ctx,
            required_passives: &built.required,
            optional_passives: &built.optional,
            required_attacks: &built.attacks,
            owner_names: &owners,
        });
        compare_layout(name, &layout, dump);
    }
}

struct Built {
    solution: Solution,
    pals: Vec<PalInstance>,
    grids: Grids,
    root: usize,
    required: Vec<palcalc_data::PassiveIdx>,
    optional: Vec<palcalc_data::PassiveIdx>,
    attacks: Vec<palcalc_data::AttackIdx>,
}

fn rebuild(db: &GameData, dump: &Value) -> Built {
    let mut grids = Grids::default();
    for size in &mut grids.sizes {
        if size.0 == LocationType::Palbox {
            *size = (
                LocationType::Palbox,
                dump["palboxWidth"].as_i64().unwrap() as i32,
                Some(dump["palboxHeight"].as_i64().unwrap() as i32),
            );
        }
    }

    let nodes = dump["nodes"].as_array().unwrap();
    let mut pals = Vec::new();
    let mut source_of = vec![None; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        if node["kind"] == "owned" {
            source_of[i] = Some(pals.len());
            pals.push(instance(db, node));
        }
    }

    let mut steps = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        steps.push(step(db, node, i, &source_of));
    }

    Built {
        solution: Solution {
            steps,
            paths: vec![dump["root"].as_u64().unwrap() as usize],
            is_canceled: false,
        },
        pals,
        grids,
        root: dump["root"].as_u64().unwrap() as usize,
        required: passive_ids(db, &dump["requiredPassives"]),
        optional: passive_ids(db, &dump["optionalPassives"]),
        attacks: attack_ids(db, &dump["requiredAttacks"]),
    }
}

fn instance(db: &GameData, node: &Value) -> PalInstance {
    PalInstance {
        pal: db
            .pal_by_internal_name(node["pal"].as_str().unwrap())
            .expect("known pal"),
        instance_id: None,
        external_container_id: None,
        nickname: {
            let n = node["nickname"].as_str().unwrap_or("");
            if n.is_empty() {
                None
            } else {
                Some(n.to_owned())
            }
        },
        level: 1,
        owner_player_id: {
            let n = node["owner"].as_str().unwrap_or("");
            if n.is_empty() {
                None
            } else {
                Some(n.to_owned())
            }
        },
        location: PalLocation {
            container_id: node["containerId"].as_str().unwrap_or("").to_owned(),
            location_type: location_type(node["locationType"].as_str().unwrap_or("Palbox")),
            index: node["locationIndex"].as_i64().unwrap_or(0) as i32,
        },
        gender: gender(node["saveGender"].as_str().unwrap_or("NONE")),
        passives: passives(db, &node["instancePassives"]),
        rank: 1,
        attacks: Vec::new(),
        equipped_attacks: Vec::new(),
        is_on_expedition: false,
        iv_hp: node["ivHp"].as_i64().unwrap_or(0) as i32,
        iv_shot: node["ivShot"].as_i64().unwrap_or(0) as i32,
        iv_defense: node["ivDefense"].as_i64().unwrap_or(0) as i32,
        iv_melee: 0,
    }
}

fn step(db: &GameData, node: &Value, index: usize, source_of: &[Option<usize>]) -> Step {
    let kind = match node["kind"].as_str().unwrap() {
        "owned" => StepKind::Owned(OwnedStep {
            source: source_of[index].unwrap(),
            attacks: None,
            training: None,
            reversed: gender(node["gender"].as_str().unwrap())
                != gender(node["saveGender"].as_str().unwrap_or("NONE")),
        }),
        "wild" => StepKind::Wild {
            random_passives: node["randomPassives"].as_u64().unwrap_or(0) as usize,
            captures: node["captures"].as_i64().unwrap_or(1) as i32,
            attacks: None,
            training: None,
        },
        "bred" => StepKind::Bred(Box::new(BredStep {
            parent1: node["parent1"].as_u64().unwrap() as usize,
            parent2: node["parent2"].as_u64().unwrap() as usize,
            eggs: node["eggs"].as_i64().unwrap_or(0) as i32,
            passives_probability: 0.5,
            ivs_probability: 1.0,
            method: Method::Ordinary,
            attacks: None,
            inheritance: inheritance(db, node),
        })),
        "surgery" => StepKind::Surgery {
            input: node["input"].as_u64().unwrap() as usize,
            operations: node["operations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|op| SurgeryOp {
                    removed: op
                        .get("removed")
                        .and_then(|v| v.as_str())
                        .map(|n| passive(db, n, false)),
                    added: passive(db, op["added"].as_str().unwrap(), false),
                    gold: 0,
                })
                .collect(),
        },
        "composite" => {
            let male = node["male"].as_u64().unwrap() as usize;
            let female = node["female"].as_u64().unwrap() as usize;
            StepKind::CompositeOwned {
                male: OwnedStep {
                    source: source_of[male].unwrap(),
                    attacks: None,
                    training: None,
                    reversed: false,
                },
                female: OwnedStep {
                    source: source_of[female].unwrap(),
                    attacks: None,
                    training: None,
                    reversed: false,
                },
            }
        }
        other => panic!("unknown kind {other}"),
    };
    Step {
        pal: db
            .pal_by_internal_name(node["pal"].as_str().unwrap())
            .expect("known pal"),
        gender: gender(node["gender"].as_str().unwrap()),
        kind,
        passives: passives(db, &node["passives"]),
        actual_passives: passives(db, &node["actualPassives"]),
        ivs: ivs(&node["ivs"]),
        effort: Ticks(node["effort"].as_i64().unwrap()),
        self_effort: Ticks(node["selfEffort"].as_i64().unwrap()),
        total_steps: 0,
        total_wild: 0,
        total_eggs: 0,
        gold: node["gold"].as_i64().unwrap() as i32,
        expected_cakes: 0,
    }
}

fn inheritance(db: &GameData, node: &Value) -> Option<Inheritance> {
    let p1 = node.get("parent1Loadout")?.as_array()?;
    let p2 = node.get("parent2Loadout")?.as_array()?;
    Some(Inheritance {
        mode: Mode::Normal,
        parent1_loadout: p1
            .iter()
            .map(|v| loadout(db, v.as_str().unwrap()))
            .collect(),
        parent2_loadout: p2
            .iter()
            .map(|v| loadout(db, v.as_str().unwrap()))
            .collect(),
        inherited: Vec::new(),
        child_learned: Vec::new(),
        attack_probability: 1.0,
    })
}

fn loadout(db: &GameData, internal: &str) -> Loadout {
    if internal == RANDOM_INTERNAL_NAME {
        Loadout::Any
    } else {
        Loadout::Attack(db.attack_by_internal_name(internal))
    }
}

fn passives(db: &GameData, value: &Value) -> Vec<PassiveRef> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            passive(
                db,
                p["internal"].as_str().unwrap_or(""),
                p["random"].as_bool().unwrap_or(false),
            )
        })
        .collect()
}

fn passive(db: &GameData, internal: &str, random: bool) -> PassiveRef {
    if random || internal == RANDOM_INTERNAL_NAME {
        PassiveRef::Random
    } else if let Some(i) = db.passive_by_internal_name(internal) {
        PassiveRef::Known(i)
    } else {
        PassiveRef::Unrecognized(internal.to_owned())
    }
}

fn passive_ids(db: &GameData, value: &Value) -> Vec<palcalc_data::PassiveIdx> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| db.passive_by_internal_name(v.as_str().unwrap_or("")))
        .collect()
}

fn attack_ids(db: &GameData, value: &Value) -> Vec<palcalc_data::AttackIdx> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(
            |v| match db.attack_by_internal_name(v.as_str().unwrap_or("")) {
                AttackRef::Known(i) => Some(i),
                _ => None,
            },
        )
        .collect()
}

fn ivs(value: &Value) -> [IvRange; 3] {
    let list = value.as_array().unwrap();
    [0, 1, 2].map(|i| IvRange {
        relevant: list[i]["relevant"].as_bool().unwrap_or(false),
        min: list[i]["min"].as_i64().unwrap_or(-1) as i32,
        max: list[i]["max"].as_i64().unwrap_or(-1) as i32,
    })
}

fn gender(name: &str) -> Gender {
    match name {
        "MALE" => Gender::Male,
        "FEMALE" => Gender::Female,
        "WILDCARD" => Gender::Wildcard,
        "OPPOSITE_WILDCARD" => Gender::OppositeWildcard,
        _ => Gender::None,
    }
}

fn location_type(name: &str) -> LocationType {
    match name {
        "PlayerParty" => LocationType::PlayerParty,
        "Base" => LocationType::Base,
        "ViewingCage" => LocationType::ViewingCage,
        "Custom" => LocationType::Custom,
        "DimensionalPalStorage" => LocationType::DimensionalPalStorage,
        "GlobalPalStorage" => LocationType::GlobalPalStorage,
        _ => LocationType::Palbox,
    }
}

fn compare_layout(name: &str, layout: &palcalc_app::tree::TreeLayout, dump: &Value) {
    assert_close(name, "width", layout.width, dump["width"].as_f64().unwrap());
    assert_close(
        name,
        "height",
        layout.height,
        dump["height"].as_f64().unwrap(),
    );
    let nodes = dump["layoutNodes"].as_array().unwrap();
    assert_eq!(layout.nodes.len(), nodes.len(), "{name}: node count");
    for (got, want) in layout.nodes.iter().zip(nodes) {
        let label = format!("{name} {}", want["speciesName"]);
        assert_eq!(got.id, want["id"].as_i64().unwrap() as i32, "{label} id");
        assert_close(&label, "x", got.x, want["x"].as_f64().unwrap());
        assert_close(&label, "y", got.y, want["y"].as_f64().unwrap());
        assert_close(&label, "width", got.width, want["width"].as_f64().unwrap());
        assert_close(
            &label,
            "height",
            got.height,
            want["height"].as_f64().unwrap(),
        );
        assert_eq!(
            source_name(got.source),
            want["source"].as_str().unwrap(),
            "{label} source"
        );
        assert_eq!(
            got.source_label,
            want["sourceLabel"].as_str().unwrap(),
            "{label} sourceLabel"
        );
        assert_eq!(
            got.species_name,
            want["speciesName"].as_str().unwrap(),
            "{label} species"
        );
        assert_eq!(
            got.internal_name,
            want["internalName"].as_str().unwrap(),
            "{label} internal"
        );
        assert_eq!(
            got.gender_label,
            want["genderLabel"].as_str().unwrap(),
            "{label} genderLabel"
        );
        assert_eq!(
            got.gender_symbol,
            want["genderSymbol"].as_str().unwrap(),
            "{label} genderSymbol"
        );
        assert_eq!(
            got.uses_gender_reverser,
            want["usesGenderReverser"].as_bool().unwrap(),
            "{label} reverser"
        );
        assert_eq!(
            got.reverser_symbol,
            want["reverserSymbol"].as_str().unwrap(),
            "{label} reverserSymbol"
        );
        assert_eq!(
            got.title_text,
            want["titleText"].as_str().unwrap(),
            "{label} title"
        );
        assert_eq!(
            got.nickname,
            want["nickname"].as_str().unwrap(),
            "{label} nickname"
        );
        assert_eq!(
            got.owner_text,
            want["ownerText"].as_str().unwrap(),
            "{label} owner"
        );
        assert_eq!(
            got.location_text,
            want["locationText"].as_str().unwrap(),
            "{label} location"
        );
        assert_eq!(
            got.detail_text,
            want["detailText"].as_str().unwrap(),
            "{label} detail"
        );
        assert_eq!(
            got.ivs_text,
            want["ivsText"].as_str().unwrap(),
            "{label} ivs"
        );
        assert_eq!(got.iv_hp, want["ivHp"].as_str().unwrap(), "{label} ivHp");
        assert_eq!(
            got.iv_attack,
            want["ivAttack"].as_str().unwrap(),
            "{label} ivAttack"
        );
        assert_eq!(
            got.iv_defense,
            want["ivDefense"].as_str().unwrap(),
            "{label} ivDefense"
        );
        assert_eq!(
            got.attacks_text,
            want["attacksText"].as_str().unwrap(),
            "{label} attacks"
        );
        assert_eq!(
            got.initials,
            want["initials"].as_str().unwrap(),
            "{label} initials"
        );
        assert_eq!(
            got.is_target,
            want["isTarget"].as_bool().unwrap(),
            "{label} target"
        );
        assert_eq!(
            got.gold_cost,
            want["goldCost"].as_i64().unwrap() as i32,
            "{label} gold"
        );
        let chips = want["passives"].as_array().unwrap();
        assert_eq!(got.passives.len(), chips.len(), "{label} passive count");
        for (chip, want) in got.passives.iter().zip(chips) {
            assert_eq!(
                chip.name,
                want["name"].as_str().unwrap(),
                "{label} passive name"
            );
            assert_eq!(
                role_name(chip.role),
                want["role"].as_str().unwrap(),
                "{label} role"
            );
            assert_eq!(
                chip.rank,
                want["rank"].as_i64().unwrap() as i32,
                "{label} rank"
            );
            assert_eq!(
                tier_name(chip.tier),
                want["tier"].as_str().unwrap(),
                "{label} tier"
            );
            assert_eq!(
                chip.chevron_count,
                want["chevronCount"].as_i64().unwrap() as i32,
                "{label} chevrons"
            );
            assert_eq!(
                chip.points_down,
                want["pointsDown"].as_bool().unwrap(),
                "{label} pointsDown"
            );
        }
    }
    let edges = dump["edges"].as_array().unwrap();
    assert_eq!(layout.edges.len(), edges.len(), "{name}: edge count");
    for (got, want) in layout.edges.iter().zip(edges) {
        assert_close(
            name,
            "startX",
            got.start_x,
            want["startX"].as_f64().unwrap(),
        );
        assert_close(
            name,
            "startY",
            got.start_y,
            want["startY"].as_f64().unwrap(),
        );
        assert_close(name, "endX", got.end_x, want["endX"].as_f64().unwrap());
        assert_close(name, "endY", got.end_y, want["endY"].as_f64().unwrap());
        assert_close(
            name,
            "control1X",
            got.control1_x,
            want["control1X"].as_f64().unwrap(),
        );
        assert_close(
            name,
            "control1Y",
            got.control1_y,
            want["control1Y"].as_f64().unwrap(),
        );
        assert_close(
            name,
            "control2X",
            got.control2_x,
            want["control2X"].as_f64().unwrap(),
        );
        assert_close(
            name,
            "control2Y",
            got.control2_y,
            want["control2Y"].as_f64().unwrap(),
        );
    }
}

fn check_view(cases: &[Value]) {
    let got = |name: &str| -> ViewState {
        match name {
            "fit-small" => ViewState::fit(336.0, 180.0, 1280.0, 640.0),
            "fit-large" => ViewState::fit(2400.0, 1600.0, 800.0, 500.0),
            "fit-empty" => ViewState::fit(0.0, 180.0, 1280.0, 640.0),
            "centered" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0),
            "zoom-at" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0)
                .zoom_at(2.0, 100.0, 50.0, 2000.0, 1200.0, 800.0, 500.0),
            "wheel" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0).zoom_at(
                1.1f64.powf(1.0),
                40.0,
                20.0,
                2000.0,
                1200.0,
                800.0,
                500.0,
            ),
            "button-in" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0)
                .zoom_at(1.15, 400.0, 250.0, 2000.0, 1200.0, 800.0, 500.0),
            "button-out" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0).zoom_at(
                1.0 / 1.15,
                400.0,
                250.0,
                2000.0,
                1200.0,
                800.0,
                500.0,
            ),
            "pan" => ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0)
                .pan(30.0, -12.0, 2000.0, 1200.0, 800.0, 500.0),
            "min-zoom" => {
                let mut tiny = ViewState::IDENTITY;
                for _ in 0..40 {
                    tiny = tiny.zoom_at(0.5, 0.0, 0.0, 2000.0, 1200.0, 800.0, 500.0);
                }
                tiny
            }
            "max-zoom" => {
                let mut huge = ViewState::IDENTITY;
                for _ in 0..40 {
                    huge = huge.zoom_at(2.0, 10.0, 10.0, 400.0, 200.0, 800.0, 500.0);
                }
                huge
            }
            other => panic!("unknown view case {other}"),
        }
    };
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let state = got(name);
        assert_close(name, "zoom", state.zoom, case["zoom"].as_f64().unwrap());
        assert_close(
            name,
            "scrollX",
            state.scroll_x,
            case["scrollX"].as_f64().unwrap(),
        );
        assert_close(
            name,
            "scrollY",
            state.scroll_y,
            case["scrollY"].as_f64().unwrap(),
        );
        if name == "fit-small" {
            assert_eq!(zoom_label(state.zoom), "Zoom: 150%");
        }
    }
}

fn source_name(source: TreeSource) -> &'static str {
    match source {
        TreeSource::Owned => "Owned",
        TreeSource::Wild => "Wild",
        TreeSource::Bred => "Bred",
        TreeSource::Surgery => "Surgery",
        TreeSource::Composite => "Composite",
        TreeSource::Other => "Other",
    }
}

fn role_name(role: PassiveRole) -> &'static str {
    match role {
        PassiveRole::Normal => "Normal",
        PassiveRole::Required => "Required",
        PassiveRole::Optional => "Optional",
        PassiveRole::Random => "Random",
    }
}

fn tier_name(tier: PassiveTier) -> &'static str {
    match tier {
        PassiveTier::Silver => "Silver",
        PassiveTier::Gold => "Gold",
        PassiveTier::Rainbow => "Rainbow",
        PassiveTier::Negative => "Negative",
        PassiveTier::Random => "Random",
    }
}

fn assert_close(case: &str, field: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() < 0.001,
        "{case} {field}: rust {got} csharp {want}"
    );
}
