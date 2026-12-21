//! A breeding path as plain-English steps: who the parents are, where an owned Pal is, how
//! many eggs a step should take, and any Surgery Table or Gender Reverser step on the way
//! (C# `BreedingPathFormatter`, same wording). Lines end with `\n`.

use std::collections::HashMap;

use palcalc_data::{AttackRef, Gender, PassiveRef};
use palcalc_savegame::PalInstance;
use palcalc_solver::native::{
    BredStep, IvRange, Loadout, OwnedStep, Solution, Step, StepKind, SurgeryOp,
};
use palcalc_solver::ticks::Ticks;

use crate::english::with_article;
use crate::location::format_location;
use crate::{Context, clean, thousands};

const TICKS_PER_SECOND: f64 = 10_000_000.0;

/// The whole text for the path ending at `solution.steps[root]`.
pub fn format_path(solution: &Solution, root: usize, ctx: &Context) -> String {
    let f = Formatter {
        steps: &solution.steps,
        numbers: number_steps(&solution.steps, root),
        ctx,
    };
    let mut lines = vec![f.overall_line(root)];

    if f.numbers.is_empty() {
        lines.push(f.leaf_sentence(root));
        lines.extend(f.leaf_extra_lines(root));
        return lines.join("\n");
    }

    lines.push(String::new());
    let mut order: Vec<(usize, usize)> = f.numbers.iter().map(|(&i, &n)| (n, i)).collect();
    order.sort();
    for (_, i) in order {
        match &f.steps[i].kind {
            StepKind::Bred(bred) => f.append_bred(&mut lines, i, bred),
            StepKind::Surgery { input, operations } => {
                f.append_surgery(&mut lines, i, *input, operations)
            }
            StepKind::Owned(owned) => f.append_gender_reverser(&mut lines, i, owned),
            _ => {}
        }
        lines.push(String::new());
    }
    // The last step leaves a blank line so steps don't run together.
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

/// The step numbers: parents first, each Pal once, counting bred Pals, surgery, and owned
/// Pals that need a Gender Reverser (C# `NumberSteps`).
fn number_steps(steps: &[Step], root: usize) -> HashMap<usize, usize> {
    fn visit(steps: &[Step], i: usize, numbers: &mut HashMap<usize, usize>) {
        match &steps[i].kind {
            StepKind::Bred(bred) => {
                visit(steps, bred.parent1, numbers);
                visit(steps, bred.parent2, numbers);
                number(i, numbers);
            }
            StepKind::Surgery { input, .. } => {
                visit(steps, *input, numbers);
                number(i, numbers);
            }
            StepKind::Owned(owned) if owned.reversed => number(i, numbers),
            _ => {}
        }
    }
    fn number(i: usize, numbers: &mut HashMap<usize, usize>) {
        let next = numbers.len() + 1;
        numbers.entry(i).or_insert(next);
    }
    let mut numbers = HashMap::new();
    visit(steps, root, &mut numbers);
    numbers
}

struct Formatter<'a> {
    steps: &'a [Step],
    numbers: HashMap<usize, usize>,
    ctx: &'a Context<'a>,
}

impl Formatter<'_> {
    fn overall_line(&self, root: usize) -> String {
        let pal = &self.steps[root];
        let mut line = format!(
            "Overall: {}. {}. {}.",
            format_total_effort(pal.effort, pal.total_steps),
            format_steps(pal.total_steps),
            format_wild_pals(pal.total_wild)
        );
        let surgeries = self
            .numbers
            .keys()
            .filter(|&&i| matches!(self.steps[i].kind, StepKind::Surgery { .. }))
            .count();
        let reversers = self
            .numbers
            .keys()
            .filter(|&&i| matches!(self.steps[i].kind, StepKind::Owned(_)))
            .count();
        let mut notes = Vec::new();
        match surgeries {
            0 => {}
            1 => notes.push("1 surgery visit".to_owned()),
            n => notes.push(format!("{n} surgery visits")),
        }
        match reversers {
            0 => {}
            1 => notes.push("1 Gender Reverser".to_owned()),
            n => notes.push(format!("{n} Gender Reversers")),
        }
        if !notes.is_empty() {
            line += &format!(" Includes {}.", notes.join(" and "));
        }
        if pal.gold > 0 {
            line += &format!(" Gold spent: {}.", thousands(pal.gold.into()));
        }
        line
    }

    fn append_bred(&self, lines: &mut Vec<String>, i: usize, bred: &BredStep) {
        let step = &self.steps[i];
        lines.push(format!(
            "Step {}. Breed {} with {}.",
            self.numbers[&i],
            self.short_parent(bred.parent1),
            self.short_parent(bred.parent2)
        ));
        lines.push(format!(
            "    The child is {}.",
            a_gender(step.gender, &self.name_of(i))
        ));
        lines.push(format!(
            "    This step takes {} and {}.",
            format_eggs(bred.eggs),
            format_duration(step.self_effort)
        ));
        lines.push(format!(
            "    Expected passives: {}.",
            format_passives(self.ctx, &step.passives)
        ));
        lines.push(format!("    Expected IVs: {}.", format_ivs(&step.ivs)));
        self.append_attacks(lines, bred);
        self.append_parent_detail(lines, 1, bred.parent1);
        self.append_parent_detail(lines, 2, bred.parent2);
    }

    /// Only when the search required attacks, so each parent's loadout was picked.
    fn append_attacks(&self, lines: &mut Vec<String>, bred: &BredStep) {
        let Some(inheritance) = &bred.inheritance else {
            return;
        };
        let parent1 = self.loadout_names(&inheritance.parent1_loadout, bred.parent1);
        let parent2 = self.loadout_names(&inheritance.parent2_loadout, bred.parent2);
        // C# Distinct: attacks by internal name, but "any attack" is never a repeat.
        let mut child: Vec<&AttackRef> = Vec::new();
        for attack in inheritance
            .inherited
            .iter()
            .chain(&inheritance.child_learned)
        {
            if matches!(attack, AttackRef::Random) || !child.contains(&attack) {
                child.push(attack);
            }
        }
        let child = attack_names(self.ctx, child.into_iter());
        if parent1.is_empty() && parent2.is_empty() && child.is_empty() {
            return;
        }
        if !parent1.is_empty() {
            lines.push(format!(
                "    Before breeding, equip on parent 1 ({}): {parent1}.",
                self.name_of(bred.parent1)
            ));
        }
        if !parent2.is_empty() {
            lines.push(format!(
                "    Before breeding, equip on parent 2 ({}): {parent2}.",
                self.name_of(bred.parent2)
            ));
        }
        if !child.is_empty() {
            lines.push(format!("    The child's attacks: {child}."));
        }
    }

    fn loadout_names(&self, loadout: &[Loadout], parent: usize) -> String {
        let attacks: Vec<AttackRef> = loadout
            .iter()
            .filter_map(|slot| match slot {
                Loadout::Attack(a) => Some(a.clone()),
                Loadout::Any => Some(AttackRef::Random),
                Loadout::NoOp => self.noop_filler(parent),
            })
            .collect();
        attack_names(self.ctx, attacks.iter())
    }

    /// C# `RustResultReader.NoopFiller`: the parent's first attack (by internal name) that
    /// can't be passed on.
    fn noop_filler(&self, parent: usize) -> Option<AttackRef> {
        let db = self.ctx.db;
        let step = &self.steps[parent];
        let training = |training: Option<&palcalc_solver::native::Training>| -> Vec<AttackRef> {
            training.map_or(Vec::new(), |t| {
                db.attack_leveling(step.pal)
                    .into_iter()
                    .filter(|&(_, level)| level > t.from as i32 && level <= t.to as i32)
                    .map(|(a, _)| a)
                    .collect()
            })
        };
        let learned: Vec<AttackRef> = match &step.kind {
            StepKind::Owned(o) => {
                let mut list = self.available_attacks(&self.ctx.pals[o.source]);
                list.extend(training(o.training.as_ref()));
                list
            }
            StepKind::Wild { training: t, .. } => {
                let mut list = db.wild_attacks(step.pal);
                list.extend(training(t.as_ref()));
                list
            }
            StepKind::CompositeOwned { male, .. } => {
                self.available_attacks(&self.ctx.pals[male.source])
            }
            StepKind::Bred(b) if b.inheritance.is_some() => {
                b.inheritance.as_ref().unwrap().child_learned.clone()
            }
            _ => db.level1_attacks(step.pal),
        };
        let mut cannot: Vec<AttackRef> = learned
            .into_iter()
            .filter(|a| !can_inherit(self.ctx, a))
            .collect();
        cannot.sort_by(|a, b| attack_key(self.ctx, a).cmp(attack_key(self.ctx, b)));
        cannot.into_iter().next()
    }

    /// C# `PalInstance.AvailableActiveSkills`: its attacks, then ones learned by its level.
    fn available_attacks(&self, pal: &PalInstance) -> Vec<AttackRef> {
        let db = self.ctx.db;
        let mut list = pal.attacks.clone();
        for entry in &db.pal(pal.pal).attack_leveling {
            if entry.level <= pal.level {
                list.push(db.attack_by_internal_name(&entry.attack_internal_id));
            }
        }
        list
    }

    fn append_surgery(
        &self,
        lines: &mut Vec<String>,
        i: usize,
        input: usize,
        operations: &[SurgeryOp],
    ) {
        let step = &self.steps[i];
        let from = match self.numbers.get(&input) {
            Some(n) => format!("the {} from step {n}", self.name_of(input)),
            None => self.short_parent(input),
        };
        lines.push(format!(
            "Step {}. Take {from} to the surgery table.",
            self.numbers[&i]
        ));
        if operations.is_empty() {
            lines.push("    No surgery operations were recorded.".to_owned());
        }
        for op in operations {
            let line = match &op.removed {
                None => format!(
                    "Add {} for {}.",
                    passive_name(self.ctx, &op.added),
                    format_gold(op.gold)
                ),
                Some(removed) => format!(
                    "Replace {} with {} for {}.",
                    passive_name(self.ctx, removed),
                    passive_name(self.ctx, &op.added),
                    format_gold(op.gold)
                ),
            };
            lines.push(format!("    {line}"));
        }
        lines.push(if step.gold <= 0 {
            "    Total gold cost: none.".to_owned()
        } else {
            format!("    Total gold cost: {}.", thousands(step.gold.into()))
        });
        lines.push(format!(
            "    Passives afterward: {}.",
            format_passives(self.ctx, &step.passives)
        ));
        lines.push(format!("    IVs stay {}.", format_ivs(&step.ivs)));
        lines.push("    Surgery doesn't add breeding time.".to_owned());
        if !self.numbers.contains_key(&input) {
            lines.push(format!("    Starting pal: {}", self.leaf_sentence(input)));
            for extra in self.leaf_extra_lines(input) {
                lines.push(format!("    {extra}"));
            }
        }
    }

    fn append_gender_reverser(&self, lines: &mut Vec<String>, i: usize, owned: &OwnedStep) {
        let step = &self.steps[i];
        let pal = &self.ctx.pals[owned.source];
        let actual = gender_word(pal.gender);
        let now = gender_word(step.gender);
        lines.push(format!(
            "Step {}. Use a Gender Reverser on the owned {actual} {} so it counts as {now}.",
            self.numbers[&i],
            self.owned_nickname(i, pal)
        ));
        lines.push(format!(
            "    The save has this pal as {actual}. After the reverser it counts as {now}."
        ));
        lines.push(format!(
            "    It stays in {}. Passives: {}. IVs: {}.",
            format_location(&pal.location, self.ctx.grids),
            format_passives(self.ctx, &pal.passives),
            instance_ivs(pal)
        ));
        lines.push("    A Gender Reverser doesn't add breeding time.".to_owned());
    }

    fn append_parent_detail(&self, lines: &mut Vec<String>, number: usize, parent: usize) {
        if let Some(step) = self.numbers.get(&parent) {
            lines.push(format!(
                "    Parent {number} is the {} from step {step}.",
                self.name_of(parent)
            ));
            return;
        }
        lines.push(format!(
            "    Parent {number}: {}",
            self.leaf_sentence(parent)
        ));
        for extra in self.leaf_extra_lines(parent) {
            lines.push(format!("    {extra}"));
        }
    }

    fn short_parent(&self, parent: usize) -> String {
        if let Some(step) = self.numbers.get(&parent) {
            return format!("the pal from step {step}");
        }
        match &self.steps[parent].kind {
            StepKind::Owned(o) => format!(
                "the owned {}",
                self.owned_with_nickname(parent, &self.ctx.pals[o.source])
            ),
            StepKind::Wild { .. } => format!("the {}", self.wild_short(parent)),
            StepKind::CompositeOwned { .. } => {
                format!("one of your {} pals", self.name_of(parent))
            }
            _ => self.name_of(parent),
        }
    }

    fn leaf_sentence(&self, i: usize) -> String {
        let step = &self.steps[i];
        match &step.kind {
            StepKind::Owned(o) => {
                let pal = &self.ctx.pals[o.source];
                format!(
                    "owned {} in {}. Passives: {}. IVs: {}.",
                    self.owned_with_nickname(i, pal),
                    format_location(&pal.location, self.ctx.grids),
                    format_passives(self.ctx, &pal.passives),
                    instance_ivs(pal)
                )
            }
            StepKind::Wild { captures, .. } => {
                // The catch time already allows for rolling too many passives.
                let body = format!(
                    "{}. Catching it takes {}, including the odds of a useful passive roll. \
                     Passives: {}. IVs: any.",
                    self.wild_short(i),
                    format_duration(step.effort),
                    format_passives(self.ctx, &step.passives)
                );
                if gender_reverser_for_wild(self.ctx, step, *captures) {
                    format!(
                        "{body} Use a Gender Reverser so this catch counts as {} without extra catches.",
                        gender_word(step.gender)
                    )
                } else {
                    body
                }
            }
            StepKind::CompositeOwned { .. } => format!(
                "owned {} pals of both genders, so the farm can use either.",
                self.name_of(i)
            ),
            StepKind::Bred(_) => format!("the bred {}.", self.name_of(i)),
            StepKind::Surgery { .. } => format!("the {} after surgery.", self.name_of(i)),
        }
    }

    fn leaf_extra_lines(&self, i: usize) -> Vec<String> {
        let StepKind::CompositeOwned { male, female } = &self.steps[i].kind else {
            return Vec::new();
        };
        vec![
            self.gender_line("Male", male),
            self.gender_line("Female", female),
        ]
    }

    fn gender_line(&self, label: &str, owned: &OwnedStep) -> String {
        let pal = &self.ctx.pals[owned.source];
        let nickname = clean(pal.nickname.as_deref().unwrap_or(""));
        let name = if nickname.is_empty() {
            String::new()
        } else {
            format!(" \"{nickname}\"")
        };
        format!(
            "{label}{name}: {}. Passives: {}. IVs: {}.",
            format_location(&pal.location, self.ctx.grids),
            format_passives(self.ctx, &pal.passives),
            instance_ivs(pal)
        )
    }

    fn owned_with_nickname(&self, i: usize, pal: &PalInstance) -> String {
        let short = format!("{} {}", gender_word(self.steps[i].gender), self.name_of(i));
        let nickname = clean(pal.nickname.as_deref().unwrap_or(""));
        if nickname.is_empty() {
            short
        } else {
            format!("{short} \"{nickname}\"")
        }
    }

    fn owned_nickname(&self, i: usize, pal: &PalInstance) -> String {
        let nickname = clean(pal.nickname.as_deref().unwrap_or(""));
        if nickname.is_empty() {
            self.name_of(i)
        } else {
            format!("{} \"{nickname}\"", self.name_of(i))
        }
    }

    fn wild_short(&self, i: usize) -> String {
        let step = &self.steps[i];
        let gender = match step.gender {
            Gender::Male | Gender::Female => format!("{} ", gender_word(step.gender)),
            _ => String::new(),
        };
        format!("wild {gender}{}", self.name_of(i))
    }

    fn name_of(&self, i: usize) -> String {
        pal_name(self.ctx, &self.steps[i])
    }
}

/// C# `NameOf`: the Pal's name, else its internal name, else "Unknown pal".
pub(crate) fn pal_name(ctx: &Context, step: &Step) -> String {
    let pal = ctx.db.pal(step.pal);
    let name = clean(&pal.name);
    if !name.is_empty() {
        return name;
    }
    let name = clean(&pal.internal_name);
    if name.is_empty() {
        "Unknown pal".to_owned()
    } else {
        name
    }
}

/// C# `GenderReverser.AppliesTo(WildPalReference)`: a wild Pal of one gender that a
/// Gender Reverser gets in one catch, where without one it would usually take more.
fn gender_reverser_for_wild(ctx: &Context, step: &Step, captures: i32) -> bool {
    if !matches!(step.gender, Gender::Male | Gender::Female) || captures != 1 {
        return false;
    }
    let Some(odds) = ctx.db.pal(step.pal).gender_odds else {
        return false;
    };
    let probability = if step.gender == Gender::Male {
        odds.male
    } else {
        odds.female
    };
    if probability <= 0.0 {
        return false;
    }
    (1.0 / f64::from(probability)).round_ties_even() > 1.0
}

fn instance_ivs(pal: &PalInstance) -> String {
    format!(
        "HP {}, Attack {}, Defense {}",
        pal.iv_hp, pal.iv_shot, pal.iv_defense
    )
}

fn can_inherit(ctx: &Context, attack: &AttackRef) -> bool {
    match attack {
        AttackRef::Known(i) => ctx.db.attack(*i).can_inherit,
        AttackRef::Random => true,
        AttackRef::Unrecognized(_) => false,
    }
}

fn attack_key<'a>(ctx: &'a Context, attack: &'a AttackRef) -> &'a str {
    match attack {
        AttackRef::Known(i) => &ctx.db.attack(*i).internal_name,
        AttackRef::Random => palcalc_data::RANDOM_INTERNAL_NAME,
        AttackRef::Unrecognized(name) => name,
    }
}

/// C# `AttackNames`: each attack's name (else its internal name), joined with commas.
fn attack_names<'a>(ctx: &Context, attacks: impl Iterator<Item = &'a AttackRef>) -> String {
    attacks
        .map(|a| {
            let name = ctx.db.attack_ref_name(a);
            if name.trim().is_empty() {
                attack_key(ctx, a).to_owned()
            } else {
                name
            }
        })
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// C# `PassiveName`: the name, else the internal name, else "a passive".
fn passive_name(ctx: &Context, passive: &PassiveRef) -> String {
    let name = clean(&ctx.db.passive_ref_name(passive));
    if !name.is_empty() {
        return name;
    }
    let key = match passive {
        PassiveRef::Known(i) => ctx.db.passive(*i).internal_name.clone(),
        PassiveRef::Random => palcalc_data::RANDOM_INTERNAL_NAME.to_owned(),
        PassiveRef::Unrecognized(name) => name.clone(),
    };
    let key = clean(&key);
    if key.is_empty() {
        "a passive".to_owned()
    } else {
        key
    }
}

/// "Already owned", "No extra time", or a duration (C# `FormatTotalEffort`).
pub fn format_total_effort(effort: Ticks, breeding_steps: i32) -> String {
    if effort.0 <= 0 {
        return if breeding_steps == 0 {
            "Already owned"
        } else {
            "No extra time"
        }
        .to_owned();
    }
    format_duration(effort)
}

pub fn format_steps(steps: i32) -> String {
    match steps {
        ..=0 => "No breeding steps".to_owned(),
        1 => "1 breeding step".to_owned(),
        n => format!("{n} breeding steps"),
    }
}

pub fn format_wild_pals(count: i32) -> String {
    match count {
        ..=0 => "No wild pals".to_owned(),
        1 => "1 wild pal".to_owned(),
        n => format!("{n} wild pals"),
    }
}

/// Passive names, with random ones counted: "Swift, Legend, 2 random passives", or "none".
pub fn format_passives(ctx: &Context, passives: &[PassiveRef]) -> String {
    let mut named = Vec::new();
    let mut random = 0;
    for passive in passives {
        match passive {
            PassiveRef::Random => random += 1,
            other => {
                let name = clean(&ctx.db.passive_ref_name(other));
                named.push(if name.is_empty() {
                    clean(match other {
                        PassiveRef::Known(i) => &ctx.db.passive(*i).internal_name,
                        PassiveRef::Unrecognized(n) => n,
                        PassiveRef::Random => unreachable!(),
                    })
                } else {
                    name
                });
            }
        }
    }
    match random {
        0 => {}
        1 => named.push("a random passive".to_owned()),
        n => named.push(format!("{n} random passives")),
    }
    named.retain(|name| !name.is_empty());
    if named.is_empty() {
        "none".to_owned()
    } else {
        named.join(", ")
    }
}

/// "HP 80, Attack 70-100, Defense any".
pub fn format_ivs(ivs: &[IvRange; 3]) -> String {
    format!(
        "HP {}, Attack {}, Defense {}",
        format_iv(ivs[0]),
        format_iv(ivs[1]),
        format_iv(ivs[2])
    )
}

fn format_iv(iv: IvRange) -> String {
    let random = !iv.relevant && iv.min == -1 && iv.max == -1;
    if random || (!iv.relevant && iv.min < 0) {
        return "any".to_owned();
    }
    if iv.min == iv.max {
        return iv.min.to_string();
    }
    format!("{}-{}", iv.min.min(iv.max), iv.min.max(iv.max))
}

/// "no gold" or "12,000 gold".
pub fn format_gold(gold: i32) -> String {
    if gold <= 0 {
        "no gold".to_owned()
    } else {
        format!("{} gold", thousands(gold.into()))
    }
}

/// "about 4 eggs".
pub fn format_eggs(eggs: i32) -> String {
    match eggs {
        ..=0 => "no eggs".to_owned(),
        1_000_000.. => "a very large number of eggs".to_owned(),
        1 => "about 1 egg".to_owned(),
        n => format!("about {} eggs", thousands(n.into())),
    }
}

/// "under a minute", "about 25 minutes", "about 3 hours 5 minutes", "about 4 days".
pub fn format_duration(time: Ticks) -> String {
    if time.0 <= 0 {
        return "no extra time".to_owned();
    }
    let ticks = time.0 as f64;
    if ticks / TICKS_PER_SECOND < 45.0 {
        return "under a minute".to_owned();
    }
    // .NET Math.Round rounds halves to even.
    let minutes = (ticks / (TICKS_PER_SECOND * 60.0)).round_ties_even() as i32;
    if minutes < 60 {
        return format!("about {minutes} {}", plural(minutes, "minute"));
    }
    // Past a day and a half, hours stop being the useful unit.
    if ticks / (TICKS_PER_SECOND * 3600.0) < 36.0 {
        let hours = minutes / 60;
        let rest = minutes % 60;
        return if rest == 0 {
            format!("about {hours} {}", plural(hours, "hour"))
        } else {
            format!(
                "about {hours} {} {rest} {}",
                plural(hours, "hour"),
                plural(rest, "minute")
            )
        };
    }
    let days = 2.max((ticks / (TICKS_PER_SECOND * 86400.0)).round_ties_even() as i32);
    format!("about {days} days")
}

fn plural(count: i32, word: &str) -> String {
    if count == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

fn a_gender(gender: Gender, name: &str) -> String {
    match gender {
        Gender::Male => format!("a male {name}"),
        Gender::Female => format!("a female {name}"),
        Gender::Wildcard => format!("{} of either gender", with_article(name)),
        Gender::OppositeWildcard => format!("{} of the other gender", with_article(name)),
        Gender::None => with_article(name),
    }
}

fn gender_word(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => "male",
        Gender::Female => "female",
        Gender::Wildcard => "either-gender",
        Gender::OppositeWildcard => "other-gender",
        Gender::None => "genderless",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(m: f64) -> Ticks {
        Ticks((m * 600_000_000.0) as i64)
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(Ticks(0)), "no extra time");
        assert_eq!(format_duration(minutes(0.5)), "under a minute");
        assert_eq!(format_duration(minutes(1.0)), "about 1 minute");
        assert_eq!(format_duration(minutes(60.0)), "about 1 hour");
        assert_eq!(format_duration(minutes(125.0)), "about 2 hours 5 minutes");
        assert_eq!(format_duration(minutes(36.0 * 60.0)), "about 2 days");
        assert_eq!(format_duration(minutes(5.0 * 24.0 * 60.0)), "about 5 days");
    }

    #[test]
    fn eggs_and_gold() {
        assert_eq!(format_eggs(1), "about 1 egg");
        assert_eq!(format_eggs(1234), "about 1,234 eggs");
        assert_eq!(format_eggs(2_000_000), "a very large number of eggs");
        assert_eq!(format_gold(0), "no gold");
        assert_eq!(format_gold(12_000), "12,000 gold");
    }

    #[test]
    fn ivs() {
        let any = IvRange {
            relevant: false,
            min: -1,
            max: -1,
        };
        let exact = IvRange {
            relevant: true,
            min: 80,
            max: 80,
        };
        let range = IvRange {
            relevant: true,
            min: 100,
            max: 70,
        };
        assert_eq!(
            format_ivs(&[exact, range, any]),
            "HP 80, Attack 70-100, Defense any"
        );
    }
}
