//! Checks this crate against the C# `PalCalc.Model`: runs `rust/parity/PalCalc.ParityDump`
//! (which writes everything C# reads from db.json and breeding.json, plus its lookups'
//! answers), builds the same JSON from this crate, and compares the two.
//!
//! Needs the .NET SDK. `PALCALC_PARITY_DUMP=<file>` uses a file the program already wrote;
//! `PALCALC_SKIP_CSHARP_PARITY=1` skips the check (CI never does).

use std::path::{Path, PathBuf};
use std::process::Command;

use palcalc_data::*;
use serde_json::{Value, json};

fn csharp_dump() -> Option<Value> {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return None;
    }
    let path = match std::env::var_os("PALCALC_PARITY_DUMP") {
        Some(path) => PathBuf::from(path),
        None => {
            let project = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
            let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("csharp-game-data.json");
            let status = Command::new("dotnet")
                .args(["run", "-c", "Release", "--project"])
                .arg(&project)
                .args(["--", "game-data"])
                .arg(&out)
                .status()
                .expect(
                    "running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)",
                );
            assert!(status.success(), "PalCalc.ParityDump failed: {status}");
            out
        }
    };
    let text = std::fs::read_to_string(&path).expect("reading the C# dump");
    Some(serde_json::from_str(&text).expect("the C# dump is JSON"))
}

fn localized(texts: &Option<Localized>) -> Value {
    match texts {
        None => Value::Null,
        Some(texts) => {
            let mut pairs: Vec<_> = texts.0.iter().collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            json!(pairs.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
        }
    }
}

fn bits(f: f32) -> Value {
    json!(f.to_bits() as i32)
}

fn passive_ref(data: &GameData, p: &PassiveRef) -> Value {
    let name = data.passive_ref_name(p);
    match p {
        PassiveRef::Known(i) => json!({"kind": "known", "index": i.0, "name": name}),
        PassiveRef::Random => json!({"kind": "random", "name": name}),
        PassiveRef::Unrecognized(n) => {
            json!({"kind": "unrecognized", "internalName": n, "name": name})
        }
    }
}

fn attack_ref(data: &GameData, a: &AttackRef) -> Value {
    let name = data.attack_ref_name(a);
    match a {
        AttackRef::Known(i) => json!({"kind": "known", "index": i.0, "name": name}),
        AttackRef::Random => json!({"kind": "random", "name": name}),
        AttackRef::Unrecognized(n) => {
            json!({"kind": "unrecognized", "internalName": n, "name": name})
        }
    }
}

fn element_ref(data: &GameData, e: &ElementRef) -> Value {
    match e {
        ElementRef::Known(i) => {
            json!({"kind": "known", "index": i.0, "name": data.element(*i).name})
        }
        ElementRef::Unrecognized(n) => {
            json!({"kind": "unrecognized", "internalName": n, "name": format!("'{n}' (unrecognized)")})
        }
    }
}

fn gendered(g: GenderedPal) -> Value {
    json!([g.pal.0, g.gender.code()])
}

fn size_name(size: PalSize) -> &'static str {
    match size {
        PalSize::None => "None",
        PalSize::XS => "XS",
        PalSize::S => "S",
        PalSize::M => "M",
        PalSize::L => "L",
        PalSize::XL => "XL",
    }
}

fn gender_name(g: Option<Gender>) -> Value {
    g.map_or(Value::Null, |g| json!(g.code()))
}

/// Inputs come from the C# dump's own lists, so both sides answer the same questions.
fn inputs(csharp: &Value, list: &str) -> Vec<Value> {
    csharp["lookups"][list]
        .as_array()
        .expect("lookup list")
        .iter()
        .map(|entry| entry[0].clone())
        .collect()
}

fn rust_dump(data: &GameData, csharp: &Value) -> Value {
    let pals: Vec<Value> = data
        .pal_entries()
        .map(|(i, p)| {
            let odds = p.gender_odds;
            json!({
                "id": {"dexNo": p.id.dex_no, "isVariant": p.id.is_variant},
                "idText": p.id.to_string(),
                "name": p.name,
                "localizedNames": localized(&p.localized_names),
                "internalName": p.internal_name,
                "internalIndex": p.internal_index,
                "breedingPower": p.breeding_power,
                "breedingPowerPriority": p.breeding_power_priority,
                "price": p.price,
                "minWildLevel": p.min_wild_level,
                "maxWildLevel": p.max_wild_level,
                "guaranteedPassives": data.guaranteed_passives(i).iter().map(|r| passive_ref(data, r)).collect::<Vec<_>>(),
                "attackLeveling": data.attack_leveling(i).iter().map(|(a, l)| json!([attack_ref(data, a), l])).collect::<Vec<_>>(),
                "level1Attacks": data.level1_attacks(i).iter().map(|a| attack_ref(data, a)).collect::<Vec<_>>(),
                "wildAttacks": data.wild_attacks(i).iter().map(|a| attack_ref(data, a)).collect::<Vec<_>>(),
                "partnerSkillPassives": p.partner_skill.as_ref().map(|s| {
                    (1..=s.rank_effects.len())
                        .map(|rank| json!(data.partner_skill_passives(i, rank).unwrap().iter().map(|x| x.map(|x| x.0)).collect::<Vec<_>>()))
                        .collect::<Vec<_>>()
                }),
                "rarity": p.rarity,
                "eggSize": p.egg_size().name(),
                "size": size_name(p.size),
                "nocturnal": p.nocturnal,
                "craftSpeed": p.craft_speed,
                "hp": p.hp,
                "defense": p.defense,
                "attack": p.attack,
                "walkSpeed": p.walk_speed,
                "runSpeed": p.run_speed,
                "rideSprintSpeed": p.ride_sprint_speed,
                "transportSpeed": p.transport_speed,
                "maxFullStomach": p.max_full_stomach,
                "foodAmount": p.food_amount,
                "stamina": p.stamina,
                "workSuitability": p.work_suitability.as_ref().map(|w| {
                    w.iter().map(|(k, v)| json!([format!("{k:?}"), v])).collect::<Vec<_>>()
                }),
                "genderOdds": odds.map(|o| json!({"male": bits(o.male), "female": bits(o.female)})),
                "mostLikelyGender": gender_name(data.most_likely_gender(i)),
                "leastLikelyGender": gender_name(data.least_likely_gender(i)),
            })
        })
        .collect();

    let passives: Vec<Value> = data
        .passives
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "localizedNames": localized(&p.localized_names),
                "internalName": p.internal_name,
                "rank": p.rank,
                "surgeryCost": p.surgery_cost,
                "surgeryRequiredItem": p.surgery_required_item,
                "supportsSurgery": p.supports_surgery,
                "description": p.description,
                "localizedDescriptions": localized(&p.localized_descriptions),
                "isStandard": p.is_standard,
                "randomInheritanceAllowed": p.random_inheritance_allowed,
                "randomInheritanceWeight": p.random_inheritance_weight,
                "trackedEffects": p.tracked_effects.iter().map(|e| json!({"internalName": e.internal_name, "strength": bits(e.strength)})).collect::<Vec<_>>(),
            })
        })
        .collect();

    let attacks: Vec<Value> = data
        .attacks
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "localizedNames": localized(&a.localized_names),
                "internalName": a.internal_name,
                "element": a.element.map(|e| e.0),
                "canInherit": a.can_inherit,
                "hasSkillFruit": a.has_skill_fruit,
                "power": a.power,
                "cooldownSeconds": bits(a.cooldown_seconds),
            })
        })
        .collect();

    let elements: Vec<Value> = data
        .elements
        .iter()
        .map(|e| json!({"name": e.name, "localizedNames": localized(&e.localized_names), "internalName": e.internal_name}))
        .collect();

    let pal_ids: Vec<PalIdx> = data.pal_entries().map(|(i, _)| i).collect();

    let mut by_parents = Vec::new();
    for &a in &pal_ids {
        for &b in &pal_ids {
            let rows = data.breeding_rows(a, b);
            if !rows.is_empty() {
                by_parents.push(json!([
                    a.0,
                    b.0,
                    rows.iter().map(|r| r.0).collect::<Vec<_>>()
                ]));
            }
        }
    }

    let mut min_steps = Vec::new();
    for &a in &pal_ids {
        for &b in &pal_ids {
            min_steps.push(json!([a.0, b.0, data.min_breeding_steps(a, b)]));
        }
    }

    let str_inputs = |list: &str| -> Vec<String> {
        inputs(csharp, list)
            .into_iter()
            .map(|v| v.as_str().expect("string input").to_owned())
            .collect()
    };

    json!({
        "version": data.version,
        "humans": data.humans,
        "pals": pals,
        "passives": passives,
        "standardPassives": data.standard_passives().map(|p| p.0).collect::<Vec<_>>(),
        "surgeryPassives": data.surgery_passives().map(|p| p.0).collect::<Vec<_>>(),
        "attacks": attacks,
        "elements": elements,
        "mechanics": {
            "ivInheritance": data.mechanics.iv_inheritance,
            "passiveInheritance": data.mechanics.passive_inheritance.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "passiveRandom": data.mechanics.passive_random.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        },
        "breeding": data.breeding.iter().map(|r| json!([gendered(r.parent1), gendered(r.parent2), r.child.0])).collect::<Vec<_>>(),
        "breedingByParents": by_parents,
        "rowsByChild": pal_ids.iter().map(|&c| json!([c.0, data.rows_for_child(c).iter().map(|r| r.0).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "parentsByChild": pal_ids.iter().map(|&c| json!([c.0, data.parent_pairs_for_child(c).iter().map(|(p, others)| json!([gendered(*p), others.iter().map(|o| gendered(*o)).collect::<Vec<_>>()])).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "minBreedingSteps": min_steps,
        "lookups": {
            "palByInternalName": str_inputs("palByInternalName").iter().map(|s| json!([s, data.pal_by_internal_name(s).map(|p| p.0)])).collect::<Vec<_>>(),
            "palById": csharp["lookups"]["palById"].as_array().unwrap().iter().map(|e| {
                let id = PalId { dex_no: e[0].as_i64().unwrap() as i32, is_variant: e[1].as_bool().unwrap() };
                json!([id.dex_no, id.is_variant, data.pal_by_id(id).map(|p| p.0)])
            }).collect::<Vec<_>>(),
            "standardPassiveByName": str_inputs("standardPassiveByName").iter().map(|s| json!([s, passive_ref(data, &data.standard_passive_by_name(s))])).collect::<Vec<_>>(),
            "standardPassiveByInternalName": str_inputs("standardPassiveByInternalName").iter().map(|s| json!([s, passive_ref(data, &data.standard_passive_by_internal_name(s))])).collect::<Vec<_>>(),
            "attackByInternalName": str_inputs("attackByInternalName").iter().map(|s| json!([s, attack_ref(data, &data.attack_by_internal_name(s))])).collect::<Vec<_>>(),
            "attackByName": str_inputs("attackByName").iter().map(|s| json!([s, attack_ref(data, &data.attack_by_name(s))])).collect::<Vec<_>>(),
            "elementByInternalName": str_inputs("elementByInternalName").iter().map(|s| json!([s, element_ref(data, &data.element_by_internal_name(s))])).collect::<Vec<_>>(),
        },
    })
}

/// Collects up to `limit` differences as "path: C# value != Rust value".
fn differences(path: &str, csharp: &Value, rust: &Value, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match (csharp, rust) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let missing = Value::String("(missing)".into());
                differences(
                    &format!("{path}.{k}"),
                    a.get(k).unwrap_or(&missing),
                    b.get(k).unwrap_or(&missing),
                    out,
                    limit,
                );
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!(
                    "{path}: C# has {} entries, Rust {}",
                    a.len(),
                    b.len()
                ));
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                differences(&format!("{path}[{i}]"), x, y, out, limit);
            }
        }
        // Numbers compare by value (C# may write 4 where Rust writes 4.0, or the reverse).
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => {}
        _ if csharp == rust => {}
        _ => out.push(format!("{path}: C# {csharp} != Rust {rust}")),
    }
}

/// Where this crate is meant to differ from C#, puts the Rust answer into the C# dump after
/// checking that C# gives exactly the known answer.
///
/// - Element names: C#'s `PalElement` constructor takes `englishName`, which Newtonsoft can't
///   match to the file's `Name`, so every element's English name is null in C#. Rust reads
///   the name.
fn allow_known_differences(mut csharp: Value, data: &GameData) -> Value {
    let element_names: Vec<Value> = data.elements.iter().map(|e| json!(e.name)).collect();
    for (i, element) in csharp["elements"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        assert_eq!(element["name"], Value::Null, "C# now reads element names");
        element["name"] = element_names[i].clone();
    }
    for entry in csharp["lookups"]["elementByInternalName"]
        .as_array_mut()
        .unwrap()
    {
        let found = &mut entry[1];
        if found["kind"] == "known" {
            assert_eq!(found["name"], Value::Null, "C# now reads element names");
            let i = found["index"].as_u64().unwrap() as usize;
            found["name"] = element_names[i].clone();
        }
    }
    csharp
}

#[test]
fn game_data_matches_csharp() {
    let Some(csharp) = csharp_dump() else { return };
    let data = GameData::embedded();
    let rust = rust_dump(data, &csharp);
    let csharp = allow_known_differences(csharp, data);

    let mut found = Vec::new();
    differences("", &csharp, &rust, &mut found, 30);
    assert!(
        found.is_empty(),
        "Rust game data differs from C#:\n{}",
        found.join("\n")
    );
}
