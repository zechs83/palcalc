//! Checks the Search Passive Skills panel against the original: FuzzySharp's scores
//! ([`palcalc_app::fuzzy`]) against the FuzzySharp package itself, and the passives listed
//! for each search ([`palcalc_app::passive_search`]) against the original window's rule,
//! both through PalCalc.ParityDump (`fuzzy-scores` and `passive-search`, see FuzzyDump.cs).
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

use std::path::Path;
use std::process::Command;

use common::Rng;
use palcalc_app::fuzzy;
use palcalc_app::passive_search::{rows, search};
use palcalc_data::GameData;
use serde_json::{Value, json};

fn dump(mode: &str, input: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let in_path = dir.join(format!("{mode}-in.json"));
    let out_path = dir.join(format!("{mode}-out.json"));
    std::fs::write(&in_path, serde_json::to_vec(input).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(project)
        .arg("--")
        .arg(mode)
        .arg(&in_path)
        .arg(&out_path)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(
        status.success(),
        "PalCalc.ParityDump {mode} failed: {status}"
    );
    serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap()
}

/// A copy of `text` with a few random typos: a letter dropped, doubled, swapped, or changed.
fn typo(rng: &mut Rng, text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..1 + rng.below(3) {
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
            _ => chars[i] = *rng.pick(&['a', 'e', 's', 't', ' ', 'x']),
        }
    }
    chars.into_iter().collect()
}

/// A random piece of `text`: a few words from somewhere in it.
fn piece(rng: &mut Rng, text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }
    let start = rng.below(words.len());
    let len = 1 + rng.below(3.min(words.len() - start));
    words[start..start + len].join(" ")
}

/// Random words. Words are ASCII: Rust sorts other characters differently from .NET (a
/// known difference), and the token scores sort words.
fn random_text(rng: &mut Rng) -> String {
    const ALPHABET: &[char] = &[
        'a', 'b', 'c', 'd', 'e', 'f', 's', 't', ' ', ' ', '%', '+', '1', '0', '-',
    ];
    (0..rng.below(14)).map(|_| *rng.pick(ALPHABET)).collect()
}

/// One random word that may hold non-ASCII text, including a character that takes two
/// UTF-16 units, so lengths and positions are checked in .NET's units.
fn random_word(rng: &mut Rng) -> String {
    const ALPHABET: &[char] = &['a', 'b', 'c', 's', 't', '%', 'é', '’', '😀'];
    (0..rng.below(10)).map(|_| *rng.pick(ALPHABET)).collect()
}

#[test]
fn search_matches_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let rows = rows(db);
    let mut rng = Rng(0xF022_5EA2);
    let texts: Vec<String> = rows
        .iter()
        .flat_map(|r| [r.name.to_lowercase(), r.description.to_lowercase()])
        .filter(|t| !t.is_empty())
        .collect();

    // Scores: real passive text against typos and pieces of it, and random strings.
    let mut pairs = vec![
        json!(["", ""]),
        json!(["", "abc"]),
        json!(["a", "a"]),
        json!(["ab", "ba"]),
        json!(["this is a test", "this is a test!"]),
        json!(["fuzzy wuzzy was a bear", "wuzzy fuzzy was a bear"]),
    ];
    for _ in 0..600 {
        let text = rng.pick(&texts).clone();
        let other = match rng.below(4) {
            0 => typo(&mut rng, &text),
            1 => piece(&mut rng, &text),
            2 => {
                let p = piece(&mut rng, &text);
                typo(&mut rng, &p)
            }
            _ => rng.pick(&texts).clone(),
        };
        pairs.push(json!([other, text]));
    }
    for _ in 0..300 {
        pairs.push(json!([random_text(&mut rng), random_text(&mut rng)]));
    }
    for _ in 0..200 {
        pairs.push(json!([random_word(&mut rng), random_word(&mut rng)]));
    }
    let want = dump("fuzzy-scores", &Value::Array(pairs.clone()));
    for (pair, want) in pairs.iter().zip(want.as_array().unwrap()) {
        let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
        let got = json!([
            fuzzy::ratio(a, b),
            fuzzy::partial_ratio(a, b),
            fuzzy::token_sort_ratio(a, b),
            fuzzy::token_set_ratio(a, b),
            fuzzy::weighted_ratio(a, b),
        ]);
        assert_eq!(&got, want, "scores for {a:?} and {b:?}");
    }

    // Searches: empty and blank, names in other cases, typos, pieces of descriptions.
    let mut queries = vec![
        json!(""),
        json!(" "),
        json!("zzzz"),
        json!("SWIFT"),
        json!("swfit"),
        json!("attack"),
        json!("work speed"),
        json!("%"),
    ];
    for _ in 0..60 {
        let row = rng.pick(&rows);
        let query = match rng.below(4) {
            0 => row.name.to_uppercase(),
            1 => typo(&mut rng, &row.name),
            2 => piece(&mut rng, &row.description),
            _ => {
                let p = piece(&mut rng, &row.description);
                typo(&mut rng, &p)
            }
        };
        queries.push(json!(query));
    }
    let want = dump("passive-search", &Value::Array(queries.clone()));
    let mut listed_some = false;
    for (query, want) in queries.iter().zip(want.as_array().unwrap()) {
        let query = query.as_str().unwrap();
        let got: Vec<&str> = search(&rows, query)
            .into_iter()
            .map(|i| db.passive(rows[i].skill).internal_name.as_str())
            .collect();
        let want: Vec<&str> = want
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(got, want, "search {query:?}");
        listed_some |= !got.is_empty() && got.len() < rows.len();
    }
    assert!(listed_some, "no search narrowed the list");
}
