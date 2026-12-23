//! Checks which passives and attacks the Target pickers grey out, and the reasons given
//! ([`palcalc_app::target::check_skills`]), against the original app's checks copied into
//! PalCalc.ParityDump (`skill-availability`, see SkillAvailability.cs). Random scenarios
//! vary the owned Pals, the target, Max Breeding Steps, Max Wild Pals, the allowed wild
//! Pals, Max gold, and the allowed surgery passives.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::Command;

use common::Rng;
use palcalc_app::target::*;
use palcalc_data::{AttackRef, GameData, Gender, PalIdx, PassiveIdx};
use palcalc_savegame::{LocationType, PalInstance, PalLocation};
use serde_json::{Value, json};

/// Each Rust warning and the original app's text code for it.
const CODES: [(&str, &str); 13] = [
    (PASSIVE_NOT_KNOWN, "LC_PASSIVE_SKILL_NOT_KNOWN"),
    (PASSIVE_NOT_REACHABLE, "LC_PASSIVE_SKILL_NOT_REACHABLE"),
    (
        PASSIVE_REQUIRES_SAME_TYPE,
        "LC_PASSIVE_SKILL_REQUIRES_SAME_TYPE",
    ),
    (PASSIVE_WILD_DISABLED, "LC_PASSIVE_SKILL_WILD_DISABLED"),
    (PASSIVE_WILD_NOT_KNOWN, "LC_PASSIVE_SKILL_WILD_NOT_KNOWN"),
    (
        PASSIVE_SURGERY_DISABLED,
        "LC_PASSIVE_SKILL_SURGERY_DISABLED",
    ),
    (
        PASSIVE_SURGERY_UNAFFORDABLE,
        "LC_PASSIVE_SKILL_SURGERY_UNAFFORDABLE",
    ),
    (ATTACK_NOT_INHERITABLE, "LC_ATTACK_SKILL_NOT_INHERITABLE"),
    (ATTACK_NOT_KNOWN, "LC_ATTACK_SKILL_NOT_KNOWN"),
    (ATTACK_NOT_REACHABLE, "LC_ATTACK_SKILL_NOT_REACHABLE"),
    (
        ATTACK_REQUIRES_SAME_TYPE,
        "LC_ATTACK_SKILL_REQUIRES_SAME_TYPE",
    ),
    (ATTACK_WILD_DISABLED, "LC_ATTACK_SKILL_WILD_DISABLED"),
    (ATTACK_WILD_NOT_KNOWN, "LC_ATTACK_SKILL_WILD_NOT_KNOWN"),
];

fn code(text: &str) -> &'static str {
    CODES
        .iter()
        .find(|(t, _)| *t == text)
        .unwrap_or_else(|| panic!("no code for {text:?}"))
        .1
}

fn owned_pal(pal: PalIdx, level: i32) -> PalInstance {
    PalInstance {
        pal,
        instance_id: None,
        external_container_id: None,
        nickname: None,
        level,
        owner_player_id: None,
        location: PalLocation {
            container_id: "box".into(),
            location_type: LocationType::Palbox,
            index: 0,
        },
        gender: Gender::Male,
        passives: Vec::new(),
        rank: 1,
        attacks: Vec::new(),
        equipped_attacks: Vec::new(),
        is_on_expedition: false,
        iv_hp: 0,
        iv_shot: 0,
        iv_defense: 0,
        iv_melee: 0,
    }
}

struct Scenario {
    pals: Vec<PalInstance>,
    settings: SkillSettings,
}

/// Targets that can only be bred from their own species, so that case comes up often.
fn same_type_targets(db: &GameData) -> Vec<PalIdx> {
    let all: Vec<PalIdx> = db.pal_entries().map(|(pal, _)| pal).collect();
    all.iter()
        .copied()
        .filter(|&target| {
            all.iter().filter(|&&p| p != target).all(|&p| {
                db.min_breeding_steps(p, target)
                    .is_none_or(|s| s == palcalc_data::NOT_REACHABLE_BREEDING_STEPS)
            })
        })
        .collect()
}

fn random_scenario(db: &GameData, rng: &mut Rng, same_type: &[PalIdx]) -> Scenario {
    let pals: Vec<PalIdx> = db.pal_entries().map(|(pal, _)| pal).collect();
    let passives: Vec<PassiveIdx> = db.standard_passives().collect();
    let surgery: Vec<PassiveIdx> = db.surgery_passives().collect();
    let attack_count = db.attacks.len();

    let target = match rng.below(10) {
        0 => None,
        1 | 2 if !same_type.is_empty() => Some(*rng.pick(same_type)),
        _ => Some(*rng.pick(&pals)),
    };
    let mut owned = Vec::new();
    for _ in 0..rng.below(9) {
        let mut pal = owned_pal(*rng.pick(&pals), 1 + rng.below(60) as i32);
        for _ in 0..rng.below(5) {
            pal.passives
                .push(palcalc_data::PassiveRef::Known(*rng.pick(&passives)));
        }
        if rng.chance(10) {
            pal.passives.push(palcalc_data::PassiveRef::Unrecognized(
                "NotARealPassive".into(),
            ));
        }
        for _ in 0..rng.below(4) {
            pal.attacks.push(AttackRef::Known(palcalc_data::AttackIdx(
                rng.below(attack_count) as u32,
            )));
        }
        owned.push(pal);
    }
    let settings = SkillSettings {
        target,
        max_breeding_steps: 1 + rng.below(20) as i32,
        wild_enabled: !rng.chance(30),
        banned_wild_pals: pals.iter().copied().filter(|_| rng.chance(20)).collect(),
        allowed_surgery_passives: surgery
            .iter()
            .copied()
            .filter(|_| !rng.chance(30))
            .collect(),
        max_gold_cost: *rng.pick(&[0, 5_000, 50_000, 1_000_000]),
    };
    Scenario {
        pals: owned,
        settings,
    }
}

fn scenario_json(db: &GameData, s: &Scenario) -> Value {
    let passive_name = |r: &palcalc_data::PassiveRef| match r {
        palcalc_data::PassiveRef::Known(i) => db.passive(*i).internal_name.clone(),
        palcalc_data::PassiveRef::Unrecognized(n) => n.clone(),
        palcalc_data::PassiveRef::Random => unreachable!(),
    };
    let attack_name = |r: &AttackRef| match r {
        AttackRef::Known(i) => db.attack(*i).internal_name.clone(),
        _ => unreachable!(),
    };
    let surgery: HashSet<PassiveIdx> = db.surgery_passives().collect();
    json!({
        "target": s.settings.target.map(|p| db.pal(p).internal_name.clone()),
        "maxBreedingSteps": s.settings.max_breeding_steps,
        // C# only asks whether Max Wild Pals is above 0.
        "maxWildPals": if s.settings.wild_enabled { 1 } else { 0 },
        "bannedWildPals": s.settings.banned_wild_pals.iter()
            .map(|p| db.pal(*p).internal_name.clone()).collect::<Vec<_>>(),
        "maxGoldCost": s.settings.max_gold_cost,
        "bannedSurgeryPassives": surgery.iter()
            .filter(|p| !s.settings.allowed_surgery_passives.contains(p))
            .map(|p| db.passive(*p).internal_name.clone()).collect::<Vec<_>>(),
        "pals": s.pals.iter().map(|p| json!({
            "pal": db.pal(p.pal).internal_name,
            "level": p.level,
            "passives": p.passives.iter().map(passive_name).collect::<Vec<_>>(),
            "attacks": p.attacks.iter().map(attack_name).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn csharp(scenarios: &Value) -> Vec<Value> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join("skill-availability-in.json");
    let out = dir.join("skill-availability-out.json");
    std::fs::write(&input, serde_json::to_vec(scenarios).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(project)
        .args(["--", "skill-availability"])
        .arg(&input)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap()
}

/// Internal name → codes, for the skills the C# side lists as unavailable.
fn codes_of(answer: &Value) -> BTreeMap<String, Vec<String>> {
    answer
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, codes)| {
            let codes = codes
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect();
            (name.clone(), codes)
        })
        .collect()
}

#[test]
fn skill_warnings_match_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let catalogs = Catalogs::new(db);
    let same_type = same_type_targets(db);
    let mut rng = Rng(0x5eed_a11a);
    let scenarios: Vec<Scenario> = (0..80)
        .map(|_| random_scenario(db, &mut rng, &same_type))
        .collect();
    let answers = csharp(&Value::Array(
        scenarios.iter().map(|s| scenario_json(db, s)).collect(),
    ));
    assert_eq!(answers.len(), scenarios.len());

    let mut seen: HashSet<&str> = HashSet::new();
    for (n, (scenario, answer)) in scenarios.iter().zip(&answers).enumerate() {
        let refs: Vec<&PalInstance> = scenario.pals.iter().collect();
        let rust = check_skills(db, &catalogs, &refs, &scenario.settings);
        let want_passives = codes_of(&answer["passives"]);
        let want_attacks = codes_of(&answer["attacks"]);
        for option in &catalogs.passives {
            let name = &db.passive(option.skill).internal_name;
            let got: Vec<&str> = rust
                .passive_warnings(option.skill)
                .into_iter()
                .map(code)
                .collect();
            let want = want_passives.get(name).cloned().unwrap_or_default();
            assert_eq!(got, want, "scenario {n}, passive {name}");
            seen.extend(got);
        }
        for option in &catalogs.attacks {
            let name = &db.attack(option.skill).internal_name;
            let got: Vec<&str> = rust
                .attack_warnings(option.skill)
                .into_iter()
                .map(code)
                .collect();
            let want = want_attacks.get(name).cloned().unwrap_or_default();
            assert_eq!(got, want, "scenario {n}, attack {name}");
            seen.extend(got);
        }
    }
    // The pickers only list attacks that can be inherited, so that reason never shows.
    let unused: Vec<&str> = CODES
        .iter()
        .map(|(_, c)| *c)
        .filter(|c| !seen.contains(c) && *c != "LC_ATTACK_SKILL_NOT_INHERITABLE")
        .collect();
    assert!(unused.is_empty(), "never came up: {unused:?}");
}
