# How C# and the Rust solver talk

Everything crosses as JSON text (UTF-8, NUL-terminated) through a few plain C functions. Rust code: `palcalc-solver-rs/src/lib.rs`, `game_data.rs`, `protocol.rs`. C# code: `PalCalc.Solver.Rust/`.

Both sides reject JSON fields they don't know, so a mismatch shows up as an error instead of a wrong answer. When you change a format here, change both sides and this file together.

## Functions

| Function | What it does |
|---|---|
| `pcs_version()` | Library version, e.g. `0.1.0`. Static: don't free it. |
| `pcs_load_game_data(json)` | Keeps game data in Rust. Replies `{"handle":N}`. |
| `pcs_unload_game_data(handle)` | Forgets that game data. 1 if it was loaded, else 0. |
| `pcs_solve(request, on_status, check_control, user)` | Runs one search and blocks until it ends. |
| `pcs_echo_json(json)` | Sends JSON back unchanged (bridge test). |
| `pcs_check_math(json)` | Test-only: evaluates single formulas so C# tests can compare them (see below). |
| `pcs_free_string(text)` | Frees any reply string above. |

Every reply string is an envelope: `{"ok":true,"value":...}` or `{"ok":false,"error":"readable message"}`. A Rust panic becomes an error reply, never a crash.

## Indexes

Game data is a set of lists. Everything else points into them by position (0-based):

- `pals[i]`, `passives[i]`, `attacks[i]`.
- C# builds the lists and keeps the index maps (`RustGameData`). Rust checks every index when the data is loaded and when a search starts.
- Owned Pals in a search are numbered by their position in the request's `ownedPals`. Results point back to them that way.

Genders are `"male"`, `"female"`, `"wildcard"` (either), and `"oppositeWildcard"` (search-only).

## Game data (`pcs_load_game_data`)

Sent once per game database and reused by every search (the breeding table alone is ~10 MB).

```json
{
  "mechanics": {
    "ivInheritanceWeights": [w0, w1, w2],
    "passiveInheritanceWeights": [[count, weight], ...],
    "passiveRandomWeights": [[count, weight], ...]
  },
  "pals": [
    { "internalName": "Anubis", "name": "Anubis",
      "attackLeveling": [[attackIndex, level], ...],
      "guaranteedPassives": [passiveIndex, ...],
      "minWildLevel": 1,
      "price": 4000, "isVariant": false, "eggSize": "huge",
      "maleProbability": 0.5, "femaleProbability": 0.5 }
  ],
  "passives": [ { "internalName": "MoveSpeed_up_2", "name": "Swift", "supportsSurgery": true, "surgeryCost": 10000, "effects": [] } ],
  "attacks":  [ { "internalName": "FireBall", "name": "Fire Ball", "canInherit": true } ],
  "breeding": [ { "parent1": 1, "parent1Gender": "wildcard", "parent2": 2, "parent2Gender": "wildcard", "child": 0 } ]
}
```

- `mechanics` holds the game's inheritance weights (C# `BreedingMechanics`); Rust derives the odds tables from them when the data loads.
- `minWildLevel` is `null` for Pals that can't be caught wild.
- `eggSize` is `"none"`, `"normal"`, `"large"`, or `"huge"`. `price` and `isVariant` set the catch time.
- `maleProbability` and `femaleProbability` are the chances of hatching each gender.
- `effects` lists passive effects the solver tracks, e.g. `"BreedSpeed"` (Philanthropist).
- Attacks or passives the C# database doesn't list are left out.
- Floats are written shortest-round-trip, so Rust reads back the same `f32` C# had.

## Search request (`pcs_solve`)

```json
{
  "gameData": 1,
  "target": {
    "pal": 0, "gender": "wildcard",
    "requiredPassives": [0], "optionalPassives": [1], "requiredAttacks": [],
    "ivHp": 0, "ivAttack": 0, "ivDefense": 0
  },
  "settings": {
    "gameSettings": { "breedingTimeTicks": 3000000000, "multipleBreedingFarms": false,
                      "massiveEggIncubationTimeTicks": 72000000000, "multipleIncubators": true },
    "maxBreedingSteps": 6, "maxSolverIterations": 20, "maxWildPals": 0,
    "allowedWildPals": [], "bannedBredPals": [],
    "maxInputIrrelevantPassives": 2, "maxBredIrrelevantPassives": 1,
    "maxEffortSeconds": 604800, "maxThreads": 0, "maxSurgeryCost": 0,
    "surgeryPassives": [], "skipSurgeryPassivesDuringSearch": false,
    "useGenderReversers": false, "specialCakePolicy": "attackInheritanceOnly", "trainPals": true
  },
  "ownedPals": [
    { "pal": 0, "gender": "male", "passives": [0, null], "activeSkills": [],
      "level": 12, "ivHp": 50, "ivAttack": 30, "ivDefense": 70 }
  ],
  "statusIntervalMs": 100
}
```

- Times are .NET ticks (100 ns), so they arrive exactly as C#'s `TimeSpan` holds them.
- The target is already normalized by C#: no duplicates, and optional passives exclude required ones. An IV of 0 means "any".
- In `ownedPals[].passives`, `null` is a passive the game data doesn't know. It can't match the target, but it still counts toward `maxInputIrrelevantPassives`.
- `specialCakePolicy` is `"never"`, `"attackInheritanceOnly"`, or `"attacksAndPassives"`.
- Settings mirror C# `BreedingSolverSettings`. Result pruning always uses the C# default policy.

## Progress and Pause/Cancel

`pcs_solve` takes two callbacks and a `user` pointer that it passes back unchanged:

- `on_status(user, *Status)` reports progress. Phase changes always report; otherwise at most once per `statusIntervalMs`. `Status` is a C struct (`#[repr(C)]` in `solve.rs`, `NativeStatus` in C#):

  | Field | Type | Meaning |
  |---|---|---|
  | `phase` | i32 | 0 Initializing, 1 Breeding, 2 Finalizing, 3 Finished |
  | `step_index` | i32 | Current breeding step |
  | `target_steps` | i32 | `maxSolverIterations` |
  | `is_paused` | i32 | 1 while paused |
  | `is_canceled` | i32 | 1 once canceled |
  | `reserved` | i32 | Always 0 (keeps the next fields aligned) |
  | `work_size` | i64 | Work items in this step |
  | `work_processed` | i64 | Done so far in this step |
  | `total_work_processed` | i64 | Done in the whole search |

- `check_control(user) -> i32` is asked between batches of work: 0 keep going, 1 pause, 2 cancel. While paused, Rust asks again every 10 ms.
- Callbacks run on the thread that called `pcs_solve` and must not throw. The C# side catches handler exceptions, cancels, and rethrows them after the call.

## Search reply

```json
{ "results": [ { "kind": "owned", "owned": 3 } ], "isCanceled": false }
```

A canceled search returns no results, like the C# solver.

Each result is a tree of nodes. C# rebuilds each node into the matching `IPalReference` type (`RustResultReader`):

| `kind` | Fields | C# type | Phase |
|---|---|---|---|
| `owned` | `owned`: index into `ownedPals` | `OwnedPalReference` | 2 |
| `compositeOwned` | `male`, `female`: owned indexes | `CompositeOwnedPalReference` | 3 (planned) |
| `wild` | `pal`, `randomPassives`, training levels | `WildPalReference` | 3 (planned) |
| `bred` | `pal`, `gender`, `parent1`, `parent2` (nodes), passives, IVs, probabilities, attack inheritance | `BredPalReference` | 3 (planned) |
| `surgery` | `input` (node), operations | `SurgeryTablePalReference` | 3 (planned) |

The planned rows are a sketch; their exact fields are settled when Phase 3 adds them.

## Formula checks (`pcs_check_math`, test-only)

The bridge tests (`MathParityTests`) use this to compare each ported formula with the C# original over thousands of inputs. The search never calls it.

```json
{ "gameData": 1, "gameSettings": { ... },
  "calls": [ { "fn": "passives", "parentCount": 3, "desiredCount": 2, "numFinal": 4 }, ... ] }
```

The reply is one value per call: a float's raw bits (`f32::to_bits`), a time in ticks, or an integer, and `null` where C# would reject the input. The call kinds are the `Call` enum in `math_check.rs`.

## Time and number details

Rust matches C# to the bit: `f32` math in the same order as C#, LINQ float sums added in `double`, and `TimeSpan` multiply/divide rounded half to even (`ticks.rs`). One difference: where .NET would throw because a time is too long for a `TimeSpan` (billions of eggs), Rust caps the time at the maximum. The C# solver's effort limit removes such paths before that point.

## What Phase 2's search does

It finds Pals the save already has that meet the target. It uses the same rules as the C# solver's `InitialPalBuilder` (extra-passive limit) and `PalSpecifier.IsSatisfiedBy`: species, gender, minimum IVs, required passives, and required attacks (learned, or learned by the Pal's current level). Level-up training and Gender Reverser variants of owned Pals come with the breeding search in Phase 3.
