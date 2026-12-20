//! Picks the best few of several equivalent breeding paths: C# `ResultPruningPolicy.Default`
//! and its rules (`PalCalc.Solver/ResultPruning`), applied in the same order.
//!
//! Some C# rules first sort by hash code (`ForceDeterministic`), which changes every
//! time the program starts. Rust sorts by creation order instead, so it always picks the
//! same paths.

use std::collections::HashMap;

use crate::protocol::Location;
use crate::search::{Kind, NodeId, Search, distinct, total_max_iv};

/// C# `DefaultCandidateSelectionPolicy.SelectRetainedAlternatives` without attacks or cakes.
pub fn select_retained(search: &Search, ids: &[NodeId]) -> Vec<NodeId> {
    let candidates = distinct(ids.iter().copied());
    if candidates.is_empty() {
        return candidates;
    }
    let refs: HashMap<NodeId, Vec<NodeId>> = candidates
        .iter()
        .map(|&id| (id, all_references(search, id)))
        .collect();
    let node = |id: NodeId| search.node(id);

    // Effort-optimizing rules.
    let mut r = sorted(candidates);
    r = min_group(r, |id| node(id).effort);
    r = min_group(r, |id| node(id).steps);
    r = optimal_ivs(search, r);
    r = min_group(r, |id| node(id).gold);
    r = min_group(r, |id| training_of(search, &refs[&id]));
    r = min_group(r, |id| node(id).wild);
    // Preference rules.
    r = min_group(r, |id| location_score(search, &refs[&id]));
    r = min_group(r, |id| {
        let observed = &refs[&id];
        observed.len() - distinct(observed.iter().copied()).len()
    });
    r = min_group(r, |id| referenced_players(search, &refs[&id]));
    // Cut-off.
    r = varied(search, &refs, sorted(r), 0.1);
    r.truncate(3);
    r
}

/// Stands in for C#'s sort by hash code.
fn sorted(mut ids: Vec<NodeId>) -> Vec<NodeId> {
    ids.sort_unstable();
    ids
}

/// C# `ResultPruningRule.MinGroupOf`: every entry tied for the lowest value, in order.
fn min_group<T: Ord>(ids: Vec<NodeId>, value: impl Fn(NodeId) -> T) -> Vec<NodeId> {
    let mut best: Option<T> = None;
    let mut out = Vec::new();
    for id in ids {
        let v = value(id);
        match &best {
            Some(b) if v > *b => {}
            Some(b) if v == *b => out.push(id),
            _ => {
                out.clear();
                out.push(id);
                best = Some(v);
            }
        }
    }
    out
}

/// C# `SolverExtensions.AllReferences`: the Pal itself, then each parent's tree (for
/// surgery, the Pal operated on).
fn all_references(search: &Search, id: NodeId) -> Vec<NodeId> {
    let mut out = vec![id];
    match search.node(id).kind {
        Kind::Bred {
            parent1, parent2, ..
        } => {
            out.extend(all_references(search, parent1));
            out.extend(all_references(search, parent2));
        }
        Kind::Surgery { input, .. } => out.extend(all_references(search, input)),
        _ => {}
    }
    out
}

/// C# `OptimalIVsPruning` with a 10-point allowance per stat.
fn optimal_ivs(search: &Search, ids: Vec<NodeId>) -> Vec<NodeId> {
    let total = |id: NodeId| i64::from(total_max_iv(&search.node(id).ivs));
    let Some(best) = ids.iter().map(|&id| total(id)).max() else {
        return ids;
    };
    let threshold = best - 10 * 3;
    ids.into_iter()
        .filter(|&id| total(id) >= threshold)
        .collect()
}

/// C# `MinimumLevelingPruning.TrainingOf`: how many Pals need leveling, and by how much.
fn training_of(search: &Search, refs: &[NodeId]) -> (usize, i64) {
    let trained: Vec<_> = distinct(refs.iter().copied())
        .into_iter()
        .filter_map(|id| search.node(id).training())
        .collect();
    let levels = trained
        .iter()
        .map(|t| i64::from(t.to) - i64::from(t.from))
        .sum();
    (trained.len(), levels)
}

/// C# `PreferredLocationPruning.LocationOrderingOf`.
fn location_order(location: Location) -> i32 {
    match location {
        Location::Palbox => 0,
        Location::DimensionalPalStorage => 1,
        Location::Base | Location::ViewingCage => 100,
        Location::PlayerParty => 10_000,
        Location::GlobalPalStorage => 1_000_000,
        Location::Custom => 100_000_000,
    }
}

/// C# `PreferredLocationPruning`: lower when the owned Pals are easier to get to.
/// C# adds in `int` without overflow checks, so this wraps the same way.
fn location_score(search: &Search, refs: &[NodeId]) -> i32 {
    let owned = &search.request().owned_pals;
    let location_of = |id: NodeId| match search.node(id).kind {
        Kind::Owned { owned: i, .. } => Some(owned[i].location),
        _ => None,
    };
    let mut score = 0i32;
    for &id in refs {
        match search.node(id).kind {
            Kind::Owned { owned: i, .. } => {
                score = score.wrapping_add(location_order(owned[i].location));
            }
            Kind::Composite { male, female } => {
                let (m, f) = (location_of(male), location_of(female));
                if let Some(m) = m {
                    score = score.wrapping_add(location_order(m));
                }
                if let Some(f) = f
                    && Some(f) != m
                {
                    score = score.wrapping_add(location_order(f));
                }
            }
            _ => {}
        }
    }
    score
}

/// C# `MinimumReferencedPlayersPruning`: how many players' Pals the path borrows.
fn referenced_players(search: &Search, refs: &[NodeId]) -> usize {
    let owned = &search.request().owned_pals;
    let mut players: Vec<&str> = Vec::new();
    let mut add = |id: NodeId| {
        if let Kind::Owned { owned: i, .. } = search.node(id).kind {
            let owner = owned[i].owner.as_str();
            if !players.contains(&owner) {
                players.push(owner);
            }
        }
    };
    for &id in refs {
        match search.node(id).kind {
            Kind::Owned { .. } => add(id),
            Kind::Composite { male, female } => {
                add(male);
                add(female);
            }
            _ => {}
        }
    }
    players.len()
}

/// C# `VariedResultsPruning`: drops paths that use nearly the same Pals as one already kept.
fn varied(
    search: &Search,
    refs: &HashMap<NodeId, Vec<NodeId>>,
    ids: Vec<NodeId>,
    max_similarity: f32,
) -> Vec<NodeId> {
    // Species counts per path, in first-seen order (C# Dictionary insertion order).
    let counts_of = |id: NodeId| {
        let mut counts: Vec<(u32, i32)> = Vec::new();
        for &r in &refs[&id] {
            let pal = search.node(r).pal;
            match counts.iter_mut().find(|(p, _)| *p == pal) {
                Some((_, c)) => *c += 1,
                None => counts.push((pal, 1)),
            }
        }
        counts
    };
    let occurrences: HashMap<NodeId, Vec<(u32, i32)>> =
        ids.iter().map(|&id| (id, counts_of(id))).collect();
    let count_in = |id: NodeId, pal: u32| {
        occurrences[&id]
            .iter()
            .find(|(p, _)| *p == pal)
            .map_or(0, |(_, c)| *c)
    };

    let mut totals: Vec<(u32, i32)> = Vec::new();
    for id in &ids {
        for &(pal, c) in &occurrences[id] {
            match totals.iter_mut().find(|(p, _)| *p == pal) {
                Some((_, t)) => *t += c,
                None => totals.push((pal, c)),
            }
        }
    }
    // Stable, most-used species first (LINQ OrderByDescending).
    totals.sort_by_key(|t| std::cmp::Reverse(t.1));

    // The path that shares the most of the most-used species.
    let mut common = ids.clone();
    for &(pal, _) in &totals {
        let mut by_count: Vec<(i32, Vec<NodeId>)> = Vec::new();
        for &id in &common {
            let c = count_in(id, pal);
            match by_count.iter_mut().find(|(k, _)| *k == c) {
                Some((_, g)) => g.push(id),
                None => by_count.push((c, vec![id])),
            }
        }
        by_count.sort_by_key(|g| std::cmp::Reverse(g.0));
        let next: Vec<NodeId> = by_count.into_iter().flat_map(|(_, g)| g).collect();
        if !next.is_empty() {
            common = next;
        }
        if common.len() == 1 {
            break;
        }
    }
    let Some(&first) = common.first() else {
        return Vec::new();
    };

    let mut kept = vec![first];
    for &id in &ids {
        if kept.contains(&id) {
            continue;
        }
        let mine = &occurrences[&id];
        let total: i32 = mine.iter().map(|(_, c)| c).sum();
        let lowest_difference = kept
            .iter()
            .map(|&other| {
                let difference: i32 = mine
                    .iter()
                    .map(|&(pal, c)| (c - count_in(other, pal)).abs())
                    .sum();
                difference as f32 / total as f32
            })
            .fold(f32::INFINITY, f32::min);
        if 1.0 - lowest_difference < max_similarity {
            kept.push(id);
        }
    }
    kept
}
