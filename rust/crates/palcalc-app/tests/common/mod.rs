//! Shared by the app tests: saved answers, path cleanup, and a repeatable random source.

#![allow(dead_code)]

pub mod random_world;

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Where a saved answer lives.
pub fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Compares `answer` with `tests/fixtures/<name>`, or writes that file when
/// `PALCALC_WRITE_FIXTURES` is set.
pub fn lock_fixture(name: &str, answer: &Value) {
    let path = fixture_path(name);
    if std::env::var_os("PALCALC_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, serde_json::to_vec(answer).unwrap()).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing fixture {}", path.display()));
    let want: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer, &want, "{name} changed");
}

/// Text that is the same on every computer: forward slashes, a plain space before
/// AM/PM, Unix line endings, and the test scratch folder written as `<tmp>`.
pub fn stable_text(text: &str) -> String {
    let mut out = text
        .replace('\\', "/")
        .replace('\u{202f}', " ")
        .replace("\r\n", "\n");
    let tmp = env!("CARGO_TARGET_TMPDIR").replace('\\', "/");
    if !tmp.is_empty() {
        out = out.replace(&tmp, "<tmp>");
    }
    // A saved answer must not keep this computer's home folder.
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home = home.to_string_lossy().replace('\\', "/");
        if home.len() > 1 {
            out = out.replace(&home, "<home>");
        }
    }
    out
}

/// [`stable_text`] on every string in a JSON value.
pub fn stable_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(stable_text(text)),
        Value::Array(items) => Value::Array(items.iter().map(stable_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), stable_value(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A small, repeatable random source (xorshift64*).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}
