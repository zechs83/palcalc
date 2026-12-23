//! Checks the Target pickers' search ([`palcalc_app::target::picker_matches`] through the
//! species, passive, and attack options) against the original's rule, through
//! PalCalc.ParityDump `picker-search` (see FuzzyDump.cs). Attacks are compared by name
//! only: Rusty PalCalc also finds them by element, which the original doesn't.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

use std::path::Path;
use std::process::Command;

use common::Rng;
use palcalc_app::target::{Catalogs, picker_matches};
use palcalc_data::GameData;
use serde_json::{Value, json};

fn dump(input: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let in_path = dir.join("picker-search-in.json");
    let out_path = dir.join("picker-search-out.json");
    std::fs::write(&in_path, serde_json::to_vec(input).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(project)
        .arg("--")
        .arg("picker-search")
        .arg(&in_path)
        .arg(&out_path)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(
        status.success(),
        "PalCalc.ParityDump picker-search failed: {status}"
    );
    serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap()
}

/// A copy of `text` with a few random typos: a letter dropped, doubled, swapped, or changed.
fn typo(rng: &mut Rng, text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..1 + rng.below(2) {
        if chars.is_empty() {
            break;
        }
        let i = rng.below(chars.len());
        match rng.below(4) {
            0 => {
                chars.remove(i);
            }
            1 => chars.insert(i, chars[i]),
            2 if i + 1 < chars.len() => chars.swap(i, i + 1),
            _ => chars[i] = *rng.pick(&['a', 'e', 'o', 's', 't', ' ']),
        }
    }
    chars.into_iter().collect()
}

/// The start of `text`, as someone part way through typing it.
fn prefix(rng: &mut Rng, text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = 1 + rng.below(chars.len().max(1));
    chars[..n.min(chars.len())].iter().collect()
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn pickers_match_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let catalogs = Catalogs::new(db);
    let mut rng = Rng(0x91C4_E255);

    let names: Vec<String> = catalogs
        .species
        .iter()
        .map(|s| s.name.clone())
        .chain(catalogs.passives.iter().map(|p| p.name.clone()))
        .chain(catalogs.attacks.iter().map(|a| a.name.clone()))
        .collect();
    let mut queries = vec![
        json!(""),
        json!(" "),
        json!("#"),
        json!("1"),
        json!("#1"),
        json!("#12"),
        json!("12.1"),
        json!("(#5"),
        json!("lmaball"),
        json!("SWIFT"),
        json!("zzzz"),
        json!("fire"),
    ];
    for _ in 0..150 {
        let name = rng.pick(&names).clone();
        let query = match rng.below(5) {
            0 => name.to_lowercase(),
            1 => typo(&mut rng, &name),
            2 => prefix(&mut rng, &name),
            3 => {
                let p = prefix(&mut rng, &name);
                typo(&mut rng, &p)
            }
            _ => {
                let dex = rng.pick(&catalogs.species).dex.clone();
                if rng.below(2) == 0 {
                    format!("#{dex}")
                } else {
                    dex
                }
            }
        };
        queries.push(json!(query));
    }

    let want = dump(&Value::Array(queries.clone()));
    let mut narrowed = 0;
    // Searches where fuzzy matching found Pals that plain "contains" didn't.
    let mut fuzzy_found = 0;
    for (query, want) in queries.iter().zip(want.as_array().unwrap()) {
        let q = query.as_str().unwrap();
        let species = sorted(
            catalogs
                .species
                .iter()
                .filter(|s| s.matches(q))
                .map(|s| db.pal(s.pal).internal_name.clone())
                .collect(),
        );
        let passives = sorted(
            catalogs
                .passives
                .iter()
                .filter(|p| p.matches(q))
                .map(|p| db.passive(p.skill).internal_name.clone())
                .collect(),
        );
        let attacks = sorted(
            catalogs
                .attacks
                .iter()
                .filter(|a| picker_matches(&a.name, q))
                .map(|a| db.attack(a.skill).internal_name.clone())
                .collect(),
        );
        assert_eq!(
            species,
            sorted(strings(&want["species"])),
            "species for {q:?}"
        );
        assert_eq!(
            passives,
            sorted(strings(&want["passives"])),
            "passives for {q:?}"
        );
        assert_eq!(
            attacks,
            sorted(strings(&want["attacks"])),
            "attacks for {q:?}"
        );
        if !species.is_empty() && species.len() < catalogs.species.len() {
            narrowed += 1;
        }
        let plain = catalogs
            .species
            .iter()
            .filter(|s| palcalc_app::load_save::contains_ignore_case(&s.search_text(), q))
            .count();
        if species.len() > plain {
            fuzzy_found += 1;
        }
    }
    assert!(
        narrowed > 50,
        "most searches narrow the Pal list ({narrowed})"
    );
    assert!(
        fuzzy_found > 10,
        "fuzzy matching is exercised ({fuzzy_found})"
    );
}
