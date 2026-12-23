//! Finding saves (C# `SaveLocator`) and turning what someone typed or picked into a
//! world folder (C# `SaveFolderResolver`), with the same rules and messages.
//!
//! Known differences: a folder that can't be read for a reason other than permission
//! gives the system's message instead of .NET's, and a save's time is the file's time
//! as UTC (C# reads it in local time; only the order of saves uses it).

use std::path::Path;
use std::time::SystemTime;

use crate::dotnet_path::{
    self as p, ListError, SEPARATOR, directory_exists, directory_name, dotnet_sort, file_exists,
    file_name, files_in, folders_in, full_path_or_same,
};
use crate::remembered::{dotnet_trim, eq_ignore_case, is_blank, ordinal_ignore_case, same_path};

/// Palworld's Steam app ID.
pub const PALWORLD_STEAM_APP_ID: &str = "1623730";

/// The Proton prefix's save folder, inside a Steam library.
const PROTON_SAVE_GAMES_PARTS: [&str; 12] = [
    "steamapps",
    "compatdata",
    PALWORLD_STEAM_APP_ID,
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

/// One world found on this computer (C# `DetectedSave`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedSave {
    /// The folder that holds `Level.sav`.
    pub world_folder: String,
    /// The world's name and in-game day from `LevelMeta.sav`, or the folder's name.
    pub label: String,
    /// When its `Level.sav` last changed; `None` if that couldn't be read.
    pub last_modified: Option<SystemTime>,
}

/// Every world under the usual save folders for this system, newest first.
pub fn find_saves() -> Vec<DetectedSave> {
    let home = home_folder();
    let local_app_data = if cfg!(windows) {
        std::env::var("LOCALAPPDATA").ok()
    } else {
        None
    };
    find_all(&save_games_roots(&home, local_app_data.as_deref()))
}

/// The `SaveGames` folders that exist: `%LOCALAPPDATA%\Pal\Saved\SaveGames` on Windows,
/// and the Proton one in each Steam library.
pub fn save_games_roots(home: &str, local_app_data: Option<&str>) -> Vec<String> {
    let mut roots = Vec::new();
    if let Some(local) = local_app_data.filter(|l| !is_blank(l)) {
        roots.push(combine_all(local, &["Pal", "Saved", "SaveGames"]));
    }
    if !is_blank(home) {
        for library in steam_libraries(home) {
            roots.push(combine_all(&library, &PROTON_SAVE_GAMES_PARTS));
        }
    }
    distinct_canonical(roots)
}

/// Worlds inside the given `SaveGames` folders (one folder per Steam user, then one per
/// world), newest first, then by name.
pub fn find_all(save_games_roots: &[String]) -> Vec<DetectedSave> {
    let mut found = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for root in save_games_roots {
        for world in worlds_under(root) {
            let key = canonical(&world);
            if !seen.iter().any(|s| same_path(s, &key)) {
                seen.push(key);
                found.push(describe(&world));
            }
        }
    }
    found.sort_by(|a: &DetectedSave, b| {
        b.last_modified
            .cmp(&a.last_modified)
            .then_with(|| ordinal_ignore_case(&a.label, &b.label))
    });
    found
}

/// The Steam folders (native and Flatpak) and the libraries their
/// `libraryfolders.vdf` lists.
pub fn steam_libraries(home: &str) -> Vec<String> {
    let steam_folders = [
        combine_all(home, &[".local", "share", "Steam"]),
        combine_all(home, &[".steam", "steam"]),
        combine_all(home, &[".steam", "root"]),
        combine_all(
            home,
            &[
                ".var",
                "app",
                "com.valvesoftware.Steam",
                ".local",
                "share",
                "Steam",
            ],
        ),
        combine_all(
            home,
            &[".var", "app", "com.valvesoftware.Steam", "data", "Steam"],
        ),
    ];
    let mut libraries = Vec::new();
    for steam in steam_folders.iter().filter(|s| directory_exists(s)) {
        libraries.push(steam.clone());
        let vdf = combine_all(steam, &["steamapps", "libraryfolders.vdf"]);
        if file_exists(&vdf)
            && let Ok(bytes) = std::fs::read(&vdf)
        {
            libraries.extend(parse_library_folders(&dotnet_text(&bytes)));
        }
    }
    distinct_canonical(libraries)
}

/// Every `"path"  "…"` value in Steam's `libraryfolders.vdf` (a backslash keeps the next
/// character as it is).
pub fn parse_library_folders(vdf: &str) -> Vec<String> {
    vdf.split('\n')
        .filter_map(|line| {
            let parts = quoted_values(dotnet_trim(line));
            (parts.len() == 2 && eq_ignore_case(&parts[0], "path") && !parts[1].is_empty())
                .then(|| parts[1].clone())
        })
        .collect()
}

fn quoted_values(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut values = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let Some(start) = chars[i..].iter().position(|&c| c == '"').map(|s| s + i) else {
            break;
        };
        let mut value = String::new();
        let mut j = start + 1;
        let mut closed = false;
        while j < chars.len() {
            let c = chars[j];
            if c == '\\' && j + 1 < chars.len() {
                value.push(chars[j + 1]);
                j += 2;
                continue;
            }
            if c == '"' {
                closed = true;
                break;
            }
            value.push(c);
            j += 1;
        }
        if !closed {
            break;
        }
        values.push(value);
        i = j + 1;
    }
    values
}

/// Text as .NET's `File.ReadAllText` reads it: UTF-8 (a byte order mark is dropped),
/// with bad bytes replaced.
fn dotnet_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn combine_all(first: &str, rest: &[&str]) -> String {
    rest.iter()
        .fold(first.to_owned(), |acc, part| p::combine(&acc, part))
}

fn distinct_canonical(paths: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in paths.iter().filter(|p| directory_exists(p)) {
        let c = canonical(path);
        if !out.iter().any(|o| same_path(o, &c)) {
            out.push(c);
        }
    }
    out
}

fn worlds_under(root: &str) -> Vec<String> {
    let mut worlds = Vec::new();
    // A folder that can't be listed is skipped (C# logs it).
    for user in folders_in(root).unwrap_or_default() {
        for world in folders_in(&user).unwrap_or_default() {
            if has_level_save(&world) {
                worlds.push(world);
            }
        }
    }
    worlds
}

fn has_level_save(folder: &str) -> bool {
    files_in(folder).is_ok_and(|files| files.iter().any(|f| is_level_save_file_name(file_name(f))))
}

fn describe(world: &str) -> DetectedSave {
    let mut label = file_name(world).to_owned();
    if let Some(Ok(meta)) = palcalc_savegame::read_level_meta_alone(Path::new(world))
        && !is_blank(&meta.world_name)
    {
        let name = dotnet_trim(&meta.world_name);
        label = if meta.in_game_day > 0 {
            format!("{name} (Day {})", meta.in_game_day)
        } else {
            name.to_owned()
        };
    }
    DetectedSave {
        world_folder: full_path_or_same(world),
        label,
        last_modified: last_write(world),
    }
}

fn last_write(world: &str) -> Option<SystemTime> {
    let modified = |path: &str| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let files = files_in(world).ok()?;
    let levels: Vec<String> = files
        .into_iter()
        .filter(|f| is_level_save_file_name(file_name(f)))
        .collect();
    if levels.is_empty() {
        return modified(world);
    }
    levels.iter().map(|f| modified(f)).max().flatten()
}

/// The full path with a link at its end followed (so `~/.steam/steam` and
/// `~/.local/share/Steam` count as one library), without a trailing separator.
fn canonical(path: &str) -> String {
    let full = p::trim_end_separators(&full_path_or_same(path)).to_owned();
    match final_link_target(&full) {
        Some(target) => p::trim_end_separators(&full_path_or_same(&target)).to_owned(),
        None => full,
    }
}

/// .NET `ResolveLinkTarget(returnFinalTarget: true)`: `None` when `path` isn't a link
/// (or can't be read); otherwise each link's target in turn, a relative one in place of
/// the last part of the path so far, until one isn't a link. More than 40 links: `None`
/// (.NET throws, and the caller keeps the path).
fn final_link_target(path: &str) -> Option<String> {
    let mut current = std::fs::read_link(path)
        .ok()?
        .to_string_lossy()
        .into_owned();
    let mut so_far = path.to_owned();
    for _ in 0..40 {
        so_far = if p::is_rooted(&current) {
            current
        } else {
            let keep = so_far.rfind(p::is_separator).map_or(0, |i| i + 1);
            format!("{}{current}", &so_far[..keep])
        };
        match std::fs::read_link(&so_far) {
            Ok(next) => current = next.to_string_lossy().into_owned(),
            Err(_) => return Some(full_path_or_same(&so_far)),
        }
    }
    None
}

// ---------------------------------------------------------------------------------------
// SaveFolderResolver

/// `StandardSaveGame`'s rule for `Level.sav` and its parts (`Level-1.sav`, `Level_2.sav`,
/// `Level3.sav`); `LevelMeta.sav` doesn't count.
pub fn is_level_save_file_name(name: &str) -> bool {
    if p::extension(name) != ".sav" {
        return false;
    }
    level_marker(p::file_stem(name), false)
}

/// The same, but ignoring case (a pasted path).
fn names_level_save(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    if is_level_save_file_name(name) {
        return true;
    }
    if !eq_ignore_case(p::extension(name), ".sav") {
        return false;
    }
    level_marker(p::file_stem(name), true)
}

fn level_marker(stem: &str, ignore_case: bool) -> bool {
    let Some(prefix) = stem.get(..5) else {
        return false;
    };
    let starts = if ignore_case {
        eq_ignore_case(prefix, "Level")
    } else {
        prefix == "Level"
    };
    if !starts {
        return false;
    }
    match stem[5..].chars().next() {
        None => true,
        Some(c) => c == '-' || c == '_' || c.is_ascii_digit(),
    }
}

/// The world folder for what someone typed or picked: the world folder itself, a file in
/// it (or in its `Players` folder), or a folder with exactly one world inside (or one
/// level further down, like `SaveGames`). Otherwise a message to show as it is.
pub fn resolve_world_folder(input: Option<&str>, home: &str) -> Result<String, String> {
    let path = normalize_save_path(input, home);
    if path.is_empty() {
        return Err(
            "Enter a save folder path or a Level.sav path, or use Browse to pick Level.sav.".into(),
        );
    }
    if !directory_exists(&path) {
        return Err(format!(
            "Couldn't find \"{path}\". Check the spelling, or browse to Level.sav."
        ));
    }
    let read_error = |e: ListError| match e {
        ListError::Denied => format!("PalCalc doesn't have permission to read \"{path}\"."),
        ListError::Other(m) => format!("PalCalc couldn't read \"{path}\". {m}"),
    };
    let found = (|| -> Result<Option<Result<String, String>>, ListError> {
        if is_world_folder(&path)? {
            return Ok(Some(Ok(full_path_or_same(&path))));
        }
        let direct = find_world_folders(&path)?;
        if direct.len() == 1 {
            return Ok(Some(Ok(full_path_or_same(&direct[0]))));
        }
        if direct.len() > 1 {
            return Ok(Some(Err(multiple_worlds_message(&direct))));
        }
        let mut nested = Vec::new();
        for child in folders_in(&path)? {
            nested.extend(find_world_folders(&child)?);
        }
        dotnet_sort(&mut nested, &|a: &String, b: &String| {
            ordinal_ignore_case(file_name(a), file_name(b))
        });
        if nested.len() == 1 {
            return Ok(Some(Ok(full_path_or_same(&nested[0]))));
        }
        if nested.len() > 1 {
            return Ok(Some(Err(multiple_worlds_message(&nested))));
        }
        Ok(None)
    })();
    match found {
        Ok(Some(result)) => result,
        Ok(None) => Err("That folder doesn't look like a Palworld save. Choose the folder that contains Level.sav, or choose the Level.sav file itself. There's usually a Players folder next to it.".into()),
        Err(e) => Err(read_error(e)),
    }
}

/// Cleans a typed or picked path into the folder the box should show: quotes, spaces,
/// a trailing separator, and `~` dealt with; a folder stays that folder; `Level.sav` or
/// another file in a save becomes the save's folder. Doesn't check it's a world.
pub fn normalize_save_path(input: Option<&str>, home: &str) -> String {
    let path = clean_user_path(input, home);
    if path.is_empty() {
        return String::new();
    }
    if directory_exists(&path) {
        return full_path_or_same(&path);
    }
    if !(file_exists(&path) || names_level_save(file_name(&path))) {
        return path;
    }
    let Some(parent) = directory_name(&path).filter(|d| !d.is_empty()) else {
        return path;
    };
    match nearest_world_folder(&parent) {
        Ok(found) => full_path_or_same(found.as_deref().unwrap_or(&parent)),
        Err(_) => parent,
    }
}

fn clean_user_path(input: Option<&str>, home: &str) -> String {
    let Some(input) = input.filter(|i| !is_blank(i)) else {
        return String::new();
    };
    let mut path = dotnet_trim(input).to_owned();
    loop {
        let chars: Vec<char> = path.chars().collect();
        let n = chars.len();
        if n >= 2
            && ((chars[0] == '"' && chars[n - 1] == '"')
                || (chars[0] == '\'' && chars[n - 1] == '\''))
        {
            path = dotnet_trim(&chars[1..n - 1].iter().collect::<String>()).to_owned();
        } else {
            break;
        }
    }
    while path.chars().count() > 1 && (path.ends_with('/') || path.ends_with('\\')) {
        path.pop();
    }
    if path == "~" || path.starts_with("~/") || path.starts_with("~\\") {
        let rest = if path.len() == 1 { "" } else { &path[2..] };
        path = if rest.is_empty() {
            home.to_owned()
        } else {
            p::combine(home, rest)
        };
    }
    path
}

/// `Level.sav` is in the world folder and a player save one folder down, so this looks
/// at most three folders up.
fn nearest_world_folder(directory: &str) -> Result<Option<String>, ListError> {
    let mut current = directory.to_owned();
    for _ in 0..3 {
        if current.is_empty() {
            break;
        }
        if directory_exists(&current) && is_world_folder(&current)? {
            return Ok(Some(current));
        }
        match directory_name(&current) {
            Some(parent) if !parent.is_empty() && parent != current => current = parent,
            _ => break,
        }
    }
    Ok(None)
}

fn is_world_folder(directory: &str) -> Result<bool, ListError> {
    Ok(files_in(directory)?
        .iter()
        .any(|f| is_level_save_file_name(file_name(f))))
}

fn find_world_folders(directory: &str) -> Result<Vec<String>, ListError> {
    let mut worlds: Vec<String> = folders_in(directory)?
        .into_iter()
        // A folder that can't be read doesn't hide the others.
        .filter(|child| is_world_folder(child).unwrap_or(false))
        .collect();
    dotnet_sort(&mut worlds, &|a: &String, b: &String| {
        ordinal_ignore_case(file_name(a), file_name(b))
    });
    Ok(worlds)
}

fn multiple_worlds_message(worlds: &[String]) -> String {
    let nl = p::NEW_LINE;
    let lines: Vec<String> = worlds
        .iter()
        .take(8)
        .map(|w| format!("• {}", world_label(w)))
        .collect();
    let extra = if worlds.len() > 8 {
        format!("{nl}• and {} more", worlds.len() - 8)
    } else {
        String::new()
    };
    format!(
        "That folder contains more than one world. Open the one you want, the folder that has Level.sav inside.{nl}{nl}{}{extra}",
        lines.join(nl)
    )
}

fn world_label(folder: &str) -> String {
    let name = file_name(folder);
    let parent_folder = directory_name(folder).unwrap_or_default();
    let parent = file_name(&parent_folder);
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}{SEPARATOR}{name}")
    }
}

// ---------------------------------------------------------------------------------------
// SaveLoadService

/// Loads the world for what someone typed or picked (C# `SaveLoadService.Load`), or the
/// message to show: the path's own messages ([`resolve_world_folder`]), an unreadable
/// `Level.sav`, or "couldn't finish reading" with the reader's reason (which is worded
/// differently from the C# reader's).
pub fn load_save(
    input: &str,
    home: &str,
    db: &palcalc_data::GameData,
) -> Result<palcalc_savegame::LoadedWorld, String> {
    let folder = resolve_world_folder(Some(input), home)?;
    let path = Path::new(&folder);
    log::debug!("Loading the save at {folder}");
    let started = std::time::Instant::now();
    if !palcalc_savegame::level_is_valid(path) {
        log::debug!("Level.sav in {folder} isn't a readable save");
        return Err("PalCalc found that folder, but couldn't read Level.sav. The file may be empty, damaged, or not a Palworld save.".into());
    }
    let loaded = palcalc_savegame::load_world(path, db);
    if let Ok(world) = &loaded {
        let c = &world.contents;
        log::debug!(
            "Loaded \"{}\" in {} ms: {} Pals, {} players, {} guilds, {} bases, {} containers",
            world.world_name,
            started.elapsed().as_millis(),
            c.pals.len(),
            c.players.len(),
            c.guilds.len(),
            c.bases.len(),
            c.containers.len()
        );
    }
    loaded.map_err(|e| {
        log::error!("Failed to load save at {folder}: {e}");
        let detail = e.to_string();
        let detail = if is_blank(&detail) {
            "The save reader didn't say why.".to_owned()
        } else {
            dotnet_trim(&detail).to_owned()
        };
        format!("PalCalc couldn't finish reading this save. {detail}")
    })
}

/// The user's home folder, as C# `Environment.SpecialFolder.UserProfile` gives it.
pub fn home_folder() -> String {
    std::env::home_dir()
        .and_then(|h| h.to_str().map(str::to_owned))
        .unwrap_or_default()
}
