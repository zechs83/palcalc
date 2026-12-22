//! The Breeding Dashboard & Tree workspace (C# `TargetPalListViewModel`,
//! `SavedTargetPalViewModel`, and `MainWindowViewModel.ResetSettingsToDefaults`):
//! the Target Pals cards, their labels, and putting every setting back to its default.
//!
//! Cards are saved in `data/targets.json`. Which card is selected, and each card's last
//! search, stay in memory for this session only. At launch no card is selected, so the
//! shared Target editor still starts empty.

use palcalc_data::{AttackIdx, GameData, Gender, PalIdx, PassiveIdx};

use crate::filters;
use crate::remembered::{
    GameSettingsBoxes, Remembered, SavedTarget, SolverBoxes, SurgeryChoices, TargetGender,
};
use crate::target::{Catalogs, Slot, TargetEditor};

/// Empty-tree title on the dashboard (C# `BreedingTreeViewModel.EmptyTitle`).
pub const EMPTY_TITLE: &str = "No breeding path yet";
/// Empty-tree message (C# `BreedingTreeViewModel.EmptyMessage`).
pub const EMPTY_MESSAGE: &str = "Pick a Target Pal on the right and press Run. The fastest path opens here when the search finishes.";
/// Shown after the card that owned a running search is deleted.
pub const SEARCH_STOPPED_DELETED: &str = "Search stopped because its Target Pal was deleted.";

pub const RESET_TITLE: &str = "Reset all settings?";
pub const RESET_MESSAGE: &str = "This puts Game Settings, the solver and surgery settings, Filters (containers, allowed Pals, and guild and player checks), and Start here next time back to their defaults.\n\nYour Target Pals, their breeding paths, your Passive Skill Presets, and your recent saves are kept.";
pub const RESET_CONFIRM: &str = "Reset settings";

/// One card in the Target Pals list. A card can lose its species without being removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPalCard {
    pub id: String,
    pub pal: Option<PalIdx>,
    /// Kept so a card whose species was cleared can still name what it used to be.
    pub species_internal: String,
    pub gender: TargetGender,
    pub required: Vec<PassiveIdx>,
    pub optional: Vec<PassiveIdx>,
    pub attacks: Vec<AttackIdx>,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// What one card shows in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    pub id: String,
    pub species_name: String,
    pub passives_summary: String,
    pub initials: String,
    pub selected: bool,
}

/// The in-memory Target Pals list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPals {
    pub cards: Vec<TargetPalCard>,
    /// Index of the open card, or none (launch, after New, or an empty list).
    pub selected: Option<usize>,
    /// The card that owns the search now running, if any.
    pub running_id: Option<String>,
    next_id: u64,
}

impl Default for TargetPals {
    fn default() -> Self {
        TargetPals {
            cards: Vec::new(),
            selected: None,
            running_id: None,
            next_id: 1,
        }
    }
}

impl TargetPals {
    /// Puts saved cards back. Nothing is selected and the editor is left alone
    /// (C# `TargetPalListViewModel.Restore`).
    pub fn restore(db: &GameData, saved: &[SavedTarget]) -> TargetPals {
        let mut list = TargetPals::default();
        for target in saved {
            if list.cards.iter().any(|c| c.id == target.id) {
                continue;
            }
            list.cards.push(card_from_saved(db, target));
        }
        // New cards count on from the highest saved counter id, so a restart doesn't
        // hand out an id a saved card already has. Other ids (older GUIDs) can't clash
        // with a counter often; `new_id` skips any that do.
        let highest = list
            .cards
            .iter()
            .filter_map(|c| u64::from_str_radix(&c.id, 16).ok())
            .max()
            .unwrap_or(0);
        list.next_id = list.next_id.max(highest.saturating_add(1));
        list
    }

    /// Cards that still have a species, in list order, for `targets.json`.
    pub fn saved_targets(&self) -> Vec<SavedTarget> {
        self.cards.iter().filter_map(card_to_saved).collect()
    }

    pub fn selected_card(&self) -> Option<&TargetPalCard> {
        self.selected.and_then(|i| self.cards.get(i))
    }

    fn selected_id(&self) -> Option<&str> {
        self.selected_card().map(|c| c.id.as_str())
    }

    fn new_id(&mut self) -> String {
        // C# uses Guid.NewGuid().ToString("N"): 32 hex digits. The value itself is
        // only a key; a counter is enough and stays the same across a test run. It
        // must never match a card already in the list (restored ones included):
        // cards share search results by id, and loading drops a repeated id.
        loop {
            let id = format!("{:032x}", self.next_id);
            self.next_id += 1;
            if !self.cards.iter().any(|c| c.id == id) {
                return id;
            }
        }
    }

    /// Writes the editor onto the open card, if there is one.
    pub fn remember_current(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        let Some(i) = self.selected else {
            return;
        };
        let id = self.cards[i].id.clone();
        self.cards[i] = capture_card(db, editor, catalogs, id);
    }

    /// First species pick with no card selected starts a card (C# `OnTargetChanged`).
    /// While a card is open, editor changes rewrite that card in place.
    pub fn editor_changed(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        if self.selected.is_some() {
            self.remember_current(db, editor, catalogs);
            return;
        }
        if editor.species.is_some() {
            self.add_from_editor(db, editor, catalogs);
        }
    }

    fn add_from_editor(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        let id = self.new_id();
        self.cards.push(capture_card(db, editor, catalogs, id));
        self.selected = Some(self.cards.len() - 1);
    }

    /// C# `New`: keep the open card, clear the editor, leave a running search alone.
    /// Returns true when the visible search session should be cleared.
    pub fn new_target(
        &mut self,
        db: &GameData,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> bool {
        self.remember_current(db, editor, catalogs);
        if self.selected.is_none() && editor.species.is_some() {
            self.add_from_editor(db, editor, catalogs);
        }
        self.selected = None;
        editor.reset();
        true
    }

    /// C# `Select`. Same card is a no-op. Returns true when the editor and session
    /// should be loaded from the card.
    pub fn select(
        &mut self,
        db: &GameData,
        index: usize,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> bool {
        if index >= self.cards.len() || self.selected == Some(index) {
            return false;
        }
        self.remember_current(db, editor, catalogs);
        self.selected = Some(index);
        apply_card(editor, catalogs, &self.cards[index]);
        true
    }

    /// C# `Delete`. `stop_search` is true when this card owned the running search.
    pub fn delete(
        &mut self,
        index: usize,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> DeleteResult {
        if index >= self.cards.len() {
            return DeleteResult {
                stop_search: false,
                load_selected: false,
                cleared_editor: false,
            };
        }
        let id = self.cards[index].id.clone();
        let stop_search = self.running_id.as_deref() == Some(id.as_str());
        let was_selected = self.selected == Some(index);
        self.cards.remove(index);
        if let Some(sel) = self.selected {
            if sel > index {
                self.selected = Some(sel - 1);
            } else if sel == index {
                self.selected = None;
            }
        }
        let mut load_selected = false;
        let mut cleared_editor = false;
        if was_selected {
            if self.cards.is_empty() {
                editor.reset();
                cleared_editor = true;
            } else {
                let neighbor = if index < self.cards.len() {
                    index
                } else {
                    self.cards.len() - 1
                };
                self.selected = Some(neighbor);
                apply_card(editor, catalogs, &self.cards[neighbor]);
                load_selected = true;
            }
        }
        if stop_search {
            self.running_id = None;
        }
        DeleteResult {
            stop_search,
            load_selected,
            cleared_editor,
        }
    }

    /// Before a search starts: make sure the editor has a card, then remember that card
    /// as the search owner (C# `EnsureCardForCurrentTarget` + `_runningTargetId`).
    pub fn search_started(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        if editor.species.is_none() {
            return;
        }
        if self.selected.is_none() {
            self.add_from_editor(db, editor, catalogs);
        } else {
            self.remember_current(db, editor, catalogs);
        }
        self.running_id = self.selected_id().map(str::to_owned);
    }

    /// After a search ends: paths belong to the card that started it. Returns that
    /// card's id, and whether the visible session should switch back to the open card.
    pub fn search_finished(&mut self) -> SearchFinish {
        let owner = self.running_id.take();
        let selected = self.selected_id().map(str::to_owned);
        let restore_selected = owner.as_deref() != selected.as_deref();
        SearchFinish {
            owner,
            restore_selected,
        }
    }

    /// True when a running search belongs to a card other than the one on screen
    /// (C# `IsSearchForAnotherTarget`). Clearing the editor then leaves the search going.
    pub fn search_is_for_another_target(&self) -> bool {
        match (&self.running_id, self.selected_id()) {
            (Some(running), selected) => selected != Some(running.as_str()),
            _ => false,
        }
    }
}

/// What `delete` did, so the window can stop a search and reload a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteResult {
    pub stop_search: bool,
    pub load_selected: bool,
    pub cleared_editor: bool,
}

/// What `search_finished` decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFinish {
    pub owner: Option<String>,
    pub restore_selected: bool,
}

/// Labels for one card (C# `SavedTargetPalViewModel.RefreshDisplay`).
pub fn card_view(db: &GameData, card: &TargetPalCard, selected: bool) -> CardView {
    let species_name = species_name(db, card);
    CardView {
        id: card.id.clone(),
        initials: initials(&species_name, Some(card.species_internal.as_str())),
        species_name,
        passives_summary: passives_summary(db, card),
        selected,
    }
}

fn species_name(db: &GameData, card: &TargetPalCard) -> String {
    match card.pal {
        Some(pal) => {
            let p = db.pal(pal);
            if !p.name.trim().is_empty() {
                p.name.clone()
            } else if !p.internal_name.trim().is_empty() {
                p.internal_name.clone()
            } else {
                "Unknown pal".into()
            }
        }
        None if card.species_internal.trim().is_empty() => "No species yet".into(),
        None => card.species_internal.clone(),
    }
}

fn passives_summary(db: &GameData, card: &TargetPalCard) -> String {
    let names: Vec<String> = card
        .required
        .iter()
        .chain(card.optional.iter())
        .map(|&p| passive_name(db, p))
        .filter(|n| !n.is_empty())
        .collect();
    let mut text = if !names.is_empty() {
        format!("Passives: {}", names.join(", "))
    } else if let Some(ivs) = iv_hint(card.iv_hp, card.iv_attack, card.iv_defense) {
        format!("No passives · {ivs}")
    } else {
        "No passives".into()
    };
    let attacks: Vec<String> = card
        .attacks
        .iter()
        .map(|&a| attack_name(db, a))
        .filter(|n| !n.is_empty())
        .collect();
    if !attacks.is_empty() {
        text.push_str(" · Attacks: ");
        text.push_str(&attacks.join(", "));
    }
    text
}

fn passive_name(db: &GameData, skill: PassiveIdx) -> String {
    let p = db.passive(skill);
    if p.name.trim().is_empty() {
        p.internal_name.clone()
    } else {
        p.name.clone()
    }
}

fn attack_name(db: &GameData, skill: AttackIdx) -> String {
    let a = db.attack(skill);
    if a.name.trim().is_empty() {
        a.internal_name.clone()
    } else {
        a.name.clone()
    }
}

fn iv_hint(hp: i32, attack: i32, defense: i32) -> Option<String> {
    let mut parts = Vec::new();
    if hp > 0 {
        parts.push(format!("HP {hp}"));
    }
    if attack > 0 {
        parts.push(format!("Attack {attack}"));
    }
    if defense > 0 {
        parts.push(format!("Defense {defense}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("IVs {}", parts.join(", ")))
    }
}

/// C# `PalIconLookup.Initials`: one word → first letter; two or more → first two initials.
pub fn initials(display_name: &str, internal_name: Option<&str>) -> String {
    let source = if display_name.trim().is_empty() {
        internal_name.unwrap_or("")
    } else {
        display_name
    };
    if source.trim().is_empty() {
        return "?".into();
    }
    let words: Vec<&str> = source
        .split([' ', '-', '_'])
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return "?".into();
    }
    if words.len() == 1 {
        return words[0]
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
    }
    let a = words[0].chars().next().unwrap_or('?').to_uppercase();
    let b = words[1].chars().next().unwrap_or('?').to_uppercase();
    format!("{a}{b}")
}

/// Snapshot of the editor for a card (C# `CaptureSnapshot`). Invalid IV text stores 0.
pub fn capture_card(
    db: &GameData,
    editor: &TargetEditor,
    catalogs: &Catalogs,
    id: String,
) -> TargetPalCard {
    let pal = editor.species;
    let species_internal = pal
        .map(|p| db.pal(p).internal_name.clone())
        .unwrap_or_default();
    TargetPalCard {
        id,
        pal,
        species_internal,
        gender: gender_of(editor.gender),
        required: editor.required_passives(catalogs),
        optional: editor.optional_passives(catalogs),
        attacks: editor.selected_attacks(catalogs),
        iv_hp: iv_or_zero(&editor.min_hp),
        iv_attack: iv_or_zero(&editor.min_attack),
        iv_defense: iv_or_zero(&editor.min_defense),
    }
}

/// Loads a card into the shared editor (C# `ApplySnapshot`).
pub fn apply_card(editor: &mut TargetEditor, catalogs: &Catalogs, card: &TargetPalCard) {
    editor.reset();
    editor.gender = match card.gender {
        TargetGender::Male => Gender::Male,
        TargetGender::Female => Gender::Female,
        TargetGender::Any => Gender::Wildcard,
    };
    editor.min_hp = iv_text(card.iv_hp);
    editor.min_attack = iv_text(card.iv_attack);
    editor.min_defense = iv_text(card.iv_defense);
    fill_passive(&mut editor.required, catalogs, &card.required);
    fill_passive(&mut editor.optional, catalogs, &card.optional);
    fill_attacks(editor, catalogs, &card.attacks);
    if let Some(pal) = card.pal {
        editor.species = Some(pal);
        if let Some(i) = catalogs.species_index(pal) {
            editor.species_query = catalogs.species[i].display.clone();
        }
    }
}

fn fill_passive(slots: &mut [Slot; 4], catalogs: &Catalogs, skills: &[PassiveIdx]) {
    let mut i = 0;
    for &skill in skills {
        if i >= slots.len() {
            break;
        }
        if let Some(index) = catalogs.passive_index(skill) {
            slots[i].selected = Some(index);
            slots[i].query = catalogs.passives[index].name.clone();
            i += 1;
        }
    }
}

fn fill_attacks(editor: &mut TargetEditor, catalogs: &Catalogs, skills: &[AttackIdx]) {
    let mut i = 0;
    for &skill in skills {
        if i >= editor.attacks.len() {
            break;
        }
        if let Some(index) = catalogs.attack_index(skill) {
            editor.attacks[i].selected = Some(index);
            editor.attacks[i].query = catalogs.attacks[index].name.clone();
            i += 1;
        }
    }
}

fn iv_or_zero(text: &str) -> i32 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    trimmed
        .parse::<i32>()
        .ok()
        .filter(|v| (0..=100).contains(v))
        .unwrap_or(0)
}

fn iv_text(value: i32) -> String {
    if value <= 0 {
        String::new()
    } else {
        value.to_string()
    }
}

fn gender_of(gender: Gender) -> TargetGender {
    match gender {
        Gender::Male => TargetGender::Male,
        Gender::Female => TargetGender::Female,
        _ => TargetGender::Any,
    }
}

fn card_from_saved(db: &GameData, target: &SavedTarget) -> TargetPalCard {
    TargetPalCard {
        id: target.id.clone(),
        pal: Some(target.pal),
        species_internal: db.pal(target.pal).internal_name.clone(),
        gender: target.gender,
        required: target.required.clone(),
        optional: target.optional.clone(),
        attacks: target.attacks.clone(),
        iv_hp: target.iv_hp,
        iv_attack: target.iv_attack,
        iv_defense: target.iv_defense,
    }
}

fn card_to_saved(card: &TargetPalCard) -> Option<SavedTarget> {
    Some(SavedTarget {
        id: card.id.clone(),
        pal: card.pal?,
        gender: card.gender,
        required: card.required.clone(),
        optional: card.optional.clone(),
        attacks: card.attacks.clone(),
        iv_hp: card.iv_hp,
        iv_attack: card.iv_attack,
        iv_defense: card.iv_defense,
    })
}

/// C# `MainWindowViewModel.ResetSettingsToDefaults`. Target Pals, presets, the loaded
/// save, recent saves, and the Target editor stay as they are.
pub fn reset_all_settings(db: &GameData, remembered: &mut Remembered) {
    remembered.game = GameSettingsBoxes::default();
    // Solver steps first: lowering breeding steps never bumps it, so the default sticks.
    remembered.solver = SolverBoxes::default();
    remembered.surgery = SurgeryChoices::new(db);
    filters::reset_to_defaults(db, &mut remembered.filters);
    remembered.start_on_dashboard = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remembered::Remembered;
    use palcalc_data::GameData;

    fn catalogs() -> (&'static GameData, Catalogs) {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        (db, catalogs)
    }

    fn lamball(catalogs: &Catalogs) -> usize {
        catalogs
            .species
            .iter()
            .position(|s| s.name == "Lamball")
            .expect("Lamball")
    }

    fn cattiva(catalogs: &Catalogs) -> usize {
        catalogs
            .species
            .iter()
            .position(|s| s.name == "Cattiva")
            .expect("Cattiva")
    }

    #[test]
    fn picking_a_species_adds_a_card_and_new_keeps_it() {
        let (db, catalogs) = catalogs();
        let mut list = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, Some(0));
        let view = card_view(db, &list.cards[0], true);
        assert_eq!(view.species_name, "Lamball");
        assert_eq!(view.passives_summary, "No passives");
        assert_eq!(view.initials, "L");

        list.new_target(db, &mut editor, &catalogs);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, None);
        assert!(editor.species.is_none());
    }

    #[test]
    fn restore_selects_nothing() {
        let (db, catalogs) = catalogs();
        let pal = catalogs.species[lamball(&catalogs)].pal;
        let saved = SavedTarget {
            id: "abc".into(),
            pal,
            gender: TargetGender::Any,
            required: vec![],
            optional: vec![],
            attacks: vec![],
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        };
        let list = TargetPals::restore(db, &[saved]);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, None);
        assert_eq!(card_view(db, &list.cards[0], false).species_name, "Lamball");
    }

    #[test]
    fn a_new_card_after_a_restart_gets_its_own_id() {
        let (db, catalogs) = catalogs();
        // A first launch makes one card and saves it.
        let mut first = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        first.editor_changed(db, &editor, &catalogs);
        let saved = first.saved_targets();
        assert_eq!(saved.len(), 1);

        // After a restart that card comes back, and a new one is made.
        let mut list = TargetPals::restore(db, &saved);
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, cattiva(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 2);
        assert_ne!(
            list.cards[0].id, list.cards[1].id,
            "the new card's id is its own"
        );

        // Saving and loading again keeps both cards.
        let again = TargetPals::restore(db, &list.saved_targets());
        assert_eq!(again.cards.len(), 2);

        // An id from elsewhere (an older GUID) that happens to match the counter is
        // skipped too.
        let mut odd = TargetPals::restore(db, &saved);
        odd.cards[0].id = format!("{:032x}", odd.next_id);
        let fresh = odd.new_id();
        assert_ne!(fresh, odd.cards[0].id);
    }

    #[test]
    fn delete_selects_the_neighbor_or_clears() {
        let (db, catalogs) = catalogs();
        let mut list = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        list.new_target(db, &mut editor, &catalogs);
        editor.pick_species(&catalogs, cattiva(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 2);

        // The selected card is Cattiva. Deleting Lamball leaves that selection alone.
        let other = list.delete(0, &mut editor, &catalogs);
        assert!(!other.stop_search);
        assert!(!other.load_selected);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, Some(0));
        assert_eq!(
            editor.species,
            Some(catalogs.species[cattiva(&catalogs)].pal)
        );

        let last = list.delete(0, &mut editor, &catalogs);
        assert!(last.cleared_editor);
        assert!(list.cards.is_empty());
        assert!(editor.species.is_none());
    }

    #[test]
    fn iv_and_attack_labels() {
        let (db, catalogs) = catalogs();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        editor.set_iv(0, "70");
        let card = capture_card(db, &editor, &catalogs, "1".into());
        assert_eq!(
            card_view(db, &card, false).passives_summary,
            "No passives · IVs HP 70"
        );
    }

    #[test]
    fn initials_follow_csharp() {
        assert_eq!(initials("Lamball", None), "L");
        assert_eq!(initials("Mystery Beast", None), "MB");
        assert_eq!(initials("", Some("SheepBall")), "S");
        assert_eq!(initials("", None), "?");
    }

    #[test]
    fn reset_keeps_targets_and_presets() {
        let db = GameData::embedded();
        let mut remembered = Remembered::new(db);
        remembered.start_on_dashboard = true;
        remembered.game.texts[0] = "45".into();
        remembered.solver.max_wild_pals = "4".into();
        remembered.targets.push(SavedTarget {
            id: "keep".into(),
            pal: Catalogs::new(db).species[0].pal,
            gender: TargetGender::Any,
            required: vec![],
            optional: vec![],
            attacks: vec![],
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        });
        reset_all_settings(db, &mut remembered);
        assert!(!remembered.start_on_dashboard);
        assert_eq!(remembered.game, GameSettingsBoxes::default());
        assert_eq!(remembered.solver.max_wild_pals, "1");
        assert_eq!(remembered.solver.max_breeding_steps, "10");
        assert_eq!(remembered.solver.max_effort_days, "");
        assert_eq!(remembered.solver.max_input_irrelevant_passives, "3");
        assert_eq!(remembered.targets.len(), 1);
        assert_eq!(remembered.targets[0].id, "keep");
    }

    #[test]
    fn search_owner_survives_new() {
        let (db, catalogs) = catalogs();
        let mut list = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        list.search_started(db, &editor, &catalogs);
        let owner = list.running_id.clone();
        list.new_target(db, &mut editor, &catalogs);
        assert!(list.search_is_for_another_target());
        let finish = list.search_finished();
        assert_eq!(finish.owner, owner);
        assert!(finish.restore_selected);
    }
}
