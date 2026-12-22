//! Checks finding saves and reading typed paths. For made-up computers (a home folder
//! with Steam folders, some of them links, `libraryfolders.vdf` files naming more
//! libraries, and Palworld worlds with real `LevelMeta.sav` files and set times), the
//! test checks the `SaveGames` folders, Steam libraries, and worlds found, the order of
//! those worlds, the folder or message for each typed path, and the library paths read
//! out of `libraryfolders.vdf` text.

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::Rng;
use palcalc_app::saves::{
    find_all, normalize_save_path, parse_library_folders, resolve_world_folder, save_games_roots,
    steam_libraries,
};
use serde_json::{Value, json};

const SAVE_GAMES: [&str; 12] = [
    "steamapps",
    "compatdata",
    "1623730",
    "pfx",
    "drive_c",
    "users",
    "steamuser",
    "AppData",
    "Local",
    "Pal",
    "Saved",
    "SaveGames",
];

const STEAM_FOLDERS: [&str; 5] = [
    ".local/share/Steam",
    ".steam/steam",
    ".steam/root",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ".var/app/com.valvesoftware.Steam/data/Steam",
];

fn s(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

/// The kinds of `LevelMeta.sav` the test writes.
#[derive(Clone, Copy)]
enum Meta {
    /// A world someone hosts: name, host, level, day.
    Hosted,
    /// A server's world: no host.
    Server,
    /// No day (read as day 1).
    NoDay,
    /// A host's name without a level, which can't be read.
    Broken,
}

/// A packed `LevelMeta.sav` with this world name and day.
fn meta(name: &str, day: i32, kind: Meta) -> Vec<u8> {
    savegame_common::pack(&savegame_common::samples::save_data(|w| {
        w.text("WorldName", name);
        if matches!(kind, Meta::Hosted | Meta::Broken) {
            w.text("HostPlayerName", "Host");
        }
        if matches!(kind, Meta::Hosted) {
            w.int("HostPlayerLevel", 21);
        }
        if !matches!(kind, Meta::NoDay) {
            w.int("InGameDay", day);
        }
    }))
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> bool {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, at).is_ok()
}

#[cfg(not(unix))]
fn link(_target: &Path, _at: &Path) -> bool {
    // Links need extra rights on Windows: the made-up computers there have none.
    false
}

/// Sets a file's time (whole seconds and some nanoseconds, as file systems keep them).
/// One in three gets the same time, so worlds are also sorted by name.
fn set_time(path: &Path, rng: &mut Rng) {
    let t = if rng.chance(33) {
        UNIX_EPOCH + Duration::from_secs(1_750_000_000)
    } else {
        UNIX_EPOCH
            + Duration::from_secs(1_700_000_000 + rng.below(50_000_000) as u64)
            + Duration::from_nanos(rng.below(1_000_000_000) as u64)
    };
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
}

/// A world folder with a random set of files.
fn world(folder: &Path, rng: &mut Rng) {
    std::fs::create_dir_all(folder).unwrap();
    let level_names = ["Level.sav", "Level-1.sav", "Level_2.sav", "Level3.sav"];
    match rng.below(10) {
        // Not a world: no Level.sav (only look-alikes).
        0 => write(
            &folder.join(rng.pick(&["level.sav", "LevelMeta.sav", "Level.txt", "Levels.sav"])),
            b"x",
        ),
        _ => {
            for name in &level_names[..1 + rng.below(3)] {
                if rng.chance(85) || *name == "Level.sav" {
                    let path = folder.join(name);
                    write(&path, b"level");
                    set_time(&path, rng);
                }
            }
        }
    }
    match rng.below(6) {
        0 => {}
        1 => write(&folder.join("LevelMeta.sav"), b"GVAS but not really"),
        2 => write(&folder.join("LevelMeta.sav"), &meta("  ", 3, Meta::Hosted)),
        _ => {
            let names = ["My World", " Spaced ", "Ünïcödé", "a", "A", "zeta"];
            let day = *rng.pick(&[0, 1, 9, 120, -2]);
            let kind = *rng.pick(&[
                Meta::Hosted,
                Meta::Hosted,
                Meta::Server,
                Meta::NoDay,
                Meta::Broken,
            ]);
            write(
                &folder.join("LevelMeta.sav"),
                &meta(rng.pick(&names), day, kind),
            );
        }
    }
    if rng.chance(60) {
        write(
            &folder
                .join("Players")
                .join("0000000000000000000000000000000A.sav"),
            b"p",
        );
    }
}

/// A `SaveGames` folder with users and worlds; returns the worlds made.
fn save_games(root: &Path, rng: &mut Rng) -> Vec<PathBuf> {
    let mut worlds = Vec::new();
    for u in 0..1 + rng.below(3) {
        let user = root.join(format!("7656119800000000{u}"));
        std::fs::create_dir_all(&user).unwrap();
        for w in 0..rng.below(4) {
            let id = rng.pick(&["0A1B", "0a1b", "FFEE", "1234", "World"]);
            let folder = user.join(format!("{id}{w}"));
            world(&folder, rng);
            worlds.push(folder);
        }
    }
    worlds
}

fn vdf(paths: &[String]) -> String {
    let mut out = String::from("\"libraryfolders\"\n{\n");
    for (i, p) in paths.iter().enumerate() {
        let escaped = p.replace('\\', "\\\\");
        out.push_str(&format!(
            "\t\"{i}\"\n\t{{\n\t\t\"path\"\t\t\"{escaped}\"\n\t\t\"label\"\t\t\"\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"1623730\"\t\t\"123\"\n\t\t}}\n\t}}\n"
        ));
    }
    out.push_str("}\n");
    out
}

/// One made-up computer under `root`, and the paths to type into the save box.
fn computer(root: &Path, rng: &mut Rng) -> (Value, Vec<Option<String>>) {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let libraries: Vec<PathBuf> = (0..3).map(|i| root.join(format!("lib{i}"))).collect();
    let mut worlds = Vec::new();
    let mut steam_made = Vec::new();
    for folder in STEAM_FOLDERS {
        let at = home.join(folder);
        match rng.below(4) {
            0 => {}
            1 if !steam_made.is_empty() => {
                // A link to a Steam folder already made (as ~/.steam/steam is).
                let target: &PathBuf = rng.pick(&steam_made);
                link(&target.clone(), &at);
            }
            _ => {
                std::fs::create_dir_all(&at).unwrap();
                steam_made.push(at.clone());
                if rng.chance(70) {
                    let mut listed: Vec<String> = Vec::new();
                    for _ in 0..rng.below(5) {
                        let lib = rng.pick(&libraries);
                        listed.push(match rng.below(6) {
                            0 => format!("{}/", s(lib)),
                            1 => s(&root.join("missing")),
                            // A link to lib0 (made below, sometimes): the same library.
                            2 => s(&root.join("lib-link")),
                            _ => s(lib),
                        });
                    }
                    let text = if rng.chance(10) {
                        "\u{feff}\"path\" \"broken".to_owned()
                    } else {
                        vdf(&listed)
                    };
                    write(
                        &at.join("steamapps").join("libraryfolders.vdf"),
                        text.as_bytes(),
                    );
                }
                if rng.chance(60) {
                    let sg = SAVE_GAMES.iter().fold(at.clone(), |p, part| p.join(part));
                    worlds.extend(save_games(&sg, rng));
                }
            }
        }
    }
    for lib in &libraries {
        if rng.chance(60) {
            let sg = SAVE_GAMES.iter().fold(lib.clone(), |p, part| p.join(part));
            worlds.extend(save_games(&sg, rng));
        }
    }
    // A library that's a link to another.
    if rng.chance(30) {
        link(&libraries[0], &root.join("lib-link"));
    }
    let local = root.join("local");
    let local_app_data = if rng.chance(40) {
        let sg = local.join("Pal").join("Saved").join("SaveGames");
        worlds.extend(save_games(&sg, rng));
        // A world linked in twice is found once.
        if let Some(w) = worlds.first().cloned()
            && rng.chance(50)
        {
            link(&w, &sg.join("76561198000000000").join("linked"));
        }
        Some(s(&local))
    } else {
        None
    };

    // A folder with many worlds, to see the "more than one world" list.
    let many = root.join("many");
    for i in 0..rng.below(12) {
        write(
            &many.join(format!("w{:02}", 11 - i)).join("Level.sav"),
            b"x",
        );
    }

    // Worlds whose names differ only in case (one folder on Windows, where case doesn't
    // count), in random order: .NET's sort can swap equal names, and the message lists
    // them in that order.
    let cased = root.join("cased");
    let mut names = vec!["Wa", "wA", "WA", "wa", "Va"];
    for _ in 0..names.len() {
        let i = rng.below(names.len());
        let name = names.remove(i);
        if rng.chance(60) {
            write(&cased.join(name).join("Level.sav"), b"x");
        }
    }

    let mut inputs: Vec<Option<String>> = vec![
        Some(s(&cased)),
        None,
        Some(String::new()),
        Some("   ".into()),
        Some(s(&root.join("nowhere"))),
        Some(s(&many)),
        Some(s(&root.join("lib0"))),
        Some(s(&home)),
        Some("~".into()),
        Some(s(&root.join("nowhere").join("Level.sav"))),
    ];
    for w in &worlds {
        let w_s = s(w);
        let pick = rng.below(12);
        let text = match pick {
            0 => w_s.clone(),
            1 => format!("{w_s}/Level.sav"),
            2 => format!("\"{w_s}/LEVEL.SAV\""),
            3 => format!("{w_s}/Players/0000000000000000000000000000000A.sav"),
            4 => format!("{w_s}/Players"),
            5 => format!("  '{w_s}///' "),
            6 => s(w.parent().unwrap()),
            7 => s(w.parent().unwrap().parent().unwrap()),
            8 => format!("{w_s}/LevelMeta.sav"),
            9 => format!(
                "{w_s}/../{}/./Level-1.sav",
                w.file_name().unwrap().to_str().unwrap()
            ),
            10 => match w.strip_prefix(&home) {
                Ok(rest) => format!("~/{}", s(rest)),
                Err(_) => w_s.clone(),
            },
            _ => format!("{w_s}/notes.txt"),
        };
        inputs.push(Some(text));
    }
    // Relative to the working folder (the test's). Built for Linux-style paths only.
    let cwd = std::env::current_dir().unwrap();
    if let Some(w) = worlds.first().filter(|_| cfg!(unix)) {
        let ups = cwd.components().count() - 1;
        let mut rel = "../".repeat(ups);
        rel.push_str(&s(w)[1..]);
        inputs.push(Some(rel));
    }

    let case = json!({
        "home": s(&home),
        "localAppData": local_app_data,
        "inputs": inputs,
        "vdfs": [],
    });
    (case, inputs)
}

/// Text for the `libraryfolders.vdf` reader alone.
fn vdf_texts() -> Vec<String> {
    vec![
        vdf(&["/a".into(), "C:\\Games\\Steam".into(), "/b c".into()]),
        "\"path\" \"/x\"\n\"PATH\"\t\"/y\"\n\"path\" \"\"\n\"path\" \"/z\" \"extra\"\n".into(),
        "\"path\" \"/q\\\"uote\"\r\n  \"path\"   \"/end\\\\\"  \n\"path\" \"/open".into(),
        "path \"/no-quote-name\"\n\"pa\\th\" \"/escaped-name\"\n\"path\"\"/tight\"".into(),
        "\"path\" \"/trailing\\\"\n\"path\" \"ü/ñ\"\n\"\" \"/empty-name\"".into(),
    ]
}

/// .NET ticks for a time (UTC), 0 for none (`DateTime.MinValue`).
fn ticks(t: Option<SystemTime>) -> i64 {
    t.map_or(0, |t| {
        let since = t.duration_since(UNIX_EPOCH).unwrap();
        621_355_968_000_000_000 + (since.as_nanos() / 100) as i64
    })
}

fn rust_side(case: &Value, inputs: &[Option<String>]) -> Value {
    let home = case["home"].as_str().unwrap();
    let local = case["localAppData"].as_str();
    let roots = save_games_roots(home, local);
    let found: Vec<Value> = find_all(&roots)
        .iter()
        .map(|f| json!({ "folder": f.world_folder, "label": f.label, "ticks": ticks(f.last_modified) }))
        .collect();
    let inputs: Vec<Value> = inputs
        .iter()
        .map(|i| {
            let normalized = normalize_save_path(i.as_deref(), home);
            match resolve_world_folder(i.as_deref(), home) {
                Ok(folder) => json!({ "normalized": normalized, "resolved": folder }),
                Err(message) => json!({ "normalized": normalized, "error": message }),
            }
        })
        .collect();
    let vdfs: Vec<Value> = case["vdfs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| json!(parse_library_folders(v.as_str().unwrap())))
        .collect();
    json!({
        "roots": roots,
        "libraries": steam_libraries(home),
        "found": found,
        "inputs": inputs,
        "vdfs": vdfs,
    })
}

#[test]
fn finding_saves_holds() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("saves-computers");
    // Unlocks the folders this test locks, even when it fails (and from a failed run).
    let _cleanup = Cleanup(root.clone());
    unlock_all(&root);
    let _ = std::fs::remove_dir_all(&root);
    let mut rng = Rng(0x4B5A7E);
    let mut cases = Vec::new();
    let mut all_inputs = Vec::new();
    for i in 0..60 {
        let (case, inputs) = computer(&root.join(i.to_string()), &mut rng);
        cases.push(case);
        all_inputs.push(inputs);
    }
    // The vdf reader on its own, on the first computer.
    cases[0]["vdfs"] = json!(vdf_texts());
    #[cfg(unix)]
    lock_one(&root.join("0"), &mut cases[0], &mut all_inputs[0]);

    let mut counts = (0, 0, 0, 0);
    for (i, (case, inputs)) in cases.iter().zip(&all_inputs).enumerate() {
        let rust = rust_side(case, inputs);
        let computer = Path::new(case["home"].as_str().unwrap())
            .parent()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut libraries = rust["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let before = libraries.len();
        libraries.sort();
        libraries.dedup();
        assert_eq!(libraries.len(), before, "computer {i}: a library twice");
        let found = rust["found"].as_array().unwrap();
        let mut last_ticks = i64::MAX;
        for world in found {
            let folder = world["folder"].as_str().unwrap();
            assert!(
                folder.starts_with(&computer) || Path::new(folder).starts_with(&computer),
                "computer {i}: found {folder} outside the computer"
            );
            assert!(
                Path::new(folder).is_dir(),
                "computer {i}: found folder missing: {folder}"
            );
            let label = world["label"].as_str().unwrap();
            assert!(!label.is_empty(), "computer {i}: empty label");
            let ticks = world["ticks"].as_i64().unwrap();
            assert!(ticks <= last_ticks, "computer {i}: worlds out of order");
            last_ticks = ticks;
        }
        for (j, answer) in rust["inputs"].as_array().unwrap().iter().enumerate() {
            if let Some(folder) = answer.get("resolved").and_then(Value::as_str) {
                assert!(
                    Path::new(folder).is_dir(),
                    "computer {i}: typed path {:?} opened a missing folder",
                    inputs[j]
                );
                counts.0 += 1;
            } else {
                let message = answer["error"].as_str().unwrap_or("");
                assert!(
                    !message.is_empty(),
                    "computer {i}: typed path {:?} failed with no message",
                    inputs[j]
                );
                counts.1 += 1;
            }
        }
        for paths in rust["vdfs"].as_array().unwrap() {
            assert!(paths.is_array(), "computer {i}: vdf answer");
        }
        counts.2 += found.len();
        counts.3 += rust["libraries"].as_array().unwrap().len();
    }
    let parsed = parse_library_folders(&vdf_texts()[0]);
    assert_eq!(parsed, ["/a", "C:\\Games\\Steam", "/b c"]);
    eprintln!(
        "60 computers: {} worlds found, {} libraries, {} typed paths opened and {} refused",
        counts.2, counts.3, counts.0, counts.1
    );
    assert!(counts.0 > 50 && counts.1 > 50 && counts.2 > 50);
}

/// Unlocks and removes the made-up computers when the test ends, however it ends.
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        unlock_all(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Makes every folder under `root` readable again.
fn unlock_all(root: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        stack.push(e.path());
                    }
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = root;
}

/// Makes folders that can't be read (and a world beside one), to see the permission
/// message. [`Cleanup`] unlocks them.
#[cfg(unix)]
fn lock_one(root: &Path, case: &mut Value, inputs: &mut Vec<Option<String>>) {
    use std::os::unix::fs::PermissionsExt;
    let parent = root.join("locked-parent");
    let locked = parent.join("locked");
    write(&locked.join("w").join("Level.sav"), b"x");
    write(&parent.join("open").join("Level.sav"), b"x");
    let solo = root.join("locked-solo");
    write(&solo.join("Level.sav"), b"x");
    for folder in [&locked, &solo] {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read_dir(&solo).is_ok() {
        // Running as root: nothing is locked, so there's nothing to see.
        eprintln!("folders can't be locked here; the permission message isn't checked");
    }
    for text in [s(&parent), s(&solo), s(&solo.join("Level.sav")), s(&locked)] {
        inputs.push(Some(text));
    }
    case["inputs"] = json!(inputs);
}
