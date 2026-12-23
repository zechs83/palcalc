//! Checks the breeding tree ([`palcalc_app::tree`]). Each sample graph is rebuilt,
//! laid out, and compared card by card with the saved answers: position, labels,
//! passives, and connectors. Zoom, Fit, pan, and the wheel factor are saved too.

mod common;

use palcalc_app::Context;
use palcalc_app::location::Grids;
use palcalc_app::tree::{
    PassiveRole, PassiveTier, TreeInput, TreeSource, ViewState, layout, segment_crosses, zoom_label,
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

/// The combined owned pair is one card, as in the original: no cards feed it, and it
/// lists the male and the female Pal side by side, which makes it taller.
fn check_combined_card(layout: &palcalc_app::tree::TreeLayout) {
    let combined: Vec<_> = layout
        .nodes
        .iter()
        .filter(|n| n.source == TreeSource::Composite)
        .collect();
    assert_eq!(combined.len(), 1, "one combined card");
    let card = combined[0];
    assert!(
        layout.edges.iter().all(|e| e.child != card.id),
        "nothing feeds the combined card"
    );
    assert_eq!(
        layout.nodes.len(),
        3,
        "the bred Pal, the pair, and the other parent"
    );
    let sides: Vec<_> = card
        .pair
        .iter()
        .map(|s| (s.gender_label.as_str(), s.gender_symbol.as_str()))
        .collect();
    assert_eq!(sides, [("Male", "♂"), ("Female", "♀")]);
    assert!(card.pair.iter().all(|s| s.owner_text == "Owned by Robin"));
    assert!(
        card.pair
            .iter()
            .all(|s| s.location_text.starts_with("Palbox"))
    );
    assert_eq!(card.location_text, "");
    let other = layout
        .nodes
        .iter()
        .find(|n| n.source == TreeSource::Owned)
        .unwrap();
    assert_eq!(
        card.height - other.height,
        palcalc_app::tree::pair_block_height(&card.pair),
        "taller than a plain owned card by the pair block (both headers are the 52px minimum)"
    );
}

#[test]
fn tree_samples_hold() {
    let db = GameData::embedded();
    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(common::fixture_path("tree-samples.json")).unwrap(),
    )
    .unwrap();
    let samples = saved["samples"].as_array().unwrap();
    assert_eq!(samples.len(), SAMPLES.len());
    check_view(saved["viewNames"].as_array().unwrap());

    let mut layouts = Vec::new();
    let mut mixed_cards = 0;
    for dump in samples {
        let name = dump["name"].as_str().unwrap();
        assert!(SAMPLES.contains(&name), "unknown sample {name}");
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
        assert!(!layout.nodes.is_empty(), "{name}: no cards");
        if name == "composite" {
            check_combined_card(&layout);
        }
        if name == "shared" {
            check_reused_bred_pal(db, dump, &owners);
        }
        check_connectors(name, &layout);
        check_one_card_per_use(name, &layout);
        layouts.push(layout_json(name, &layout));

        // Cards list wanted passives first and a random one last, whatever order
        // the Pal holds them in: reverse every list and the cards still read that way.
        let mut reversed = built.solution.clone();
        for step in &mut reversed.steps {
            step.passives.reverse();
            step.actual_passives.reverse();
        }
        let mut reversed_pals = built.pals.clone();
        for pal in &mut reversed_pals {
            pal.passives.reverse();
        }
        let reversed_ctx = Context {
            db,
            pals: &reversed_pals,
            grids: &built.grids,
        };
        let flipped = palcalc_app::tree::layout(&TreeInput {
            solution: &reversed,
            root: built.root,
            ctx: &reversed_ctx,
            required_passives: &built.required,
            optional_passives: &built.optional,
            required_attacks: &built.attacks,
            owner_names: &owners,
        });
        for node in &flipped.nodes {
            let ranks: Vec<u8> = node.passives.iter().map(|p| role_rank(p.role)).collect();
            assert!(
                ranks.is_sorted(),
                "{name}: {} pills out of order: {:?}",
                node.title_text,
                node.passives.iter().map(|p| &p.name).collect::<Vec<_>>()
            );
            mixed_cards += usize::from(ranks.first() != ranks.last());
        }
    }
    assert!(
        mixed_cards > 0,
        "a sample card mixes wanted and other passives"
    );
    common::lock_fixture("tree-layouts.json", &json!(layouts));
}

/// A card's saved answer with its use count added (outside `json!`, which runs out of
/// macro depth on a card).
fn with_uses(uses: i32, mut card: Value) -> Value {
    card["uses"] = json!(uses);
    card
}

fn layout_json(name: &str, layout: &palcalc_app::tree::TreeLayout) -> Value {
    json!({
        "name": name,
        "width": layout.width,
        "height": layout.height,
        "nodes": layout.nodes.iter().map(|node| with_uses(node.uses, json!({
            "id": node.id,
            "x": node.x,
            "y": node.y,
            "width": node.width,
            "height": node.height,
            "source": source_name(node.source),
            "sourceLabel": node.source_label,
            "speciesName": node.species_name,
            "internalName": node.internal_name,
            "genderLabel": node.gender_label,
            "genderSymbol": node.gender_symbol,
            "usesGenderReverser": node.uses_gender_reverser,
            "reverserSymbol": node.reverser_symbol,
            "titleText": node.title_text,
            "nickname": node.nickname,
            "ownerText": node.owner_text,
            "locationText": node.location_text,
            "pair": node.pair.iter().map(|side| json!({
                "genderLabel": side.gender_label,
                "genderSymbol": side.gender_symbol,
                "ownerText": side.owner_text,
                "locationText": side.location_text,
            })).collect::<Vec<_>>(),
            "detailText": node.detail_text,
            "ivsText": node.ivs_text,
            "ivHp": node.iv_hp,
            "ivAttack": node.iv_attack,
            "ivDefense": node.iv_defense,
            "attacksText": node.attacks_text,
            "initials": node.initials,
            "isTarget": node.is_target,
            "goldCost": node.gold_cost,
            "checkable": node.checkable,
            "passives": node.passives.iter().map(|chip| json!({
                "name": chip.name,
                "role": role_name(chip.role),
                "rank": chip.rank,
                "tier": tier_name(chip.tier),
                "chevronCount": chip.chevron_count,
                "pointsDown": chip.points_down,
            })).collect::<Vec<_>>(),
        }))).collect::<Vec<_>>(),
        "edges": layout.edges.iter().map(|edge| json!({
            "points": edge.points.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(),
            "parent": edge.parent,
            "child": edge.child,
        })).collect::<Vec<_>>(),
    })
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

fn check_view(names: &[Value]) {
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
    let mut answers = Vec::new();
    for name in names {
        let name = name.as_str().unwrap();
        let state = got(name);
        if name == "fit-small" {
            assert_eq!(zoom_label(state.zoom), "Zoom: 150%");
        }
        answers.push(json!({
            "name": name,
            "zoom": state.zoom,
            "scrollX": state.scroll_x,
            "scrollY": state.scroll_y,
        }));
    }
    common::lock_fixture("tree-view.json", &json!(answers));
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

/// Reading order of a pill on its card: required, optional, the rest, random.
fn role_rank(role: PassiveRole) -> u8 {
    match role {
        PassiveRole::Required => 0,
        PassiveRole::Optional => 1,
        PassiveRole::Normal => 2,
        PassiveRole::Random => 3,
    }
}

/// Every connector is straight segments that never run through a card, one straight
/// line when nothing is in the way, ending on its child's left edge heading right.
/// A true tree, as in the original: every card but the target feeds exactly one child,
/// and a Pal used more than once has a card per use, each saying how many there are.
fn check_one_card_per_use(name: &str, layout: &palcalc_app::tree::TreeLayout) {
    for node in &layout.nodes {
        let feeds = layout.edges.iter().filter(|e| e.parent == node.id).count();
        assert_eq!(
            feeds,
            usize::from(!node.is_target),
            "{name}: {} feeds {feeds} cards",
            node.title_text
        );
        let copies = layout
            .nodes
            .iter()
            .filter(|n| {
                n.title_text == node.title_text
                    && n.source == node.source
                    && n.owner_text == node.owner_text
                    && n.location_text == node.location_text
                    && n.ivs_text == node.ivs_text
            })
            .count();
        assert!(
            node.uses >= 1 && node.uses as usize <= copies,
            "{name}: {} uses {}",
            node.title_text,
            node.uses
        );
    }
    if name == "shared" {
        assert!(
            layout.nodes.iter().any(|n| n.uses > 1),
            "shared: the Pal used twice has a card per use"
        );
    }
}

/// A bred Pal used twice is drawn twice with its parents under each copy. "Used 2×"
/// goes on the bred Pal only: its parents are bred with once.
fn check_reused_bred_pal(db: &GameData, dump: &Value, owners: &[(String, String)]) {
    // In "shared", step 1 (bred from steps 2 and 3) feeds the target; let step 4 use it too.
    let mut dump = dump.clone();
    dump["nodes"][4]["parent2"] = json!(1);
    let built = rebuild(db, &dump);
    let ctx = Context {
        db,
        pals: &built.pals,
        grids: &built.grids,
    };
    let layout = layout(&TreeInput {
        solution: &built.solution,
        root: built.root,
        ctx: &ctx,
        required_passives: &built.required,
        optional_passives: &built.optional,
        required_attacks: &built.attacks,
        owner_names: owners,
    });
    let uses_of = |species: &str| -> Vec<i32> {
        layout
            .nodes
            .iter()
            .filter(|n| n.species_name == species)
            .map(|n| n.uses)
            .collect()
    };
    let bred = db
        .pal(db.pal_by_internal_name("PinkCat").unwrap())
        .name
        .clone();
    let parent = db
        .pal(db.pal_by_internal_name("Kitsunebi").unwrap())
        .name
        .clone();
    assert_eq!(uses_of(&bred), [2, 2], "the reused bred Pal");
    assert_eq!(
        uses_of(&parent),
        [1, 1],
        "its parent, copied under each use"
    );
}

fn check_connectors(name: &str, layout: &palcalc_app::tree::TreeLayout) {
    for edge in &layout.edges {
        let child = layout.nodes.iter().find(|n| n.id == edge.child).unwrap();
        let parent = layout.nodes.iter().find(|n| n.id == edge.parent).unwrap();
        assert_eq!(
            parent.x + parent.width + palcalc_app::tree::COLUMN_GAP,
            child.x,
            "{name}: a parent sits in the column just left of its child"
        );
        let [first, end] = edge.points[..] else {
            panic!("{name}: a connector is one straight line");
        };
        assert_eq!(
            first,
            (parent.x + parent.width, parent.y + parent.height / 2.0)
        );
        assert_eq!(
            end.0, child.x,
            "{name}: arrow ends on the child's left edge"
        );
        assert!(end.1 > child.y && end.1 < child.y + child.height, "{name}");
        for node in &layout.nodes {
            assert!(
                !segment_crosses(first, end, node),
                "{name}: connector {} -> {} runs through {}",
                edge.parent,
                edge.child,
                node.title_text
            );
        }
        assert!(
            first.1 >= 0.0 && end.1 <= layout.height && end.1 >= 0.0 && first.1 <= layout.height,
            "{name}: connector stays on the canvas"
        );
    }
}
