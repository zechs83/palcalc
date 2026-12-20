//! The end of a search with required attacks: C# `ResultPostProcessor.Finalize`,
//! `AttackResultMaterializer`, `FinalizationAlternatives`, and the grouped
//! `SelectFinalResults`.
//!
//! The search only tracked which sets of attacks each path could give. Here each
//! finished path gets its actual loadouts (which attacks each parent equips, cake or
//! not), its exact egg count and time with the attack odds, and its cake count. Paths
//! that are slower but use fewer cakes are kept alongside the fastest.

use super::*;
use crate::attacks::Choice;

/// Time and cakes of one way to get a path (C# `BreedingPathMetrics`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Metrics {
    effort: Ticks,
    cakes: i32,
}

impl Metrics {
    fn covers(self, other: Metrics) -> bool {
        self.effort <= other.effort && self.cakes <= other.cakes
    }

    fn dominates(self, other: Metrics) -> bool {
        self.covers(other) && self != other
    }
}

/// One way to get a mask of attacks on a Pal (C# `EvaluatedAttackResult`).
#[derive(Debug)]
struct Eval {
    source: NodeId,
    metrics: Metrics,
    /// `None` for owned and wild Pals, which have their attacks already.
    choice: Option<Choice>,
    breedings: i32,
    attack_probability: f32,
    parents: Option<(usize, usize)>,
    /// For a surgery Pal, the evaluation of the Pal operated on (C# `OriginalResult`).
    input: Option<usize>,
}

/// One owned or wild Pal at the start of a path (C# `FinalizationComparison.InputChoice`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Input {
    Owned(usize, Gender, Option<Training>),
    Pair(usize, usize, Gender),
    Wild(u32, Vec<i64>, Ticks, Gender, Option<Training>),
}

/// C# `FinalizationComparison.Key`: paths with the same key only differ in time and
/// cakes, so only the best tradeoffs are kept. Attack loadouts aren't part of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FinalKey {
    pal: u32,
    gender: Gender,
    effective: Vec<i64>,
    actual: Vec<i64>,
    ivs: IvSet,
    steps: i32,
    gold: i32,
    wild: i32,
    levels: i32,
    /// The starting Pals, as numbers in a sorted list (so order doesn't matter).
    inputs: Vec<u32>,
}

/// Numbers each starting Pal the first time it's seen.
#[derive(Default)]
struct Inputs {
    ids: HashMap<Input, u32>,
}

impl Inputs {
    fn key(&mut self, search: &Search, id: NodeId) -> FinalKey {
        let n = search.node(id);
        let mut inputs = Vec::new();
        self.collect(search, id, &mut inputs);
        inputs.sort_unstable();
        FinalKey {
            pal: n.pal,
            gender: n.gender,
            effective: names_of(&n.effective),
            actual: names_of(&n.actual),
            ivs: n.ivs,
            steps: n.steps,
            gold: n.gold,
            wild: n.wild,
            levels: n.levels,
            inputs,
        }
    }

    fn collect(&mut self, search: &Search, id: NodeId, out: &mut Vec<u32>) {
        let n = search.node(id);
        let input = match n.kind {
            Kind::Bred {
                parent1, parent2, ..
            } => {
                self.collect(search, parent1, out);
                self.collect(search, parent2, out);
                return;
            }
            Kind::Surgery { input, .. } => {
                self.collect(search, input, out);
                return;
            }
            Kind::Owned {
                owned, training, ..
            } => Input::Owned(owned, n.gender, training),
            Kind::Composite { male, female } => {
                let owned = |id: NodeId| match search.node(id).kind {
                    Kind::Owned { owned, .. } => owned,
                    _ => usize::MAX,
                };
                Input::Pair(owned(male), owned(female), n.gender)
            }
            Kind::Wild { training, .. } => {
                Input::Wild(n.pal, names_of(&n.effective), n.effort, n.gender, training)
            }
        };
        let next = self.ids.len() as u32;
        out.push(*self.ids.entry(input).or_insert(next));
    }
}

/// C# `FinalizationAlternatives`: per key, the paths no other path beats on both time
/// and cakes, in first-seen order. Entries are evaluation indexes (with required attacks)
/// or node ids (Special Cakes for passives only).
#[derive(Default)]
struct Alternatives {
    keys: Vec<FinalKey>,
    groups: HashMap<FinalKey, Vec<(usize, Metrics)>>,
}

impl Alternatives {
    fn dominates_lower_bounds(&self, key: &FinalKey, bounds: Metrics) -> bool {
        self.groups
            .get(key)
            .is_some_and(|g| g.iter().any(|(_, m)| m.dominates(bounds)))
    }

    fn add(&mut self, key: FinalKey, metrics: Metrics, eval: usize) {
        if !self.groups.contains_key(&key) {
            self.keys.push(key.clone());
        }
        let group = self.groups.entry(key).or_default();
        if group.iter().any(|(_, m)| m.dominates(metrics)) {
            return;
        }
        group.retain(|(_, m)| !metrics.dominates(*m));
        // Equal times and cakes can still be different paths.
        group.push((eval, metrics));
    }

    fn results(&self) -> Vec<usize> {
        self.keys
            .iter()
            .flat_map(|k| self.groups[k].iter().map(|&(e, _)| e))
            .collect()
    }
}

/// C# `AttackResultMaterializer`'s evaluation half: reads the search, never changes it.
struct Evaluator<'s, 'a> {
    search: &'s Search<'a>,
    evals: Vec<Eval>,
    cache: HashMap<(NodeId, u8), Vec<usize>>,
    bounds: HashMap<NodeId, Ticks>,
}

impl Evaluator<'_, '_> {
    /// C# `RequiredBreedings`: eggs for the passives, IVs, and attacks, then for the gender.
    fn required_breedings(&self, id: NodeId, attack_probability: f32) -> i32 {
        let n = self.search.node(id);
        let Kind::Bred {
            passives_probability,
            ivs_probability,
            ..
        } = n.kind
        else {
            return 0;
        };
        let p = passives_probability * ivs_probability * attack_probability;
        let base = f64::from(1.0f32 / p).ceil() as i32;
        if n.gender == Gender::Wildcard {
            base
        } else {
            effort::with_guaranteed_gender(
                self.search.data.pals[n.pal as usize].gender_odds(),
                base,
                n.gender,
                self.search.reversers,
            )
        }
    }

    /// The parents' combined time, given each one's time.
    fn combine(&self, a: NodeId, a_effort: Ticks, b: NodeId, b_effort: Ticks) -> Ticks {
        let effort = |id: NodeId, effort: Ticks| ParentEffort {
            effort,
            ..self.search.parent_effort(id)
        };
        effort::combine_parent_effort(
            &self.search.request.settings.game_settings,
            effort(a, a_effort),
            effort(b, b_effort),
        )
    }

    fn self_effort(&self, id: NodeId, breedings: i32) -> Ticks {
        let n = self.search.node(id);
        let Kind::Bred {
            parent1, parent2, ..
        } = n.kind
        else {
            return Ticks::ZERO;
        };
        effort::self_breeding_effort(
            &self.search.request.settings.game_settings,
            self.search.data.pals[n.pal as usize].egg_size,
            self.search.node(parent1).time_factor,
            self.search.node(parent2).time_factor,
            breedings,
        )
    }

    /// C# `EffortLowerBound`: the time with every attack roll certain.
    fn lower_bound(&mut self, id: NodeId) -> Ticks {
        if let Some(&b) = self.bounds.get(&id) {
            return b;
        }
        let n = self.search.node(id);
        let bound = match n.kind {
            Kind::Bred {
                parent1, parent2, ..
            } => {
                let (b1, b2) = (self.lower_bound(parent1), self.lower_bound(parent2));
                self.combine(parent1, b1, parent2, b2)
                    + self.self_effort(id, self.required_breedings(id, 1.0))
            }
            Kind::Surgery { input, .. } => self.lower_bound(input),
            _ => n.effort,
        };
        self.bounds.insert(id, bound);
        bound
    }

    /// C# `Evaluate`: every best way (time vs. cakes) to get exactly `mask` on this Pal.
    fn evaluate(&mut self, id: NodeId, mask: u8) -> Result<Vec<usize>, String> {
        if let Some(cached) = self.cache.get(&(id, mask)) {
            return Ok(cached.clone());
        }
        let n = self.search.node(id);
        let result = match n.kind {
            Kind::Bred {
                parent1,
                parent2,
                passives_probability,
                ivs_probability,
                method,
                ..
            } => self.evaluate_bred(
                id,
                mask,
                parent1,
                parent2,
                passives_probability,
                ivs_probability,
                method,
            )?,
            // Surgery only changes passives: the Pal operated on decides the attacks.
            Kind::Surgery { input, .. } => {
                let mut result = Vec::new();
                for e in self.evaluate(input, mask)? {
                    self.evals.push(Eval {
                        source: id,
                        metrics: self.evals[e].metrics,
                        choice: None,
                        breedings: 0,
                        attack_probability: 1.0,
                        parents: None,
                        input: Some(e),
                    });
                    result.push(self.evals.len() - 1);
                }
                result
            }
            _ => {
                if n.attacks.masks & (1u64 << mask) == 0 {
                    return Err(UNRECONSTRUCTABLE.to_owned());
                }
                self.evals.push(Eval {
                    source: id,
                    metrics: Metrics {
                        effort: n.effort,
                        cakes: n.expected_cakes,
                    },
                    choice: None,
                    breedings: 0,
                    attack_probability: 1.0,
                    parents: None,
                    input: None,
                });
                vec![self.evals.len() - 1]
            }
        };
        self.cache.insert((id, mask), result.clone());
        Ok(result)
    }

    /// C# `EvaluateBred`.
    #[allow(clippy::too_many_arguments)]
    fn evaluate_bred(
        &mut self,
        id: NodeId,
        mask: u8,
        parent1: NodeId,
        parent2: NodeId,
        passives_probability: f32,
        ivs_probability: f32,
        method: Method,
    ) -> Result<Vec<usize>, String> {
        let search = self.search;
        let n = search.node(id);
        let (a1, a2) = (search.node(parent1).attacks, search.node(parent2).attacks);
        let choices = search.attacks.choices(
            n.pal,
            a1,
            a2,
            method,
            passives_probability * ivs_probability,
            search.cake_policy,
        );
        let mut alternatives: Vec<usize> = Vec::new();
        let mut found = false;
        for choice in choices {
            if choice.child_mask != mask {
                continue;
            }
            found = true;
            let first = self.evaluate(parent1, choice.parent1_mask)?;
            let second = self.evaluate(parent2, choice.parent2_mask)?;
            for &e1 in &first {
                for &e2 in &second {
                    if passives_probability <= 0.0 {
                        return Err(
                            "A materialized attack choice has an impossible passive outcome."
                                .to_owned(),
                        );
                    }
                    let attack_probability = match choice.mode {
                        Mode::Baseline | Mode::InheritAll => 1.0,
                        Mode::Normal => probabilities::attack(
                            choice.parent1_targets != 0,
                            choice.parent2_targets != 0,
                            a1.noop,
                            a2.noop,
                        ),
                    };
                    let breedings = self.required_breedings(id, attack_probability);
                    let (m1, m2) = (self.evals[e1].metrics, self.evals[e2].metrics);
                    let metrics = Metrics {
                        effort: self.combine(parent1, m1.effort, parent2, m2.effort)
                            + self.self_effort(id, breedings),
                        cakes: m1.cakes + m2.cakes + method.cakes_for(breedings),
                    };
                    let candidate = Eval {
                        source: id,
                        metrics,
                        choice: Some(choice),
                        breedings,
                        attack_probability,
                        parents: Some((e1, e2)),
                        input: None,
                    };
                    // Same time and cakes: keep the first choice in C#'s order.
                    if let Some(i) = alternatives
                        .iter()
                        .position(|&a| self.evals[a].metrics == metrics)
                    {
                        let existing = self.evals[alternatives[i]].choice.map(|c| c.order());
                        if Some(choice.order()) < existing {
                            self.evals.push(candidate);
                            alternatives[i] = self.evals.len() - 1;
                        }
                        continue;
                    }
                    if alternatives
                        .iter()
                        .any(|&a| self.evals[a].metrics.dominates(metrics))
                    {
                        continue;
                    }
                    alternatives.retain(|&a| !metrics.dominates(self.evals[a].metrics));
                    self.evals.push(candidate);
                    alternatives.push(self.evals.len() - 1);
                }
            }
        }
        if !found {
            return Err(UNRECONSTRUCTABLE.to_owned());
        }
        Ok(alternatives)
    }
}

const UNRECONSTRUCTABLE: &str = "The selected attack mask cannot be reconstructed.";

impl Search<'_> {
    /// C# `ResultPostProcessor.Finalize` with Special Cakes for passives but no required
    /// attacks: per kind of path, the best time-vs-cakes tradeoffs, then the final
    /// selection. `candidates` are the finalists (already gendered and meeting the target).
    pub(super) fn finalize_with_passive_cakes(&self, candidates: Vec<NodeId>) -> Vec<NodeId> {
        let max_effort = Ticks(self.request.settings.max_effort_ticks);
        let mut inputs = Inputs::default();
        let mut alternatives = Alternatives::default();
        for id in candidates {
            let n = self.node(id);
            if n.effort <= max_effort {
                let metrics = Metrics {
                    effort: n.effort,
                    cakes: n.expected_cakes,
                };
                alternatives.add(inputs.key(self, id), metrics, id as usize);
            }
        }
        let paths = alternatives.results().into_iter().map(|id| id as NodeId);
        self.select_final_with_cakes(paths.collect())
    }

    /// C# `ResultPostProcessor.Finalize` with required attacks, from the finalists
    /// (already gendered and meeting the target).
    pub(super) fn finalize_with_attacks(
        &mut self,
        mut candidates: Vec<NodeId>,
    ) -> Result<Vec<NodeId>, String> {
        // C# sorts by cakes so cheap paths come first; its sort isn't stable, but the
        // kept set doesn't depend on the order.
        candidates.sort_by_key(|&id| self.node(id).base_cakes);

        let max_effort = Ticks(self.request.settings.max_effort_ticks);
        let full = self.attacks.full_mask;
        let mut evaluator = Evaluator {
            search: self,
            evals: Vec::new(),
            cache: HashMap::new(),
            bounds: HashMap::new(),
        };
        let mut inputs = Inputs::default();
        let mut alternatives = Alternatives::default();
        for id in candidates {
            let key = inputs.key(evaluator.search, id);
            let bounds = Metrics {
                effort: evaluator.lower_bound(id),
                cakes: evaluator.search.node(id).base_cakes,
            };
            if alternatives.dominates_lower_bounds(&key, bounds) {
                continue;
            }
            for e in evaluator.evaluate(id, full)? {
                let metrics = evaluator.evals[e].metrics;
                if metrics.effort <= max_effort {
                    alternatives.add(key.clone(), metrics, e);
                }
            }
        }
        let evals = evaluator.evals;

        let mut made = HashMap::new();
        let mut materialized = Vec::new();
        for e in alternatives.results() {
            let id = self.materialize(&evals, e, &mut made);
            let n = self.node(id);
            // C# `SatisfiesMaterializedConstraints`.
            if n.attacks.masks.count_ones() == 1
                && self.node_satisfies(id)
                && n.effort <= max_effort
            {
                materialized.push(id);
            }
        }
        Ok(self.select_final_with_cakes(materialized))
    }

    /// C# `Materialize`: the path rebuilt with the chosen loadouts.
    fn materialize(
        &mut self,
        evals: &[Eval],
        e: usize,
        made: &mut HashMap<usize, NodeId>,
    ) -> NodeId {
        if let Some(&id) = made.get(&e) {
            return id;
        }
        let eval = &evals[e];
        if let Some(input) = eval.input {
            // The same surgery on the rebuilt Pal (C# builds it from all the operations).
            let Kind::Surgery { ref ops, .. } = self.node(eval.source).kind else {
                unreachable!("only surgery Pals have an input evaluation");
            };
            let ops = ops.clone();
            let base = self.materialize(evals, input, made);
            let id = self.surgery_node(base, ops);
            made.insert(e, id);
            return id;
        }
        let (Some(choice), Some((e1, e2))) = (eval.choice, eval.parents) else {
            made.insert(e, eval.source);
            return eval.source;
        };
        let m1 = self.materialize(evals, e1, made);
        let m2 = self.materialize(evals, e2, made);
        let source = self.node(eval.source).clone();
        let Kind::Bred {
            parent1,
            parent2,
            passives_probability,
            ivs_probability,
            method,
            ..
        } = source.kind
        else {
            unreachable!("only bred Pals have a choice");
        };
        // With one parent passing on the wanted attack, the other equips one that can't
        // be passed on, so the wanted one is certain.
        let normal = choice.mode == Mode::Normal;
        let inheritance = Inheritance {
            mode: choice.mode,
            parent1_targets: choice.parent1_targets,
            parent2_targets: choice.parent2_targets,
            parent1_noop: normal
                && choice.parent1_targets == 0
                && choice.parent2_targets != 0
                && self.node(parent1).attacks.noop,
            parent2_noop: normal
                && choice.parent2_targets == 0
                && choice.parent1_targets != 0
                && self.node(parent2).attacks.noop,
            inherited: choice.parent1_targets | choice.parent2_targets,
            attack_probability: eval.attack_probability,
        };
        let (n1, n2) = (self.node(m1).clone(), self.node(m2).clone());
        let parent_effort = self.combine(m1, m2);
        let self_effort = effort::self_breeding_effort(
            &self.request.settings.game_settings,
            self.data.pals[source.pal as usize].egg_size,
            n1.time_factor,
            n2.time_factor,
            eval.breedings,
        );
        let self_cakes = method.cakes_for(eval.breedings);
        let node = Node {
            kind: Kind::Bred {
                parent1: m1,
                parent2: m2,
                passives_probability,
                ivs_probability,
                avg_breedings: eval.breedings,
                base_breedings: eval.breedings,
                parent_effort,
                method,
                inheritance: Some(Box::new(inheritance)),
            },
            self_effort,
            effort: parent_effort + self_effort,
            attacks: AttackProfile::single(source.attacks.noop, choice.child_mask),
            base_cakes: n1.base_cakes + n2.base_cakes + self_cakes,
            expected_cakes: n1.expected_cakes + n2.expected_cakes + self_cakes,
            levels: n1.levels + n2.levels,
            variants: [None; 4],
            ..source
        };
        let id = self.arena.add(node);
        made.insert(e, id);
        id
    }

    /// C# `SelectFinalResults` when cake tradeoffs are kept: paths alike in everything
    /// but loadouts, time, and cakes are trimmed together; a lone path is kept.
    fn select_final_with_cakes(&self, ids: Vec<NodeId>) -> Vec<NodeId> {
        let mut inputs = Inputs::default();
        let mut order: Vec<(FinalKey, Ticks, i32)> = Vec::new();
        let mut groups: HashMap<(FinalKey, Ticks, i32), Vec<NodeId>> = HashMap::new();
        for id in distinct(ids) {
            let n = self.node(id);
            let key = (inputs.key(self, id), n.effort, n.expected_cakes);
            let group = groups.entry(key.clone()).or_default();
            if group.is_empty() {
                order.push(key);
            }
            group.push(id);
        }
        let mut results = Vec::new();
        for key in order {
            let group = &groups[&key];
            if group.len() == 1 {
                results.push(group[0]);
            } else {
                results.extend(self.select_retained(group));
            }
        }
        results
    }
}
