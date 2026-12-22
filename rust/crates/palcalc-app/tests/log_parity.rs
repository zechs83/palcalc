//! Checks the log file: Information and up are written, quieter messages are dropped,
//! a file that has reached 1 MB starts the next one, only the newest two log files stay,
//! and a restart carries on in the newest file. Times are masked before the files are
//! compared with the saved answers.

mod common;

use std::path::Path;

use common::Rng;
use palcalc_app::log_file::{Level, LogFile};
use serde_json::{Value, json};

const LEVELS: [(&str, Level); 6] = [
    ("Verbose", Level::Verbose),
    ("Debug", Level::Debug),
    ("Information", Level::Information),
    ("Warning", Level::Warning),
    ("Error", Level::Error),
    ("Fatal", Level::Fatal),
];

fn ev(level: &str, source: Option<&str>, text: &str, exception: Option<&str>) -> Value {
    json!({ "level": level, "source": source, "text": text, "exception": exception })
}

fn big(n: usize, size: usize) -> Vec<Value> {
    (0..n)
        .map(|i| {
            ev(
                "Information",
                Some("Big"),
                &format!("{i:05}{}", "x".repeat(size)),
                None,
            )
        })
        .collect()
}

fn case(files: &[(&str, String)], phases: Vec<Vec<Value>>) -> Value {
    json!({
        "files": files.iter().map(|(n, t)| json!({ "name": n, "text": t })).collect::<Vec<_>>(),
        "phases": phases,
    })
}

fn cases() -> Vec<Value> {
    let mixed = vec![
        ev(
            "Information",
            Some("PalCalc.App.Saves"),
            "Loaded a save",
            None,
        ),
        ev("Debug", Some("A"), "left out", None),
        ev("Verbose", Some("A"), "left out", None),
        ev(
            "Warning",
            None,
            "no source {x} ü\ttab [12:00:00 INF fake]",
            None,
        ),
        ev("Error", Some("S"), "bad", Some("boom")),
        ev("Fatal", Some("S"), "two\nlines", Some("multi\nline error")),
        // Line breaks in an error's details are rewritten; in the text they're kept.
        ev(
            "Error",
            Some("S"),
            "cr\rcrlf\r\nend",
            Some("cr\rcrlf\r\nlf\n\nend\n"),
        ),
        ev("Information", Some(""), "", None),
    ];
    // (Ending with a line break, so each time starts a line and can be masked.)
    let full = "y".repeat(1_100_000) + "\n";
    let half = "z".repeat(500_000) + "\n";
    let mut out = vec![
        case(&[], vec![mixed.clone()]),
        case(&[], vec![mixed.clone(), mixed.clone(), vec![]]),
        case(&[], vec![vec![ev("Debug", Some("A"), "only debug", None)]]),
        case(&[], vec![big(2500, 1000)]),
        case(&[], vec![big(900, 1000), big(900, 1000), big(900, 1000)]),
        case(&[], vec![big(5000, 700)]),
        // Older logs: carry on in the newest, which may be full already.
        case(
            &[("log.txt", "old\n".into()), ("log_005.txt", half.clone())],
            vec![big(900, 1000)],
        ),
        case(&[("log_005.txt", full.clone())], vec![mixed.clone()]),
        // Exactly 1 MB is full; one byte less isn't.
        case(
            &[("log.txt", "w".repeat(1024 * 1024 - 1) + "\n")],
            vec![mixed.clone()],
        ),
        case(
            &[("log.txt", "w".repeat(1024 * 1024 - 2) + "\n")],
            vec![mixed.clone()],
        ),
        case(
            &[("log.txt", full.clone())],
            vec![mixed.clone(), big(10, 10)],
        ),
        // Names that aren't log files are left alone. (Not tried: one number written two
        // ways, like log_0007.txt beside log_007.txt; which goes depends on the order the
        // folder lists them, in C# too.)
        case(
            &[
                ("log_01.txt", "a".into()),
                ("log_abc.txt", "b".into()),
                ("Log.txt", "c".into()),
                ("log_1000.txt", half.clone()),
                ("log.txt.bak", "d".into()),
                ("mylog.txt", "e".into()),
            ],
            vec![big(1200, 1000)],
        ),
    ];
    // Random messages around the size limit.
    let mut rng = Rng(0x4C06);
    for _ in 0..6 {
        let mut phases = Vec::new();
        for _ in 0..1 + rng.below(3) {
            let phase: Vec<Value> = (0..rng.below(600))
                .map(|_| {
                    let (level, _) = *rng.pick(&LEVELS);
                    let size = *rng.pick(&[0, 10, 999, 4000, 30_000]);
                    let error = rng.chance(10).then(|| "System.Exception: e".to_owned());
                    ev(level, Some("R"), &"r".repeat(size), error.as_deref())
                })
                .collect();
            phases.push(phase);
        }
        out.push(case(&[], phases));
    }
    out
}

/// The same events through the Rust log file; the files afterwards, by name.
fn rust_side(c: &Value, folder: &Path) -> Value {
    std::fs::create_dir_all(folder).unwrap();
    for f in c["files"].as_array().unwrap() {
        std::fs::write(
            folder.join(f["name"].as_str().unwrap()),
            f["text"].as_str().unwrap(),
        )
        .unwrap();
    }
    for phase in c["phases"].as_array().unwrap() {
        let mut log = LogFile::start(folder);
        for e in phase.as_array().unwrap() {
            let level = LEVELS.iter().find(|(n, _)| *n == e["level"]).unwrap().1;
            // C# writes an exception with its type name first.
            let error = e["exception"]
                .as_str()
                .map(|m| format!("System.Exception: {m}"));
            log.write(
                level,
                e["source"].as_str(),
                e["text"].as_str().unwrap(),
                error.as_deref(),
            );
        }
    }
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    json!(
        names
            .iter()
            .map(|n| json!({ "name": n, "text": std::fs::read_to_string(folder.join(n)).unwrap() }))
            .collect::<Vec<_>>()
    )
}

/// The times at the start of lines, as `TT:TT:TT`.
fn without_times(v: &Value) -> Value {
    let mask = |text: &str| -> String {
        text.split_inclusive('\n')
            .map(|line| {
                let b = line.as_bytes();
                let is_time = b.len() >= 10
                    && b[0] == b'['
                    && [1, 2, 4, 5, 7, 8].iter().all(|&i| b[i].is_ascii_digit())
                    && b[3] == b':'
                    && b[6] == b':';
                if is_time {
                    format!("[TT:TT:TT{}", &line[9..])
                } else {
                    line.to_owned()
                }
            })
            .collect()
    };
    json!(
        v.as_array()
            .unwrap()
            .iter()
            .map(|f| json!({ "name": f["name"], "text": mask(f["text"].as_str().unwrap()) }))
            .collect::<Vec<_>>()
    )
}

/// Log files the roller knows: `log.txt` and `log_NNN.txt`.
fn is_log_name(name: &str) -> bool {
    let Some(middle) = name
        .strip_prefix("log")
        .and_then(|n| n.strip_suffix(".txt"))
    else {
        return false;
    };
    middle.is_empty()
        || middle
            .strip_prefix('_')
            .is_some_and(|digits| digits.len() >= 3 && digits.bytes().all(|b| b.is_ascii_digit()))
}

#[test]
fn log_files_hold() {
    let cases = cases();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("log-rust");
    let _ = std::fs::remove_dir_all(&root);
    let mut answers = Vec::new();
    let mut files = 0;
    for (i, case) in cases.iter().enumerate() {
        let rust =
            common::stable_value(&without_times(&rust_side(case, &root.join(i.to_string()))));
        let kept: Vec<&str> = rust
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .filter(|name| is_log_name(name))
            .collect();
        assert!(
            kept.len() <= 2,
            "case {i}: kept {} log files: {kept:?}",
            kept.len()
        );
        let text = rust
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["text"].as_str().unwrap())
            .collect::<String>();
        assert!(
            !text.contains("left out") && !text.contains("only debug"),
            "case {i}: a quiet message was written"
        );
        files += rust.as_array().unwrap().len();
        // The rolled files are about a megabyte each, so the saved answer keeps a
        // fingerprint of the masked text instead of the text itself.
        let summary: Vec<Value> = rust
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                let text = file["text"].as_str().unwrap();
                json!({
                    "name": file["name"],
                    "bytes": text.len(),
                    "hash": fingerprint(text),
                })
            })
            .collect();
        answers.push(json!(summary));
    }
    let _ = std::fs::remove_dir_all(&root);
    common::lock_fixture("log.json", &json!(answers));
    eprintln!("{} cases: {files} files with the saved lines", cases.len());
}

/// A short fingerprint of the masked log text (FNV-1a 64).
fn fingerprint(text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}
