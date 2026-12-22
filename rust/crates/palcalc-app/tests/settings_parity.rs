//! Checks the files in `data/`: for the same `settings.json`, `targets.json`, and
//! `presets.json`, Rust must
//!
//! - read the values and write them back, or refuse the file, keep a `*.bad.json` copy,
//!   and show a notice;
//! - restore the settings and save them again;
//! - put the save path back in the save box;
//! - handle typing in the number boxes afterwards;
//! - then refuse to search with a message, or build search settings.
//!
//! The expected answers are in `tests/fixtures/`. Cases: hand-made ones for each rule
//! (comments, trailing commas, odd dates and numbers, wrong types, nulls), random files
//! built from real game data, and damaged copies of them.
//! `PALCALC_TEST_DATA=<folder>` adds a real `data/` folder.
//!
//! The Threads box is checked against this computer's core count, so the saved
//! search answer uses one fixed count. A separate live check still uses the real count.
//! Recent-save folders differ by more than letter case, because Windows treats
//! case-only names as the same folder.

mod common;

use std::path::Path;

use common::Rng;

use palcalc_app::files::{PRESETS_FILE, SETTINGS_FILE, Store, TARGETS_FILE};
use palcalc_app::remembered::{GameBox, Remembered};
use palcalc_app::search::{check_settings, grids, processor_count, search_settings};
use palcalc_data::GameData;
use serde_json::{Value, json};

/// One case: the text of each file (`None` for no file), and boxes typed in after
/// restoring.
#[derive(Clone, Default)]
struct Case {
    settings: Option<String>,
    targets: Option<String>,
    presets: Option<String>,
    edits: Vec<(&'static str, String)>,
}

fn only_settings(text: &str) -> Case {
    Case {
        settings: Some(text.to_owned()),
        ..Case::default()
    }
}

const BOXES: [&str; 7] = [
    "breedingSeconds",
    "incubationMinutes",
    "palboxWidth",
    "palboxHeight",
    "maxBreedingSteps",
    "maxSolverIterations",
    "maxGoldCost",
];

/// Types `text` into a box, as the screens will.
fn type_in(r: &mut Remembered, b: &str, text: &str) {
    match b {
        "breedingSeconds" => r.game.set_text(GameBox::BreedingSeconds, text),
        "incubationMinutes" => r.game.set_text(GameBox::IncubationMinutes, text),
        "palboxWidth" => r.game.set_text(GameBox::PalboxWidth, text),
        "palboxHeight" => r.game.set_text(GameBox::PalboxHeight, text),
        "maxBreedingSteps" => r.solver.set_max_breeding_steps(text),
        "maxSolverIterations" => text.clone_into(&mut r.solver.max_solver_iterations),
        "maxGoldCost" => r.surgery.set_max_gold_cost(text),
        other => panic!("unknown box {other}"),
    }
}

/// Hand-made cases, one rule each.
fn fixed_cases() -> Vec<Case> {
    let mut out = vec![
        Case::default(),
        Case {
            settings: Some(String::new()),
            targets: Some("null".into()),
            presets: Some("[]".into()),
            ..Case::default()
        },
        // Typing: Solver steps stay as typed when Breeding steps equal them…
        Case {
            edits: vec![
                ("maxSolverIterations", "07".into()),
                ("maxBreedingSteps", "7".into()),
                ("palboxWidth", "0".into()),
                ("maxGoldCost", "-1".into()),
            ],
            ..Case::default()
        },
        // …and follow them up when they're fewer.
        Case {
            edits: vec![
                ("maxSolverIterations", "07".into()),
                ("maxBreedingSteps", "9".into()),
            ],
            ..Case::default()
        },
        Case {
            settings: Some(
                "\u{feff}{\"version\": 2, /* hi */ \"startOnDashboard\": true, }".into(),
            ),
            targets: Some("{\"targets\": null}".into()),
            presets: Some("{\"presets\": [null, {\"name\": null}, {\"name\": \"  \"}]}".into()),
            ..Case::default()
        },
    ];
    for text in [
        "{",
        "{} x",
        "{\"version\": 1.0}",
        "{\"version\": null}",
        "{\"version\": \"1\"}",
        "{\"version\": 2147483648}",
        "{\"lastSavePath\": 5}",
        "{\"recentSaves\": {}}",
        "{\"recentSaves\": [5]}",
        "{\"recentSaves\": [{\"lastOpenedUtc\": null}]}",
        "{\"recentSaves\": [{\"lastOpenedUtc\": \"yesterday\"}]}",
        "{\"startOnDashboard\": \"true\"}",
        "{\"filters\": {\"containers\": {\"palbox\": null}}}",
        "{\"filters\": {\"containers\": []}}",
        "{\"filters\": {\"wildPals\": {\"allowed\": \"x\"}}}",
        "{\"gameSettings\": {\"palboxTabWidth\": 5}}",
        "{\"solver\": {\"allowSpecialCakesForPassives\": 1}}",
        "{\"version\": 1, \"version\": \"x\"}",
        "// only a comment",
        "{\"a\": 01}",
        "{\"a\": \"\\x\"}",
        "{\"a\": \"tab\tinside\"}",
        "{\"a\": [1,,2]}",
        "{\"Version\": \"ignored, names are case-sensitive\"}",
        "{\"unknown\": {\"deep\": [1, 2, {\"x\": null}]}, \"version\": 3}",
        "{\"recentSaves\": [{\"path\": \"/b\", \"lastOpenedUtc\": \"2026-01-02\"}, {\"path\": \"/c\", \"lastOpenedUtc\": \"2026-01-02T03:04\"}, {\"path\": \"/d\", \"lastOpenedUtc\": \"2026-01-02T24:00:00Z\"}, {\"path\": \"/e\", \"lastOpenedUtc\": \"2026-01-02T03:04:05.Z\"}, {\"path\": \"/f\", \"lastOpenedUtc\": \"2026-01-02T03:04:05.123456789Z\"}, {\"path\": \"/g\", \"lastOpenedUtc\": \"2026-01-02T03:04:05+02:00\"}, {\"path\": \"/h\", \"lastOpenedUtc\": \"2026-01-02T03:04:05-01\"}]}",
        "{\"recentSaves\": [{\"lastOpenedUtc\": \"2026-02-29T00:00:00Z\"}]}",
        "{\"recentSaves\": [{\"lastOpenedUtc\": \"2024-02-29T00:00:00Z\"}]}",
        "{\"recentSaves\": [{\"lastOpenedUtc\": \"0001-01-01T00:00:00Z\"}, {\"lastOpenedUtc\": \"9999-12-31T23:59:59.9999999Z\"}]}",
        "{\"lastSavePath\": \"\\u00e9\\ud83d\\ude00 <&'+`> \\\"q\\\" \\\\ \\u007f\"}",
        "{\"lastSavePath\": \"\\ud800\"}",
    ] {
        out.push(only_settings(text));
    }
    // Typed-in boxes: out of range, garbage, signs, spaces.
    for (steps, iterations) in [
        ("8", None),
        ("30", None),
        ("25", Some("3")),
        ("x", None),
        (" 9 ", Some("4")),
    ] {
        let mut solver = json!({ "maxBreedingSteps": steps });
        if let Some(i) = iterations {
            solver["maxSolverIterations"] = json!(i);
        }
        out.push(only_settings(&json!({ "solver": solver }).to_string()));
    }
    out
}

/// Text a person might type in a number box.
fn box_text(rng: &mut Rng) -> String {
    rng.pick(&[
        "0",
        "1",
        "5",
        "6",
        "20",
        "99",
        "100",
        "101",
        "-3",
        "+7",
        " 12 ",
        "007",
        "",
        " ",
        "abc",
        "1.5",
        "2147483647",
        "2147483648",
        "-2147483648",
        "1,000",
        "\u{a0}8\u{a0}",
        "1\0",
        "1000000",
        "1000001",
    ])
    .to_string()
}

/// A real name in a random case, sometimes made up or blank.
fn name_from(rng: &mut Rng, names: &[String]) -> Value {
    match rng.below(20) {
        0 => Value::Null,
        1 => json!("Not_A_Real_Name"),
        2 => json!(" "),
        3 => json!(rng.pick(names).to_lowercase()),
        4 => json!(rng.pick(names).to_uppercase()),
        _ => json!(rng.pick(names)),
    }
}

fn names(rng: &mut Rng, pool: &[String], most: usize) -> Value {
    let n = rng.below(most + 1);
    Value::Array((0..n).map(|_| name_from(rng, pool)).collect())
}

fn time(rng: &mut Rng) -> Value {
    let day = 1 + rng.below(28);
    let hour = rng.below(24);
    match rng.below(10) {
        0 => json!(format!("2026-03-{day:02}")),
        1 => json!(format!("2026-03-{day:02}T{hour:02}:30")),
        2 => json!(format!("2026-03-{day:02}T{hour:02}:30:15.5")),
        _ => json!(format!(
            "2026-03-{day:02}T{hour:02}:{:02}:{:02}.{}Z",
            rng.below(60),
            rng.below(60),
            rng.below(10_000)
        )),
    }
}

fn random_settings(rng: &mut Rng, db: &GameData) -> Value {
    let pals: Vec<String> = db.pals.iter().map(|p| p.internal_name.clone()).collect();
    let surgery: Vec<String> = db
        .surgery_passives()
        .map(|p| db.passive(p).internal_name.clone())
        .collect();
    // More folders than the recent-saves list keeps, and one with spaces around it.
    // Names that differ only by case stay out: Windows treats those as one folder.
    let folders = [
        "/saves/a",
        "/saves/b",
        "/saves/k",
        "/saves/c",
        "/saves/d",
        "/saves/e",
        "/saves/f",
        "/saves/g",
        "/saves/h",
        "/saves/i",
        " /saves/j ",
        " ",
        "",
    ];
    let mut s = serde_json::Map::new();
    if rng.chance(90) {
        s.insert("version".into(), json!(1));
    }
    if rng.chance(50) {
        s.insert("lastSavePath".into(), json!(rng.pick(&folders)));
    }
    if rng.chance(80) {
        let n = rng.below(16);
        // Sometimes every entry gets the same time, so ties are tried.
        let same_time = rng.chance(20).then(|| time(rng));
        let list: Vec<Value> = (0..n)
            .map(|_| {
                if rng.chance(5) {
                    return Value::Null;
                }
                let when = same_time.clone().unwrap_or_else(|| time(rng));
                let mut e = json!({ "path": rng.pick(&folders), "lastOpenedUtc": when });
                if rng.chance(80) {
                    e["label"] = json!(format!("World {}", rng.below(5)));
                }
                if rng.chance(5) {
                    e["path"] = Value::Null;
                }
                e
            })
            .collect();
        s.insert("recentSaves".into(), Value::Array(list));
    }
    if rng.chance(70) {
        let mut g = serde_json::Map::new();
        for key in [
            "breedingTimeSeconds",
            "massiveEggIncubationMinutes",
            "palboxTabWidth",
            "palboxTabHeight",
        ] {
            if rng.chance(60) {
                g.insert(key.into(), json!(box_text(rng)));
            }
        }
        if rng.chance(50) {
            g.insert("multipleBreedingFarms".into(), json!(rng.chance(50)));
        }
        s.insert("gameSettings".into(), Value::Object(g));
    }
    if rng.chance(70) {
        let mut x = serde_json::Map::new();
        for key in [
            "maxBreedingSteps",
            "maxWildPals",
            "maxSolverIterations",
            "maxThreads",
            "maxEffortDays",
            "maxInputIrrelevantPassives",
            "maxBredIrrelevantPassives",
        ] {
            if rng.chance(60) {
                x.insert(key.into(), json!(box_text(rng)));
            }
        }
        if rng.chance(50) {
            x.insert("allowSpecialCakesForPassives".into(), json!(rng.chance(50)));
        }
        if rng.chance(50) {
            x.insert(
                "solver".into(),
                json!(rng.pick(&["Rust", "CSharp", "csharp", "other"])),
            );
        }
        s.insert("solver".into(), Value::Object(x));
    }
    if rng.chance(70) {
        let mut x = json!({});
        if rng.chance(50) {
            x["useGenderReversers"] = json!(rng.chance(50));
        }
        if rng.chance(50) {
            x["simplifySurgerySearch"] = json!(rng.chance(50));
        }
        if rng.chance(60) {
            x["maxGoldCost"] = json!(box_text(rng));
        }
        if rng.chance(70) {
            x["passives"] =
                json!({ "allowed": names(rng, &surgery, 6), "blocked": names(rng, &surgery, 6) });
        }
        s.insert("surgery".into(), x);
    }
    if rng.chance(70) {
        let mut f = json!({});
        if rng.chance(70) {
            let keys = [
                "palbox",
                "party",
                "base",
                "cages",
                "dps",
                "gps",
                "custom",
                "expedition",
                "Palbox",
                "other",
            ];
            let mut text = String::from("{");
            for i in 0..rng.below(8) {
                if i > 0 {
                    text.push(',');
                }
                // Repeated keys are allowed in the file: the last value counts.
                text.push_str(&format!("\"{}\": {}", rng.pick(&keys), rng.chance(50)));
            }
            text.push('}');
            f["containers"] = json!(format!("@@RAW@@{text}"));
        }
        for key in ["wildPals", "bredPals"] {
            if rng.chance(60) {
                f[key] =
                    json!({ "allowed": names(rng, &pals, 5), "blocked": names(rng, &pals, 5) });
            }
        }
        if rng.chance(60) {
            let n = rng.below(5);
            let ids = ["p1", "P1", "p2", " ", "p3"];
            let list: Vec<Value> = (0..n)
                .map(|_| {
                    let k = rng.below(4);
                    json!({
                        "worldFolder": rng.pick(&folders),
                        "playerIds": (0..k).map(|_| json!(rng.pick(&ids))).collect::<Vec<_>>(),
                    })
                })
                .collect();
            f["playersByWorld"] = Value::Array(list);
        }
        s.insert("filters".into(), f);
    }
    if rng.chance(50) {
        s.insert("startOnDashboard".into(), json!(rng.chance(50)));
    }
    Value::Object(s)
}

fn random_targets(rng: &mut Rng, db: &GameData) -> Value {
    let pals: Vec<String> = db.pals.iter().map(|p| p.internal_name.clone()).collect();
    let passives: Vec<String> = db
        .passives
        .iter()
        .map(|p| p.internal_name.clone())
        .collect();
    let attacks: Vec<String> = db.attacks.iter().map(|a| a.internal_name.clone()).collect();
    let genders = [
        "MALE",
        "FEMALE",
        "WILDCARD",
        "male",
        "1",
        "2",
        "3",
        "MALE,FEMALE",
        "x",
        " FEMALE ",
    ];
    let ids = ["t1", "t2", "t3", "T1", " ", ""];
    let n = rng.below(6);
    let list: Vec<Value> = (0..n)
        .map(|_| {
            if rng.chance(5) {
                return Value::Null;
            }
            let mut t = json!({ "id": rng.pick(&ids), "species": name_from(rng, &pals) });
            if rng.chance(80) {
                t["gender"] = json!(rng.pick(&genders));
            }
            // A small pool half the time, so optional passives repeat required ones.
            let pool: Vec<String> = if rng.chance(50) {
                (0..3).map(|_| rng.pick(&passives).clone()).collect()
            } else {
                passives.clone()
            };
            t["requiredPassives"] = names(rng, &pool, 6);
            t["optionalPassives"] = names(rng, &pool, 6);
            if rng.chance(70) {
                t["requiredAttacks"] = names(rng, &attacks, 8);
            }
            for key in ["ivHp", "ivAttack", "ivDefense"] {
                if rng.chance(50) {
                    t[key] = json!(rng.pick(&[0, 50, 100, 101, -5, 2147483647]));
                }
            }
            t
        })
        .collect();
    json!({ "version": 1, "targets": list })
}

fn random_presets(rng: &mut Rng, db: &GameData) -> Value {
    let passives: Vec<String> = db
        .passives
        .iter()
        .map(|p| p.internal_name.clone())
        .collect();
    let n = rng.below(8);
    let list: Vec<Value> = (0..n)
        .map(|_| {
            // Names with every kind of ASCII character, so the sort order is tested.
            let len = 1 + rng.below(6);
            let name: String = (0..len)
                .map(|_| {
                    let c = rng.pick(b" _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$09aZbYz\t");
                    char::from(*c)
                })
                .collect();
            json!({
                "name": name,
                "requiredPassives": names(rng, &passives, 6),
                "optionalPassives": names(rng, &passives, 6),
            })
        })
        .collect();
    json!({ "version": 1, "presets": list })
}

/// Pretty text from a random value. A string `"@@RAW@@{…}"` is written as the raw JSON
/// after the marker (for repeated keys, which a JSON value can't hold).
fn text(v: &Value) -> String {
    fn raw_parts(v: &Value, out: &mut Vec<String>) -> Value {
        match v {
            Value::String(s) if s.starts_with("@@RAW@@") => {
                out.push(s["@@RAW@@".len()..].to_owned());
                json!(format!("@@PLACE{}@@", out.len() - 1))
            }
            Value::Array(items) => Value::Array(items.iter().map(|i| raw_parts(i, out)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), raw_parts(v, out)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let mut raws = Vec::new();
    let v = raw_parts(v, &mut raws);
    let mut out = serde_json::to_string_pretty(&v).unwrap();
    for (i, raw) in raws.iter().enumerate() {
        out = out.replace(&format!("\"@@PLACE{i}@@\""), raw);
    }
    out
}

/// A copy with one value changed to another type, or a few bytes cut off.
fn damaged(rng: &mut Rng, text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let i = rng.below(lines.len());
    let line = lines[i];
    let replaced = match line.find(": ") {
        Some(at) if rng.chance(80) => {
            let value = rng.pick(&["5", "\"x\"", "null", "[]", "{}", "true", "1.5"]);
            let comma = if line.trim_end().ends_with(',') {
                ","
            } else {
                ""
            };
            format!("{}: {value}{comma}", &line[..at])
        }
        _ => line[..line.len() / 2].to_owned(),
    };
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out[i] = replaced;
    out.join("\n")
}

fn random_cases(db: &GameData, count: usize) -> Vec<Case> {
    let mut rng = Rng(0x4A_F11E);
    let mut out = Vec::new();
    for _ in 0..count {
        let mut case = Case {
            settings: rng.chance(90).then(|| text(&random_settings(&mut rng, db))),
            targets: rng.chance(80).then(|| text(&random_targets(&mut rng, db))),
            presets: rng.chance(80).then(|| text(&random_presets(&mut rng, db))),
            edits: Vec::new(),
        };
        if rng.chance(40) {
            for _ in 0..1 + rng.below(6) {
                // Small numbers often, so Breeding and Solver steps meet.
                let t = if rng.chance(50) {
                    (1 + rng.below(25)).to_string()
                } else {
                    box_text(&mut rng)
                };
                case.edits.push((*rng.pick(&BOXES), t));
            }
        }
        if rng.chance(25) {
            match rng.below(3) {
                0 => case.settings = case.settings.map(|t| damaged(&mut rng, &t)),
                1 => case.targets = case.targets.map(|t| damaged(&mut rng, &t)),
                _ => case.presets = case.presets.map(|t| damaged(&mut rng, &t)),
            }
        }
        out.push(case);
    }
    out
}

/// Cores used in the saved answer. 12 is the count on the computer that first
/// wrote the fixture; a later rewrite has to keep this number.
const FIXTURE_CORES: i32 = 12;

/// What Rust does with a case, in the same shape as the C# dump. Also returns the
/// restored boxes so the live search check can use this computer's core count.
fn rust_side(db: &GameData, case: &Case, folder: &Path, cores: i32) -> (Value, Remembered) {
    let data = folder.join("data");
    std::fs::create_dir_all(&data).unwrap();
    for (name, text) in [
        (SETTINGS_FILE, &case.settings),
        (TARGETS_FILE, &case.targets),
        (PRESETS_FILE, &case.presets),
    ] {
        if let Some(t) = text {
            std::fs::write(data.join(name), t).unwrap();
        }
    }
    let mut store = Store::new(&data);
    let settings = store.load_settings();
    let targets = store.load_targets();
    let presets = store.load_presets();
    let mut bad_files = Vec::new();
    for (name, text) in [
        (SETTINGS_FILE, &case.settings),
        (TARGETS_FILE, &case.targets),
        (PRESETS_FILE, &case.presets),
    ] {
        let bad = data.join(name.replace(".json", ".bad.json"));
        if let Ok(copy) = std::fs::read_to_string(&bad) {
            bad_files.push(json!({
                "name": bad.file_name().unwrap().to_str().unwrap(),
                "same": text.as_deref() == Some(copy.as_str()),
            }));
        }
    }

    // Through the store's own writer, as C# does.
    let mut loaded = Store::new(folder.join("loaded"));
    loaded.save_settings(&settings);
    loaded.save_targets(&targets);
    loaded.save_presets(&presets);
    let read =
        |dir: &str, name: &str| std::fs::read_to_string(folder.join(dir).join(name)).unwrap();

    let mut remembered = Remembered::new(db);
    remembered.restore(db, &settings, &targets, &presets);
    for (b, t) in &case.edits {
        type_in(&mut remembered, b, t);
    }
    let mut restored = Store::new(folder.join("restored"));
    restored.save_settings(&remembered.capture_settings(db));
    restored.save_targets(&remembered.capture_targets(db));
    restored.save_presets(&remembered.capture_presets(db));

    let answer = json!({
        "notice": store.notice(),
        "badFiles": bad_files,
        "loadedSettings": read("loaded", SETTINGS_FILE),
        "loadedTargets": read("loaded", TARGETS_FILE),
        "loadedPresets": read("loaded", PRESETS_FILE),
        "savePath": remembered.save_path,
        "restoredSettings": read("restored", SETTINGS_FILE),
        "restoredTargets": read("restored", TARGETS_FILE),
        "restoredPresets": read("restored", PRESETS_FILE),
        "search": search_json(db, &remembered, cores),
    });
    (answer, remembered)
}

/// What pressing Run checks and uses, in the C# dump's shape. The solver keeps the
/// thread count within `cores`, as C#'s `BreedingSolverSettings` does on creation.
fn search_json(db: &GameData, r: &Remembered, cores: i32) -> Value {
    let limits = match check_settings(r, cores) {
        Ok(l) => l,
        Err(message) => return json!({ "processorCount": cores, "error": message }),
    };
    let s = search_settings(r, &limits);
    let pal_names = |pals: &[palcalc_data::PalIdx]| -> Vec<String> {
        pals.iter()
            .map(|&p| db.pal(p).internal_name.clone())
            .collect()
    };
    let mut grid: Vec<(String, i32, Option<i32>)> = grids(&r.game)
        .sizes
        .iter()
        .map(|(t, w, h)| (t.code().to_owned(), *w, *h))
        .collect();
    grid.sort();
    json!({
        "processorCount": cores,
        "breedingTimeTicks": s.game_settings.breeding_time_ticks,
        "multipleBreedingFarms": s.game_settings.multiple_breeding_farms,
        "massiveEggIncubationTimeTicks": s.game_settings.massive_egg_incubation_time_ticks,
        "multipleIncubators": s.game_settings.multiple_incubators,
        "grids": grid.iter().map(|(t, w, h)| json!([t, w, h])).collect::<Vec<_>>(),
        "maxBreedingSteps": s.max_breeding_steps,
        "maxSolverIterations": s.max_solver_iterations,
        "maxWildPals": s.max_wild_pals,
        "allowedWildPals": pal_names(&s.allowed_wild_pals),
        "bannedBredPals": pal_names(&s.banned_bred_pals),
        "maxInputIrrelevantPassives": s.max_input_irrelevant_passives,
        "maxBredIrrelevantPassives": s.max_bred_irrelevant_passives,
        "maxEffortTicks": s.max_effort.0,
        "maxThreads": if s.max_threads <= 0 { cores } else { s.max_threads.clamp(1, cores) },
        "maxSurgeryCost": s.max_surgery_cost,
        "surgeryPassives": s.surgery_passives.iter().map(|p| match p {
            palcalc_data::PassiveRef::Known(i) => db.passive(*i).internal_name.clone(),
            other => panic!("not a listed passive: {other:?}"),
        }).collect::<Vec<_>>(),
        "skipSurgeryPassivesDuringSearch": s.skip_surgery_passives_during_search,
        "useGenderReversers": s.use_gender_reversers,
        "specialCakePolicy": format!("{:?}", s.special_cake_policy),
        "trainPals": s.train_pals,
    })
}

/// The saved answer uses [`FIXTURE_CORES`], and still leaves out the thread count
/// fields that the original fixture dropped.
fn without_machine(mut answer: Value) -> Value {
    if let Some(search) = answer.get_mut("search").and_then(Value::as_object_mut) {
        search.remove("processorCount");
        search.remove("maxThreads");
    }
    answer
}

/// The live search uses this computer's cores. A Threads error has to name that
/// count, and a successful thread count has to stay inside it.
fn check_live_search(i: usize, db: &GameData, remembered: &Remembered, cores: i32) {
    let search = search_json(db, remembered, cores);
    if let Some(error) = search.get("error").and_then(Value::as_str) {
        if error.starts_with("Threads needs") {
            assert_eq!(
                error,
                format!("Threads needs a whole number from 0 to {cores}."),
                "case {i}: Threads error used the wrong core count"
            );
        }
        return;
    }
    let threads = search["maxThreads"].as_i64().unwrap();
    assert!(
        (1..=i64::from(cores)).contains(&threads),
        "case {i}: thread count {threads} is outside 1..={cores}"
    );
}

/// Runs the cases and compares them with the saved answers. Returns how many were refused.
fn check(db: &GameData, cases: &[Case], name: &str) -> usize {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-settings-rust"));
    let _ = std::fs::remove_dir_all(&root);
    let cores = processor_count();
    let mut answers = Vec::new();
    let mut refused = 0;
    for (i, case) in cases.iter().enumerate() {
        let (rust, remembered) = rust_side(db, case, &root.join(i.to_string()), FIXTURE_CORES);
        if !rust["notice"].as_str().unwrap_or_default().is_empty() {
            refused += 1;
            assert!(
                rust["badFiles"]
                    .as_array()
                    .is_some_and(|files| !files.is_empty()),
                "case {i}: a refused file left no bad copy"
            );
        }
        check_live_search(i, db, &remembered, cores);
        answers.push(without_machine(rust));
    }
    common::lock_fixture(&format!("{name}-settings.json"), &json!(answers));
    refused
}

#[test]
fn settings_files_hold() {
    let db = GameData::embedded();
    let mut cases = fixed_cases();
    let fixed = cases.len();
    cases.extend(random_cases(db, 300));
    let refused = check(db, &cases, "settings");
    eprintln!(
        "{} cases ({fixed} hand-made) read, restored, and saved; {refused} refused",
        cases.len()
    );
    assert!(refused >= 40, "too few broken files were tried: {refused}");
    assert!(
        refused < cases.len() / 2,
        "too many cases failed to read: {refused}"
    );
}

#[test]
fn real_data_folder_holds() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_DATA") else {
        eprintln!("PALCALC_TEST_DATA isn't set: no real data folder to check");
        return;
    };
    let folder = Path::new(&folder);
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
    let case = Case {
        settings: read(SETTINGS_FILE),
        targets: read(TARGETS_FILE),
        presets: read(PRESETS_FILE),
        edits: Vec::new(),
    };
    let db = GameData::embedded();
    // A real folder differs from one computer to the next, so this only checks that
    // reading, restoring, and saving finish and that a refused file leaves a copy.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("real-settings-rust");
    let _ = std::fs::remove_dir_all(&root);
    let (rust, _) = rust_side(db, &case, &root, processor_count());
    if !rust["notice"].as_str().unwrap_or_default().is_empty() {
        assert!(
            rust["badFiles"]
                .as_array()
                .is_some_and(|files| !files.is_empty()),
            "a refused file left no bad copy"
        );
    }
    eprintln!("the data folder reads, restores, and saves");
}
