//! Surgery: C# `SolverRunContext.TargetDuringBreeding`, `SurgeryFinalistAccumulator`,
//! `ResultPostProcessor.ApplySurgery`, and `SurgeryTablePalReference`.
//!
//! The surgery table adds or swaps passives for gold, instantly. The search breeds as
//! usual (with "skip surgery passives during search", without the passives surgery will
//! add), keeping aside every Pal that would meet the target after surgery. Once breeding
//! is done, the kept Pals and the frontier's target Pals get every useful surgery within
//! the gold limit, and those that now meet the target become results.
//!
//! No Pal costs gold until then, so the search itself never compares gold.

use super::*;

/// One surgery-table operation (C# `ISurgeryOperation`). `slot` is where the passive
/// taken off sits in the first Pal's actual passives (C# `Input.ActualPassives`); surgery
/// only ever takes off passives the Pal was born with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SurgeryOp {
    Add(u32),
    Replace { slot: u8, add: u32 },
}

impl SurgeryOp {
    pub fn added(self) -> u32 {
        match self {
            SurgeryOp::Add(p) | SurgeryOp::Replace { add: p, .. } => p,
        }
    }
}

/// A Pal's actual passives, each with its place in the first Pal's list (`None` for one
/// surgery added). In C#'s order: a swapped passive's slot goes, the new one goes last.
type Tracked = Vec<(Passive, Option<u8>)>;

/// What surgery may do for this target.
pub struct Plan {
    /// Wanted passives surgery may add, in the target's order (required, then optional).
    desired: Vec<u32>,
    /// Those of them the target requires.
    required: Vec<u32>,
}

impl Plan {
    /// `None` unless the target wants a passive that supports surgery and is allowed for it
    /// (C# `SurgeryFinalistAccumulator.Create`, `ApplySurgery`).
    pub fn new(
        request: &SolveRequest,
        data: &GameData,
        required: &[u32],
        optional: &[u32],
    ) -> Option<Plan> {
        let desired: Vec<u32> = required
            .iter()
            .chain(optional)
            .copied()
            .filter(|&p| allowed(request, data, p))
            .collect();
        if desired.is_empty() {
            return None;
        }
        let required = required
            .iter()
            .copied()
            .filter(|p| desired.contains(p))
            .collect();
        Some(Plan { desired, required })
    }

    /// C# `SurgeryFinalistAccumulator.TryRetain`: meets the target except for passives
    /// surgery can add, lacks at least one of those, and the required ones fit the gold
    /// limit. A wrong gender is fine only if a Gender Reverser can fix it.
    #[allow(clippy::too_many_arguments)]
    pub fn is_finalist(
        &self,
        search: &Search,
        pal: u32,
        gender: Gender,
        ivs: &IvSet,
        effective: &[Passive],
        attacks: AttackProfile,
        gold: i32,
    ) -> bool {
        let target = &search.request.target;
        let has = |p: u32| effective.contains(&Passive::Known(p));
        if pal != target.pal
            || (search.attacks.active() && !attacks::contains(attacks, search.attacks.full_mask))
            || !search.meets_ivs(ivs)
            || !search
                .required
                .iter()
                .all(|&r| self.desired.contains(&r) || has(r))
        {
            return false;
        }
        if target.gender != Gender::Wildcard
            && gender != Gender::Wildcard
            && gender != target.gender
            && !search.reversers
        {
            return false;
        }
        if self.desired.iter().all(|&p| has(p)) {
            return false;
        }
        let max = i64::from(search.request.settings.max_surgery_cost);
        let mut total = i64::from(gold);
        for &p in &self.required {
            if !has(p) {
                total += i64::from(search.data.passives[p as usize].surgery_cost);
                if total > max {
                    return false;
                }
            }
        }
        true
    }
}

/// Wanted passive `p` supports surgery and the settings allow it.
fn allowed(request: &SolveRequest, data: &GameData, p: u32) -> bool {
    data.passives[p as usize].supports_surgery && request.settings.surgery_passives.contains(&p)
}

/// C# `SolverRunContext.TargetDuringBreeding`: with "skip surgery passives during search",
/// required passives surgery can add aren't bred for, if surgery can afford them all.
/// Passives with effects the solver tracks (faster breeding) are still bred for.
pub fn breeding_required(request: &SolveRequest, data: &GameData, required: &[u32]) -> Vec<u32> {
    if !request.settings.skip_surgery_passives_during_search {
        return required.to_vec();
    }
    let selected: Vec<u32> = required
        .iter()
        .copied()
        .filter(|&p| allowed(request, data, p))
        .collect();
    let cost: i64 = selected
        .iter()
        .map(|&p| i64::from(data.passives[p as usize].surgery_cost))
        .sum();
    if selected.is_empty() || cost > i64::from(request.settings.max_surgery_cost) {
        return required.to_vec();
    }
    required
        .iter()
        .copied()
        .filter(|p| !selected.contains(p) || !data.passives[*p as usize].effects.is_empty())
        .collect()
}

/// C# `Combinations`: every subset of `items` up to `max` items, smallest first, each size
/// in index order.
fn combinations(items: &[u32], max: usize) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    for size in 0..=max.min(items.len()) {
        let mut indices: Vec<usize> = (0..size).collect();
        loop {
            out.push(indices.iter().map(|&i| items[i]).collect());
            if size == 0 {
                break;
            }
            let mut k = size;
            while k > 0 && indices[k - 1] == items.len() - size + k - 1 {
                k -= 1;
            }
            if k == 0 {
                break;
            }
            indices[k - 1] += 1;
            for j in k..size {
                indices[j] = indices[j - 1] + 1;
            }
        }
    }
    out
}

impl Search<'_> {
    /// C# `PalSpecifier`'s IV check.
    pub(super) fn meets_ivs(&self, ivs: &IvSet) -> bool {
        let t = &self.request.target;
        let ok = |min: i32, v: IvValue| min == 0 || v.min >= min;
        ok(t.iv_hp, ivs.hp) && ok(t.iv_attack, ivs.attack) && ok(t.iv_defense, ivs.defense)
    }

    /// Keeps `id` for surgery at the end if it would meet the target after surgery.
    pub(super) fn retain_finalist(&mut self, id: NodeId) {
        let Some(plan) = &self.surgery else { return };
        let n = self.arena.get(id);
        if plan.is_finalist(
            self,
            n.pal,
            n.gender,
            &n.ivs,
            &n.effective,
            n.attacks,
            n.gold,
        ) && self.finalist_seen.insert(id)
        {
            self.finalists.push(id);
        }
    }

    /// C# `ResultPostProcessor.ApplySurgery`: surgery on the frontier's target Pals and the
    /// kept finalists; those that now meet the target become results. (C# also merges them
    /// into the frontier, but nothing reads the frontier after this.)
    pub(super) fn apply_surgery(&mut self) {
        if self.surgery.is_none() {
            return;
        }
        let mut sources = self.frontier.all();
        sources.extend(self.finalists.iter().copied());
        let target = self.request.target.pal;
        let mut made = Vec::new();
        for id in distinct(sources) {
            let n = self.arena.get(id);
            if n.pal != target {
                continue;
            }
            // A pair's copies each get surgery; the pair itself can't.
            if let Kind::Composite { male, female } = n.kind {
                made.extend(self.expand_surgery(male, false));
                made.extend(self.expand_surgery(female, false));
            } else {
                made.extend(self.expand_surgery(id, true));
            }
        }
        self.observe(&made);
    }

    /// C# `ExpandSurgeryCandidates`: the Pal with the required passives surgery can add,
    /// then with each affordable set of optional ones. `keep_unchanged`: include results
    /// with no surgery.
    fn expand_surgery(&mut self, id: NodeId, keep_unchanged: bool) -> Vec<NodeId> {
        if self.arena.get(id).effective.len() >= MAX_PASSIVES
            && self.removable(id, false).is_empty()
        {
            return Vec::new();
        }
        let with_required = self.add_required(id);
        self.add_optional(with_required)
            .into_iter()
            .filter(|&r| keep_unchanged || self.new_ops(r) > 0)
            .collect()
    }

    /// Operations a surgery Pal adds to the Pal it was built on (0 for other Pals).
    fn new_ops(&self, id: NodeId) -> usize {
        match &self.arena.get(id).kind {
            Kind::Surgery { base, ops, .. } => ops.len() - self.all_ops(*base).len(),
            _ => 0,
        }
    }

    fn all_ops(&self, id: NodeId) -> &[SurgeryOp] {
        match &self.arena.get(id).kind {
            Kind::Surgery { ops, .. } => ops,
            _ => &[],
        }
    }

    /// C# `AddRequiredPassives`: unchanged if nothing's missing or it costs too much.
    fn add_required(&mut self, id: NodeId) -> NodeId {
        let plan = self.surgery.as_ref().expect("surgery is on");
        let n = self.arena.get(id);
        let missing: Vec<u32> = plan
            .required
            .iter()
            .copied()
            .filter(|&p| !n.effective.contains(&Passive::Known(p)))
            .collect();
        let cost: i64 = missing.iter().map(|&p| self.surgery_cost(p)).sum();
        if missing.is_empty()
            || cost + i64::from(n.gold) > i64::from(self.request.settings.max_surgery_cost)
        {
            return id;
        }
        let ops = self.plan_ops(id, &missing, false);
        self.surgery_node(id, ops)
    }

    /// C# `AddOptionalPassives`: the Pal itself, then the Pal with each affordable set of
    /// missing optional passives that fits.
    fn add_optional(&mut self, id: NodeId) -> Vec<NodeId> {
        let plan = self.surgery.as_ref().expect("surgery is on");
        let n = self.arena.get(id);
        let missing: Vec<u32> = plan
            .desired
            .iter()
            .copied()
            .filter(|p| self.optional.contains(p) && !n.effective.contains(&Passive::Known(*p)))
            .collect();
        // Slots already holding a wanted passive.
        let used = n
            .actual
            .iter()
            .filter(|p| match p {
                Passive::Known(i) => self.required.contains(i) || self.optional.contains(i),
                _ => false,
            })
            .count();
        let addable = MAX_PASSIVES.saturating_sub(used);
        let max = i64::from(self.request.settings.max_surgery_cost);
        let gold = i64::from(n.gold);

        let mut results = vec![id];
        for passives in combinations(&missing, addable) {
            let cost: i64 = passives.iter().map(|&p| self.surgery_cost(p)).sum();
            if passives.is_empty() || gold + cost > max {
                continue;
            }
            let ops = self.plan_ops(id, &passives, true);
            results.push(self.surgery_node(id, ops));
        }
        results
    }

    fn surgery_cost(&self, p: u32) -> i64 {
        i64::from(self.data.passives[p as usize].surgery_cost)
    }

    /// The operations adding `passives` to Pal `id`: into empty slots first, then over the
    /// passives it can lose (C# `AddRequiredPassives`/`AddOptionalPassives` loops). A passive
    /// with no room left is skipped, as in C#.
    fn plan_ops(&self, id: NodeId, passives: &[u32], keep_optional: bool) -> Vec<SurgeryOp> {
        let mut removable = self.removable(id, keep_optional).into_iter();
        let mut count = self.tracked(id).len();
        let mut ops = Vec::new();
        for &p in passives {
            if count < MAX_PASSIVES {
                count += 1;
                ops.push(SurgeryOp::Add(p));
            } else if let Some(slot) = removable.next() {
                ops.push(SurgeryOp::Replace { slot, add: p });
            }
        }
        ops
    }

    /// C# `RemovablePassives`: the slots surgery may swap out, random passives first, then
    /// unwanted ones, then optional ones (left out with `keep_optional`). Never required ones.
    fn removable(&self, id: NodeId, keep_optional: bool) -> Vec<u8> {
        let rank = |p: Passive| match p {
            Passive::Random => 1,
            Passive::Known(i) if self.optional.contains(&i) => 3,
            _ => 2,
        };
        let mut slots: Vec<(i32, u8)> = self
            .tracked(id)
            .into_iter()
            .filter(|&(p, _)| !matches!(p, Passive::Known(i) if self.required.contains(&i)))
            // A passive surgery added is wanted (required or optional), so it's never taken off.
            .filter_map(|(p, slot)| Some((rank(p), slot?)))
            .filter(|&(rank, _)| !keep_optional || rank != 3)
            .collect();
        // Stable, like LINQ `OrderBy`.
        slots.sort_by_key(|&(rank, _)| rank);
        slots.into_iter().map(|(_, slot)| slot).collect()
    }

    /// The Pal's actual passives with their slots in the first Pal's list.
    fn tracked(&self, id: NodeId) -> Tracked {
        match &self.arena.get(id).kind {
            Kind::Surgery { input, ops, .. } => self.applied(*input, ops).1,
            _ => slots_of(&self.arena.get(id).actual),
        }
    }

    /// The effective and actual passives of `input` after `ops` (C#
    /// `SurgeryTablePalReference`'s constructor).
    fn applied(&self, input: NodeId, ops: &[SurgeryOp]) -> (Vec<Passive>, Tracked) {
        let n = self.arena.get(input);
        let mut effective = n.effective.clone();
        let mut actual = slots_of(&n.actual);
        for &op in ops {
            if let SurgeryOp::Replace { slot, .. } = op {
                let removed = n.actual[slot as usize];
                // C# removes it by name, or else the first random passive.
                let e = effective
                    .iter()
                    .position(|q| q.same(removed))
                    .or_else(|| effective.iter().position(|&q| q == Passive::Random));
                if let Some(e) = e {
                    effective.remove(e);
                }
                if let Some(a) = actual.iter().position(|&(_, s)| s == Some(slot)) {
                    actual.remove(a);
                }
            }
            let added = Passive::Known(op.added());
            effective.push(added);
            actual.push((added, None));
        }
        (effective, actual)
    }

    /// C# `new SurgeryTablePalReference(base, ops)`. Surgery on a surgery Pal becomes one
    /// surgery on the first Pal with both sets of operations. Gold is the first Pal's plus
    /// every operation's, so each operation is paid for once (upstream #264). `base` is
    /// kept so C# rebuilds exactly this Pal.
    pub(super) fn surgery_node(&mut self, base: NodeId, new_ops: Vec<SurgeryOp>) -> NodeId {
        let b = self.arena.get(base);
        let (input, mut ops) = match &b.kind {
            Kind::Surgery { input, ops, .. } => (*input, ops.clone()),
            _ => (base, Vec::new()),
        };
        ops.extend(new_ops);
        // C# adds in `int` without overflow checks.
        let start = self.arena.get(input).gold;
        let gold = ops.iter().fold(start, |g, op| {
            g.wrapping_add(self.data.passives[op.added() as usize].surgery_cost)
        });
        let (effective, actual) = self.applied(input, &ops);
        let n = self.arena.get(input);
        let node = Node {
            pal: n.pal,
            gender: n.gender,
            kind: Kind::Surgery { input, base, ops },
            time_factor: self.time_factor(&effective),
            effective,
            actual: actual.into_iter().map(|(p, _)| p).collect(),
            ivs: n.ivs,
            self_effort: n.self_effort,
            effort: n.effort,
            steps: n.steps,
            wild: n.wild,
            attacks: n.attacks,
            base_cakes: n.base_cakes,
            expected_cakes: n.expected_cakes,
            levels: n.levels,
            gold,
            variants: [None; 4],
        };
        self.arena.add(node)
    }

    /// C# `SurgeryTablePalReference.WithGuaranteedGender`: the same surgery on the first
    /// Pal with that gender. If that Pal has fewer passives, swaps become additions.
    pub(super) fn surgery_with_gender(
        &mut self,
        id: NodeId,
        gender: Gender,
    ) -> Result<NodeId, String> {
        let Kind::Surgery { input, ref ops, .. } = self.arena.get(id).kind else {
            unreachable!("only for surgery Pals");
        };
        let mut ops = ops.clone();
        self.ensure_variants(input);
        let gendered = self.with_gender(input, gender)?;
        let mut left = self
            .arena
            .get(input)
            .effective
            .len()
            .saturating_sub(self.arena.get(gendered).effective.len());
        for op in &mut ops {
            if let SurgeryOp::Replace { add, .. } = *op
                && left > 0
            {
                *op = SurgeryOp::Add(add);
                left -= 1;
            }
        }
        Ok(self.surgery_node(gendered, ops))
    }

    /// The operations a surgery Pal adds to the Pal it was built on, with each swapped
    /// passive's place in that Pal's actual passives (for the reply).
    pub fn surgery_ops_on_base(&self, id: NodeId) -> (NodeId, Vec<(Option<usize>, u32)>) {
        let Kind::Surgery { base, ref ops, .. } = self.arena.get(id).kind else {
            unreachable!("only for surgery Pals");
        };
        let base_actual = self.tracked(base);
        let new = &ops[self.all_ops(base).len()..];
        let ops = new
            .iter()
            .map(|&op| match op {
                SurgeryOp::Add(p) => (None, p),
                SurgeryOp::Replace { slot, add } => {
                    (base_actual.iter().position(|&(_, s)| s == Some(slot)), add)
                }
            })
            .collect();
        (base, ops)
    }
}

fn slots_of(passives: &[Passive]) -> Tracked {
    passives
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, Some(i as u8)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidates::owned_candidate;
    use crate::game_data::tests::sample_json;
    use crate::solve::tests::{ANY_ANUBIS, owned, request};

    /// Upstream's `NestedSurgery_CountsEachOperationOnce`: surgery on a surgery Pal costs
    /// the same as doing every operation at once.
    #[test]
    fn nested_surgery_counts_each_operation_once() {
        let data = GameData::from_json(&sample_json()).unwrap();
        let req = request(
            0,
            ANY_ANUBIS,
            &format!("[{}]", owned(0, "male", "[]", 1, (0, 0, 0))),
        );
        let mut search = Search::new(&req, &data);
        let pal = search.owned_node(&owned_candidate(&req, &data, 0));
        // Swift costs 10,000 gold and Legend nothing, in the sample data.
        let (swift, legend) = (SurgeryOp::Add(0), SurgeryOp::Add(1));

        let combined = search.surgery_node(pal, vec![swift, legend]);
        let first = search.surgery_node(pal, vec![swift]);
        let nested = search.surgery_node(first, vec![legend]);

        let gold = |id| search.arena.get(id).gold;
        assert_eq!(gold(combined), 10_000);
        assert_eq!(gold(nested), gold(combined));
        match (
            &search.arena.get(nested).kind,
            &search.arena.get(combined).kind,
        ) {
            (Kind::Surgery { input, ops, .. }, Kind::Surgery { ops: all_ops, .. }) => {
                assert_eq!(*input, pal);
                assert_eq!(ops, all_ops);
            }
            _ => panic!("both should be surgery Pals"),
        }
    }

    #[test]
    fn combinations_match_csharp_order() {
        assert_eq!(
            combinations(&[1, 2, 3], 2),
            vec![
                vec![],
                vec![1],
                vec![2],
                vec![3],
                vec![1, 2],
                vec![1, 3],
                vec![2, 3]
            ]
        );
        assert_eq!(combinations(&[1, 2], 0), vec![Vec::<u32>::new()]);
    }
}
