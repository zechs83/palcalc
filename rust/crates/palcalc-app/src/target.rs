//! What the Target tab shows and how its pickers behave (C# `TargetSelectionViewModel`,
//! `PalSpeciesOption`, `PassiveSkillOption`, `AttackSkillOption`, `PassiveSlotViewModel`,
//! `AttackSlotViewModel`, `GenderChoice`, and `PassivePresetListViewModel`), with the same
//! words and the same rules.
//!
//! The Target tab's editor is never saved: each launch starts empty. Presets are saved in
//! `data/presets.json`. The Breeding Dashboard & Tree will use this same editor.

use std::collections::{HashMap, HashSet};

use palcalc_data::{
    AttackIdx, AttackRef, GameData, Gender, NOT_REACHABLE_BREEDING_STEPS, PalIdx, PassiveIdx,
    PassiveRef,
};
use palcalc_savegame::{PalInstance, WorldContents};

use crate::english::with_article;
use crate::filters::{GuildNode, avoids_philanthropist, search_pals, speeds_breeding};
use crate::fuzzy;
use crate::load_save::contains_ignore_case;
use crate::remembered::SolverBoxes;
use crate::remembered::{
    FilterChoices, MAX_PASSIVES, MAX_REQUIRED_ATTACKS, Preset, SurgeryChoices, culture_compare,
    eq_ignore_case, ordinal_ignore_case,
};

/// A Pal the target picker can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeciesOption {
    pub pal: PalIdx,
    pub name: String,
    /// Paldeck number as C# writes it ("12" or "12.1"), or empty.
    pub dex: String,
    /// "#12  Lamball", or just the name when there is no number.
    pub display: String,
}

impl SpeciesOption {
    /// The text the original's Pal picker searches: its label, "Lamball (#1)".
    pub fn search_text(&self) -> String {
        format!("{} (#{})", self.name, self.dex)
    }

    /// The original's picker rule ([`picker_matches`]) on [`Self::search_text`], so typing
    /// a Paldeck number lists every Pal whose label holds it.
    pub fn matches(&self, query: &str) -> bool {
        picker_matches(&self.search_text(), query)
    }
}

/// The original's rule for its auto-complete pickers (`AutoCompleteComboBoxSearchSettings`):
/// the text contains the query, ignoring case, or FuzzySharp's `PartialRatio` of the two in
/// lower case is over 80, so near misses like "lmaball" still match. The query isn't
/// trimmed, and an empty one matches everything.
pub fn picker_matches(text: &str, query: &str) -> bool {
    contains_ignore_case(text, query)
        || fuzzy::partial_ratio(&query.to_lowercase(), &text.to_lowercase()) > 80
}

/// A standard passive the target can ask for (C# `PassiveSkillOption`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveOption {
    pub skill: PassiveIdx,
    pub name: String,
}

impl PassiveOption {
    /// The original's picker rule ([`picker_matches`]) on the passive's name.
    pub fn matches(&self, query: &str) -> bool {
        picker_matches(&self.name, query)
    }
}

/// An inheritable attack the target can require (C# `AttackSkillOption`).
/// `element` is the English name from the game data. C# leaves that name empty
/// (the JSON `Name` never fills `PalElement`'s `englishName`). Rust shows the element
/// name from the game data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackOption {
    pub skill: AttackIdx,
    pub name: String,
    pub element: String,
}

impl AttackOption {
    /// The original's picker rule ([`picker_matches`]) on the attack's name. Rusty PalCalc
    /// also lists attacks whose element contains the query ("fire"); the original searches
    /// names only.
    pub fn matches(&self, query: &str) -> bool {
        picker_matches(&self.name, query) || contains_ignore_case(&self.element, query)
    }
}

/// One Required, Optional, or Attack Skills picker.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Slot {
    /// Place in the matching catalog, or none when the slot is empty.
    pub selected: Option<usize>,
    pub query: String,
}

/// Gender choices, in the order the dropdown lists them.
pub const GENDERS: [(&str, Gender); 3] = [
    ("Any", Gender::Wildcard),
    ("Male", Gender::Male),
    ("Female", Gender::Female),
];

/// The Target tab's form. Starts empty every launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetEditor {
    pub species: Option<PalIdx>,
    /// Text in the Pal picker (C# `SpeciesSearchText`).
    pub species_query: String,
    pub gender: Gender,
    pub required: [Slot; MAX_PASSIVES],
    pub optional: [Slot; MAX_PASSIVES],
    pub attacks: [Slot; MAX_REQUIRED_ATTACKS],
    pub min_hp: String,
    pub min_attack: String,
    pub min_defense: String,
    pub passive_message: String,
    pub attack_message: String,
}

impl Default for TargetEditor {
    fn default() -> Self {
        TargetEditor {
            species: None,
            species_query: String::new(),
            gender: Gender::Wildcard,
            required: Default::default(),
            optional: Default::default(),
            attacks: Default::default(),
            min_hp: String::new(),
            min_attack: String::new(),
            min_defense: String::new(),
            passive_message: String::new(),
            attack_message: String::new(),
        }
    }
}

/// Catalogs built once from the game data, in the C# lists' order.
#[derive(Debug, Clone)]
pub struct Catalogs {
    pub species: Vec<SpeciesOption>,
    pub passives: Vec<PassiveOption>,
    pub attacks: Vec<AttackOption>,
}

impl Catalogs {
    pub fn new(db: &GameData) -> Catalogs {
        let mut species: Vec<SpeciesOption> = db
            .pal_entries()
            .map(|(pal, p)| {
                let name = if p.name.trim().is_empty() {
                    if p.internal_name.is_empty() {
                        "Unknown pal".into()
                    } else {
                        p.internal_name.clone()
                    }
                } else {
                    p.name.clone()
                };
                let dex = p.id.to_string();
                let display = if dex.is_empty() {
                    name.clone()
                } else {
                    format!("#{dex}  {name}")
                };
                SpeciesOption {
                    pal,
                    name,
                    dex,
                    display,
                }
            })
            .collect();
        species.sort_by(|a, b| {
            let da = db.pal(a.pal).id.dex_no;
            let dbx = db.pal(b.pal).id.dex_no;
            da.cmp(&dbx)
                .then_with(|| {
                    db.pal(a.pal)
                        .id
                        .is_variant
                        .cmp(&db.pal(b.pal).id.is_variant)
                })
                .then_with(|| ordinal_ignore_case(&a.name, &b.name))
        });

        let mut passives: Vec<PassiveOption> = db
            .standard_passives()
            .map(|skill| {
                let p = db.passive(skill);
                let name = if p.name.trim().is_empty() {
                    p.internal_name.clone()
                } else {
                    p.name.clone()
                };
                PassiveOption { skill, name }
            })
            .collect();
        passives.sort_by(|a, b| {
            ordinal_ignore_case(&a.name, &b.name).then_with(|| {
                db.passive(a.skill)
                    .internal_name
                    .cmp(&db.passive(b.skill).internal_name)
            })
        });

        let mut attacks: Vec<AttackOption> = db
            .attacks
            .iter()
            .enumerate()
            .filter(|(_, a)| a.can_inherit)
            .map(|(i, a)| {
                let name = if a.name.trim().is_empty() {
                    a.internal_name.clone()
                } else {
                    a.name.clone()
                };
                let element = a
                    .element
                    .map(|e| db.element(e).name.clone())
                    .unwrap_or_default();
                AttackOption {
                    skill: AttackIdx(i as u32),
                    name,
                    element,
                }
            })
            .collect();
        attacks.sort_by(|a, b| {
            ordinal_ignore_case(&a.name, &b.name).then_with(|| {
                db.attack(a.skill)
                    .internal_name
                    .cmp(&db.attack(b.skill).internal_name)
            })
        });

        Catalogs {
            species,
            passives,
            attacks,
        }
    }

    pub fn species_index(&self, pal: PalIdx) -> Option<usize> {
        self.species.iter().position(|s| s.pal == pal)
    }

    pub fn passive_index(&self, skill: PassiveIdx) -> Option<usize> {
        self.passives.iter().position(|p| p.skill == skill)
    }

    pub fn attack_index(&self, skill: AttackIdx) -> Option<usize> {
        self.attacks.iter().position(|a| a.skill == skill)
    }
}

/// What the Target tab (and Next) show after the form is filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetView {
    pub has_species: bool,
    pub is_valid: bool,
    pub has_problem: bool,
    pub readiness: String,
    pub summary: String,
    pub validation: String,
    pub details: String,
    pub species_display: String,
    pub hp_hint: String,
    pub attack_hint: String,
    pub defense_hint: String,
    pub hp_ok: bool,
    pub attack_ok: bool,
    pub defense_ok: bool,
}

/// Sources the availability warnings look at.
pub struct Availability<'a> {
    pub db: &'a GameData,
    /// The Pal being bred, when one is chosen.
    pub target: Option<PalIdx>,
    pub world: Option<&'a WorldContents>,
    pub tree: &'a [GuildNode],
    pub filters: &'a FilterChoices,
    pub surgery: &'a SurgeryChoices,
    pub solver: &'a SolverBoxes,
    /// The target's required and optional passives: wanting Philanthropist turns off
    /// Avoid Philanthropist Pals.
    pub wanted: &'a [PassiveIdx],
}

impl TargetEditor {
    /// Typing in the Pal picker. Emptying the box clears the chosen Pal; an exact name
    /// or display picks that Pal; anything else only filters.
    pub fn species_typed(&mut self, catalogs: &Catalogs, text: &str) {
        self.species_query = text.to_owned();
        if text.trim().is_empty() {
            self.species = None;
            return;
        }
        let typed = text.trim();
        if let Some(option) = catalogs
            .species
            .iter()
            .find(|o| eq_ignore_case(&o.display, typed) || eq_ignore_case(&o.name, typed))
        {
            // C# only rewrites the box when the chosen Pal actually changes.
            if self.species != Some(option.pal) {
                self.species = Some(option.pal);
                self.species_query = option.display.clone();
            }
        }
    }

    /// Picking a row in the Pal dropdown.
    pub fn pick_species(&mut self, catalogs: &Catalogs, index: usize) {
        if let Some(option) = catalogs.species.get(index) {
            self.species = Some(option.pal);
            self.species_query = option.display.clone();
        }
    }

    /// C# `ClearSpecies`: drops the chosen Pal and leaves the picker text as it is.
    pub fn clear_species(&mut self) {
        self.species = None;
    }

    /// Empties the Pal box, label included. The screen's clear button uses this.
    /// `clear_species` keeps the typed text, which is what the C# picker did.
    pub fn blank_species(&mut self) {
        self.species = None;
        self.species_query.clear();
    }

    /// Empties one Required or Optional slot.
    pub fn blank_passive(&mut self, required: bool, slot: usize) {
        let slots = if required {
            &mut self.required
        } else {
            &mut self.optional
        };
        if let Some(entry) = slots.get_mut(slot) {
            entry.selected = None;
            entry.query.clear();
        }
    }

    /// Empties one Attack Skills slot.
    pub fn blank_attack(&mut self, slot: usize) {
        if let Some(entry) = self.attacks.get_mut(slot) {
            entry.selected = None;
            entry.query.clear();
        }
    }

    pub fn set_gender(&mut self, gender: Gender) {
        if matches!(gender, Gender::Wildcard | Gender::Male | Gender::Female) {
            self.gender = gender;
        }
    }

    /// Typing in a Required or Optional slot. Clearing the box empties the slot. An exact
    /// name only replaces a skill already in the slot; a duplicate is refused.
    pub fn passive_typed(&mut self, catalogs: &Catalogs, required: bool, slot: usize, text: &str) {
        let slots = if required {
            &mut self.required
        } else {
            &mut self.optional
        };
        let Some(entry) = slots.get_mut(slot) else {
            return;
        };
        entry.query = text.to_owned();
        if text.trim().is_empty() {
            entry.selected = None;
            self.passive_message.clear();
            return;
        }
        let typed = text.trim();
        // C# only switches skills when the slot already has one. Typing an exact
        // name into an empty slot leaves it empty until a row is picked.
        if entry.selected.is_some()
            && let Some((i, option)) = catalogs
                .passives
                .iter()
                .enumerate()
                .find(|(_, o)| eq_ignore_case(&o.name, typed))
            && entry.selected != Some(i)
        {
            entry.selected = Some(i);
            entry.query = option.name.clone();
        }
        self.after_passive_change(catalogs, required, slot);
    }

    pub fn pick_passive(&mut self, catalogs: &Catalogs, required: bool, slot: usize, index: usize) {
        let Some(option) = catalogs.passives.get(index) else {
            return;
        };
        let slots = if required {
            &mut self.required
        } else {
            &mut self.optional
        };
        let Some(entry) = slots.get_mut(slot) else {
            return;
        };
        entry.selected = Some(index);
        entry.query = option.name.clone();
        self.after_passive_change(catalogs, required, slot);
    }

    fn after_passive_change(&mut self, catalogs: &Catalogs, required: bool, slot: usize) {
        let chosen = {
            let slots = if required {
                &self.required
            } else {
                &self.optional
            };
            slots.get(slot).and_then(|s| s.selected)
        };
        let Some(index) = chosen else {
            self.passive_message.clear();
            return;
        };
        if self.passive_taken_elsewhere(required, slot, index) {
            let name = catalogs.passives[index].name.clone();
            self.passive_message = format!("{name} is already on this target.");
            let slots = if required {
                &mut self.required
            } else {
                &mut self.optional
            };
            if let Some(entry) = slots.get_mut(slot) {
                entry.selected = None;
                entry.query.clear();
            }
            return;
        }
        self.passive_message.clear();
    }

    fn passive_taken_elsewhere(&self, required: bool, slot: usize, index: usize) -> bool {
        self.required
            .iter()
            .enumerate()
            .any(|(i, s)| !(required && i == slot) && s.selected == Some(index))
            || self
                .optional
                .iter()
                .enumerate()
                .any(|(i, s)| !(!required && i == slot) && s.selected == Some(index))
    }

    pub fn attack_typed(&mut self, catalogs: &Catalogs, slot: usize, text: &str) {
        let Some(entry) = self.attacks.get_mut(slot) else {
            return;
        };
        entry.query = text.to_owned();
        if text.trim().is_empty() {
            entry.selected = None;
            self.attack_message.clear();
            return;
        }
        let typed = text.trim();
        // Same as passives: an exact name only replaces a skill already in the slot.
        if entry.selected.is_some()
            && let Some((i, option)) = catalogs
                .attacks
                .iter()
                .enumerate()
                .find(|(_, o)| eq_ignore_case(&o.name, typed))
            && entry.selected != Some(i)
        {
            entry.selected = Some(i);
            entry.query = option.name.clone();
        }
        self.after_attack_change(catalogs, slot);
    }

    pub fn pick_attack(&mut self, catalogs: &Catalogs, slot: usize, index: usize) {
        let Some(option) = catalogs.attacks.get(index) else {
            return;
        };
        let Some(entry) = self.attacks.get_mut(slot) else {
            return;
        };
        entry.selected = Some(index);
        entry.query = option.name.clone();
        self.after_attack_change(catalogs, slot);
    }

    fn after_attack_change(&mut self, catalogs: &Catalogs, slot: usize) {
        let Some(index) = self.attacks.get(slot).and_then(|s| s.selected) else {
            self.attack_message.clear();
            return;
        };
        if self
            .attacks
            .iter()
            .enumerate()
            .any(|(i, s)| i != slot && s.selected == Some(index))
        {
            let name = catalogs.attacks[index].name.clone();
            self.attack_message = format!("{name} is already on this target.");
            if let Some(entry) = self.attacks.get_mut(slot) {
                entry.selected = None;
                entry.query.clear();
            }
            return;
        }
        self.attack_message.clear();
    }

    pub fn set_iv(&mut self, which: usize, text: &str) {
        match which {
            0 => self.min_hp = text.to_owned(),
            1 => self.min_attack = text.to_owned(),
            _ => self.min_defense = text.to_owned(),
        }
    }

    /// Reset All: empty form, gender Any, lists unfiltered.
    pub fn reset(&mut self) {
        *self = TargetEditor::default();
    }

    /// The Minimum IVs box's Reset: the three IV boxes empty. Everything else stays.
    pub fn clear_ivs(&mut self) {
        self.min_hp.clear();
        self.min_attack.clear();
        self.min_defense.clear();
    }

    /// The skills box's Reset: every Required, Optional, and Attack Skills slot empty,
    /// with their messages. Everything else stays.
    pub fn clear_skills(&mut self) {
        let empty = TargetEditor::default();
        self.required = empty.required;
        self.optional = empty.optional;
        self.attacks = empty.attacks;
        self.passive_message.clear();
        self.attack_message.clear();
    }

    /// Fills Required and Optional from a preset. Species, gender, IVs, and attacks stay.
    /// A passive in both lists stays required only.
    pub fn apply_preset(&mut self, catalogs: &Catalogs, preset: &Preset) {
        for slot in self.required.iter_mut().chain(self.optional.iter_mut()) {
            *slot = Slot::default();
        }
        fill_passive_slots(&mut self.required, catalogs, &preset.required);
        let required: HashSet<PassiveIdx> = preset.required.iter().copied().collect();
        let optional: Vec<PassiveIdx> = preset
            .optional
            .iter()
            .copied()
            .filter(|p| !required.contains(p))
            .collect();
        fill_passive_slots(&mut self.optional, catalogs, &optional);
        self.passive_message.clear();
    }

    /// Required passives currently in the slots, in slot order.
    pub fn required_passives(&self, catalogs: &Catalogs) -> Vec<PassiveIdx> {
        slot_passives(&self.required, catalogs)
    }

    pub fn optional_passives(&self, catalogs: &Catalogs) -> Vec<PassiveIdx> {
        slot_passives(&self.optional, catalogs)
    }

    pub fn selected_attacks(&self, catalogs: &Catalogs) -> Vec<AttackIdx> {
        self.attacks
            .iter()
            .filter_map(|s| {
                s.selected
                    .and_then(|i| catalogs.attacks.get(i).map(|a| a.skill))
            })
            .collect()
    }

    /// Species rows the Pal picker shows for the current query. When the box still shows
    /// the chosen Pal, every species is listed so a click can replace it.
    pub fn shown_species<'a>(&self, catalogs: &'a Catalogs) -> Vec<(usize, &'a SpeciesOption)> {
        let filter = match self.species.and_then(|p| catalogs.species_index(p)) {
            Some(i)
                if eq_ignore_case(self.species_query.trim(), &catalogs.species[i].display)
                    || eq_ignore_case(self.species_query.trim(), &catalogs.species[i].name) =>
            {
                ""
            }
            _ => self.species_query.trim(),
        };
        catalogs
            .species
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .collect()
    }

    pub fn shown_passives<'a>(
        &self,
        catalogs: &'a Catalogs,
        required: bool,
        slot: usize,
    ) -> Vec<(usize, &'a PassiveOption)> {
        let slots = if required {
            &self.required
        } else {
            &self.optional
        };
        let Some(entry) = slots.get(slot) else {
            return Vec::new();
        };
        let filter = match entry.selected {
            Some(i)
                if catalogs
                    .passives
                    .get(i)
                    .is_some_and(|o| eq_ignore_case(entry.query.trim(), &o.name)) =>
            {
                ""
            }
            _ => entry.query.trim(),
        };
        catalogs
            .passives
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .collect()
    }

    pub fn shown_attacks<'a>(
        &self,
        catalogs: &'a Catalogs,
        slot: usize,
    ) -> Vec<(usize, &'a AttackOption)> {
        let Some(entry) = self.attacks.get(slot) else {
            return Vec::new();
        };
        let filter = match entry.selected {
            Some(i)
                if catalogs
                    .attacks
                    .get(i)
                    .is_some_and(|o| eq_ignore_case(entry.query.trim(), &o.name)) =>
            {
                ""
            }
            _ => entry.query.trim(),
        };
        catalogs
            .attacks
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .collect()
    }
}

fn fill_passive_slots(
    slots: &mut [Slot; MAX_PASSIVES],
    catalogs: &Catalogs,
    skills: &[PassiveIdx],
) {
    let mut seen = HashSet::new();
    let mut i = 0;
    for &skill in skills {
        if i >= slots.len() {
            break;
        }
        if !seen.insert(skill) {
            continue;
        }
        if let Some(index) = catalogs.passive_index(skill) {
            slots[i].selected = Some(index);
            slots[i].query = catalogs.passives[index].name.clone();
            i += 1;
        }
    }
}

fn slot_passives(slots: &[Slot], catalogs: &Catalogs) -> Vec<PassiveIdx> {
    slots
        .iter()
        .filter_map(|s| {
            s.selected
                .and_then(|i| catalogs.passives.get(i).map(|p| p.skill))
        })
        .collect()
}

/// Empty and 0 both mean "any". Anything else must be a whole number from 0 to 100.
fn read_iv(text: &str, label: &str) -> (i32, bool, String) {
    if text.trim().is_empty() {
        return (0, true, "Any".into());
    }
    // C# int.TryParse(..., NumberStyles.Integer, InvariantCulture): optional sign, no decimal.
    let trimmed = text.trim();
    match trimmed.parse::<i32>() {
        Ok(value) if (0..=100).contains(&value) => {
            let hint = if value == 0 {
                "Any".into()
            } else {
                format!("At least {value}")
            };
            (value, true, hint)
        }
        Ok(value) => (
            value,
            false,
            format!("{label} must be from 0 to 100. 0 means any."),
        ),
        Err(_) => (
            0,
            false,
            format!("{label} must be a whole number from 0 to 100."),
        ),
    }
}

fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        _ => {
            let (last, rest) = names.split_last().unwrap();
            format!("{}, and {last}", rest.join(", "))
        }
    }
}

fn species_label(option: &SpeciesOption) -> String {
    if option.dex.is_empty() {
        option.name.clone()
    } else {
        format!("{} (#{})", option.name, option.dex)
    }
}

fn gender_label(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => "Male",
        Gender::Female => "Female",
        _ => "Any",
    }
}

/// Summary, validation, and the Next-button flags for the current form.
pub fn view(editor: &TargetEditor, catalogs: &Catalogs) -> TargetView {
    let hp = read_iv(&editor.min_hp, "Minimum HP");
    let attack = read_iv(&editor.min_attack, "Minimum Attack");
    let defense = read_iv(&editor.min_defense, "Minimum Defense");
    let mut errors = Vec::new();
    if !matches!(
        editor.gender,
        Gender::Wildcard | Gender::Male | Gender::Female
    ) {
        errors.push("Choose Any, Male, or Female.".into());
    }
    if !hp.1 {
        errors.push(hp.2.clone());
    }
    if !attack.1 {
        errors.push(attack.2.clone());
    }
    if !defense.1 {
        errors.push(defense.2.clone());
    }
    let required = editor.required_passives(catalogs);
    let optional = editor.optional_passives(catalogs);
    if required.len() > MAX_PASSIVES {
        errors.push(format!(
            "Pick at most {MAX_PASSIVES} required passive skills."
        ));
    }
    if optional.len() > MAX_PASSIVES {
        errors.push(format!(
            "Pick at most {MAX_PASSIVES} optional passive skills."
        ));
    }
    let mut seen = HashSet::new();
    for skill in required.iter().chain(optional.iter()) {
        if !seen.insert(*skill) {
            let name = catalogs
                .passive_index(*skill)
                .map(|i| catalogs.passives[i].name.clone())
                .unwrap_or_default();
            errors.push(format!("{name} is listed more than once."));
        }
    }

    let has_species = editor.species.is_some();
    let ivs_ready = hp.1 && attack.1 && defense.1;
    let is_valid = has_species && errors.is_empty();
    let validation = errors.join(" ");
    let has_problem = has_species && !validation.is_empty();
    let species_display = editor
        .species
        .and_then(|p| catalogs.species_index(p))
        .map(|i| catalogs.species[i].display.clone())
        .unwrap_or_default();

    TargetView {
        has_species,
        is_valid,
        has_problem,
        readiness: if is_valid {
            "Ready for the solver.".into()
        } else {
            "Not ready yet.".into()
        },
        summary: describe_summary(editor, catalogs, ivs_ready, hp.0, attack.0, defense.0),
        validation,
        details: if is_valid {
            describe_specifier(editor, catalogs, hp.0, attack.0, defense.0)
        } else {
            "Choose a Pal to see what the solver will search for.".into()
        },
        species_display,
        hp_hint: hp.2,
        attack_hint: attack.2,
        defense_hint: defense.2,
        hp_ok: hp.1,
        attack_ok: attack.1,
        defense_ok: defense.1,
    }
}

fn describe_summary(
    editor: &TargetEditor,
    catalogs: &Catalogs,
    ivs_ready: bool,
    hp: i32,
    attack: i32,
    defense: i32,
) -> String {
    let Some(pal) = editor.species.and_then(|p| catalogs.species_index(p)) else {
        return "No target yet. Choose a Pal species to start.".into();
    };
    let option = &catalogs.species[pal];
    let who = match editor.gender {
        Gender::Male => format!("a male {}", species_label(option)),
        Gender::Female => format!("a female {}", species_label(option)),
        _ => format!("{} of any gender", with_article(&species_label(option))),
    };
    let required: Vec<String> = editor
        .required_passives(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .passive_index(s)
                .map(|i| catalogs.passives[i].name.clone())
        })
        .collect();
    let optional: Vec<String> = editor
        .optional_passives(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .passive_index(s)
                .map(|i| catalogs.passives[i].name.clone())
        })
        .collect();
    let passives = match (required.len(), optional.len()) {
        (0, 0) => "with no passive skills".into(),
        (_, 0) => format!("with {} required", join_names(&required)),
        (0, _) => format!("with {} optional", join_names(&optional)),
        _ => format!(
            "with {} required and {} optional",
            join_names(&required),
            join_names(&optional)
        ),
    };
    let ivs = if ivs_ready {
        describe_ivs(hp, attack, defense)
    } else {
        "Minimum IVs need a whole number from 0 to 100.".into()
    };
    let attacks: Vec<String> = editor
        .selected_attacks(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .attack_index(s)
                .map(|i| catalogs.attacks[i].name.clone())
        })
        .collect();
    let attack_text = if attacks.is_empty() {
        String::new()
    } else {
        format!(" It must know {}.", join_names(&attacks))
    };
    format!("Looking for {who} {passives}. {ivs}{attack_text}")
}

fn describe_specifier(
    editor: &TargetEditor,
    catalogs: &Catalogs,
    hp: i32,
    attack: i32,
    defense: i32,
) -> String {
    let pal = editor
        .species
        .and_then(|p| catalogs.species_index(p))
        .map(|i| catalogs.species[i].name.clone())
        .unwrap_or_default();
    let required: Vec<String> = editor
        .required_passives(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .passive_index(s)
                .map(|i| catalogs.passives[i].name.clone())
        })
        .collect();
    let optional: Vec<String> = editor
        .optional_passives(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .passive_index(s)
                .map(|i| catalogs.passives[i].name.clone())
        })
        .collect();
    let attacks: Vec<String> = editor
        .selected_attacks(catalogs)
        .into_iter()
        .filter_map(|s| {
            catalogs
                .attack_index(s)
                .map(|i| catalogs.attacks[i].name.clone())
        })
        .collect();
    let iv = |n: i32| {
        if n == 0 { "any".into() } else { n.to_string() }
    };
    [
        format!("Pal: {pal}"),
        format!("Gender: {}", gender_label(editor.gender)),
        format!(
            "Required passives: {}",
            if required.is_empty() {
                "none".into()
            } else {
                required.join(", ")
            }
        ),
        format!(
            "Optional passives: {}",
            if optional.is_empty() {
                "none".into()
            } else {
                optional.join(", ")
            }
        ),
        format!("Minimum HP: {}", iv(hp)),
        format!("Minimum Attack: {}", iv(attack)),
        format!("Minimum Defense: {}", iv(defense)),
        format!(
            "Attacks: {}",
            if attacks.is_empty() {
                "none".into()
            } else {
                attacks.join(", ")
            }
        ),
    ]
    // C# joins with Environment.NewLine (`\r\n` on Windows). Slint wants `\n`.
    .join("\n")
}

fn describe_ivs(hp: i32, attack: i32, defense: i32) -> String {
    let mut set = Vec::new();
    let mut open = Vec::new();
    if hp > 0 {
        set.push(format!("HP at least {hp}"));
    } else {
        open.push("HP".into());
    }
    if attack > 0 {
        set.push(format!("Attack at least {attack}"));
    } else {
        open.push("Attack".into());
    }
    if defense > 0 {
        set.push(format!("Defense at least {defense}"));
    } else {
        open.push("Defense".into());
    }
    if set.is_empty() {
        return "IVs can be anything.".into();
    }
    if open.is_empty() {
        return format!("{}.", join_names(&set));
    }
    format!(
        "{}. {} can be anything.",
        join_names(&set),
        join_names(&open)
    )
}

// ---------------------------------------------------------------------------------------
// Skill availability (C# `PassiveSkillSourceViewModel`, `AttackSkillSourceViewModel`,
// `SkillAvailabilityInfo`, `AvailablePassiveSkillViewModel`, `AvailableAttackSkillViewModel`)

pub const PASSIVE_NOT_KNOWN: &str = "None of your Pals have this passive";
pub const PASSIVE_NOT_REACHABLE: &str =
    "Your Pals with this passive can't reach this target within the max breeding steps";
pub const PASSIVE_REQUIRES_SAME_TYPE: &str =
    "The target Pal can only use other Pals of the same type; none of those Pals have this passive";
pub const PASSIVE_WILD_DISABLED: &str =
    "This passive is available from Wild Pals, but Wild Pals are disabled";
pub const PASSIVE_WILD_NOT_KNOWN: &str = "No available wild Pal has this passive";
pub const PASSIVE_SURGERY_DISABLED: &str = "Surgery is not allowed for this passive";
pub const PASSIVE_SURGERY_UNAFFORDABLE: &str = "Surgery for this passive exceeds the max gold cost";
pub const ATTACK_NOT_INHERITABLE: &str = "Cannot be inherited";
pub const ATTACK_NOT_KNOWN: &str = "No Pals know this attack";
pub const ATTACK_NOT_REACHABLE: &str =
    "Your Pals that know this attack can't reach this target within the max breeding steps";
pub const ATTACK_REQUIRES_SAME_TYPE: &str =
    "The target Pal can only use other Pals of the same type; none of those Pals know this attack";
pub const ATTACK_WILD_DISABLED: &str =
    "This attack is available from Wild Pals, but Wild Pals are disabled";
pub const ATTACK_WILD_NOT_KNOWN: &str = "No available wild Pal has this attack";

/// Whether an included source Pal can bring a skill to the target (C#
/// `OwnedSkillAvailabilityInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedInfo {
    /// An included Pal has the skill.
    pub has_carrier: bool,
    /// One of those Pals' species can breed into the target at all.
    pub has_compatible_carrier: bool,
    /// ...within Max Breeding Steps.
    pub within_breeding_limit: bool,
    /// The target can only be bred from its own species.
    pub target_requires_same_type: bool,
}

impl OwnedInfo {
    fn from_carriers(carrier_steps: impl Iterator<Item = i32>, limits: &SkillLimits) -> OwnedInfo {
        let min = carrier_steps.min();
        let has_carrier = min.is_some();
        let min = min.unwrap_or(NOT_REACHABLE_BREEDING_STEPS);
        let has_compatible_carrier = min < NOT_REACHABLE_BREEDING_STEPS;
        OwnedInfo {
            has_carrier,
            has_compatible_carrier,
            within_breeding_limit: has_compatible_carrier && limits.within_steps(min),
            target_requires_same_type: limits.target_requires_same_type,
        }
    }

    pub fn is_available(&self) -> bool {
        self.has_carrier && self.has_compatible_carrier && self.within_breeding_limit
    }

    fn requires_same_type_warning(&self) -> bool {
        !self.is_available()
            && (self.target_requires_same_type || self.has_carrier && !self.has_compatible_carrier)
    }

    fn warning(
        &self,
        same_type: &'static str,
        not_known: &'static str,
        not_reachable: &'static str,
    ) -> Option<&'static str> {
        if self.requires_same_type_warning() {
            Some(same_type)
        } else if !self.has_carrier {
            Some(not_known)
        } else if !self.within_breeding_limit {
            Some(not_reachable)
        } else {
            None
        }
    }
}

/// Why a skill can or can't come from a wild Pal (C# `WildSkillAvailabilityInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildInfo {
    pub has_carrier: bool,
    /// Max Wild Pals is above 0.
    pub enabled: bool,
}

impl WildInfo {
    pub fn is_available(&self) -> bool {
        self.has_carrier && self.enabled
    }

    fn warning(&self, not_known: &'static str, disabled: &'static str) -> Option<&'static str> {
        if self.is_available() {
            None
        } else if !self.has_carrier {
            Some(not_known)
        } else {
            Some(disabled)
        }
    }
}

/// Whether surgery can add a passive (C# `SurgeryPassiveAvailabilityInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurgeryInfo {
    /// Checked in the surgery list.
    pub enabled: bool,
    /// Costs no more than Max gold.
    pub affordable: bool,
}

impl SurgeryInfo {
    pub fn is_available(&self) -> bool {
        self.enabled && self.affordable
    }
}

/// Every way a passive could reach the target. `surgery` is `None` when the game has no
/// surgery for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassiveAvailability {
    pub owned: OwnedInfo,
    pub wild: WildInfo,
    pub surgery: Option<SurgeryInfo>,
}

impl PassiveAvailability {
    pub fn is_available(&self) -> bool {
        self.owned.is_available()
            || self.wild.is_available()
            || self.surgery.is_some_and(|s| s.is_available())
    }

    /// One line per way that fails, in the original order; empty when available.
    pub fn warnings(&self) -> Vec<&'static str> {
        if self.is_available() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        lines.extend(self.owned.warning(
            PASSIVE_REQUIRES_SAME_TYPE,
            PASSIVE_NOT_KNOWN,
            PASSIVE_NOT_REACHABLE,
        ));
        lines.extend(
            self.wild
                .warning(PASSIVE_WILD_NOT_KNOWN, PASSIVE_WILD_DISABLED),
        );
        if let Some(s) = self.surgery
            && !s.is_available()
        {
            lines.push(if s.enabled {
                PASSIVE_SURGERY_UNAFFORDABLE
            } else {
                PASSIVE_SURGERY_DISABLED
            });
        }
        lines
    }
}

/// Every way an attack could reach the target (C# `AttackSkillAvailabilityInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackAvailability {
    pub can_inherit: bool,
    pub owned: OwnedInfo,
    pub wild: WildInfo,
}

impl AttackAvailability {
    pub fn is_available(&self) -> bool {
        self.can_inherit && (self.owned.is_available() || self.wild.is_available())
    }

    /// One line per way that fails, in the original order; empty when available.
    pub fn warnings(&self) -> Vec<&'static str> {
        if self.is_available() {
            Vec::new()
        } else if !self.can_inherit {
            vec![ATTACK_NOT_INHERITABLE]
        } else {
            let mut lines = Vec::new();
            lines.extend(self.owned.warning(
                ATTACK_REQUIRES_SAME_TYPE,
                ATTACK_NOT_KNOWN,
                ATTACK_NOT_REACHABLE,
            ));
            lines.extend(
                self.wild
                    .warning(ATTACK_WILD_NOT_KNOWN, ATTACK_WILD_DISABLED),
            );
            lines
        }
    }
}

/// The settings every skill is checked against: the target, the Solve tab's limits, the
/// Filters tab's wild Pals, and the surgery list.
#[derive(Debug, Clone, Default)]
pub struct SkillSettings {
    pub target: Option<PalIdx>,
    pub max_breeding_steps: i32,
    /// Max Wild Pals is above 0.
    pub wild_enabled: bool,
    pub banned_wild_pals: HashSet<PalIdx>,
    pub allowed_surgery_passives: HashSet<PassiveIdx>,
    pub max_gold_cost: i32,
}

impl SkillSettings {
    pub fn new(av: &Availability<'_>) -> SkillSettings {
        SkillSettings {
            target: av.target,
            // The last numbers the boxes held, as the original's number boxes keep them.
            max_breeding_steps: av.solver.last_breeding_steps,
            wild_enabled: av.solver.last_wild_pals > 0,
            banned_wild_pals: av
                .filters
                .wild_pals
                .iter()
                .filter(|(_, on)| !on)
                .map(|(pal, _)| *pal)
                .collect(),
            allowed_surgery_passives: av
                .surgery
                .passives
                .iter()
                .filter(|(_, on)| *on)
                .map(|(skill, _)| *skill)
                .collect(),
            // The last number the box held, as the solver uses it.
            max_gold_cost: av.surgery.max_gold_cost,
        }
    }
}

/// [`SkillSettings`] plus what follows from the target.
struct SkillLimits<'a> {
    settings: &'a SkillSettings,
    target_requires_same_type: bool,
}

impl<'a> SkillLimits<'a> {
    fn new(db: &GameData, settings: &'a SkillSettings) -> SkillLimits<'a> {
        let mut limits = SkillLimits {
            settings,
            target_requires_same_type: false,
        };
        limits.target_requires_same_type = settings.target.is_some_and(|target| {
            db.pal_entries()
                .filter(|(pal, _)| *pal != target)
                .all(|(pal, _)| limits.steps(db, pal) == NOT_REACHABLE_BREEDING_STEPS)
        });
        limits
    }

    /// Fewest breedings from `pal` to the target; 0 with no target chosen.
    fn steps(&self, db: &GameData, pal: PalIdx) -> i32 {
        match self.settings.target {
            None => 0,
            Some(target) => db
                .min_breeding_steps(pal, target)
                .unwrap_or(NOT_REACHABLE_BREEDING_STEPS),
        }
    }

    fn within_steps(&self, steps: i32) -> bool {
        steps <= self.settings.max_breeding_steps
    }

    /// Wild species that may be used: not the target, allowed in Filters, and close enough.
    fn wild_species<'d>(&'d self, db: &'d GameData) -> impl Iterator<Item = PalIdx> + 'd {
        db.pal_entries().map(|(pal, _)| pal).filter(move |&pal| {
            Some(pal) != self.settings.target
                && !self.settings.banned_wild_pals.contains(&pal)
                && self.within_steps(self.steps(db, pal))
        })
    }
}

/// Why each skill in the pickers is or isn't available. Empty before a save loads: then
/// nothing is marked.
#[derive(Debug, Clone, Default)]
pub struct SkillAvailability {
    pub passives: HashMap<PassiveIdx, PassiveAvailability>,
    pub attacks: HashMap<AttackIdx, AttackAvailability>,
}

impl SkillAvailability {
    /// The passive's warning lines; empty when it's available or no save is loaded.
    pub fn passive_warnings(&self, skill: PassiveIdx) -> Vec<&'static str> {
        self.passives
            .get(&skill)
            .map(PassiveAvailability::warnings)
            .unwrap_or_default()
    }

    /// The attack's warning lines; empty when it's available or no save is loaded.
    pub fn attack_warnings(&self, skill: AttackIdx) -> Vec<&'static str> {
        self.attacks
            .get(&skill)
            .map(AttackAvailability::warnings)
            .unwrap_or_default()
    }
}

/// Checks every passive and attack in the pickers against the included source Pals, the
/// allowed wild Pals, surgery, and the target.
pub fn skill_availability(av: &Availability<'_>, catalogs: &Catalogs) -> SkillAvailability {
    let Some(world) = av.world else {
        return SkillAvailability::default();
    };
    let settings = SkillSettings::new(av);
    let check = |avoid: bool| {
        let owned: Vec<&PalInstance> = search_pals(av.db, Some(world), av.tree, av.filters, avoid)
            .into_iter()
            .filter_map(|i| world.pals.get(i))
            .collect();
        check_skills(av.db, catalogs, &owned, &settings)
    };
    if !avoids_philanthropist(av.db, av.solver, av.wanted) {
        return check(false);
    }
    // Picking Philanthropist brings its Pals back, so it's judged with them included.
    let mut skills = check(true);
    skills.passives.extend(
        check(false)
            .passives
            .into_iter()
            .filter(|(skill, _)| speeds_breeding(av.db, *skill)),
    );
    skills
}

/// [`skill_availability`] for a given list of owned Pals.
pub fn check_skills(
    db: &GameData,
    catalogs: &Catalogs,
    owned: &[&PalInstance],
    settings: &SkillSettings,
) -> SkillAvailability {
    let limits = SkillLimits::new(db, settings);

    // Passives: which species carry each one.
    let mut passive_carriers: HashMap<PassiveIdx, HashSet<PalIdx>> = HashMap::new();
    for pal in owned {
        for skill in &pal.passives {
            if let PassiveRef::Known(i) = skill {
                passive_carriers.entry(*i).or_default().insert(pal.pal);
            }
        }
    }
    let wild_passives: HashSet<PassiveIdx> = limits
        .wild_species(db)
        .flat_map(|pal| db.guaranteed_passives(pal))
        .filter_map(|skill| match skill {
            PassiveRef::Known(i) => Some(i),
            _ => None,
        })
        .collect();
    let passives = catalogs
        .passives
        .iter()
        .map(|option| {
            let skill = option.skill;
            let carriers = passive_carriers.get(&skill);
            let info = db.passive(skill);
            let availability = PassiveAvailability {
                owned: OwnedInfo::from_carriers(
                    carriers
                        .into_iter()
                        .flatten()
                        .map(|&pal| limits.steps(db, pal)),
                    &limits,
                ),
                wild: WildInfo {
                    has_carrier: wild_passives.contains(&skill),
                    enabled: settings.wild_enabled,
                },
                surgery: info.supports_surgery.then(|| SurgeryInfo {
                    enabled: settings.allowed_surgery_passives.contains(&skill),
                    affordable: info.surgery_cost <= settings.max_gold_cost,
                }),
            };
            (skill, availability)
        })
        .collect();

    // Attacks: an owned Pal knows its own attacks and everything its species learns.
    let owned_species: HashSet<PalIdx> = owned.iter().map(|pal| pal.pal).collect();
    let mut attack_carriers: HashMap<AttackIdx, HashSet<PalIdx>> = HashMap::new();
    for pal in owned {
        let learned = db
            .pal(pal.pal)
            .attack_leveling
            .iter()
            .map(|entry| db.attack_by_internal_name(&entry.attack_internal_id));
        for skill in pal.attacks.iter().cloned().chain(learned) {
            if let AttackRef::Known(i) = skill {
                attack_carriers.entry(i).or_default().insert(pal.pal);
            }
        }
    }
    let wild_attacks: HashSet<AttackIdx> = limits
        .wild_species(db)
        .filter(|pal| !owned_species.contains(pal))
        .flat_map(|pal| {
            let min_level = db.pal(pal).min_wild_level.unwrap_or(1);
            let later = db
                .attack_leveling(pal)
                .into_iter()
                .filter(move |(_, level)| *level > min_level)
                .map(|(skill, _)| skill);
            db.wild_attacks(pal).into_iter().chain(later)
        })
        .filter_map(|skill| match skill {
            AttackRef::Known(i) => Some(i),
            _ => None,
        })
        .collect();
    let attacks = catalogs
        .attacks
        .iter()
        .map(|option| {
            let skill = option.skill;
            let carriers = attack_carriers.get(&skill);
            (
                skill,
                AttackAvailability {
                    can_inherit: db.attack(skill).can_inherit,
                    owned: OwnedInfo::from_carriers(
                        carriers
                            .into_iter()
                            .flatten()
                            .map(|&pal| limits.steps(db, pal)),
                        &limits,
                    ),
                    wild: WildInfo {
                        has_carrier: wild_attacks.contains(&skill),
                        enabled: settings.wild_enabled,
                    },
                },
            )
        })
        .collect();

    SkillAvailability { passives, attacks }
}

/// Empty when `name` can be used: not blank, and not another preset's name.
pub fn validate_preset_name(presets: &[Preset], name: &str, except: Option<usize>) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "Enter a name.".into();
    }
    let taken = presets
        .iter()
        .enumerate()
        .any(|(i, p)| except != Some(i) && eq_ignore_case(&p.name, trimmed));
    if taken {
        format!("There's already a preset named \"{trimmed}\".")
    } else {
        String::new()
    }
}

/// The line under a preset's name.
pub fn preset_summary(db: &GameData, preset: &Preset) -> String {
    let name_of = |skill: PassiveIdx| {
        let p = db.passive(skill);
        if p.name.trim().is_empty() {
            p.internal_name.clone()
        } else {
            p.name.clone()
        }
    };
    let required: Vec<String> = preset.required.iter().copied().map(name_of).collect();
    let optional: Vec<String> = preset.optional.iter().copied().map(name_of).collect();
    if required.is_empty() && optional.is_empty() {
        return "No passives".into();
    }
    let mut parts = Vec::new();
    if !required.is_empty() {
        parts.push(format!("Required: {}", required.join(", ")));
    }
    if !optional.is_empty() {
        parts.push(format!("Optional: {}", optional.join(", ")));
    }
    parts.join(" · ")
}

/// Renames a preset and puts it back in name order. The name must already be valid.
pub fn rename_preset(presets: &mut Vec<Preset>, index: usize, name: &str) {
    if index >= presets.len() {
        return;
    }
    let mut preset = presets.remove(index);
    preset.name = name.trim().to_owned();
    let at = presets
        .iter()
        .take_while(|p| culture_compare(&p.name, &preset.name) != std::cmp::Ordering::Greater)
        .count();
    presets.insert(at, preset);
}

/// Adds a preset in name order. Passives: no repeats, at most four each list.
pub fn add_preset(
    presets: &mut Vec<Preset>,
    name: &str,
    required: Vec<PassiveIdx>,
    optional: Vec<PassiveIdx>,
) {
    let preset = Preset {
        name: name.trim().to_owned(),
        required: clean_passives(required),
        optional: clean_passives(optional),
    };
    let at = presets
        .iter()
        .take_while(|p| culture_compare(&p.name, &preset.name) != std::cmp::Ordering::Greater)
        .count();
    presets.insert(at, preset);
}

fn clean_passives(skills: Vec<PassiveIdx>) -> Vec<PassiveIdx> {
    let mut out = Vec::new();
    for skill in skills {
        if !out.contains(&skill) {
            out.push(skill);
        }
    }
    out.truncate(MAX_PASSIVES);
    out
}

pub const PASSIVE_HELP: &str = "Up to 4 required and 4 optional. Required skills must land on the result. Optional skills are used when they fit.";
pub const ATTACK_HELP: &str = "Up to 6. Every attack chosen here must be on the bred pal. Only attacks that can be passed down by breeding are listed.";

#[cfg(test)]
mod tests {
    use super::*;

    /// Each section Reset clears only its own boxes.
    #[test]
    fn section_resets_clear_only_their_boxes() {
        let full = || {
            let mut e = TargetEditor {
                species: Some(PalIdx(3)),
                species_query: "Lamball".into(),
                gender: Gender::Female,
                passive_message: "p".into(),
                attack_message: "a".into(),
                ..TargetEditor::default()
            };
            e.required[0].query = "Lucky".into();
            e.optional[1].query = "Swift".into();
            e.attacks[2].query = "Ice Missile".into();
            for i in 0..3 {
                e.set_iv(i, "50");
            }
            e
        };

        let mut e = full();
        e.clear_ivs();
        let want = TargetEditor {
            min_hp: String::new(),
            min_attack: String::new(),
            min_defense: String::new(),
            ..full()
        };
        assert_eq!(e, want);

        let mut e = full();
        e.clear_skills();
        let blank = TargetEditor::default();
        let want = TargetEditor {
            required: blank.required,
            optional: blank.optional,
            attacks: blank.attacks,
            passive_message: String::new(),
            attack_message: String::new(),
            ..full()
        };
        assert_eq!(e, want);
    }

    #[test]
    fn empty_form_asks_for_a_pal() {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        let editor = TargetEditor::default();
        let v = view(&editor, &catalogs);
        assert!(!v.has_species && !v.is_valid);
        assert_eq!(v.summary, "No target yet. Choose a Pal species to start.");
        assert_eq!(
            v.details,
            "Choose a Pal to see what the solver will search for."
        );
        assert!(catalogs.species.len() > 100);
        assert!(
            catalogs
                .passives
                .iter()
                .all(|p| db.passive(p.skill).is_standard)
        );
        assert!(
            catalogs
                .attacks
                .iter()
                .all(|a| db.attack(a.skill).can_inherit)
        );
    }

    #[test]
    fn picking_a_species_makes_the_target_ready() {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        let mut editor = TargetEditor::default();
        let lamball = catalogs
            .species
            .iter()
            .position(|s| s.name == "Lamball")
            .unwrap();
        editor.pick_species(&catalogs, lamball);
        let v = view(&editor, &catalogs);
        assert!(v.is_valid);
        assert!(v.summary.starts_with("Looking for a Lamball"));
        assert!(v.summary.contains("of any gender"));
        editor.set_gender(Gender::Male);
        let v = view(&editor, &catalogs);
        assert!(v.summary.contains("a male Lamball"));
    }

    #[test]
    fn ivs_and_duplicate_passives() {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, 0);
        editor.set_iv(0, "101");
        let v = view(&editor, &catalogs);
        assert!(!v.is_valid && v.has_problem);
        assert!(v.validation.contains("Minimum HP must be from 0 to 100"));
        editor.set_iv(0, "50");
        editor.pick_passive(&catalogs, true, 0, 0);
        editor.pick_passive(&catalogs, true, 1, 0);
        assert_eq!(
            editor.passive_message,
            format!("{} is already on this target.", catalogs.passives[0].name)
        );
        assert!(editor.required[1].selected.is_none());
    }

    #[test]
    fn species_search_uses_the_label() {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        let lamball = catalogs
            .species
            .iter()
            .find(|s| s.name == "Lamball")
            .unwrap();
        assert_eq!(lamball.search_text(), format!("Lamball (#{})", lamball.dex));
        assert!(lamball.matches("lamb"));
        // FuzzySharp scores these 86 and 80 (checked against the package): over 80 matches.
        assert!(lamball.matches("lmaball"), "a near miss matches");
        assert!(!lamball.matches("lmabll zz"), "a far miss doesn't");
        assert!(lamball.matches(&format!("#{}", lamball.dex)));
        assert!(lamball.matches(""));
        assert!(!lamball.matches("zzzz-no-such"));
    }

    #[test]
    fn preset_names() {
        let mut presets = Vec::new();
        add_preset(&mut presets, "Workers", vec![], vec![]);
        assert_eq!(validate_preset_name(&presets, "  ", None), "Enter a name.");
        assert!(validate_preset_name(&presets, "workers", None).contains("already a preset"));
        assert_eq!(validate_preset_name(&presets, "workers", Some(0)), "");
    }
}
