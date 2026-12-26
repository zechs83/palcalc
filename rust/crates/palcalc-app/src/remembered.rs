//! The settings the app remembers, as the screens hold them, and how they go to and from
//! the files in `data/` ([`crate::files`]). Same rules as the C# app's
//! `RememberedSettings.cs` and the view models it fills:
//!
//! - Text boxes keep what was typed. Game Settings and Max gold put a number that's out
//!   of range back in range (and show it); other boxes keep the text as it is, and the
//!   search reads it later.
//! - Setting Breeding steps raises Solver steps when they would be too few.
//! - Allow lists (wild Pals, bred Pals, surgery passives) start at their defaults; a name
//!   in the file's `allowed` or `blocked` list overrides it, other names keep it.
//! - Recent saves: newest first, one per folder, at most [`MAX_RECENT_SAVES`].
//! - Target Pals: a species that no longer exists drops the card; unknown passives and
//!   attacks are skipped. Which card was selected isn't kept: the Target tab starts empty.
//! - Presets: sorted by name, ignoring case, in the order the system's language sorts
//!   (see [`culture_compare`]).
//!
//! The C# app saves half a second after the last change; that timing belongs to the
//! screens (Phase 5). Here, `capture_*` gives what would be written at any moment.

use std::cmp::Ordering;

use palcalc_data::{AttackIdx, GameData, PalIdx, PassiveIdx};

use crate::files::{
    AllowListState, FiltersState, GameSettingsState, List, PassivePresetRecord, PassivePresetsFile,
    PortableSettings, RecentSaveEntry, SolverSettingsState, SurgerySettingsState, TargetPalRecord,
    TargetPalsFile, WorldPlayerSelection,
};

/// The recent-saves list never grows past this (C# `RecentSaveList.MaxEntries`).
pub const MAX_RECENT_SAVES: usize = 8;
/// Player checks are kept for this many worlds (C# `FiltersViewModel.MaxRememberedWorlds`).
pub const MAX_REMEMBERED_WORLDS: usize = 20;
/// Passives in each half of a target or preset (C# `GameConstants.MaxTotalPassives`).
pub const MAX_PASSIVES: usize = 4;
/// C# `PalSpecifier.MaxRequiredAttacks`.
pub const MAX_REQUIRED_ATTACKS: usize = 6;
pub const MAX_GOLD_COST: i32 = 1_000_000;

/// Wild Pals a normal save can't find, so they start unchecked (C# `PalAllowDefaults`).
pub const BANNED_WILD_PALS: [&str; 2] = ["PlantSlime_Flower", "ChickenPal_Gold"];

/// Surgery passives that need a crafted implant, so they start unchecked (C#
/// `SurgeryPassiveDefaults`, copied from the original app's list as of 8/2026).
pub const BANNED_SURGERY_PASSIVES: [&str; 21] = [
    "SwimSpeed_up_3",              // King of the Waves
    "Vampire",                     // Vampiric
    "WorldTree_ATK",               // Twin-Edged Holy Blade
    "MoveSpeed_up_3",              // Swift
    "RideJumpCount_Increase2",     // Sky Strider
    "WorldTree_DEF",               // Sanctified Meat Shield
    "CraftSpeed_up3",              // Remarkable Craftsmanship
    "PAL_FullStomach_Down_3",      // Mastery of Fasting
    "MutationPal_Immortal",        // Immortality
    "MutationPal_Mutant",          // Idiosyncratic
    "WorldTree_Sanity",            // Hermit Sage
    "MutationPal_ExplosionResist", // Heavily Armored
    "PAL_Sanity_Down_3",           // Heart of the Immovable King
    "WorldTree_ATK_DEF",           // God of Destruction
    "WorldTree_FullStomach",       // World Tree's Bounty
    "Stamina_Up_3",                // Eternal Engine
    "WorldTree_MoveSpeed",         // Dimensional Leap
    "Deffence_up3",                // Diamond Body
    "Demon's Hand",                // Demon's Hand
    "MutationPal_Babysitter",      // Babysitter
    "PAL_ALLAttack_up3",           // Demon God
];

/// The Filters screen's containers: key, as stored in the file.
pub const CONTAINER_KEYS: [&str; 8] = [
    "palbox",
    "party",
    "base",
    "cages",
    "dps",
    "gps",
    "custom",
    "expedition",
];

/// Everything the app remembers between launches.
#[derive(Debug, Clone, PartialEq)]
pub struct Remembered {
    /// "Start here next time": load the last save and open the dashboard at launch.
    pub start_on_dashboard: bool,
    /// What the save box shows.
    pub save_path: String,
    /// The world folder loaded now; none until a save loads.
    pub world_folder: Option<String>,
    pub recent_saves: Vec<RecentSaveEntry>,
    pub game: GameSettingsBoxes,
    pub solver: SolverBoxes,
    pub surgery: SurgeryChoices,
    pub filters: FilterChoices,
    /// The dashboard's Target Pals.
    pub targets: Vec<SavedTarget>,
    pub presets: Vec<Preset>,
}

impl Remembered {
    /// A first launch: every default.
    pub fn new(db: &GameData) -> Remembered {
        Remembered {
            start_on_dashboard: false,
            save_path: String::new(),
            world_folder: None,
            recent_saves: Vec::new(),
            game: GameSettingsBoxes::default(),
            solver: SolverBoxes::default(),
            surgery: SurgeryChoices::new(db),
            filters: FilterChoices::new(db),
            targets: Vec::new(),
            presets: Vec::new(),
        }
    }

    /// Puts back what the three files hold (C# `RememberedSettings.Restore`).
    pub fn restore(
        &mut self,
        db: &GameData,
        settings: &PortableSettings,
        targets: &TargetPalsFile,
        presets: &PassivePresetsFile,
    ) {
        self.restore_settings(db, settings);
        self.restore_targets(db, targets);
        self.restore_presets(db, presets);
    }

    fn restore_settings(&mut self, db: &GameData, s: &PortableSettings) {
        if let Some(start) = s.start_on_dashboard {
            self.start_on_dashboard = start;
        }
        if let Some(g) = &s.game_settings {
            let game = &mut self.game;
            if let Some(t) = &g.breeding_time_seconds {
                game.set_text(GameBox::BreedingSeconds, t);
            }
            if let Some(t) = &g.massive_egg_incubation_minutes {
                game.set_text(GameBox::IncubationMinutes, t);
            }
            if let Some(farms) = g.multiple_breeding_farms {
                game.multiple_breeding_farms = farms;
            }
            if let Some(t) = &g.palbox_tab_width {
                game.set_text(GameBox::PalboxWidth, t);
            }
            if let Some(t) = &g.palbox_tab_height {
                game.set_text(GameBox::PalboxHeight, t);
            }
        }
        if let Some(x) = &s.solver {
            let solver = &mut self.solver;
            // Breeding steps first: it can raise solver steps, and the saved solver steps
            // then win over that.
            if let Some(t) = &x.max_breeding_steps {
                solver.set_max_breeding_steps(t);
            }
            let rest = [
                (&x.max_solver_iterations, &mut solver.max_solver_iterations),
                (&x.max_wild_pals, &mut solver.max_wild_pals),
                (&x.max_threads, &mut solver.max_threads),
                (&x.max_effort_days, &mut solver.max_effort_days),
                (
                    &x.max_input_irrelevant_passives,
                    &mut solver.max_input_irrelevant_passives,
                ),
                (
                    &x.max_bred_irrelevant_passives,
                    &mut solver.max_bred_irrelevant_passives,
                ),
            ];
            for (value, target) in rest {
                if let Some(t) = value {
                    t.clone_into(target);
                }
            }
            solver.note_numbers();
            if let Some(cakes) = x.allow_special_cakes_for_passives {
                solver.allow_special_cakes_for_passives = cakes;
            }
            if let Some(avoid) = x.avoid_philanthropist {
                solver.avoid_philanthropist = avoid;
            }
            if let Some(name) = &x.solver {
                solver.use_rust_solver = !eq_ignore_case(name, "CSharp");
            }
        }
        if let Some(x) = &s.surgery {
            let surgery = &mut self.surgery;
            if let Some(reversers) = x.use_gender_reversers {
                surgery.use_gender_reversers = reversers;
            }
            if let Some(skip) = x.simplify_surgery_search {
                surgery.skip_surgery_search = skip;
            }
            if let Some(t) = &x.max_gold_cost {
                surgery.set_max_gold_cost(t);
            }
            apply_allow_list(x.passives.as_ref(), &mut surgery.passives, |&p| {
                db.passive(p).internal_name.clone()
            });
        }
        if let Some(f) = &s.filters {
            let filters = &mut self.filters;
            if let Some(file) = &f.containers {
                for (key, included) in &mut filters.containers {
                    // C# reads the file into a dictionary: the last value of a key counts.
                    if let Some((_, value)) = file.iter().rev().find(|(k, _)| k == key) {
                        *included = *value;
                    }
                }
            }
            apply_allow_list(f.wild_pals.as_ref(), &mut filters.wild_pals, |&p| {
                db.pal(p).internal_name.clone()
            });
            apply_allow_list(f.bred_pals.as_ref(), &mut filters.bred_pals, |&p| {
                db.pal(p).internal_name.clone()
            });
            filters.restore_players_by_world(f.players_by_world.as_deref());
        }
        self.restore_recent(s.last_save_path.as_deref(), s.recent_saves.as_deref());
    }

    /// C# `LoadSaveViewModel.RestoreRemembered`: one entry per folder (the newest), newest
    /// first, at most [`MAX_RECENT_SAVES`]; the last save goes in the save box.
    fn restore_recent(
        &mut self,
        last_save_path: Option<&str>,
        recent: Option<&[Option<RecentSaveEntry>]>,
    ) {
        let mut groups: Vec<Vec<&RecentSaveEntry>> = Vec::new();
        for entry in recent.unwrap_or_default().iter().flatten() {
            let Some(path) = entry.path.as_deref().filter(|p| !is_blank(p)) else {
                continue;
            };
            match groups
                .iter_mut()
                .find(|g| same_path(g[0].path.as_deref().unwrap_or_default(), path))
            {
                Some(group) => group.push(entry),
                None => groups.push(vec![entry]),
            }
        }
        // The newest of each folder (the first one on a tie), then newest first; a stable
        // sort keeps ties in file order, as LINQ's OrderByDescending does.
        let mut newest: Vec<&RecentSaveEntry> = groups
            .iter()
            .map(|g| {
                let mut best = g[0];
                for e in &g[1..] {
                    if e.last_opened_utc.ticks > best.last_opened_utc.ticks {
                        best = e;
                    }
                }
                best
            })
            .collect();
        newest.sort_by_key(|e| std::cmp::Reverse(e.last_opened_utc.ticks));
        self.recent_saves = newest.into_iter().take(MAX_RECENT_SAVES).cloned().collect();
        if let Some(path) = last_save_path.filter(|p| !is_blank(p)) {
            self.save_path = dotnet_trim(path).to_owned();
        }
    }

    fn restore_targets(&mut self, db: &GameData, file: &TargetPalsFile) {
        let mut restored: Vec<SavedTarget> = Vec::new();
        for record in file.targets.as_deref().unwrap_or_default().iter().flatten() {
            let Some(id) = record.id.as_deref().filter(|id| !is_blank(id)) else {
                continue;
            };
            let Some(target) = SavedTarget::from_record(db, id, record) else {
                continue;
            };
            // C# TargetPalListViewModel.Restore: a repeated id keeps the first card.
            if !restored.iter().any(|t| t.id == target.id) {
                restored.push(target);
            }
        }
        // An empty list leaves the cards as they are (C# skips Restore then).
        if !restored.is_empty() {
            self.targets = restored;
        }
    }

    fn restore_presets(&mut self, db: &GameData, file: &PassivePresetsFile) {
        self.presets.clear();
        for record in file.presets.as_deref().unwrap_or_default().iter().flatten() {
            let name = dotnet_trim(record.name.as_deref().unwrap_or_default()).to_owned();
            if name.is_empty() || self.presets.iter().any(|p| eq_ignore_case(&p.name, &name)) {
                continue;
            }
            let preset = Preset {
                name,
                required: passives(db, record.required_passives.as_deref()),
                optional: passives(db, record.optional_passives.as_deref()),
            };
            self.insert_preset(preset);
        }
    }

    /// Adds a preset in name order, after any that sort the same (C#
    /// `PassivePresetsViewModel.Insert`).
    pub fn insert_preset(&mut self, preset: Preset) {
        let at = self
            .presets
            .iter()
            .take_while(|p| culture_compare(&p.name, &preset.name) != Ordering::Greater)
            .count();
        self.presets.insert(at, preset);
    }

    /// `settings.json` as it would be written now (C# `RememberedSettings.Capture`).
    pub fn capture_settings(&self, db: &GameData) -> PortableSettings {
        let last_save_path = match self.world_folder.as_deref().filter(|f| !is_blank(f)) {
            Some(folder) => Some(folder.to_owned()),
            None => self.recent_saves.first().and_then(|e| e.path.clone()),
        };
        let game = &self.game;
        let solver = &self.solver;
        let surgery = &self.surgery;
        let filters = &self.filters;
        PortableSettings {
            version: 1,
            last_save_path,
            recent_saves: Some(self.recent_saves.iter().cloned().map(Some).collect()),
            game_settings: Some(GameSettingsState {
                breeding_time_seconds: Some(game.texts[0].clone()),
                massive_egg_incubation_minutes: Some(game.texts[1].clone()),
                multiple_breeding_farms: Some(game.multiple_breeding_farms),
                palbox_tab_width: Some(game.texts[2].clone()),
                palbox_tab_height: Some(game.texts[3].clone()),
            }),
            solver: Some(SolverSettingsState {
                max_breeding_steps: Some(solver.max_breeding_steps.clone()),
                max_wild_pals: Some(solver.max_wild_pals.clone()),
                max_solver_iterations: Some(solver.max_solver_iterations.clone()),
                max_threads: Some(solver.max_threads.clone()),
                max_effort_days: Some(solver.max_effort_days.clone()),
                max_input_irrelevant_passives: Some(solver.max_input_irrelevant_passives.clone()),
                max_bred_irrelevant_passives: Some(solver.max_bred_irrelevant_passives.clone()),
                allow_special_cakes_for_passives: Some(solver.allow_special_cakes_for_passives),
                // Written only when on, so other settings files stay as the original's.
                avoid_philanthropist: solver.avoid_philanthropist.then_some(true),
                solver: Some(
                    if solver.use_rust_solver {
                        "Rust"
                    } else {
                        "CSharp"
                    }
                    .to_owned(),
                ),
            }),
            surgery: Some(SurgerySettingsState {
                use_gender_reversers: Some(surgery.use_gender_reversers),
                simplify_surgery_search: Some(surgery.skip_surgery_search),
                max_gold_cost: Some(surgery.max_gold_cost_text.clone()),
                passives: Some(allow_list(&surgery.passives, |&p| {
                    db.passive(p).internal_name.clone()
                })),
            }),
            filters: Some(FiltersState {
                containers: Some(
                    filters
                        .containers
                        .iter()
                        .map(|(k, v)| ((*k).to_owned(), *v))
                        .collect(),
                ),
                wild_pals: Some(allow_list(&filters.wild_pals, |&p| {
                    db.pal(p).internal_name.clone()
                })),
                bred_pals: Some(allow_list(&filters.bred_pals, |&p| {
                    db.pal(p).internal_name.clone()
                })),
                players_by_world: Some(
                    filters
                        .players_by_world
                        .iter()
                        .map(|w| {
                            Some(WorldPlayerSelection {
                                world_folder: Some(w.world_folder.clone()),
                                player_ids: Some(w.player_ids.iter().cloned().map(Some).collect()),
                            })
                        })
                        .collect(),
                ),
            }),
            start_on_dashboard: Some(self.start_on_dashboard),
        }
    }

    /// `targets.json` as it would be written now.
    pub fn capture_targets(&self, db: &GameData) -> TargetPalsFile {
        let names = |list: &[PassiveIdx]| -> List<String> {
            list.iter()
                .map(|&p| db.passive(p).internal_name.clone())
                .filter(|n| !is_blank(n))
                .map(Some)
                .collect()
        };
        TargetPalsFile {
            version: 1,
            targets: Some(
                self.targets
                    .iter()
                    .map(|t| {
                        Some(TargetPalRecord {
                            id: Some(t.id.clone()),
                            species: Some(db.pal(t.pal).internal_name.clone()),
                            gender: Some(t.gender.code().to_owned()),
                            required_passives: Some(names(&t.required)),
                            optional_passives: Some(names(&t.optional)),
                            required_attacks: Some(
                                t.attacks
                                    .iter()
                                    .map(|&a| db.attack(a).internal_name.clone())
                                    .filter(|n| !n.is_empty())
                                    .map(Some)
                                    .collect(),
                            ),
                            iv_hp: t.iv_hp,
                            iv_attack: t.iv_attack,
                            iv_defense: t.iv_defense,
                        })
                    })
                    .collect(),
            ),
        }
    }

    /// `presets.json` as it would be written now.
    pub fn capture_presets(&self, db: &GameData) -> PassivePresetsFile {
        let names = |list: &[PassiveIdx]| -> List<String> {
            list.iter()
                .map(|&p| db.passive(p).internal_name.clone())
                .filter(|n| !n.is_empty())
                .map(Some)
                .collect()
        };
        PassivePresetsFile {
            version: 1,
            presets: Some(
                self.presets
                    .iter()
                    .map(|p| {
                        Some(PassivePresetRecord {
                            name: Some(p.name.clone()),
                            required_passives: Some(names(&p.required)),
                            optional_passives: Some(names(&p.optional)),
                        })
                    })
                    .collect(),
            ),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Game Settings

/// The four Game Settings number boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameBox {
    BreedingSeconds,
    IncubationMinutes,
    PalboxWidth,
    PalboxHeight,
}

/// Game Settings (C# `GameSettingsViewModel`): text as typed, and the last numbers read.
#[derive(Debug, Clone, PartialEq)]
pub struct GameSettingsBoxes {
    /// In [`GameBox`] order.
    pub texts: [String; 4],
    pub numbers: [i32; 4],
    pub multiple_breeding_farms: bool,
}

/// (min, max) of each [`GameBox`].
const GAME_RANGES: [(i32, i32); 4] = [(1, i32::MAX), (0, i32::MAX), (1, 100), (1, 100)];

impl Default for GameSettingsBoxes {
    /// The game's defaults: 5-minute breeding, 2-hour massive eggs, a 6 × 5 Palbox tab.
    fn default() -> Self {
        let numbers = [300, 120, 6, 5];
        GameSettingsBoxes {
            texts: numbers.map(|n| n.to_string()),
            numbers,
            multiple_breeding_farms: false,
        }
    }
}

impl GameSettingsBoxes {
    /// Typing in a box. Each box is read again; a number out of range is put back in range
    /// and shown that way; unreadable text keeps the last number.
    pub fn set_text(&mut self, which: GameBox, text: &str) {
        let i = which as usize;
        if self.texts[i] == text {
            return;
        }
        text.clone_into(&mut self.texts[i]);
        for (i, &(min, max)) in GAME_RANGES.iter().enumerate() {
            if let Some((value, clamped)) = read_whole_number(&self.texts[i], min, max) {
                self.numbers[i] = value;
                if clamped {
                    self.texts[i] = value.to_string();
                }
            }
        }
    }

    /// Whether every box holds a number.
    pub fn is_valid(&self) -> bool {
        self.texts
            .iter()
            .zip(GAME_RANGES)
            .all(|(t, (min, max))| read_whole_number(t, min, max).is_some())
    }
}

/// C# `WholeNumberReading.Read`: the number in range and whether it was moved there, or
/// `None` for blank or unreadable text.
pub fn read_whole_number(text: &str, min: i32, max: i32) -> Option<(i32, bool)> {
    let parsed = parse_int(text)?;
    let clamped = parsed.clamp(min, max);
    Some((clamped, clamped != parsed))
}

/// C# `int.TryParse(text.Trim(), NumberStyles.Integer, InvariantCulture)`: an optional sign
/// and ASCII digits, in range. .NET also allows trailing NUL characters.
pub fn parse_int(text: &str) -> Option<i32> {
    let t = dotnet_trim(text).trim_end_matches('\0');
    let (negative, digits) = match t.as_bytes().first()? {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut value: i64 = 0;
    for b in digits.bytes() {
        value = value * 10 + i64::from(b - b'0');
        if value > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    i32::try_from(if negative { -value } else { value }).ok()
}

// ---------------------------------------------------------------------------------------
// Solver settings

/// The search settings boxes. The text stays as typed; the search checks each box
/// when it starts. A new window uses the original PalCalc numbers: 10 breeding
/// steps, 1 wild pal, 3 input irrelevant passives, and a blank Max days box.
#[derive(Debug, Clone, PartialEq)]
pub struct SolverBoxes {
    pub max_breeding_steps: String,
    pub max_wild_pals: String,
    pub max_solver_iterations: String,
    pub max_threads: String,
    pub max_effort_days: String,
    pub max_input_irrelevant_passives: String,
    pub max_bred_irrelevant_passives: String,
    pub allow_special_cakes_for_passives: bool,
    /// Leave Pals with a breeding-speed passive out of the search, unless the target wants
    /// it (see `filters::search_pals`). Rusty PalCalc only.
    pub avoid_philanthropist: bool,
    /// The last numbers the Breeding steps and Wild pals boxes held, kept the way the
    /// original's number boxes keep them: text that isn't a number leaves the value as it
    /// was, and a number below the minimum counts as the minimum (1 step, 0 wild Pals).
    /// The Target pickers' skill warnings use these; the search reads the text. Change
    /// the two boxes with the setters below so these follow.
    pub last_breeding_steps: i32,
    pub last_wild_pals: i32,
    /// The C# app's solver choice, kept for the file (see `SolverSettingsState::solver`).
    pub use_rust_solver: bool,
}

pub const MAX_BREEDING_STEPS: i32 = 20;
pub const MAX_SOLVER_ITERATIONS: i32 = 99;

impl Default for SolverBoxes {
    fn default() -> Self {
        SolverBoxes {
            max_breeding_steps: "10".into(),
            max_wild_pals: "1".into(),
            max_solver_iterations: "20".into(),
            max_threads: "0".into(),
            // Blank means no day limit. A saved number still drops slower paths.
            max_effort_days: String::new(),
            max_input_irrelevant_passives: "3".into(),
            max_bred_irrelevant_passives: "1".into(),
            allow_special_cakes_for_passives: false,
            avoid_philanthropist: false,
            last_breeding_steps: 10,
            last_wild_pals: 1,
            use_rust_solver: true,
        }
    }
}

impl SolverBoxes {
    /// Typing in Breeding steps: Solver steps go up to match when they're fewer.
    pub fn set_max_breeding_steps(&mut self, text: &str) {
        if self.max_breeding_steps == text {
            return;
        }
        text.clone_into(&mut self.max_breeding_steps);
        self.note_numbers();
        let in_range = |t: &str, max| parse_int(t).filter(|v| (1..=max).contains(v));
        if let (Some(steps), Some(iterations)) = (
            in_range(text, MAX_BREEDING_STEPS),
            in_range(&self.max_solver_iterations, MAX_SOLVER_ITERATIONS),
        ) && iterations < steps
        {
            self.max_solver_iterations = steps.to_string();
        }
    }

    /// Typing in Wild pals.
    pub fn set_max_wild_pals(&mut self, text: &str) {
        text.clone_into(&mut self.max_wild_pals);
        self.note_numbers();
    }

    /// Updates [`Self::last_breeding_steps`] and [`Self::last_wild_pals`] from the boxes.
    pub fn note_numbers(&mut self) {
        if let Some(steps) = parse_int(&self.max_breeding_steps) {
            self.last_breeding_steps = steps.max(1);
        }
        if let Some(wild) = parse_int(&self.max_wild_pals) {
            self.last_wild_pals = wild.max(0);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Surgery

/// Gender Reversers and the Surgery Table (C# `SurgerySettingsViewModel`).
#[derive(Debug, Clone, PartialEq)]
pub struct SurgeryChoices {
    pub use_gender_reversers: bool,
    /// "Simplify Surgery Search".
    pub skip_surgery_search: bool,
    pub max_gold_cost_text: String,
    pub max_gold_cost: i32,
    /// Surgery passives in game-data order, and whether each is allowed.
    pub passives: Vec<(PassiveIdx, bool)>,
}

impl SurgeryChoices {
    pub fn new(db: &GameData) -> SurgeryChoices {
        SurgeryChoices {
            use_gender_reversers: false,
            skip_surgery_search: false,
            max_gold_cost_text: "0".into(),
            max_gold_cost: 0,
            passives: db
                .surgery_passives()
                .map(|p| {
                    (
                        p,
                        surgery_passive_allowed_by_default(&db.passive(p).internal_name),
                    )
                })
                .collect(),
        }
    }

    /// Typing in Max gold: a number out of range is put back in range and shown that way.
    pub fn set_max_gold_cost(&mut self, text: &str) {
        if self.max_gold_cost_text == text {
            return;
        }
        text.clone_into(&mut self.max_gold_cost_text);
        if let Some((value, clamped)) = read_whole_number(text, 0, MAX_GOLD_COST) {
            self.max_gold_cost = value;
            if clamped {
                self.max_gold_cost_text = value.to_string();
            }
        }
    }
}

pub fn surgery_passive_allowed_by_default(internal_name: &str) -> bool {
    !internal_name.is_empty()
        && !BANNED_SURGERY_PASSIVES
            .iter()
            .any(|b| eq_ignore_case(b, internal_name))
}

// ---------------------------------------------------------------------------------------
// Filters

/// The Filters screen's remembered choices (C# `FiltersViewModel`).
#[derive(Debug, Clone, PartialEq)]
pub struct FilterChoices {
    /// [`CONTAINER_KEYS`] and whether each is included. All start included.
    pub containers: Vec<(&'static str, bool)>,
    /// Every Pal in checklist order ([`pal_catalog`]) and whether it may be caught wild.
    pub wild_pals: Vec<(PalIdx, bool)>,
    /// The same, for bred parents.
    pub bred_pals: Vec<(PalIdx, bool)>,
    /// Checked players per world, newest first.
    pub players_by_world: Vec<PlayerChecks>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerChecks {
    pub world_folder: String,
    pub player_ids: Vec<String>,
}

impl FilterChoices {
    pub fn new(db: &GameData) -> FilterChoices {
        let catalog = pal_catalog(db);
        FilterChoices {
            containers: CONTAINER_KEYS.iter().map(|&k| (k, true)).collect(),
            wild_pals: catalog
                .iter()
                .map(|&p| (p, wild_pal_allowed_by_default(&db.pal(p).internal_name)))
                .collect(),
            bred_pals: catalog.iter().map(|&p| (p, true)).collect(),
            players_by_world: Vec::new(),
        }
    }

    /// C# `RestorePlayersByWorld`: one entry per world folder (the first), its player ids
    /// without blanks or repeats (ignoring case), at most [`MAX_REMEMBERED_WORLDS`].
    pub fn restore_players_by_world(&mut self, list: Option<&[Option<WorldPlayerSelection>]>) {
        let mut out: Vec<PlayerChecks> = Vec::new();
        for item in list.unwrap_or_default().iter().flatten() {
            let Some(folder) = item.world_folder.as_deref().filter(|f| !is_blank(f)) else {
                continue;
            };
            if out.iter().any(|w| same_path(&w.world_folder, folder)) {
                continue;
            }
            let mut ids: Vec<String> = Vec::new();
            for id in item
                .player_ids
                .as_deref()
                .unwrap_or_default()
                .iter()
                .flatten()
            {
                if !is_blank(id) && !ids.iter().any(|x| eq_ignore_case(x, id)) {
                    ids.push(id.clone());
                }
            }
            out.push(PlayerChecks {
                world_folder: folder.to_owned(),
                player_ids: ids,
            });
        }
        out.truncate(MAX_REMEMBERED_WORLDS);
        self.players_by_world = out;
    }
}

pub fn wild_pal_allowed_by_default(internal_name: &str) -> bool {
    is_blank(internal_name)
        || !BANNED_WILD_PALS
            .iter()
            .any(|b| eq_ignore_case(b, internal_name))
}

/// Every Pal in the Filters checklists' order (C# `PalAllowDefaults.Catalog`): Paldeck
/// number, the normal form before its variant, then name ignoring case.
pub fn pal_catalog(db: &GameData) -> Vec<PalIdx> {
    let mut pals: Vec<PalIdx> = db.pal_entries().map(|(i, _)| i).collect();
    pals.sort_by(|&a, &b| {
        let (a, b) = (db.pal(a), db.pal(b));
        a.id.dex_no
            .cmp(&b.id.dex_no)
            .then(a.id.is_variant.cmp(&b.id.is_variant))
            .then_with(|| ordinal_ignore_case(&a.name, &b.name))
    });
    pals
}

// ---------------------------------------------------------------------------------------
// Target Pals and presets

/// The gender a target asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetGender {
    Male,
    Female,
    Any,
}

impl TargetGender {
    /// As the file stores it (C# `PalGender` names).
    pub fn code(self) -> &'static str {
        match self {
            TargetGender::Male => "MALE",
            TargetGender::Female => "FEMALE",
            TargetGender::Any => "WILDCARD",
        }
    }

    /// C# `Enum.TryParse<PalGender>(text, ignoreCase: true)`, keeping MALE and FEMALE and
    /// reading anything else as any gender: a name, names joined by commas (combined, so
    /// "MALE,FEMALE" is any), or a number (1 male, 2 female).
    pub fn parse(text: Option<&str>) -> TargetGender {
        const NAMES: [(&str, i64); 5] = [
            ("MALE", 1),
            ("FEMALE", 2),
            ("WILDCARD", 3),
            ("OPPOSITE_WILDCARD", 4),
            ("NONE", 8),
        ];
        let Some(t) = text.map(dotnet_trim).filter(|t| !t.is_empty()) else {
            return TargetGender::Any;
        };
        let value = if t.starts_with(|c: char| c.is_ascii_digit() || c == '+' || c == '-') {
            parse_int(t).map(i64::from)
        } else {
            t.split(',').try_fold(0i64, |acc, part| {
                let part = dotnet_trim(part);
                NAMES
                    .iter()
                    .find(|(n, _)| eq_ignore_case(n, part))
                    .map(|(_, v)| acc | v)
            })
        };
        match value {
            Some(1) => TargetGender::Male,
            Some(2) => TargetGender::Female,
            _ => TargetGender::Any,
        }
    }
}

/// A card in the dashboard's Target Pals list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTarget {
    pub id: String,
    pub pal: PalIdx,
    pub gender: TargetGender,
    pub required: Vec<PassiveIdx>,
    pub optional: Vec<PassiveIdx>,
    pub attacks: Vec<AttackIdx>,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

impl SavedTarget {
    /// C# `RememberedSettings.ToSnapshot`.
    fn from_record(db: &GameData, id: &str, r: &TargetPalRecord) -> Option<SavedTarget> {
        let species = r.species.as_deref()?;
        let pal = db
            .pal_entries()
            .find(|(_, p)| eq_ignore_case(&p.internal_name, species))?
            .0;
        let required = passives(db, r.required_passives.as_deref());
        let optional = passives(db, r.optional_passives.as_deref())
            .into_iter()
            .filter(|p| !required.contains(p))
            .collect();
        let mut attacks: Vec<AttackIdx> = Vec::new();
        for name in r
            .required_attacks
            .as_deref()
            .unwrap_or_default()
            .iter()
            .flatten()
        {
            let found = db
                .attacks
                .iter()
                .enumerate()
                .find(|(_, a)| a.can_inherit && eq_ignore_case(&a.internal_name, name));
            if let Some((i, _)) = found {
                let i = AttackIdx(i as u32);
                if !attacks.contains(&i) {
                    attacks.push(i);
                }
            }
        }
        attacks.truncate(MAX_REQUIRED_ATTACKS);
        Some(SavedTarget {
            id: id.to_owned(),
            pal,
            gender: TargetGender::parse(r.gender.as_deref()),
            required,
            optional,
            attacks,
            iv_hp: r.iv_hp.clamp(0, 100),
            iv_attack: r.iv_attack.clamp(0, 100),
            iv_defense: r.iv_defense.clamp(0, 100),
        })
    }
}

/// A Passive Skill Preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub required: Vec<PassiveIdx>,
    pub optional: Vec<PassiveIdx>,
}

/// Passive internal names to passives (C# `RememberedSettings.Passives`): the first passive
/// with that name ignoring case, unknown names skipped, no repeats, at most four.
fn passives(db: &GameData, names: Option<&[Option<String>]>) -> Vec<PassiveIdx> {
    let mut out: Vec<PassiveIdx> = Vec::new();
    for name in names.unwrap_or_default().iter().flatten() {
        let found = db
            .passives
            .iter()
            .position(|p| eq_ignore_case(&p.internal_name, name));
        if let Some(i) = found {
            let i = PassiveIdx(i as u32);
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out.truncate(MAX_PASSIVES);
    out
}

// ---------------------------------------------------------------------------------------
// Allow lists

fn allow_list<T>(options: &[(T, bool)], name: impl Fn(&T) -> String) -> AllowListState {
    let mut state = AllowListState::default();
    let (allowed, blocked) = (
        state.allowed.as_mut().unwrap(),
        state.blocked.as_mut().unwrap(),
    );
    for (item, is_allowed) in options {
        let n = name(item);
        if is_blank(&n) {
            continue;
        }
        if *is_allowed {
            allowed.push(Some(n));
        } else {
            blocked.push(Some(n));
        }
    }
    state
}

fn apply_allow_list<T>(
    state: Option<&AllowListState>,
    options: &mut [(T, bool)],
    name: impl Fn(&T) -> String,
) {
    let Some(state) = state else {
        return;
    };
    let has = |list: &Option<List<String>>, n: &str| {
        list.as_deref()
            .unwrap_or_default()
            .iter()
            .flatten()
            .any(|x| eq_ignore_case(x, n))
    };
    for (item, allowed) in options {
        let n = name(item);
        if is_blank(&n) {
            continue;
        }
        if has(&state.allowed, &n) {
            *allowed = true;
        } else if has(&state.blocked, &n) {
            *allowed = false;
        }
    }
}

// ---------------------------------------------------------------------------------------
// .NET string rules

/// C# `string.IsNullOrWhiteSpace` for a string that exists.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

/// C# `string.Trim()`.
pub fn dotnet_trim(text: &str) -> &str {
    text.trim_matches(char::is_whitespace)
}

/// .NET's simple upper-case mapping of one character (one character in, one out).
pub(crate) fn upper(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// C# `StringComparison.OrdinalIgnoreCase` equality.
pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.chars().map(upper).eq(b.chars().map(upper))
}

/// C# `StringComparer.OrdinalIgnoreCase` order: upper case, then UTF-16 code units (so a
/// character outside the Basic Multilingual Plane sorts before U+E000–U+FFFF, as in .NET).
pub fn ordinal_ignore_case(a: &str, b: &str) -> Ordering {
    let up = |s: &str| s.chars().map(upper).collect::<String>();
    up(a).encode_utf16().cmp(up(b).encode_utf16())
}

/// Folder paths as the C# app compares them: ignoring case on Windows, exactly elsewhere.
pub fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        eq_ignore_case(a, b)
    } else {
        a == b
    }
}

/// C# `StringComparison.CurrentCultureIgnoreCase` for preset names, as .NET sorts with
/// English (and most languages') rules: some control characters are ignored, then
/// whitespace, punctuation and symbols in a fixed order, digits, and letters ignoring
/// case. Characters outside ASCII sort after all of them by code point, which can differ
/// from .NET for accented letters.
pub fn culture_compare(a: &str, b: &str) -> Ordering {
    let weights = |s: &str| -> Vec<u32> { s.chars().filter_map(culture_weight).collect() };
    weights(a).cmp(&weights(b))
}

/// The order .NET 11 (ICU, en-US) gives ASCII characters, measured; `None` = ignored.
const ASCII_ORDER: &[u8] =
    b"\t\n\x0B\x0C\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789abcdefghijklmnopqrstuvwxyz";

fn culture_weight(c: char) -> Option<u32> {
    if c.is_ascii() {
        let c = c.to_ascii_lowercase() as u8;
        ASCII_ORDER
            .iter()
            .position(|&x| x == c)
            .map(|i| i as u32 + 1)
    } else {
        Some(1000 + upper(c) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solver_boxes_keep_the_last_number() {
        let mut b = SolverBoxes::default();
        assert_eq!((b.last_breeding_steps, b.last_wild_pals), (10, 1));
        b.set_max_breeding_steps("4");
        b.set_max_wild_pals("0");
        assert_eq!((b.last_breeding_steps, b.last_wild_pals), (4, 0));
        // Text that isn't a number keeps the last one; below the minimum counts as it.
        b.set_max_breeding_steps("x");
        b.set_max_wild_pals("");
        assert_eq!((b.last_breeding_steps, b.last_wild_pals), (4, 0));
        b.set_max_breeding_steps("0");
        b.set_max_wild_pals("-3");
        assert_eq!((b.last_breeding_steps, b.last_wild_pals), (1, 0));
    }

    #[test]
    fn whole_numbers_like_csharp() {
        assert_eq!(read_whole_number(" 5 ", 1, 10), Some((5, false)));
        assert_eq!(read_whole_number("-5", 1, 10), Some((1, true)));
        assert_eq!(read_whole_number("+12", 1, 10), Some((10, true)));
        assert_eq!(read_whole_number("007", 1, 10), Some((7, false)));
        assert_eq!(read_whole_number("2147483648", 1, 10), None);
        assert_eq!(read_whole_number("-2147483648", 1, 10), Some((1, true)));
        assert_eq!(read_whole_number("1.5", 1, 10), None);
        assert_eq!(read_whole_number("", 1, 10), None);
    }

    #[test]
    fn genders_like_csharp() {
        // .NET 11's Enum.TryParse<PalGender>(…, ignoreCase: true), MALE/FEMALE kept.
        use TargetGender::*;
        for (text, gender) in [
            ("MALE", Male),
            (" male ", Male),
            ("1", Male),
            ("+1", Male),
            ("2", Female),
            ("MALE,FEMALE", Any),
            ("MALE, 2", Any),
            ("5", Any),
            ("", Any),
            ("Male;", Any),
            ("WILDCARD,", Any),
            ("female,female", Female),
        ] {
            assert_eq!(TargetGender::parse(Some(text)), gender, "{text}");
        }
    }

    #[test]
    fn culture_order_like_dotnet() {
        let mut names = vec!["b", "A", "a-b", "ab", "_x", "1", "Z", "a\u{1}b"];
        names.sort_by(|a, b| culture_compare(a, b));
        assert_eq!(
            names,
            vec!["_x", "1", "A", "a-b", "ab", "a\u{1}b", "b", "Z"]
        );
    }
}
