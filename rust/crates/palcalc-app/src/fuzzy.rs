//! Fuzzy string scores, translated from FuzzySharp 2.0.2
//! (https://github.com/JakeBayer/FuzzySharp, MIT License, "Copyright (c) 2018"; its notice
//! is in rusty-palcalc's Licenses/THIRD-PARTY-NOTICES.txt), the library the original
//! PalCalc uses to find near matches. Only the
//! parts the original calls are here: `Ratio`, `PartialRatio`, `TokenSortRatio`,
//! `TokenSetRatio`, and `WeightedRatio`, each without FuzzySharp's preprocessing (the
//! original lowercases both strings itself).
//!
//! Strings are compared as UTF-16 code units and rounding is half-to-even, as in .NET, so
//! the scores are the same as FuzzySharp's. Tokens are sorted with
//! [`culture_compare`](crate::remembered::culture_compare), the .NET en-US order for
//! ASCII; words with other characters can sort differently, which only changes the token
//! scores when two words match up to such a character (the English passive text has
//! only two: a curly apostrophe).
//! `tests/passive_search_parity.rs` compares these scores with FuzzySharp itself.

use std::collections::HashSet;

use crate::remembered::culture_compare;

/// .NET `Math.Round`: halves go to the even neighbor.
fn round(x: f64) -> i32 {
    x.round_ties_even() as i32
}

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// FuzzySharp `Levenshtein.GetRatio`: how alike two strings are, 0 to 1, from the edit
/// distance where a replacement costs 2 (that is, insertions and deletions only).
fn ratio_of(a: &[u16], b: &[u16]) -> f64 {
    let sum = a.len() + b.len();
    let distance = sum - 2 * common_subsequence(a, b);
    if distance == 0 {
        1.0
    } else {
        (sum - distance) as f64 / sum as f64
    }
}

/// The length of the longest common subsequence.
fn common_subsequence(a: &[u16], b: &[u16]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for &x in a {
        let mut diagonal = 0;
        for (j, &y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y {
                diagonal + 1
            } else {
                above.max(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Replace,
    Insert,
    Delete,
}

#[derive(Debug, Clone, Copy)]
struct EditOp {
    kind: EditKind,
    source: usize,
    dest: usize,
}

/// FuzzySharp `Levenshtein.GetEditOps`: the edits that turn `c1` into `c2`, read back from
/// the cost matrix the same way, so ties pick the same edits.
fn edit_ops(c1: &[u16], c2: &[u16]) -> Vec<EditOp> {
    let (mut len1, mut len2) = (c1.len(), c2.len());
    let mut prefix = 0;
    while len1 > 0 && len2 > 0 && c1[prefix] == c2[prefix] {
        len1 -= 1;
        len2 -= 1;
        prefix += 1;
    }
    while len1 > 0 && len2 > 0 && c1[prefix + len1 - 1] == c2[prefix + len2 - 1] {
        len1 -= 1;
        len2 -= 1;
    }
    len1 += 1;
    len2 += 1;

    let mut matrix = vec![0usize; len1 * len2];
    for (i, cell) in matrix.iter_mut().enumerate().take(len2) {
        *cell = i;
    }
    for i in 1..len1 {
        matrix[len2 * i] = i;
    }
    for i in 1..len1 {
        let mut prev = (i - 1) * len2;
        let mut cell = i * len2;
        let end = cell + len2 - 1;
        let ch1 = c1[prefix + i - 1];
        let mut p2 = prefix;
        let mut x = i;
        cell += 1;
        while cell <= end {
            let mut c3 = matrix[prev] + usize::from(ch1 != c2[p2]);
            prev += 1;
            p2 += 1;
            x += 1;
            if x > c3 {
                x = c3;
            }
            c3 = matrix[prev] + 1;
            if x > c3 {
                x = c3;
            }
            matrix[cell] = x;
            cell += 1;
        }
    }

    // EditOpsFromCostMatrix.
    let mut pos = matrix[len1 * len2 - 1];
    let mut ops = vec![
        EditOp {
            kind: EditKind::Replace,
            source: 0,
            dest: 0,
        };
        pos
    ];
    let (mut i, mut j) = (len1 - 1, len2 - 1);
    let mut ptr = len1 * len2 - 1;
    let mut dir = 0i32;
    let at = |i: usize, j: usize| (i + prefix, j + prefix);
    while i > 0 || j > 0 {
        if i != 0
            && j != 0
            && matrix[ptr] == matrix[ptr - len2 - 1]
            && c1[prefix + i - 1] == c2[prefix + j - 1]
        {
            i -= 1;
            j -= 1;
            ptr -= len2 + 1;
            dir = 0;
            continue;
        }
        let mut push = |kind: EditKind, (source, dest): (usize, usize)| {
            pos -= 1;
            ops[pos] = EditOp { kind, source, dest };
        };
        if dir < 0 && j != 0 && matrix[ptr] == matrix[ptr - 1] + 1 {
            j -= 1;
            push(EditKind::Insert, at(i, j));
            ptr -= 1;
            continue;
        }
        if dir > 0 && i != 0 && matrix[ptr] == matrix[ptr - len2] + 1 {
            i -= 1;
            push(EditKind::Delete, at(i, j));
            ptr -= len2;
            continue;
        }
        if i != 0 && j != 0 && matrix[ptr] == matrix[ptr - len2 - 1] + 1 {
            i -= 1;
            j -= 1;
            push(EditKind::Replace, at(i, j));
            ptr -= len2 + 1;
            dir = 0;
            continue;
        }
        if dir == 0 && j != 0 && matrix[ptr] == matrix[ptr - 1] + 1 {
            j -= 1;
            push(EditKind::Insert, at(i, j));
            ptr -= 1;
            dir = -1;
            continue;
        }
        if dir == 0 && i != 0 && matrix[ptr] == matrix[ptr - len2] + 1 {
            i -= 1;
            push(EditKind::Delete, at(i, j));
            ptr -= len2;
            dir = 1;
            continue;
        }
        unreachable!("FuzzySharp: can't calculate edit op");
    }
    ops
}

/// FuzzySharp `Levenshtein.GetMatchingBlocks`: where runs of equal text start in each
/// string, as (source position, destination position), ending with (len1, len2).
fn matching_blocks(len1: usize, len2: usize, ops: &[EditOp]) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let (mut source, mut dest) = (0, 0);
    let mut o = 0;
    let mut left = ops.len();
    while left != 0 {
        if source < ops[o].source || dest < ops[o].dest {
            blocks.push((source, dest));
            source = ops[o].source;
            dest = ops[o].dest;
        }
        let kind = ops[o].kind;
        loop {
            match kind {
                EditKind::Replace => {
                    source += 1;
                    dest += 1;
                }
                EditKind::Delete => source += 1,
                EditKind::Insert => dest += 1,
            }
            left -= 1;
            o += 1;
            if !(left != 0 && ops[o].kind == kind && source == ops[o].source && dest == ops[o].dest)
            {
                break;
            }
        }
    }
    if source < len1 || dest < len2 {
        blocks.push((source, dest));
    }
    blocks.push((len1, len2));
    blocks
}

fn simple_ratio(a: &[u16], b: &[u16]) -> i32 {
    if a.is_empty() || b.is_empty() {
        0
    } else {
        round(100.0 * ratio_of(a, b))
    }
}

fn partial_units(a: &[u16], b: &[u16]) -> i32 {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let (shorter, longer) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let blocks = matching_blocks(shorter.len(), longer.len(), &edit_ops(shorter, longer));
    let mut best = 0.0f64;
    for (source, dest) in blocks {
        let start = dest.saturating_sub(source);
        let end = (start + shorter.len()).min(longer.len());
        let ratio = ratio_of(shorter, &longer[start..end]);
        if ratio > 0.995 {
            return 100;
        }
        best = best.max(ratio);
    }
    round(100.0 * best)
}

/// FuzzySharp `Fuzz.Ratio`.
pub fn ratio(a: &str, b: &str) -> i32 {
    simple_ratio(&units(a), &units(b))
}

/// FuzzySharp `Fuzz.PartialRatio`: the best match of the shorter string against a piece of
/// the longer one.
pub fn partial_ratio(a: &str, b: &str) -> i32 {
    partial_units(&units(a), &units(b))
}

/// Words split on whitespace, empty ones dropped.
fn tokens(s: &str) -> Vec<&str> {
    s.split(char::is_whitespace)
        .filter(|t| !t.is_empty())
        .collect()
}

/// .NET `OrderBy(s => s)`: a stable sort in culture order.
fn sorted_join(mut words: Vec<&str>) -> String {
    words.sort_by(|a, b| culture_compare(a, b));
    words.join(" ")
}

/// FuzzySharp `Fuzz.TokenSortRatio`: the ratio after sorting each string's words.
pub fn token_sort_ratio(a: &str, b: &str) -> i32 {
    ratio(&sorted_join(tokens(a)), &sorted_join(tokens(b)))
}

/// Each word once, in the order it first appears (a .NET `HashSet`'s order).
fn unique(words: Vec<&str>) -> Vec<&str> {
    let mut seen = HashSet::new();
    words.into_iter().filter(|w| seen.insert(*w)).collect()
}

/// FuzzySharp `Fuzz.TokenSetRatio`: compares the shared words, and the shared words plus
/// each string's own.
pub fn token_set_ratio(a: &str, b: &str) -> i32 {
    let words1 = unique(tokens(a));
    let words2 = unique(tokens(b));
    let set1: HashSet<&str> = words1.iter().copied().collect();
    let set2: HashSet<&str> = words2.iter().copied().collect();
    let shared = sorted_join(
        words1
            .iter()
            .copied()
            .filter(|w| set2.contains(w))
            .collect(),
    );
    let only1 = sorted_join(
        words1
            .iter()
            .copied()
            .filter(|w| !set2.contains(w))
            .collect(),
    );
    let only2 = sorted_join(
        words2
            .iter()
            .copied()
            .filter(|w| !set1.contains(w))
            .collect(),
    );
    let with1 = format!("{shared} {only1}").trim().to_owned();
    let with2 = format!("{shared} {only2}").trim().to_owned();
    let shared = shared.trim();
    ratio(shared, &with1)
        .max(ratio(shared, &with2))
        .max(ratio(&with1, &with2))
}

/// FuzzySharp `Fuzz.WeightedRatio`: the best of the other scores, with the partial ones
/// counted less and only when one string is much longer.
pub fn weighted_ratio(a: &str, b: &str) -> i32 {
    let (len1, len2) = (units(a).len(), units(b).len());
    if len1 == 0 || len2 == 0 {
        return 0;
    }
    const UNBASE_SCALE: f64 = 0.95;
    let base = f64::from(ratio(a, b));
    let len_ratio = len1.max(len2) as f64 / len1.min(len2) as f64;
    let partial_scale = if len_ratio > 8.0 { 0.6 } else { 0.90 };
    let best = if len_ratio >= 1.5 {
        let partial = f64::from(partial_ratio(a, b)) * partial_scale;
        let sort = f64::from(token_sort_ratio(a, b)) * UNBASE_SCALE * partial_scale;
        let set = f64::from(token_set_ratio(a, b)) * UNBASE_SCALE * partial_scale;
        base.max(partial).max(sort).max(set)
    } else {
        let sort = f64::from(token_sort_ratio(a, b)) * UNBASE_SCALE;
        let set = f64::from(token_set_ratio(a, b)) * UNBASE_SCALE;
        base.max(sort).max(set)
    };
    round(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_scores() {
        assert_eq!(ratio("this is a test", "this is a test!"), 97);
        assert_eq!(partial_ratio("this is a test", "this is a test!"), 100);
        assert_eq!(
            token_sort_ratio("fuzzy wuzzy was a bear", "wuzzy fuzzy was a bear"),
            100
        );
        assert_eq!(
            token_set_ratio("fuzzy was a bear", "fuzzy fuzzy was a bear"),
            100
        );
        assert_eq!(weighted_ratio("", "abc"), 0);
        assert_eq!(weighted_ratio("abc", "abc"), 100);
    }
}
