//! Checks breeding-path numbers against the C# solver. Rust runs real searches;
//! `rust/parity/PalCalc.ParityDump csharp-solve` runs the same search in C# on one thread.
//! Compared exactly: the best path's time, eggs, gold, and Special Cakes.
//! The path text itself is Rusty PalCalc's own wording, checked by the unit tests in
//! `path_text.rs`.
//!
//! C# breaks ties by a hash that changes every launch, so its best path can change even
//! on one thread. Rust sorts those ties by creation order and always returns the same
//! path. The dump is run until one C# launch matches Rust, or until the tries run out.
//! Which tree produced that time can still differ, so the tree itself is not compared.
//!
//! - `made_up_searches_match_csharp`: random Pals, targets, and settings (wild Pals,
//!   Gender Reversers, surgery, required attacks, Special Cakes, minimum IVs).
//! - `real_world_searches_match_csharp`: with `PALCALC_TEST_SAVES=<folder>`, a few searches
//!   on the first world under it.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips them (CI never does).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use palcalc_app::results::row;
use palcalc_app::{Context, Grids, source_pals};
use palcalc_data::{AttackRef, GameData, Gender, PalIdx, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, PalLocation};
use palcalc_solver::native::{Quiet, SearchSettings, SearchTarget, Solution, SolverData, StepKind};
use palcalc_solver::protocol::{GameSettings, SpecialCakePolicy};
use palcalc_solver::ticks::Ticks;
use serde_json::{Value, json};

static DOTNET: Mutex<()> = Mutex::new(());

fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// A small, repeatable random source (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const LOCATIONS: [LocationType; 6] = [
    LocationType::PlayerParty,
    LocationType::Palbox,
    LocationType::Base,
    LocationType::ViewingCage,
    LocationType::DimensionalPalStorage,
    LocationType::GlobalPalStorage,
];

/// One search: what Rust passes, and the same for C# as a solver-requests scenario.
struct Case {
    target: SearchTarget,
    settings: SearchSettings,
    pals: Vec<PalInstance>,
    scenario: Value,
}

fn game_settings_json(g: &GameSettings) -> Value {
    json!({
        "breedingTimeTicks": g.breeding_time_ticks,
        "multipleBreedingFarms": g.multiple_breeding_farms,
        "massiveEggIncubationTimeTicks": g.massive_egg_incubation_time_ticks,
        "multipleIncubators": g.multiple_incubators,
    })
}

fn passive_names(db: &GameData, list: &[PassiveRef]) -> Vec<String> {
    list.iter()
        .map(|p| match p {
            PassiveRef::Known(i) => db.passive(*i).internal_name.clone(),
            PassiveRef::Random => "__VIRT_RAND__".to_owned(),
            PassiveRef::Unrecognized(n) => n.clone(),
        })
        .collect()
}

fn attack_names(db: &GameData, list: &[AttackRef]) -> Vec<String> {
    list.iter()
        .map(|a| match a {
            AttackRef::Known(i) => db.attack(*i).internal_name.clone(),
            AttackRef::Random => "__VIRT_RAND__".to_owned(),
            AttackRef::Unrecognized(n) => n.clone(),
        })
        .collect()
}

fn pal_names(db: &GameData, list: &[PalIdx]) -> Vec<String> {
    list.iter()
        .map(|&p| db.pal(p).internal_name.clone())
        .collect()
}

/// The solver-requests scenario for a case (`world` instead of inline Pals if given).
fn scenario(
    db: &GameData,
    target: &SearchTarget,
    s: &SearchSettings,
    pals: &[PalInstance],
    world: Option<&Path>,
) -> Value {
    let mut settings = json!({
        "maxBreedingSteps": s.max_breeding_steps,
        "maxSolverIterations": s.max_solver_iterations,
        "maxWildPals": s.max_wild_pals,
        "allowedWildPals": pal_names(db, &s.allowed_wild_pals),
        "bannedBredPals": pal_names(db, &s.banned_bred_pals),
        "maxInputIrrelevantPassives": s.max_input_irrelevant_passives,
        "maxBredIrrelevantPassives": s.max_bred_irrelevant_passives,
        "maxEffortTicks": s.max_effort.0,
        "maxThreads": s.max_threads,
        "maxSurgeryCost": s.max_surgery_cost,
        "surgeryPassives": passive_names(db, &s.surgery_passives),
        "skipSurgeryPassivesDuringSearch": s.skip_surgery_passives_during_search,
        "useGenderReversers": s.use_gender_reversers,
        "specialCakePolicy": match s.special_cake_policy {
            SpecialCakePolicy::Never => "never",
            SpecialCakePolicy::AttackInheritanceOnly => "attackInheritanceOnly",
            SpecialCakePolicy::AttacksAndPassives => "attacksAndPassives",
        },
        "trainPals": s.train_pals,
    });
    for (k, v) in game_settings_json(&s.game_settings).as_object().unwrap() {
        settings[k] = v.clone();
    }
    let mut out = json!({
        "target": {
            "pal": db.pal(target.pal).internal_name,
            "gender": target.gender.code(),
            "requiredPassives": passive_names(db, &target.required_passives),
            "optionalPassives": passive_names(db, &target.optional_passives),
            "requiredAttacks": attack_names(db, &target.required_attacks),
            "ivHp": target.iv_hp, "ivAttack": target.iv_attack, "ivDefense": target.iv_defense,
        },
        "settings": settings,
        "statusIntervalMs": 100,
    });
    match world {
        Some(folder) => out["world"] = json!(folder.to_str().unwrap()),
        None => {
            out["pals"] = pals
                .iter()
                .map(|p| {
                    json!({
                        "pal": db.pal(p.pal).internal_name,
                        "gender": p.gender.code(),
                        "passives": passive_names(db, &p.passives),
                        "attacks": attack_names(db, &p.attacks),
                        "location": p.location.location_type.code(),
                        "slot": p.location.index,
                        "nickname": p.nickname,
                        "owner": p.owner_player_id,
                        "level": p.level,
                        "ivHp": p.iv_hp, "ivShot": p.iv_shot, "ivDefense": p.iv_defense,
                    })
                })
                .collect();
        }
    }
    out
}

fn base_settings() -> SearchSettings {
    SearchSettings {
        game_settings: GameSettings {
            breeding_time_ticks: 5 * 60 * 10_000_000,
            multiple_breeding_farms: false,
            massive_egg_incubation_time_ticks: 2 * 3600 * 10_000_000,
            multiple_incubators: true,
        },
        max_breeding_steps: 3,
        max_solver_iterations: 6,
        max_wild_pals: 0,
        allowed_wild_pals: Vec::new(),
        banned_bred_pals: Vec::new(),
        max_input_irrelevant_passives: 2,
        max_bred_irrelevant_passives: 1,
        max_effort: Ticks(7 * 24 * 3600 * 10_000_000),
        max_threads: 1,
        max_surgery_cost: 0,
        surgery_passives: Vec::new(),
        skip_surgery_passives_during_search: false,
        use_gender_reversers: false,
        special_cake_policy: SpecialCakePolicy::AttackInheritanceOnly,
        train_pals: true,
    }
}

fn plain_target(pal: PalIdx) -> SearchTarget {
    SearchTarget {
        pal,
        gender: Gender::Wildcard,
        required_passives: Vec::new(),
        optional_passives: Vec::new(),
        required_attacks: Vec::new(),
        iv_hp: 0,
        iv_attack: 0,
        iv_defense: 0,
    }
}

/// A random search that should find paths: the target is bred from Pals on the list.
fn made_up_case(rng: &mut Rng, db: &GameData) -> Case {
    let row = &db.breeding[rng.below(db.breeding.len())];
    let target_pal = row.child;
    let mut species = vec![row.parent1.pal, row.parent2.pal, target_pal];
    for _ in 0..rng.below(6) {
        species.push(PalIdx(rng.below(db.pals.len()) as u32));
    }
    // Passives: common real ones, a surgery one, and sometimes one the data doesn't know.
    let standard: Vec<_> = db.standard_passives().collect();
    // Standard ones only: C# reads scenario passives as a save's (standard) passives.
    let surgery: Vec<_> = db
        .surgery_passives()
        .filter(|&i| db.passive(i).is_standard)
        .collect();
    let mut pool: Vec<PassiveRef> = (0..5)
        .map(|_| PassiveRef::Known(*rng.pick(&standard)))
        .collect();
    pool.push(PassiveRef::Known(*rng.pick(&surgery)));
    if rng.chance(30) {
        pool.push(PassiveRef::Unrecognized("Made_Up_Passive".to_owned()));
    }
    let nicknames = [None, Some("Fluffy"), Some("  Big \t Boss  "), Some("")];

    let mut pals = Vec::new();
    for _ in 0..rng.range(6, 18) {
        let pal = *rng.pick(&species);
        let gender = if rng.chance(50) {
            Gender::Male
        } else {
            Gender::Female
        };
        let passives = (0..rng.below(5))
            .map(|_| rng.pick(&pool).clone())
            .collect::<Vec<_>>();
        let mut passives_unique: Vec<PassiveRef> = Vec::new();
        for p in passives {
            if !passives_unique.contains(&p) {
                passives_unique.push(p);
            }
        }
        let level = rng.range(1, 50) as i32;
        let attacks = db
            .attack_leveling(pal)
            .into_iter()
            .filter(|&(_, l)| l <= level)
            .map(|(a, _)| a)
            .take(rng.below(3))
            .collect();
        pals.push(PalInstance {
            pal,
            instance_id: None,
            external_container_id: None,
            nickname: rng.pick(&nicknames).map(str::to_owned),
            level,
            owner_player_id: if rng.chance(50) {
                Some("player-a".to_owned())
            } else {
                None
            },
            location: PalLocation {
                container_id: String::new(),
                location_type: *rng.pick(&LOCATIONS),
                index: rng.range(0, 80) as i32,
            },
            gender,
            passives: passives_unique,
            rank: 1,
            attacks,
            equipped_attacks: Vec::new(),
            is_on_expedition: false,
            iv_hp: rng.range(0, 100) as i32,
            iv_shot: rng.range(0, 100) as i32,
            iv_defense: rng.range(0, 100) as i32,
            iv_melee: 0,
        });
    }

    let mut target = plain_target(target_pal);
    let mut settings = base_settings();
    target.gender = *rng.pick(&[
        Gender::Wildcard,
        Gender::Wildcard,
        Gender::Male,
        Gender::Female,
    ]);
    for _ in 0..rng.below(3) {
        let p = rng.pick(&pool).clone();
        if matches!(p, PassiveRef::Known(_)) && !target.required_passives.contains(&p) {
            target.required_passives.push(p);
        }
    }
    if rng.chance(30) {
        target.optional_passives.push(rng.pick(&pool).clone());
    }
    if rng.chance(15) {
        target.iv_hp = rng.range(1, 80) as i32;
    }
    if rng.chance(25) {
        // An attack a parent can pass on.
        let inheritable: Vec<AttackRef> = pals
            .iter()
            .flat_map(|p| p.attacks.clone())
            .filter(|a| matches!(a, AttackRef::Known(i) if db.attack(*i).can_inherit))
            .collect();
        if !inheritable.is_empty() {
            target.required_attacks.push(rng.pick(&inheritable).clone());
        }
    }
    if rng.chance(40) {
        settings.max_wild_pals = rng.range(1, 2) as i32;
        settings.allowed_wild_pals = species.clone();
    }
    // Reversers often come with wild Pals, so a wild catch of one gender shows up.
    settings.use_gender_reversers = rng.chance(if settings.max_wild_pals > 0 { 60 } else { 20 });
    if rng.chance(30) {
        settings.max_surgery_cost = rng.range(0, 400_000) as i32;
        settings.surgery_passives = surgery.iter().map(|&i| PassiveRef::Known(i)).collect();
        settings.skip_surgery_passives_during_search = rng.chance(50);
    }
    if rng.chance(20) {
        settings.special_cake_policy = SpecialCakePolicy::AttacksAndPassives;
    }
    settings.game_settings.multiple_breeding_farms = rng.chance(30);
    settings.max_breeding_steps = rng.range(2, 4) as i32;

    let scenario = scenario(db, &target, &settings, &pals, None);
    Case {
        target,
        settings,
        pals,
        scenario,
    }
}

/// How many C# launches to try. One launch can pick a different tied path.
const CSHARP_TRIES: usize = 12;

/// True when this C# answer has the same best-path numbers as Rust.
fn same_best(solution: &Solution, csharp: &Value) -> bool {
    if csharp.get("error").is_some() || csharp["found"] != json!(true) {
        return false;
    }
    let step = &solution.steps[best_path(solution)];
    step.effort.0 == csharp["effort"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.total_eggs) == csharp["eggs"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.gold) == csharp["gold"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.expected_cakes) == csharp["cakes"].as_i64().unwrap_or(i64::MIN)
}

/// C# answers for each scenario. Launches stop once every Rust search has matched one
/// of them, because C# can pick a different tied path on the next launch.
fn csharp(searched: &[Searched], name: &str) -> Vec<Vec<Value>> {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join(format!("{name}-path-cases.json"));
    let out = dir.join(format!("{name}-path-solve.json"));
    let cases: Vec<Value> = searched.iter().map(|s| s.json.clone()).collect();
    std::fs::write(&input, serde_json::to_vec(&cases).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let mut runs = vec![Vec::new(); searched.len()];
    for _ in 0..CSHARP_TRIES {
        let status = Command::new("dotnet")
            .args(["run", "-c", "Release", "--project"])
            .arg(&project)
            .args(["--", "csharp-solve"])
            .arg(&input)
            .arg(&out)
            .stdout(std::process::Stdio::null())
            .status()
            .expect(
                "running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)",
            );
        assert!(status.success(), "PalCalc.ParityDump failed: {status}");
        let all: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        let run = all.as_array().expect("a list");
        assert_eq!(run.len(), searched.len());
        for (slot, answer) in runs.iter_mut().zip(run) {
            slot.push(answer.clone());
        }
        if searched
            .iter()
            .zip(&runs)
            .all(|(s, answers)| answers.iter().any(|c| same_best(&s.solution, c)))
        {
            break;
        }
    }
    runs
}

/// A searched case, ready for C#.
struct Searched {
    pals: Vec<PalInstance>,
    solution: Solution,
    json: Value,
}

/// Runs each case and drops ones that find nothing. Every path is kept, because C#
/// picks the best path from the whole list.
fn search_all(native: &SolverData, db: &GameData, cases: Vec<Case>) -> Vec<Searched> {
    let mut out = Vec::new();
    for case in cases {
        let sources = source_pals(&case.pals);
        let Ok(prepared) = native.request(
            db,
            &case.target,
            &case.settings,
            &sources,
            Duration::from_millis(100),
        ) else {
            continue;
        };
        let Ok(solution) = native.solve(&prepared, &Quiet) else {
            continue;
        };
        if solution.paths.is_empty() {
            continue;
        }
        out.push(Searched {
            json: case.scenario,
            pals: case.pals,
            solution,
        });
    }
    out
}

fn best_path(solution: &Solution) -> usize {
    *solution
        .paths
        .iter()
        .min_by_key(|&&i| {
            let s = &solution.steps[i];
            (s.effort.0, s.total_eggs, s.gold, s.total_steps)
        })
        .expect("a path")
}

/// Runs C# on the searches and compares the best path's numbers. Also writes each
/// path's text, so a broken formatter fails here too. Returns (searches, paths, lines).
fn check(db: &GameData, searched: Vec<Searched>, name: &str) -> (usize, usize, usize) {
    let csharp = csharp(&searched, name);
    assert_eq!(csharp.len(), searched.len());
    let grids = Grids::default();
    let (mut paths, mut lines) = (0, 0);
    for (case, (s, answers)) in searched.iter().zip(&csharp).enumerate() {
        if answers.iter().all(|c| c.get("error").is_some()) {
            panic!("case {case}: C# failed: {}", answers[0]["error"]);
        }
        assert!(
            answers.iter().any(|c| same_best(&s.solution, c)),
            "case {case}: Rust best path matched none of the C# launches"
        );
        let ctx = Context {
            db,
            pals: &s.pals,
            grids: &grids,
        };
        for (i, &path) in s.solution.paths.iter().enumerate() {
            let built = row(&s.solution, path, i + 1, &ctx);
            assert!(!built.path_text.is_empty(), "case {case}: empty path text");
            paths += 1;
            lines += built.path_text.lines().count();
        }
    }
    (searched.len(), paths, lines)
}

/// What the text covers, so a quiet run can't pass by finding nothing interesting.
fn coverage(searched: &[Searched]) -> [usize; 6] {
    let mut seen = [0; 6];
    for s in searched {
        for step in &s.solution.steps {
            match &step.kind {
                StepKind::Owned(o) if o.reversed => seen[0] += 1,
                StepKind::CompositeOwned { .. } => seen[1] += 1,
                StepKind::Wild { .. } => seen[2] += 1,
                StepKind::Bred(b) if b.inheritance.is_some() => seen[3] += 1,
                StepKind::Surgery { .. } => seen[4] += 1,
                StepKind::Bred(_) => seen[5] += 1,
                _ => {}
            }
        }
    }
    seen
}

#[test]
fn made_up_searches_match_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let native = SolverData::new(db).unwrap();
    let mut rng = Rng(0x3B_7E47);
    let cases = (0..160).map(|_| made_up_case(&mut rng, db)).collect();
    let searched = search_all(&native, db, cases);
    let seen = coverage(&searched);
    let (searches, paths, lines) = check(db, searched, "made-up");
    eprintln!(
        "{searches} searches, {paths} paths, {lines} lines of text; steps seen: \
         {} Gender Reverser, {} both-gender pairs, {} wild, {} with attacks, {} surgery, \
         {} other bred",
        seen[0], seen[1], seen[2], seen[3], seen[4], seen[5]
    );
    assert!(searches >= 60, "too few searches found paths");
    assert!(
        seen.iter().all(|&n| n > 0),
        "some kind of step never came up: {seen:?}"
    );
}

/// World folders (with a whole `Level.sav`) under `root`, sorted.
fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if dir.join("Level.sav").is_file() {
            found.push(dir.clone());
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            stack.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        }
    }
    found.sort();
    found
}

#[test]
fn real_world_searches_match_csharp() {
    let Some(root) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let native = SolverData::new(db).unwrap();
    let folder = world_folders(Path::new(&root))
        .into_iter()
        .next()
        .expect("a world folder");
    let world = palcalc_savegame::load_world(&folder, db).expect("the world loads");
    let pals = world.contents.pals;

    // The world's most common passives, for targets like the ones people search.
    let mut counts = std::collections::HashMap::new();
    for p in pals.iter().flat_map(|p| &p.passives) {
        if let PassiveRef::Known(i) = p {
            *counts.entry(*i).or_insert(0) += 1;
        }
    }
    let mut common: Vec<_> = counts.into_iter().collect();
    common.sort_by_key(|&(i, n)| (std::cmp::Reverse(n), i));
    let common: Vec<PassiveRef> = common
        .iter()
        .take(3)
        .map(|&(i, _)| PassiveRef::Known(i))
        .collect();

    let mut cases = Vec::new();
    for (name, passives, tweak) in [
        ("Anubis", 1, 0),
        ("Anubis", 2, 1),
        ("Jetragon", 1, 2),
        ("Lamball", 2, 3),
        ("Frostallion", 1, 4),
    ] {
        let mut target = plain_target(db.pal_by_internal_name(name).unwrap_or(PalIdx(0)));
        target.required_passives = common.iter().take(passives).cloned().collect();
        let mut settings = base_settings();
        settings.max_breeding_steps = 5;
        settings.max_solver_iterations = 20;
        match tweak {
            1 => settings.use_gender_reversers = true,
            2 => {
                settings.max_wild_pals = 1;
                settings.allowed_wild_pals = db.pal_entries().map(|(i, _)| i).collect();
            }
            3 => target.gender = Gender::Female,
            4 => {
                settings.max_surgery_cost = 200_000;
                settings.surgery_passives = db
                    .surgery_passives()
                    .filter(|&i| db.passive(i).is_standard)
                    .map(PassiveRef::Known)
                    .collect();
            }
            _ => {}
        }
        let scenario = scenario(db, &target, &settings, &pals, Some(&folder));
        cases.push(Case {
            target,
            settings,
            pals: pals.clone(),
            scenario,
        });
    }
    let searched = search_all(&native, db, cases);
    let (searches, paths, lines) = check(db, searched, "real");
    eprintln!("real world: {searches} searches, {paths} paths, {lines} lines of text");
    assert!(searches > 0);
}
