//! The files in `data/` beside the app: `settings.json` (settings, filters, recent saves,
//! "Start here next time"), `targets.json` (the dashboard's Target Pals list), and
//! `presets.json` (the Passive Skill Presets). Same format as the C# app's
//! `PortableSettings.cs`, read and written by the same rules (`PortableSettingsStore.cs`):
//!
//! - A missing file, or one that holds just `null`, means defaults.
//! - A file that isn't valid JSON, or has a value of the wrong type, is copied to
//!   `<name>.bad.json` and defaults are used, with a notice for the Load save screen.
//! - Writes go to `<name>.json.tmp` first, then replace the old file in one step.
//! - A missing property keeps its default; `null` is kept as "nothing" and each screen
//!   decides what that means ([`crate::remembered`]), as in C#.
//!
//! Known differences from C#: a time written with an offset (`+02:00`) is read as the same
//! moment and written back in UTC (`Z`); C# writes it in the computer's time zone. The
//! notice for a file that can't be opened ends with the system's own error text, which
//! differs between .NET and Rust.
//!
//! The store also reads and writes `paths.json` (each card's last breeding paths,
//! [`crate::saved_paths`]), which C# doesn't have. It uses the same `.bad.json` and
//! `.tmp` rules.

use std::path::{Path, PathBuf};

use crate::json::{self, JsonError, Value, Writer};
use crate::saved_paths::{PATHS_FILE, PathsFile};

pub const SETTINGS_FILE: &str = "settings.json";
pub const TARGETS_FILE: &str = "targets.json";
pub const PRESETS_FILE: &str = "presets.json";

/// A list whose items may be `null` in the file (C# keeps them as null).
pub type List<T> = Vec<Option<T>>;

/// `settings.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct PortableSettings {
    pub version: i32,
    /// World folder from the last load.
    pub last_save_path: Option<String>,
    /// Newest first. `None` only when the file said `null`; reading fixes that to empty.
    pub recent_saves: Option<List<RecentSaveEntry>>,
    pub game_settings: Option<GameSettingsState>,
    pub solver: Option<SolverSettingsState>,
    pub surgery: Option<SurgerySettingsState>,
    pub filters: Option<FiltersState>,
    /// "Start here next time".
    pub start_on_dashboard: Option<bool>,
}

impl Default for PortableSettings {
    fn default() -> Self {
        PortableSettings {
            version: 1,
            last_save_path: None,
            recent_saves: Some(Vec::new()),
            game_settings: None,
            solver: None,
            surgery: None,
            filters: None,
            start_on_dashboard: None,
        }
    }
}

/// One save opened before. The label was taken at load time.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentSaveEntry {
    pub path: Option<String>,
    pub label: Option<String>,
    pub last_opened_utc: DateTime,
}

impl Default for RecentSaveEntry {
    fn default() -> Self {
        RecentSaveEntry {
            path: Some(String::new()),
            label: Some(String::new()),
            last_opened_utc: DateTime::MIN,
        }
    }
}

/// The text boxes keep what was typed, so these are text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GameSettingsState {
    pub breeding_time_seconds: Option<String>,
    pub massive_egg_incubation_minutes: Option<String>,
    pub multiple_breeding_farms: Option<bool>,
    pub palbox_tab_width: Option<String>,
    pub palbox_tab_height: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SolverSettingsState {
    pub max_breeding_steps: Option<String>,
    pub max_wild_pals: Option<String>,
    pub max_solver_iterations: Option<String>,
    pub max_threads: Option<String>,
    pub max_effort_days: Option<String>,
    pub max_input_irrelevant_passives: Option<String>,
    pub max_bred_irrelevant_passives: Option<String>,
    pub allow_special_cakes_for_passives: Option<bool>,
    /// Rusty PalCalc only; missing means off.
    pub avoid_philanthropist: Option<bool>,
    /// An older settings file's solver choice, "Rust" or "CSharp". Rusty PalCalc always
    /// uses its own solver and keeps this field so a saved file still loads.
    pub solver: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SurgerySettingsState {
    pub use_gender_reversers: Option<bool>,
    pub simplify_surgery_search: Option<bool>,
    pub max_gold_cost: Option<String>,
    pub passives: Option<AllowListState>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FiltersState {
    /// Container key (palbox, party, …) to whether it's included, in file order.
    pub containers: Option<Vec<(String, bool)>>,
    pub wild_pals: Option<AllowListState>,
    pub bred_pals: Option<AllowListState>,
    /// Checked players per world folder, newest first.
    pub players_by_world: Option<List<WorldPlayerSelection>>,
}

impl Default for FiltersState {
    fn default() -> Self {
        FiltersState {
            containers: Some(Vec::new()),
            wild_pals: None,
            bred_pals: None,
            players_by_world: Some(Vec::new()),
        }
    }
}

/// Internal names that were checked and unchecked; others keep their defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct AllowListState {
    pub allowed: Option<List<String>>,
    pub blocked: Option<List<String>>,
}

impl Default for AllowListState {
    fn default() -> Self {
        AllowListState {
            allowed: Some(Vec::new()),
            blocked: Some(Vec::new()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorldPlayerSelection {
    pub world_folder: Option<String>,
    pub player_ids: Option<List<String>>,
}

impl Default for WorldPlayerSelection {
    fn default() -> Self {
        WorldPlayerSelection {
            world_folder: Some(String::new()),
            player_ids: Some(Vec::new()),
        }
    }
}

/// `targets.json`: the dashboard's Target Pals, by internal name.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetPalsFile {
    pub version: i32,
    pub targets: Option<List<TargetPalRecord>>,
}

impl Default for TargetPalsFile {
    fn default() -> Self {
        TargetPalsFile {
            version: 1,
            targets: Some(Vec::new()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetPalRecord {
    pub id: Option<String>,
    pub species: Option<String>,
    /// MALE, FEMALE, or WILDCARD (any).
    pub gender: Option<String>,
    pub required_passives: Option<List<String>>,
    pub optional_passives: Option<List<String>>,
    pub required_attacks: Option<List<String>>,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

impl Default for TargetPalRecord {
    fn default() -> Self {
        TargetPalRecord {
            id: Some(String::new()),
            species: None,
            gender: None,
            required_passives: Some(Vec::new()),
            optional_passives: Some(Vec::new()),
            required_attacks: Some(Vec::new()),
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        }
    }
}

/// `presets.json`: the Passive Skill Presets.
#[derive(Debug, Clone, PartialEq)]
pub struct PassivePresetsFile {
    pub version: i32,
    pub presets: Option<List<PassivePresetRecord>>,
}

impl Default for PassivePresetsFile {
    fn default() -> Self {
        PassivePresetsFile {
            version: 1,
            presets: Some(Vec::new()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PassivePresetRecord {
    pub name: Option<String>,
    pub required_passives: Option<List<String>>,
    pub optional_passives: Option<List<String>>,
}

impl Default for PassivePresetRecord {
    fn default() -> Self {
        PassivePresetRecord {
            name: Some(String::new()),
            required_passives: Some(Vec::new()),
            optional_passives: Some(Vec::new()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Times

/// A .NET `DateTime`: 100 ns ticks since 0001-01-01, and whether it's UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    pub ticks: i64,
    /// `true`: written with `Z`. `false`: no zone given (C# `Unspecified`).
    pub utc: bool,
}

const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_DAY: i64 = 86_400 * TICKS_PER_SECOND;
const MAX_TICKS: i64 = 3_155_378_975_999_999_999;

impl DateTime {
    /// C# `default(DateTime)`: 0001-01-01T00:00:00, no zone.
    pub const MIN: DateTime = DateTime {
        ticks: 0,
        utc: false,
    };

    /// Now, in UTC.
    pub fn now_utc() -> DateTime {
        let since_1970 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        DateTime {
            ticks: UNIX_EPOCH_TICKS + (since_1970.as_nanos() / 100) as i64,
            utc: true,
        }
    }

    /// The ISO 8601 form System.Text.Json reads (C# `JsonHelpers.TryParseAsISO`):
    /// `yyyy-MM-dd`, then optionally `THH:mm`, `:ss`, `.fraction` (any number of digits,
    /// cut to 7), and `Z`, `+HH`, or `+HH:mm`. An offset is turned into UTC.
    pub fn parse(text: &str) -> Option<DateTime> {
        let b = text.as_bytes();
        let digits = |from: usize, n: usize| -> Option<i64> {
            let part = b.get(from..from + n)?;
            part.iter().all(u8::is_ascii_digit).then(|| {
                part.iter()
                    .fold(0i64, |acc, d| acc * 10 + i64::from(d - b'0'))
            })
        };
        let year = digits(0, 4)?;
        if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
            return None;
        }
        let month = digits(5, 2)?;
        let day = digits(8, 2)?;
        let (mut hour, mut minute, mut second, mut fraction) = (0, 0, 0, 0i64);
        let mut at = 10;
        let mut zone: Option<i64> = None; // offset in minutes; Some(0) for Z
        if at < b.len() {
            if b[at] != b'T' {
                return None;
            }
            hour = digits(at + 1, 2)?;
            if b.get(at + 3) != Some(&b':') {
                return None;
            }
            minute = digits(at + 4, 2)?;
            at += 6;
            if b.get(at) == Some(&b':') {
                second = digits(at + 1, 2)?;
                at += 3;
                if b.get(at) == Some(&b'.') {
                    at += 1;
                    let mut n = 0;
                    while let Some(d) = b.get(at).filter(|d| d.is_ascii_digit()) {
                        if n < 7 {
                            fraction = fraction * 10 + i64::from(d - b'0');
                        }
                        n += 1;
                        at += 1;
                    }
                    for _ in n.min(7)..7 {
                        fraction *= 10;
                    }
                }
            }
            match b.get(at) {
                None => {}
                Some(b'Z') => {
                    zone = Some(0);
                    at += 1;
                }
                Some(&sign @ (b'+' | b'-')) => {
                    let hours = digits(at + 1, 2)?;
                    let mut minutes = 0;
                    at += 3;
                    if b.get(at) == Some(&b':') {
                        minutes = digits(at + 1, 2)?;
                        at += 3;
                    }
                    if hours > 14 || minutes > 59 {
                        return None;
                    }
                    let total = hours * 60 + minutes;
                    zone = Some(if sign == b'-' { -total } else { total });
                }
                _ => return None,
            }
            if at != b.len() {
                return None;
            }
        }
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) || year < 1 {
            return None;
        }
        // 24:00:00 means the end of the day.
        if hour == 24 {
            if minute != 0 || second != 0 || fraction != 0 {
                return None;
            }
        } else if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        let mut ticks = days_from_civil(year, month, day) * TICKS_PER_DAY
            + (hour * 3600 + minute * 60 + second) * TICKS_PER_SECOND
            + fraction;
        if let Some(offset) = zone {
            ticks -= offset * 60 * TICKS_PER_SECOND;
        }
        if !(0..=MAX_TICKS).contains(&ticks) {
            return None;
        }
        Some(DateTime {
            ticks,
            utc: zone.is_some(),
        })
    }

    /// As System.Text.Json writes it: `2026-01-02T03:04:05.12345Z`, fraction without
    /// trailing zeros, `Z` only for UTC.
    pub fn to_iso(self) -> String {
        let days = self.ticks.div_euclid(TICKS_PER_DAY);
        let rest = self.ticks.rem_euclid(TICKS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let seconds = rest / TICKS_PER_SECOND;
        let fraction = rest % TICKS_PER_SECOND;
        let mut out = format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        if fraction != 0 {
            let digits = format!("{fraction:07}");
            out.push('.');
            out.push_str(digits.trim_end_matches('0'));
        }
        if self.utc {
            out.push('Z');
        }
        out
    }
}

/// 1970-01-01 in .NET ticks.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 0001-01-01 (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - 1;
    let mut days = y * 365 + y / 4 - y / 100 + y / 400;
    for m in 1..month {
        days += days_in_month(year, m);
    }
    days + day - 1
}

fn civil_from_days(mut days: i64) -> (i64, i64, i64) {
    // 400-year cycles have 146,097 days.
    let mut year = 1 + 400 * days.div_euclid(146_097);
    days = days.rem_euclid(146_097);
    loop {
        let length = if is_leap(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let mut month = 1;
    while days >= days_in_month(year, month) {
        days -= days_in_month(year, month);
        month += 1;
    }
    (year, month, days + 1)
}

// ---------------------------------------------------------------------------------------
// Reading: each value must have the type C# expects, or the whole file fails.

fn wrong(what: &str) -> JsonError {
    JsonError(format!("{what} has the wrong type"))
}

fn opt_string(v: &Value, what: &str) -> Result<Option<String>, JsonError> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(wrong(what)),
    }
}

fn opt_bool(v: &Value, what: &str) -> Result<Option<bool>, JsonError> {
    match v {
        Value::Null => Ok(None),
        Value::Bool(b) => Ok(Some(*b)),
        _ => Err(wrong(what)),
    }
}

fn bool_value(v: &Value, what: &str) -> Result<bool, JsonError> {
    match v {
        Value::Bool(b) => Ok(*b),
        _ => Err(wrong(what)),
    }
}

/// A C# `int`: a whole number in range, without a fraction or exponent.
fn int(v: &Value, what: &str) -> Result<i32, JsonError> {
    match v {
        Value::Number(text) if !text.contains(['.', 'e', 'E']) => {
            text.parse::<i32>().map_err(|_| wrong(what))
        }
        _ => Err(wrong(what)),
    }
}

fn date_time(v: &Value, what: &str) -> Result<DateTime, JsonError> {
    match v {
        Value::String(s) => DateTime::parse(s).ok_or_else(|| wrong(what)),
        _ => Err(wrong(what)),
    }
}

/// A list (`None` for null), each item read by `item`.
fn list<T>(
    v: &Value,
    what: &str,
    item: impl Fn(&Value) -> Result<Option<T>, JsonError>,
) -> Result<Option<List<T>>, JsonError> {
    match v {
        Value::Null => Ok(None),
        Value::Array(items) => items.iter().map(item).collect::<Result<_, _>>().map(Some),
        _ => Err(wrong(what)),
    }
}

fn strings(v: &Value, what: &str) -> Result<Option<List<String>>, JsonError> {
    list(v, what, |i| opt_string(i, what))
}

/// An object (`None` for null), read by `read` from its members.
fn object<T: Default>(
    v: &Value,
    what: &str,
    read: impl Fn(&Value, &mut T) -> Result<(), JsonError>,
) -> Result<Option<T>, JsonError> {
    match v {
        Value::Null => Ok(None),
        Value::Object(_) => {
            let mut out = T::default();
            read(v, &mut out)?;
            Ok(Some(out))
        }
        _ => Err(wrong(what)),
    }
}

/// Runs `set` for a member that's present (the last one, if repeated).
fn field<T>(
    obj: &Value,
    name: &str,
    target: &mut T,
    read: impl Fn(&Value) -> Result<T, JsonError>,
) -> Result<(), JsonError> {
    // C# reads every repeat in turn, so an earlier one with the wrong type fails too.
    if let Value::Object(members) = obj {
        for (key, value) in members {
            if key == name {
                *target = read(value)?;
            }
        }
    }
    Ok(())
}

fn allow_list(v: &Value) -> Result<Option<AllowListState>, JsonError> {
    object(v, "an allow list", |o, s: &mut AllowListState| {
        field(o, "allowed", &mut s.allowed, |v| strings(v, "allowed"))?;
        field(o, "blocked", &mut s.blocked, |v| strings(v, "blocked"))
    })
}

impl PortableSettings {
    pub fn from_json(v: &Value) -> Result<Option<PortableSettings>, JsonError> {
        object(v, "settings", |o, s: &mut PortableSettings| {
            field(o, "version", &mut s.version, |v| int(v, "version"))?;
            field(o, "lastSavePath", &mut s.last_save_path, |v| {
                opt_string(v, "lastSavePath")
            })?;
            field(o, "recentSaves", &mut s.recent_saves, |v| {
                list(v, "recentSaves", |i| {
                    object(i, "a recent save", |o, e: &mut RecentSaveEntry| {
                        field(o, "path", &mut e.path, |v| opt_string(v, "path"))?;
                        field(o, "label", &mut e.label, |v| opt_string(v, "label"))?;
                        field(o, "lastOpenedUtc", &mut e.last_opened_utc, |v| {
                            date_time(v, "lastOpenedUtc")
                        })
                    })
                })
            })?;
            field(o, "gameSettings", &mut s.game_settings, |v| {
                object(v, "gameSettings", |o, g: &mut GameSettingsState| {
                    field(
                        o,
                        "breedingTimeSeconds",
                        &mut g.breeding_time_seconds,
                        |v| opt_string(v, "breedingTimeSeconds"),
                    )?;
                    field(
                        o,
                        "massiveEggIncubationMinutes",
                        &mut g.massive_egg_incubation_minutes,
                        |v| opt_string(v, "massiveEggIncubationMinutes"),
                    )?;
                    field(
                        o,
                        "multipleBreedingFarms",
                        &mut g.multiple_breeding_farms,
                        |v| opt_bool(v, "multipleBreedingFarms"),
                    )?;
                    field(o, "palboxTabWidth", &mut g.palbox_tab_width, |v| {
                        opt_string(v, "palboxTabWidth")
                    })?;
                    field(o, "palboxTabHeight", &mut g.palbox_tab_height, |v| {
                        opt_string(v, "palboxTabHeight")
                    })
                })
            })?;
            field(o, "solver", &mut s.solver, |v| {
                object(v, "solver", |o, x: &mut SolverSettingsState| {
                    let texts: [(&str, &mut Option<String>); 7] = [
                        ("maxBreedingSteps", &mut x.max_breeding_steps),
                        ("maxWildPals", &mut x.max_wild_pals),
                        ("maxSolverIterations", &mut x.max_solver_iterations),
                        ("maxThreads", &mut x.max_threads),
                        ("maxEffortDays", &mut x.max_effort_days),
                        (
                            "maxInputIrrelevantPassives",
                            &mut x.max_input_irrelevant_passives,
                        ),
                        (
                            "maxBredIrrelevantPassives",
                            &mut x.max_bred_irrelevant_passives,
                        ),
                    ];
                    for (name, target) in texts {
                        field(o, name, target, |v| opt_string(v, name))?;
                    }
                    field(
                        o,
                        "allowSpecialCakesForPassives",
                        &mut x.allow_special_cakes_for_passives,
                        |v| opt_bool(v, "allowSpecialCakesForPassives"),
                    )?;
                    field(o, "avoidPhilanthropist", &mut x.avoid_philanthropist, |v| {
                        opt_bool(v, "avoidPhilanthropist")
                    })?;
                    field(o, "solver", &mut x.solver, |v| opt_string(v, "solver"))
                })
            })?;
            field(o, "surgery", &mut s.surgery, |v| {
                object(v, "surgery", |o, x: &mut SurgerySettingsState| {
                    field(o, "useGenderReversers", &mut x.use_gender_reversers, |v| {
                        opt_bool(v, "useGenderReversers")
                    })?;
                    field(
                        o,
                        "simplifySurgerySearch",
                        &mut x.simplify_surgery_search,
                        |v| opt_bool(v, "simplifySurgerySearch"),
                    )?;
                    field(o, "maxGoldCost", &mut x.max_gold_cost, |v| {
                        opt_string(v, "maxGoldCost")
                    })?;
                    field(o, "passives", &mut x.passives, allow_list)
                })
            })?;
            field(o, "filters", &mut s.filters, |v| {
                object(v, "filters", |o, f: &mut FiltersState| {
                    field(o, "containers", &mut f.containers, |v| match v {
                        Value::Null => Ok(None),
                        Value::Object(members) => {
                            // A repeated key keeps its first place and takes the last value.
                            let mut out: Vec<(String, bool)> = Vec::new();
                            for (key, value) in members {
                                let value = bool_value(value, "a container")?;
                                match out.iter_mut().find(|(k, _)| k == key) {
                                    Some(slot) => slot.1 = value,
                                    None => out.push((key.clone(), value)),
                                }
                            }
                            Ok(Some(out))
                        }
                        _ => Err(wrong("containers")),
                    })?;
                    field(o, "wildPals", &mut f.wild_pals, allow_list)?;
                    field(o, "bredPals", &mut f.bred_pals, allow_list)?;
                    field(o, "playersByWorld", &mut f.players_by_world, |v| {
                        list(v, "playersByWorld", |i| {
                            object(i, "a world", |o, w: &mut WorldPlayerSelection| {
                                field(o, "worldFolder", &mut w.world_folder, |v| {
                                    opt_string(v, "worldFolder")
                                })?;
                                field(o, "playerIds", &mut w.player_ids, |v| {
                                    strings(v, "playerIds")
                                })
                            })
                        })
                    })
                })
            })?;
            field(o, "startOnDashboard", &mut s.start_on_dashboard, |v| {
                opt_bool(v, "startOnDashboard")
            })
        })
    }

    pub fn to_json(&self) -> String {
        let mut w = Writer::new();
        w.begin_object();
        w.int_property("version", self.version.into());
        w.opt_string("lastSavePath", self.last_save_path.as_deref());
        if let Some(list) = &self.recent_saves {
            w.property("recentSaves");
            w.begin_array();
            for entry in list {
                let Some(e) = entry else {
                    w.null();
                    continue;
                };
                w.begin_object();
                w.opt_string("path", e.path.as_deref());
                w.opt_string("label", e.label.as_deref());
                w.property("lastOpenedUtc");
                w.string(&e.last_opened_utc.to_iso());
                w.end_object();
            }
            w.end_array();
        }
        if let Some(g) = &self.game_settings {
            w.property("gameSettings");
            w.begin_object();
            w.opt_string("breedingTimeSeconds", g.breeding_time_seconds.as_deref());
            w.opt_string(
                "massiveEggIncubationMinutes",
                g.massive_egg_incubation_minutes.as_deref(),
            );
            w.opt_bool("multipleBreedingFarms", g.multiple_breeding_farms);
            w.opt_string("palboxTabWidth", g.palbox_tab_width.as_deref());
            w.opt_string("palboxTabHeight", g.palbox_tab_height.as_deref());
            w.end_object();
        }
        if let Some(x) = &self.solver {
            w.property("solver");
            w.begin_object();
            w.opt_string("maxBreedingSteps", x.max_breeding_steps.as_deref());
            w.opt_string("maxWildPals", x.max_wild_pals.as_deref());
            w.opt_string("maxSolverIterations", x.max_solver_iterations.as_deref());
            w.opt_string("maxThreads", x.max_threads.as_deref());
            w.opt_string("maxEffortDays", x.max_effort_days.as_deref());
            w.opt_string(
                "maxInputIrrelevantPassives",
                x.max_input_irrelevant_passives.as_deref(),
            );
            w.opt_string(
                "maxBredIrrelevantPassives",
                x.max_bred_irrelevant_passives.as_deref(),
            );
            w.opt_bool(
                "allowSpecialCakesForPassives",
                x.allow_special_cakes_for_passives,
            );
            w.opt_bool("avoidPhilanthropist", x.avoid_philanthropist);
            w.opt_string("solver", x.solver.as_deref());
            w.end_object();
        }
        if let Some(x) = &self.surgery {
            w.property("surgery");
            w.begin_object();
            w.opt_bool("useGenderReversers", x.use_gender_reversers);
            w.opt_bool("simplifySurgerySearch", x.simplify_surgery_search);
            w.opt_string("maxGoldCost", x.max_gold_cost.as_deref());
            write_allow_list(&mut w, "passives", x.passives.as_ref());
            w.end_object();
        }
        if let Some(f) = &self.filters {
            w.property("filters");
            w.begin_object();
            if let Some(containers) = &f.containers {
                w.property("containers");
                w.begin_object();
                for (key, included) in containers {
                    w.property(key);
                    w.bool(*included);
                }
                w.end_object();
            }
            write_allow_list(&mut w, "wildPals", f.wild_pals.as_ref());
            write_allow_list(&mut w, "bredPals", f.bred_pals.as_ref());
            if let Some(list) = &f.players_by_world {
                w.property("playersByWorld");
                w.begin_array();
                for item in list {
                    let Some(world) = item else {
                        w.null();
                        continue;
                    };
                    w.begin_object();
                    w.opt_string("worldFolder", world.world_folder.as_deref());
                    w.opt_strings("playerIds", world.player_ids.as_deref());
                    w.end_object();
                }
                w.end_array();
            }
            w.end_object();
        }
        w.opt_bool("startOnDashboard", self.start_on_dashboard);
        w.end_object();
        w.finish()
    }
}

fn write_allow_list(w: &mut Writer, name: &str, list: Option<&AllowListState>) {
    if let Some(list) = list {
        w.property(name);
        w.begin_object();
        w.opt_strings("allowed", list.allowed.as_deref());
        w.opt_strings("blocked", list.blocked.as_deref());
        w.end_object();
    }
}

impl TargetPalsFile {
    pub fn from_json(v: &Value) -> Result<Option<TargetPalsFile>, JsonError> {
        object(v, "targets", |o, f: &mut TargetPalsFile| {
            field(o, "version", &mut f.version, |v| int(v, "version"))?;
            field(o, "targets", &mut f.targets, |v| {
                list(v, "targets", |i| {
                    object(i, "a target", |o, t: &mut TargetPalRecord| {
                        field(o, "id", &mut t.id, |v| opt_string(v, "id"))?;
                        field(o, "species", &mut t.species, |v| opt_string(v, "species"))?;
                        field(o, "gender", &mut t.gender, |v| opt_string(v, "gender"))?;
                        field(o, "requiredPassives", &mut t.required_passives, |v| {
                            strings(v, "requiredPassives")
                        })?;
                        field(o, "optionalPassives", &mut t.optional_passives, |v| {
                            strings(v, "optionalPassives")
                        })?;
                        field(o, "requiredAttacks", &mut t.required_attacks, |v| {
                            strings(v, "requiredAttacks")
                        })?;
                        field(o, "ivHp", &mut t.iv_hp, |v| int(v, "ivHp"))?;
                        field(o, "ivAttack", &mut t.iv_attack, |v| int(v, "ivAttack"))?;
                        field(o, "ivDefense", &mut t.iv_defense, |v| int(v, "ivDefense"))
                    })
                })
            })
        })
    }

    pub fn to_json(&self) -> String {
        let mut w = Writer::new();
        w.begin_object();
        w.int_property("version", self.version.into());
        if let Some(list) = &self.targets {
            w.property("targets");
            w.begin_array();
            for item in list {
                let Some(t) = item else {
                    w.null();
                    continue;
                };
                w.begin_object();
                w.opt_string("id", t.id.as_deref());
                w.opt_string("species", t.species.as_deref());
                w.opt_string("gender", t.gender.as_deref());
                w.opt_strings("requiredPassives", t.required_passives.as_deref());
                w.opt_strings("optionalPassives", t.optional_passives.as_deref());
                w.opt_strings("requiredAttacks", t.required_attacks.as_deref());
                w.int_property("ivHp", t.iv_hp.into());
                w.int_property("ivAttack", t.iv_attack.into());
                w.int_property("ivDefense", t.iv_defense.into());
                w.end_object();
            }
            w.end_array();
        }
        w.end_object();
        w.finish()
    }
}

impl PassivePresetsFile {
    pub fn from_json(v: &Value) -> Result<Option<PassivePresetsFile>, JsonError> {
        object(v, "presets", |o, f: &mut PassivePresetsFile| {
            field(o, "version", &mut f.version, |v| int(v, "version"))?;
            field(o, "presets", &mut f.presets, |v| {
                list(v, "presets", |i| {
                    object(i, "a preset", |o, p: &mut PassivePresetRecord| {
                        field(o, "name", &mut p.name, |v| opt_string(v, "name"))?;
                        field(o, "requiredPassives", &mut p.required_passives, |v| {
                            strings(v, "requiredPassives")
                        })?;
                        field(o, "optionalPassives", &mut p.optional_passives, |v| {
                            strings(v, "optionalPassives")
                        })
                    })
                })
            })
        })
    }

    pub fn to_json(&self) -> String {
        let mut w = Writer::new();
        w.begin_object();
        w.int_property("version", self.version.into());
        if let Some(list) = &self.presets {
            w.property("presets");
            w.begin_array();
            for item in list {
                let Some(p) = item else {
                    w.null();
                    continue;
                };
                w.begin_object();
                w.opt_string("name", p.name.as_deref());
                w.opt_strings("requiredPassives", p.required_passives.as_deref());
                w.opt_strings("optionalPassives", p.optional_passives.as_deref());
                w.end_object();
            }
            w.end_array();
        }
        w.end_object();
        w.finish()
    }
}

// ---------------------------------------------------------------------------------------
// The store

/// Reads and writes the data files in one folder (C# `PortableSettingsStore`, plus
/// `paths.json`).
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    read_notice: String,
    write_notice: String,
}

impl Store {
    pub fn new(folder: impl AsRef<Path>) -> Store {
        let folder = folder.as_ref();
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        Store {
            folder,
            read_notice: String::new(),
            write_notice: String::new(),
        }
    }

    /// `data/` beside the app, or beside the `.AppImage` file when the `APPIMAGE`
    /// variable names one (the app itself then runs from a read-only mount).
    pub fn default_data_folder() -> PathBuf {
        let exe = std::env::current_exe().unwrap_or_default();
        let app_folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::data_folder_for(&app_folder, std::env::var("APPIMAGE").ok().as_deref())
    }

    /// [`Self::default_data_folder`] for a given app folder and `APPIMAGE` value.
    pub fn data_folder_for(app_folder: &Path, app_image: Option<&str>) -> PathBuf {
        let beside = app_image
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|image| Path::new(image).parent())
            .filter(|p| !p.as_os_str().is_empty());
        beside.unwrap_or(app_folder).join("data")
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// One line about a problem reading or writing, or empty. A write problem is shown
    /// first; the app keeps working with what it has in memory.
    pub fn notice(&self) -> &str {
        if self.write_notice.is_empty() {
            &self.read_notice
        } else {
            &self.write_notice
        }
    }

    pub fn load_settings(&mut self) -> PortableSettings {
        let mut loaded = self
            .read(SETTINGS_FILE, PortableSettings::from_json)
            .unwrap_or_default();
        loaded.recent_saves.get_or_insert_with(Vec::new);
        loaded
    }

    pub fn load_targets(&mut self) -> TargetPalsFile {
        let mut loaded = self
            .read(TARGETS_FILE, TargetPalsFile::from_json)
            .unwrap_or_default();
        loaded.targets.get_or_insert_with(Vec::new);
        loaded
    }

    pub fn load_presets(&mut self) -> PassivePresetsFile {
        let mut loaded = self
            .read(PRESETS_FILE, PassivePresetsFile::from_json)
            .unwrap_or_default();
        loaded.presets.get_or_insert_with(Vec::new);
        loaded
    }

    /// [`Self::load_presets`], except that a missing file gives the built-in presets
    /// ([`crate::builtin_presets`]). Nothing is written here: the first preset change
    /// saves them with it, so deleting them all keeps them gone. A file that exists but
    /// can't be read still gives no presets, as before.
    pub fn load_presets_or_builtin(&mut self) -> PassivePresetsFile {
        if matches!(self.folder.join(PRESETS_FILE).try_exists(), Ok(false)) {
            return crate::builtin_presets::file();
        }
        self.load_presets()
    }

    pub fn save_settings(&mut self, settings: &PortableSettings) {
        self.write(SETTINGS_FILE, &settings.to_json());
    }

    pub fn save_targets(&mut self, targets: &TargetPalsFile) {
        self.write(TARGETS_FILE, &targets.to_json());
    }

    pub fn save_presets(&mut self, presets: &PassivePresetsFile) {
        self.write(PRESETS_FILE, &presets.to_json());
    }

    /// Each card's saved breeding paths. A file that can't be read is kept as
    /// `paths.bad.json` and the cards start without paths.
    pub fn load_paths(&mut self) -> PathsFile {
        let Some(bytes) = self.read_bytes(PATHS_FILE) else {
            return PathsFile::default();
        };
        match PathsFile::from_json(&bytes) {
            Ok(file) => file,
            Err(e) => {
                self.set_aside(PATHS_FILE, &e);
                PathsFile::default()
            }
        }
    }

    pub fn save_paths(&mut self, paths: &PathsFile) {
        self.write(PATHS_FILE, &paths.to_json());
    }

    fn read<T>(
        &mut self,
        name: &str,
        from_json: fn(&Value) -> Result<Option<T>, JsonError>,
    ) -> Option<T> {
        let bytes = self.read_bytes(name)?;
        match json::parse(&bytes).and_then(|v| from_json(&v)) {
            Ok(value) => value,
            Err(e) => {
                self.set_aside(name, &e.to_string());
                None
            }
        }
    }

    /// The file's bytes; `None` when it's missing (quietly) or can't be opened (with a
    /// notice).
    fn read_bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        let path = self.folder.join(name);
        match std::fs::read(&path) {
            Ok(bytes) => {
                log::debug!("Read {} ({} bytes)", path.display(), bytes.len());
                Some(bytes)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                log::warn!("Couldn't open {}; using defaults: {e}", path.display());
                self.read_notice =
                    format!("{name} couldn't be opened, so defaults are in use. {e}");
                None
            }
        }
    }

    /// Keeps an unreadable file as `<name>.bad.json` and says so.
    fn set_aside(&mut self, name: &str, error: &str) {
        let path = self.folder.join(name);
        log::warn!("Couldn't parse {}; using defaults: {error}", path.display());
        let stem = name.trim_end_matches(".json");
        let bad = self.folder.join(format!("{stem}.bad.json"));
        if let Err(e) = std::fs::copy(&path, &bad) {
            log::warn!("Couldn't keep a copy of {}: {e}", path.display());
        }
        self.read_notice = format!(
            "{name} couldn't be read, so defaults are in use. The old file was kept as {stem}.bad.json."
        );
    }

    fn write(&mut self, name: &str, text: &str) {
        let path = self.folder.join(name);
        let temp = self.folder.join(format!("{name}.tmp"));
        let result = std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::write(&temp, text))
            .and_then(|()| std::fs::rename(&temp, &path));
        match result {
            Ok(()) => {
                log::debug!("Wrote {} ({} bytes)", path.display(), text.len());
                self.write_notice.clear();
            }
            Err(e) => {
                log::warn!("Couldn't write {}: {e}", path.display());
                let _ = std::fs::remove_file(&temp);
                self.write_notice = format!(
                    "Settings can't be saved in {}, so changes last until the app closes. Move the app to a folder you can write to.",
                    self.folder.display()
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_like_csharp() {
        // Values printed by .NET 11 (System.Text.Json) for the same input.
        let t = DateTime::parse("2026-01-02T03:04:05.123456789Z").unwrap();
        assert_eq!(t.ticks, 639_029_198_451_234_567);
        assert_eq!(t.to_iso(), "2026-01-02T03:04:05.1234567Z");
        assert_eq!(
            DateTime::parse("2026-01-02").unwrap().to_iso(),
            "2026-01-02T00:00:00"
        );
        assert_eq!(
            DateTime::parse("2026-01-02T03:04").unwrap().ticks,
            639_029_198_400_000_000
        );
        // C# turns these into the computer's time zone; Rust keeps the same moment in UTC
        // (01:04:05Z).
        for text in ["2026-01-02T03:04:05+02:00", "2026-01-02T03:04:05+02"] {
            let t = DateTime::parse(text).unwrap();
            assert_eq!(t.to_iso(), "2026-01-02T01:04:05Z", "{text}");
        }
        assert_eq!(
            DateTime::parse("2026-01-02T24:00:00Z").unwrap().to_iso(),
            "2026-01-03T00:00:00Z"
        );
        assert_eq!(
            DateTime::parse("2026-01-02T03:04:05.Z").unwrap().to_iso(),
            "2026-01-02T03:04:05Z"
        );
        for bad in [
            "2026-01-02 03:04:05Z",
            "2026-1-02T03:04:05Z",
            "2026-01-02T03:04:05z",
            "2026-01-02T03:04:05-0130",
            "2026-02-30T03:04:05Z",
            "2026-01-02T03",
        ] {
            assert_eq!(DateTime::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn escaping_like_csharp() {
        // .NET 11's JsonSerializer.Serialize of every ASCII character, then é € 😀.
        let mut all: String = (0u8..128).map(char::from).collect();
        all.push_str("é€😀");
        let mut out = String::new();
        json::escape(&mut out, &all);
        assert_eq!(
            out,
            "\"\\u0000\\u0001\\u0002\\u0003\\u0004\\u0005\\u0006\\u0007\\b\\t\\n\\u000B\\f\\r\\u000E\\u000F\\u0010\\u0011\\u0012\\u0013\\u0014\\u0015\\u0016\\u0017\\u0018\\u0019\\u001A\\u001B\\u001C\\u001D\\u001E\\u001F !\\u0022#$%\\u0026\\u0027()*\\u002B,-./0123456789:;\\u003C=\\u003E?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\\\]^_\\u0060abcdefghijklmnopqrstuvwxyz{|}~\\u007F\\u00E9\\u20AC\\uD83D\\uDE00\""
        );
    }

    #[test]
    fn numbers_like_csharp() {
        for (text, ok) in [
            ("1", Some(1)),
            ("-0", Some(0)),
            ("1.0", None),
            ("1e2", None),
            ("2147483648", None),
        ] {
            let v = json::parse(text.as_bytes()).unwrap();
            assert_eq!(int(&v, "n").ok(), ok, "{text}");
        }
        for bad in ["01", "+1", "\"1\"x"] {
            assert!(json::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn comments_and_trailing_commas() {
        for (text, ok) in [
            ("{\"a\":true,}", true),
            ("{\"a\":true,,}", false),
            ("{\"a\":true}//x", true),
            ("/*x*/{\"a\":true}", true),
            ("{\"a\":true} x", false),
            ("", false),
        ] {
            assert_eq!(json::parse(text.as_bytes()).is_ok(), ok, "{text}");
        }
        let v = json::parse(b"{\"a\":true,\"a\":false}").unwrap();
        assert_eq!(v.get("a"), Some(&Value::Bool(false)));
    }
}
