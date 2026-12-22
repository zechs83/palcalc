//! What the Target tab shows and how its pickers behave (C# `TargetSelectionViewModel`,
//! `PalSpeciesOption`, `PassiveSkillOption`, `AttackSkillOption`, `PassiveSlotViewModel`,
//! `AttackSlotViewModel`, `GenderChoice`, and `PassivePresetListViewModel`), with the same
//! words and the same rules.
//!
//! The Target tab's editor is never saved: each launch starts empty. Presets are saved in
//! `data/presets.json`. The Breeding Dashboard & Tree will use this same editor.

use std::collections::HashSet;

use palcalc_data::{AttackIdx, AttackRef, GameData, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_savegame::{PalInstance, WorldContents};

use crate::english::with_article;
use crate::filters::{GuildNode, source_pals};
use crate::load_save::contains_ignore_case;
use crate::remembered::SolverBoxes;
use crate::remembered::{
    FilterChoices, MAX_PASSIVES, MAX_REQUIRED_ATTACKS, Preset, SurgeryChoices, culture_compare,
    eq_ignore_case, ordinal_ignore_case,
};
use crate::search::read_limits;

/// A Pal the target picker can choose (C# `PalSpeciesOption`).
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
    /// C# `PalSpeciesOption.Matches`: name contains, or Paldeck prefix / padded number.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        if contains_ignore_case(&self.name, query) {
            return true;
        }
        if self.dex.is_empty() {
            return false;
        }
        let typed = query.strip_prefix('#').unwrap_or(query);
        if typed.is_empty() {
            return false;
        }
        if self.dex.starts_with(typed) {
            return true;
        }
        let (head, suffix) = match typed.split_once('.') {
            Some((h, s)) => (h, Some(s)),
            None => (typed, None),
        };
        let Ok(number) = head.parse::<i32>() else {
            return false;
        };
        // NumberStyles.None: no sign, no spaces. parse allows a leading +, so reject that.
        if head.starts_with('+') || head.starts_with('-') {
            return false;
        }
        let dex_no: i32 = self
            .dex
            .split('.')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(-1);
        if number != dex_no {
            return false;
        }
        match suffix {
            None => true,
            Some("1") => self.dex.ends_with(".1"),
            Some(_) => false,
        }
    }
}

/// A standard passive the target can ask for (C# `PassiveSkillOption`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveOption {
    pub skill: PassiveIdx,
    pub name: String,
}

impl PassiveOption {
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        query.is_empty() || contains_ignore_case(&self.name, query)
    }
}

/// An inheritable attack the target can require (C# `AttackSkillOption`).
/// `element` is the English name from the game data. C# leaves that name empty
/// (the JSON `Name` never fills `PalElement`'s `englishName`), so the Avalonia
/// list hides the element; Rust shows it, which is what the picker was written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackOption {
    pub skill: AttackIdx,
    pub name: String,
    pub element: String,
}

impl AttackOption {
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        query.is_empty()
            || contains_ignore_case(&self.name, query)
            || contains_ignore_case(&self.element, query)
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
    pub world: Option<&'a WorldContents>,
    pub tree: &'a [GuildNode],
    pub filters: &'a FilterChoices,
    pub surgery: &'a SurgeryChoices,
    pub solver: &'a SolverBoxes,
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

    /// Reset: empty form, gender Any, lists unfiltered.
    pub fn reset(&mut self) {
        *self = TargetEditor::default();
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

fn skill_internal(db: &GameData, skill: &PassiveRef) -> Option<String> {
    let name = match skill {
        PassiveRef::Known(i) => db.passive(*i).internal_name.clone(),
        PassiveRef::Random => palcalc_data::RANDOM_INTERNAL_NAME.into(),
        PassiveRef::Unrecognized(n) => n.clone(),
    };
    if name.trim().is_empty() {
        None
    } else {
        Some(name)
    }
}

fn attack_internal(db: &GameData, skill: &AttackRef) -> Option<String> {
    let name = match skill {
        AttackRef::Known(i) => db.attack(*i).internal_name.clone(),
        AttackRef::Random => palcalc_data::RANDOM_INTERNAL_NAME.into(),
        AttackRef::Unrecognized(n) => n.clone(),
    };
    if name.trim().is_empty() {
        None
    } else {
        Some(name)
    }
}

fn add_name(set: &mut HashSet<String>, name: Option<String>) {
    if let Some(n) = name {
        set.insert(n.to_ascii_lowercase());
    }
}

/// Passives that are on an included source Pal, an allowed wild Pal, or a surgery option.
/// Before a save loads, every catalog passive counts as available.
pub fn available_passives(av: &Availability<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    if let Some(world) = av.world {
        for i in source_pals(Some(world), av.tree, av.filters) {
            if let Some(pal) = world.pals.get(i) {
                for skill in &pal.passives {
                    add_name(&mut names, skill_internal(av.db, skill));
                }
            }
        }
        let wild_ok = read_limits(av.solver, crate::search::processor_count())
            .ok()
            .is_some_and(|l| l.max_wild_pals > 0);
        if wild_ok {
            for &(pal, on) in &av.filters.wild_pals {
                if on {
                    for skill in av.db.guaranteed_passives(pal) {
                        add_name(&mut names, skill_internal(av.db, &skill));
                    }
                }
            }
        }
    }
    for &(skill, on) in &av.surgery.passives {
        if on {
            add_name(&mut names, Some(av.db.passive(skill).internal_name.clone()));
        }
    }
    if av.world.is_none() {
        for option in Catalogs::new(av.db).passives {
            add_name(
                &mut names,
                Some(av.db.passive(option.skill).internal_name.clone()),
            );
        }
    }
    names
}

/// Attacks an included source Pal has or can learn, plus allowed wild Pals' leveling
/// attacks when wild Pals are allowed. `None` before a save loads (no warnings).
pub fn available_attacks(av: &Availability<'_>) -> Option<HashSet<String>> {
    let world = av.world?;
    let mut names = HashSet::new();
    let add_pal = |names: &mut HashSet<String>, pal: &PalInstance| {
        for skill in &pal.attacks {
            add_name(names, attack_internal(av.db, skill));
        }
        for (skill, _) in av.db.attack_leveling(pal.pal) {
            add_name(names, attack_internal(av.db, &skill));
        }
    };
    for i in source_pals(Some(world), av.tree, av.filters) {
        if let Some(pal) = world.pals.get(i) {
            add_pal(&mut names, pal);
        }
    }
    let wild_ok = read_limits(av.solver, crate::search::processor_count())
        .ok()
        .is_some_and(|l| l.max_wild_pals > 0);
    if wild_ok {
        for &(pal, on) in &av.filters.wild_pals {
            if on {
                for (skill, _) in av.db.attack_leveling(pal) {
                    add_name(&mut names, attack_internal(av.db, &skill));
                }
            }
        }
    }
    Some(names)
}

pub const PASSIVE_WARNING: &str =
    "This passive is not on any included source pal, allowed wild pal, or surgery option.";
pub const ATTACK_WARNING: &str =
    "No included source pal or allowed wild pal knows or can learn this attack.";

pub fn passive_warning(
    db: &GameData,
    available: &HashSet<String>,
    skill: PassiveIdx,
) -> Option<&'static str> {
    let name = db.passive(skill).internal_name.to_ascii_lowercase();
    if available.contains(&name) {
        None
    } else {
        Some(PASSIVE_WARNING)
    }
}

pub fn attack_warning(
    db: &GameData,
    available: Option<&HashSet<String>>,
    skill: AttackIdx,
) -> Option<&'static str> {
    // No save loaded: every attack is listed without a warning.
    let available = available?;
    let name = db.attack(skill).internal_name.to_ascii_lowercase();
    if available.contains(&name) {
        None
    } else {
        Some(ATTACK_WARNING)
    }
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
    fn species_search_matches_dex_and_name() {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        let lamball = catalogs
            .species
            .iter()
            .find(|s| s.name == "Lamball")
            .unwrap();
        assert!(lamball.matches("lamb"));
        assert!(lamball.matches(&lamball.dex));
        assert!(lamball.matches(&format!("#{}", lamball.dex)));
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
