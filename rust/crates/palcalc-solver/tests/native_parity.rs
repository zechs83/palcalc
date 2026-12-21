//! Checks [`palcalc_solver::native`] against the C# bridge: what Rust builds for the solver
//! must be exactly what C# sends it, since the search itself is already checked against C#
//! (rust/bridge/PalCalc.Solver.Rust.Tests). Runs `rust/parity/PalCalc.ParityDump`:
//!
//! - `game_data_matches_csharp`: `solver-game-data`, every list in the same order.
//! - `requests_match_csharp`: `solver-requests` on random targets, settings, and Pals
//!   (unknown and "any" passives and attacks, duplicates, Pals without a gender, ...): the
//!   same request or an error in both. Some are also searched both ways (Rust's input from
//!   C#'s JSON and from [`SolverData`]), which must give the same paths.
//! - `real_worlds_match_csharp`: with `PALCALC_TEST_SAVES=<folder>`, the first worlds under
//!   it, loaded by each side's save reader, give the same requests.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips them (CI never does).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use palcalc_data::{AttackRef, GameData as Db, Gender, PalIdx, PassiveRef};
use palcalc_solver::game_data::GameData;
use palcalc_solver::native::{
    OwnedStep, Quiet, SearchSettings, SearchTarget, SolverData, SourcePal, StepKind,
};
use palcalc_solver::protocol::{GameSettings, Location, SolveRequest, SpecialCakePolicy};
use palcalc_solver::solve;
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

/// Runs a ParityDump command whose last argument is the output file; returns that file.
fn parity_dump(args: &[&str], out_name: &str) -> PathBuf {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(out_name);
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .arg("--")
        .args(args)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    out
}

fn csharp_game_data() -> GameData {
    let out = parity_dump(&["solver-game-data"], "csharp-solver-game-data.json");
    GameData::from_json(&std::fs::read_to_string(out).expect("the C# output"))
        .expect("C#'s game data loads")
}

/// The first place two lists differ, for a readable failure.
fn assert_same_list<T: PartialEq + std::fmt::Debug>(what: &str, rust: &[T], csharp: &[T]) {
    if let Some(i) = (0..rust.len().min(csharp.len())).find(|&i| rust[i] != csharp[i]) {
        panic!(
            "{what} #{i} differs:\n  Rust: {:?}\n  C#:   {:?}",
            rust[i], csharp[i]
        );
    }
    assert_eq!(rust.len(), csharp.len(), "{what}: different counts");
}

#[test]
fn game_data_matches_csharp() {
    if skip() {
        return;
    }
    let db = Db::embedded();
    let native = SolverData::new(db).expect("Rust builds the solver's game data");
    let rust = native.game_data();
    let csharp = csharp_game_data();

    assert_eq!(rust.mechanics_data, csharp.mechanics_data, "mechanics");
    assert_same_list("Pal", &rust.pals, &csharp.pals);
    assert_same_list("passive", &rust.passives, &csharp.passives);
    assert_same_list("attack", &rust.attacks, &csharp.attacks);
    assert_same_list("breeding row", &rust.breeding, &csharp.breeding);
    assert_same_list(
        "breeding-steps row",
        &rust.min_breeding_steps,
        &csharp.min_breeding_steps,
    );

    // The way back to palcalc-data's entries names the same things.
    for (i, pal) in rust.pals.iter().enumerate() {
        let back = native.pal(i as u32);
        assert_eq!(db.pal(back).internal_name, pal.internal_name);
        assert_eq!(native.pal_index(back), i as u32);
    }
    for (i, passive) in rust.passives.iter().enumerate() {
        assert_eq!(db.passive_ref_name(native.passive(i as u32)), passive.name);
    }
    for (i, attack) in rust.attacks.iter().enumerate() {
        assert_eq!(db.attack_ref_name(native.attack(i as u32)), attack.name);
    }
    eprintln!(
        "game data: {} Pals, {} passives, {} attacks, {} breeding rows match",
        rust.pals.len(),
        rust.passives.len(),
        rust.attacks.len(),
        rust.breeding.len()
    );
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

const LOCATIONS: [(Location, &str); 7] = [
    (Location::PlayerParty, "PlayerParty"),
    (Location::Palbox, "Palbox"),
    (Location::Base, "Base"),
    (Location::ViewingCage, "ViewingCage"),
    (Location::Custom, "Custom"),
    (Location::DimensionalPalStorage, "DimensionalPalStorage"),
    (Location::GlobalPalStorage, "GlobalPalStorage"),
];

const POLICIES: [(SpecialCakePolicy, &str); 3] = [
    (SpecialCakePolicy::Never, "never"),
    (
        SpecialCakePolicy::AttackInheritanceOnly,
        "attackInheritanceOnly",
    ),
    (SpecialCakePolicy::AttacksAndPassives, "attacksAndPassives"),
];

/// One search to build both ways: the scenario JSON for C# and the same in Rust.
struct Scenario {
    json: Value,
    target: SearchTarget,
    settings: SearchSettings,
    /// `None` when the Pals come from a world folder.
    pals: Option<Vec<SourcePal>>,
    status_interval: Duration,
}

/// Names to draw from: mostly real ones, plus ones C# can't find and "any".
struct Pools {
    pals: Vec<String>,
    passives: Vec<String>,
    attacks: Vec<String>,
}

impl Pools {
    fn new(db: &Db) -> Self {
        let mut passives: Vec<String> = db
            .standard_passives()
            .map(|p| db.passive(p).internal_name.clone())
            .collect();
        // Partner-skill passives (not "standard"), unknown names, and "any passive".
        passives.extend(
            db.passives
                .iter()
                .filter(|p| !p.is_standard)
                .take(5)
                .map(|p| p.internal_name.clone()),
        );
        passives.extend(["Not_A_Passive".into(), "__VIRT_RAND__".into()]);
        let mut attacks: Vec<String> = db.attacks.iter().map(|a| a.internal_name.clone()).collect();
        attacks.extend(["Not_An_Attack".into(), "__VIRT_RAND__".into()]);
        Pools {
            pals: db.pals.iter().map(|p| p.internal_name.clone()).collect(),
            passives,
            attacks,
        }
    }
}

fn gender_code(rng: &mut Rng, none_percent: u64) -> &'static str {
    if rng.chance(none_percent) {
        "NONE"
    } else {
        rng.pick(&["MALE", "FEMALE", "WILDCARD"])
    }
}

fn names(rng: &mut Rng, pool: &[String], max: usize, common: usize) -> Vec<String> {
    let count = rng.below(max + 1);
    (0..count)
        .map(|_| {
            // Mostly the first `common` (real ones); sometimes the odd ones after them.
            if rng.chance(90) || common >= pool.len() {
                pool[rng.below(common.min(pool.len()))].clone()
            } else {
                pool[common + rng.below(pool.len() - common)].clone()
            }
        })
        .collect()
}

fn gender(code: &str) -> Gender {
    match code {
        "MALE" => Gender::Male,
        "FEMALE" => Gender::Female,
        "WILDCARD" => Gender::Wildcard,
        _ => Gender::None,
    }
}

fn pal_of(db: &Db, name: &str) -> PalIdx {
    db.pal_by_internal_name(name).expect("a real Pal")
}

fn passives(db: &Db, names: &[String]) -> Vec<PassiveRef> {
    names
        .iter()
        .map(|n| db.standard_passive_by_internal_name(n))
        .collect()
}

fn attacks(db: &Db, names: &[String]) -> Vec<AttackRef> {
    names
        .iter()
        .map(|n| db.attack_by_internal_name(n))
        .collect()
}

/// A random scenario. `small` keeps the search quick enough to run.
fn scenario(rng: &mut Rng, db: &Db, pools: &Pools, small: bool) -> Scenario {
    let common_passives = pools.passives.len() - 7;
    let target_pal = rng.pick(&pools.pals).clone();
    let target_gender = gender_code(rng, 3);
    let required = names(
        rng,
        &pools.passives,
        if small { 2 } else { 5 },
        common_passives,
    );
    let mut optional = names(rng, &pools.passives, 4, common_passives);
    if rng.chance(30) && !required.is_empty() {
        optional.push(required[0].clone());
    }
    // Mostly inheritable-or-not real attacks; unknown ones fail the target in both.
    let required_attacks = names(
        rng,
        &pools.attacks,
        if small { 1 } else { 3 },
        pools.attacks.len() - 2,
    );
    let (iv_hp, iv_attack, iv_defense) = (
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
    );

    let wild: Vec<String> = (0..rng.below(if small { 6 } else { 40 }))
        .map(|_| rng.pick(&pools.pals).clone())
        .collect();
    let banned: Vec<String> = (0..rng.below(5))
        .map(|_| rng.pick(&pools.pals).clone())
        .collect();
    let surgery = names(rng, &pools.passives, 6, common_passives);
    let (policy, policy_name) = *rng.pick(&POLICIES);
    let breeding_ticks = rng.range(1, 20) * 60 * 10_000_000;
    let massive_ticks = rng.range(1, 4) * 3600 * 10_000_000;
    let farms = rng.chance(50);
    let incubators = rng.chance(50);
    let steps = if small {
        rng.range(1, 3)
    } else {
        rng.range(-1, 9)
    } as i32;
    let iterations = if small {
        rng.range(1, 4)
    } else {
        rng.range(0, 25)
    } as i32;
    let max_wild = if small {
        rng.range(0, 1)
    } else {
        rng.range(-1, 4)
    } as i32;
    let input_extra = rng.range(-2, 6) as i32;
    let bred_extra = rng.range(-2, 6) as i32;
    let effort = rng.range(1, 10 * 24) * 3600 * 10_000_000;
    let threads = if small {
        1
    } else {
        *rng.pick(&[-2, 0, 1, 2, 3, 1000])
    };
    let gold = rng.range(-10, 2_000_000) as i32;
    let skip_surgery = rng.chance(50);
    let reversers = rng.chance(30);
    let train = rng.chance(70);

    let pal_count = rng.below(if small { 12 } else { 40 });
    let mut pal_json = Vec::new();
    let mut pals = Vec::new();
    for _ in 0..pal_count {
        let name = if small && rng.chance(50) {
            // Near the target, so small searches find something.
            target_pal.clone()
        } else {
            rng.pick(&pools.pals).clone()
        };
        let g = gender_code(rng, 10);
        let g = if g == "WILDCARD" { "MALE" } else { g };
        let p = names(rng, &pools.passives, 4, common_passives);
        let a = names(rng, &pools.attacks, 3, pools.attacks.len());
        let (location, location_name) = *rng.pick(&LOCATIONS);
        let owner = *rng.pick(&[None, Some("player-a"), Some("player-b")]);
        let level = rng.range(-3, 60) as i32;
        let ivs = [
            rng.range(0, 100) as i32,
            rng.range(0, 100) as i32,
            rng.range(0, 100) as i32,
        ];
        pal_json.push(json!({
            "pal": name, "gender": g, "passives": p, "attacks": a,
            "location": location_name, "owner": owner, "level": level,
            "ivHp": ivs[0], "ivShot": ivs[1], "ivDefense": ivs[2],
        }));
        pals.push(SourcePal {
            pal: pal_of(db, &name),
            gender: gender(g),
            passives: passives(db, &p),
            attacks: attacks(db, &a),
            location,
            owner: owner.map(str::to_owned),
            level,
            iv_hp: ivs[0],
            iv_attack: ivs[1],
            iv_defense: ivs[2],
        });
    }
    let interval = rng.range(0, 500) as u64;

    let json = json!({
        "target": {
            "pal": target_pal, "gender": target_gender,
            "requiredPassives": required, "optionalPassives": optional,
            "requiredAttacks": required_attacks,
            "ivHp": iv_hp, "ivAttack": iv_attack, "ivDefense": iv_defense,
        },
        "settings": {
            "breedingTimeTicks": breeding_ticks, "multipleBreedingFarms": farms,
            "massiveEggIncubationTimeTicks": massive_ticks, "multipleIncubators": incubators,
            "maxBreedingSteps": steps, "maxSolverIterations": iterations,
            "maxWildPals": max_wild, "allowedWildPals": wild, "bannedBredPals": banned,
            "maxInputIrrelevantPassives": input_extra, "maxBredIrrelevantPassives": bred_extra,
            "maxEffortTicks": effort, "maxThreads": threads, "maxSurgeryCost": gold,
            "surgeryPassives": surgery, "skipSurgeryPassivesDuringSearch": skip_surgery,
            "useGenderReversers": reversers, "specialCakePolicy": policy_name,
            "trainPals": train,
        },
        "pals": pal_json,
        "statusIntervalMs": interval,
    });

    Scenario {
        json,
        target: SearchTarget {
            pal: pal_of(db, &target_pal),
            gender: gender(target_gender),
            required_passives: passives(db, &required),
            optional_passives: passives(db, &optional),
            required_attacks: attacks(db, &required_attacks),
            iv_hp,
            iv_attack,
            iv_defense,
        },
        settings: SearchSettings {
            game_settings: GameSettings {
                breeding_time_ticks: breeding_ticks,
                multiple_breeding_farms: farms,
                massive_egg_incubation_time_ticks: massive_ticks,
                multiple_incubators: incubators,
            },
            max_breeding_steps: steps,
            max_solver_iterations: iterations,
            max_wild_pals: max_wild,
            allowed_wild_pals: wild.iter().map(|n| pal_of(db, n)).collect(),
            banned_bred_pals: banned.iter().map(|n| pal_of(db, n)).collect(),
            max_input_irrelevant_passives: input_extra,
            max_bred_irrelevant_passives: bred_extra,
            max_effort: Ticks(effort),
            max_threads: threads,
            max_surgery_cost: gold,
            surgery_passives: passives(db, &surgery),
            skip_surgery_passives_during_search: skip_surgery,
            use_gender_reversers: reversers,
            special_cake_policy: policy,
            train_pals: train,
        },
        pals: Some(pals),
        status_interval: Duration::from_millis(interval),
    }
}

/// C#'s answer for each scenario: its request, or its error.
fn csharp_requests(scenarios: &[Value], name: &str) -> Vec<Result<SolveRequest, String>> {
    let input = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-scenarios.json"));
    std::fs::write(&input, serde_json::to_vec(scenarios).unwrap()).unwrap();
    let out = parity_dump(
        &["solver-requests", input.to_str().unwrap()],
        &format!("{name}-requests.json"),
    );
    let all: Value = serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap();
    all.as_array()
        .expect("a list")
        .iter()
        .map(|entry| match entry.get("request") {
            Some(request) => Ok(serde_json::from_value(request.clone())
                .expect("C#'s request reads as a SolveRequest")),
            None => Err(entry["error"].as_str().unwrap_or("?").to_owned()),
        })
        .collect()
}

/// Compares one scenario's requests; returns C#'s when both built one.
fn compare(
    i: usize,
    rust: &Result<palcalc_solver::native::Prepared, String>,
    csharp: &Result<SolveRequest, String>,
) -> Option<SolveRequest> {
    match (rust, csharp) {
        (Ok(prepared), Ok(request)) => {
            let mut request = request.clone();
            // C# sends a handle for game data it loaded; Rust passes the data itself.
            request.game_data = 0;
            assert_eq!(
                prepared.request, request,
                "scenario {i}: the requests differ"
            );
            assert_eq!(prepared.sources.len(), request.owned_pals.len());
            Some(request)
        }
        (Err(_), Err(_)) => None,
        (Ok(_), Err(e)) => panic!("scenario {i}: C# failed ({e}), Rust didn't"),
        (Err(e), Ok(_)) => panic!("scenario {i}: Rust failed ({e}), C# didn't"),
    }
}

#[test]
fn requests_match_csharp() {
    if skip() {
        return;
    }
    let db = Db::embedded();
    let native = SolverData::new(db).unwrap();
    let pools = Pools::new(db);
    let mut rng = Rng(0x3A_5EED);
    // Every 10th is small enough to search.
    let scenarios: Vec<Scenario> = (0..300)
        .map(|i| scenario(&mut rng, db, &pools, i % 10 == 0))
        .collect();
    let csharp = csharp_requests(
        &scenarios.iter().map(|s| s.json.clone()).collect::<Vec<_>>(),
        "random",
    );
    assert_eq!(csharp.len(), scenarios.len());

    let csharp_data = csharp_game_data();
    let (mut same, mut both_failed, mut searched, mut paths) = (0, 0, 0, 0);
    for (i, (s, c)) in scenarios.iter().zip(&csharp).enumerate() {
        let rust = native.request(
            db,
            &s.target,
            &s.settings,
            s.pals.as_deref().unwrap(),
            s.status_interval,
        );
        let Some(request) = compare(i, &rust, c) else {
            both_failed += 1;
            continue;
        };
        same += 1;
        if i % 10 != 0 {
            continue;
        }
        // The search: from C#'s input (game data and request) and from Rust's.
        let prepared = rust.unwrap();
        let from_csharp = solve::solve_with(&csharp_data, &request, &Quiet);
        let from_rust = native.solve_with_response(&prepared, &Quiet);
        match (&from_csharp, &from_rust) {
            (Ok(response), Ok((solution, rust_response, _))) => {
                assert_eq!(response, rust_response, "scenario {i}: the searches differ");
                assert_eq!(
                    native.solve(&prepared, &Quiet).as_ref(),
                    Ok(solution),
                    "scenario {i}: solve and solve_with_response differ"
                );
                check_solution(&native, s.pals.as_deref().unwrap(), &prepared, solution);
                searched += 1;
                paths += solution.paths.len();
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "scenario {i}"),
            _ => panic!("scenario {i}: C#'s input gave {from_csharp:?}, Rust's {from_rust:?}"),
        }
    }
    eprintln!(
        "{same} requests match, {both_failed} fail in both; {searched} searched both ways \
         ({paths} paths)"
    );
    assert!(same >= 150 && both_failed >= 30, "too few of one kind");
    assert!(searched >= 20 && paths > 0, "too few searches");
}

/// The Rust-facing answer points at real entries: owned steps at the caller's Pals (never one
/// without a gender), parents and surgery inputs earlier in the list.
fn check_solution(
    native: &SolverData,
    pals: &[SourcePal],
    prepared: &palcalc_solver::native::Prepared,
    solution: &palcalc_solver::native::Solution,
) {
    let check_owned = |o: &OwnedStep| {
        let at = prepared
            .sources
            .iter()
            .position(|&s| s == o.source)
            .expect("an owned step is one of the Pals sent");
        assert_ne!(pals[o.source].gender, Gender::None);
        assert_eq!(
            native.pal_index(pals[o.source].pal),
            prepared.request.owned_pals[at].pal
        );
    };
    for (i, step) in solution.steps.iter().enumerate() {
        match &step.kind {
            StepKind::Owned(o) => check_owned(o),
            StepKind::CompositeOwned { male, female } => {
                check_owned(male);
                check_owned(female);
            }
            StepKind::Bred(b) => assert!(b.parent1 < i && b.parent2 < i),
            StepKind::Surgery { input, .. } => assert!(*input < i),
            StepKind::Wild { .. } => {}
        }
    }
    for &p in &solution.paths {
        assert!(p < solution.steps.len());
    }
}

/// palcalc-savegame's Pal as the solver reads it: a copy of `palcalc_app::source_pal`
/// (the app crate depends on this one, so this test keeps its own; change both together).
fn source_pal(p: &palcalc_savegame::PalInstance) -> SourcePal {
    use palcalc_savegame::LocationType as L;
    SourcePal {
        pal: p.pal,
        gender: p.gender,
        passives: p.passives.clone(),
        attacks: p.attacks.clone(),
        location: match p.location.location_type {
            L::PlayerParty => Location::PlayerParty,
            L::Palbox => Location::Palbox,
            L::Base => Location::Base,
            L::ViewingCage => Location::ViewingCage,
            L::Custom => Location::Custom,
            L::DimensionalPalStorage => Location::DimensionalPalStorage,
            L::GlobalPalStorage => Location::GlobalPalStorage,
        },
        owner: p.owner_player_id.clone(),
        level: p.level,
        iv_hp: p.iv_hp,
        iv_attack: p.iv_shot,
        iv_defense: p.iv_defense,
    }
}

/// World folders (with a whole `Level.sav`) under `root`, sorted, at most `max`.
fn world_folders(root: &Path, max: usize) -> Vec<PathBuf> {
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
    found.truncate(max);
    found
}

#[test]
fn real_worlds_match_csharp() {
    let Some(root) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    if skip() {
        return;
    }
    let db = Db::embedded();
    let native = SolverData::new(db).unwrap();
    let pools = Pools::new(db);
    let mut rng = Rng(0x5A_7E5);

    let mut scenarios = Vec::new();
    let mut world_pals = Vec::new();
    for folder in world_folders(Path::new(&root), 3) {
        let world = palcalc_savegame::load_world(&folder, db).expect("the world loads");
        let pals: Vec<SourcePal> = world.contents.pals.iter().map(source_pal).collect();
        for _ in 0..10 {
            let mut s = scenario(&mut rng, db, &pools, false);
            s.json.as_object_mut().unwrap().remove("pals");
            s.json["world"] = json!(folder.to_str().unwrap());
            s.pals = None;
            scenarios.push(s);
            world_pals.push(pals.clone());
        }
    }
    assert!(!scenarios.is_empty(), "no world folders under {root:?}");

    let csharp = csharp_requests(
        &scenarios.iter().map(|s| s.json.clone()).collect::<Vec<_>>(),
        "real",
    );
    let (mut same, mut pal_count) = (0, 0);
    for (i, ((s, c), pals)) in scenarios.iter().zip(&csharp).zip(&world_pals).enumerate() {
        let rust = native.request(db, &s.target, &s.settings, pals, s.status_interval);
        if let Some(request) = compare(i, &rust, c) {
            same += 1;
            pal_count += request.owned_pals.len();
        }
    }
    eprintln!(
        "{} real-world scenarios: {same} requests match ({pal_count} Pals), the rest fail in both",
        scenarios.len()
    );

    // A typical search on the first world, timed: Anubis with the world's most common
    // passive, using the app's starting settings (every core).
    let pals = &world_pals[0];
    let mut counts = std::collections::HashMap::new();
    for p in pals.iter().flat_map(|p| &p.passives) {
        if let PassiveRef::Known(i) = p {
            *counts.entry(*i).or_insert(0) += 1;
        }
    }
    let common = counts
        .into_iter()
        .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)));
    let target = SearchTarget {
        pal: pal_of(db, "Anubis"),
        gender: Gender::Wildcard,
        required_passives: common
            .map(|(i, _)| PassiveRef::Known(i))
            .into_iter()
            .collect(),
        optional_passives: Vec::new(),
        required_attacks: Vec::new(),
        iv_hp: 0,
        iv_attack: 0,
        iv_defense: 0,
    };
    let settings = SearchSettings {
        game_settings: GameSettings {
            breeding_time_ticks: 5 * 60 * 10_000_000,
            multiple_breeding_farms: false,
            massive_egg_incubation_time_ticks: 2 * 3600 * 10_000_000,
            multiple_incubators: true,
        },
        max_breeding_steps: 6,
        max_solver_iterations: 20,
        max_wild_pals: 0,
        allowed_wild_pals: Vec::new(),
        banned_bred_pals: Vec::new(),
        max_input_irrelevant_passives: 2,
        max_bred_irrelevant_passives: 1,
        max_effort: Ticks(7 * 24 * 3600 * 10_000_000),
        max_threads: 0,
        max_surgery_cost: 0,
        surgery_passives: Vec::new(),
        skip_surgery_passives_during_search: false,
        use_gender_reversers: false,
        special_cake_policy: SpecialCakePolicy::AttackInheritanceOnly,
        train_pals: true,
    };
    let prepared = native
        .request(db, &target, &settings, pals, Duration::from_millis(100))
        .expect("the request builds");
    let started = Instant::now();
    let solution = native.solve(&prepared, &Quiet).expect("the search runs");
    check_solution(&native, pals, &prepared, &solution);
    eprintln!(
        "Anubis with {} on {} Pals: {} paths in {:.1} s",
        target
            .required_passives
            .first()
            .map_or("no passives".to_owned(), |p| db.passive_ref_name(p)),
        prepared.request.owned_pals.len(),
        solution.paths.len(),
        started.elapsed().as_secs_f64()
    );
}
