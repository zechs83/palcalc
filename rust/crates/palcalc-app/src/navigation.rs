//! The tab bar (C# `MainWindowViewModel`): which tabs show, and the one button at its right
//! end: Next (green when the step is ready, red with what's missing when it isn't) or, on
//! Breeding Dashboard & Tree, Reset All Settings to Default.

/// The tabs, in order.
pub const LOAD_SAVE_TAB: usize = 0;
pub const FILTERS_TAB: usize = 1;
pub const TARGET_TAB: usize = 2;
pub const SOLVE_TAB: usize = 3;
pub const DASHBOARD_TAB: usize = 4;

/// What the tab bar depends on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavState {
    /// Filters, Target, Solve, and the dashboard show (a save is loaded, or one was and is
    /// being read again).
    pub show_other_tabs: bool,
    pub selected_tab: usize,
    /// Filters leaves Pals to start from, or wild Pals the search may add.
    pub has_sources: bool,
    pub target_is_valid: bool,
    /// A Pal is picked but something about the target is wrong.
    pub target_has_problem: bool,
    pub target_has_pal: bool,
    pub has_solutions: bool,
    pub solver_running: bool,
}

/// The button at the right of the tab bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavButtons {
    pub show_next: bool,
    /// Green and clickable; otherwise red, and a click does nothing (except Run Solver
    /// First, which scrolls Solve to its Run button).
    pub next_ready: bool,
    pub next_label: &'static str,
    pub show_reset: bool,
}

/// Which tabs show after a load starts, finishes, or fails: they stay up while a loaded
/// save is read again, and go when nothing is left loaded.
pub fn show_other_tabs(was_showing: bool, has_save: bool, loading: bool) -> bool {
    has_save || (loading && was_showing)
}

/// The tab to show when `wanted` is picked: Load save while the others are hidden.
pub fn allowed_tab(wanted: usize, show_other_tabs: bool) -> usize {
    if show_other_tabs {
        wanted
    } else {
        LOAD_SAVE_TAB
    }
}

/// The button for the tab on screen.
pub fn buttons(s: &NavState) -> NavButtons {
    let ready_from_solve = s.show_other_tabs && s.has_solutions;
    let show_reset = s.show_other_tabs && s.selected_tab == DASHBOARD_TAB;
    if s.selected_tab == DASHBOARD_TAB || (s.selected_tab == SOLVE_TAB && ready_from_solve) {
        return NavButtons {
            show_next: false,
            next_ready: false,
            next_label: "",
            show_reset,
        };
    }
    let (next_ready, next_label) = match s.selected_tab {
        LOAD_SAVE_TAB if s.show_other_tabs => (true, "Next: Filters"),
        LOAD_SAVE_TAB => (false, "No Save Loaded"),
        FILTERS_TAB if s.show_other_tabs && s.has_sources => (true, "Next: Target"),
        FILTERS_TAB => (false, "Select a Source"),
        TARGET_TAB if s.show_other_tabs && s.target_is_valid => (true, "Next: Solve"),
        TARGET_TAB if s.target_has_pal && s.target_has_problem => (false, "Fix Target Settings"),
        TARGET_TAB => (false, "Choose a Target Pal"),
        SOLVE_TAB if s.solver_running => (false, "Solver Running"),
        SOLVE_TAB => (false, "Run Solver First"),
        _ => (false, ""),
    };
    NavButtons {
        show_next: true,
        next_ready,
        next_label,
        show_reset,
    }
}

/// The tab a green Next opens; `None` when Next does nothing.
pub fn next_tab(s: &NavState) -> Option<usize> {
    let b = buttons(s);
    if !b.show_next || !b.next_ready {
        return None;
    }
    match s.selected_tab {
        LOAD_SAVE_TAB => Some(FILTERS_TAB),
        FILTERS_TAB => Some(TARGET_TAB),
        TARGET_TAB => Some(SOLVE_TAB),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_save_waits_for_a_save() {
        let mut s = NavState::default();
        assert_eq!(buttons(&s).next_label, "No Save Loaded");
        assert_eq!(next_tab(&s), None);
        assert_eq!(allowed_tab(DASHBOARD_TAB, false), LOAD_SAVE_TAB);
        s.show_other_tabs = true;
        assert_eq!(buttons(&s).next_label, "Next: Filters");
        assert_eq!(next_tab(&s), Some(FILTERS_TAB));
    }

    #[test]
    fn each_tab_says_what_it_needs() {
        let mut s = NavState {
            show_other_tabs: true,
            ..NavState::default()
        };
        let label = |s: &NavState| buttons(s).next_label;
        s.selected_tab = FILTERS_TAB;
        assert_eq!(label(&s), "Select a Source");
        s.has_sources = true;
        assert_eq!(label(&s), "Next: Target");
        s.selected_tab = TARGET_TAB;
        assert_eq!(label(&s), "Choose a Target Pal");
        s.target_has_pal = true;
        s.target_has_problem = true;
        assert_eq!(label(&s), "Fix Target Settings");
        s.target_is_valid = true;
        assert_eq!(label(&s), "Next: Solve");
        s.selected_tab = SOLVE_TAB;
        assert_eq!(label(&s), "Run Solver First");
        s.solver_running = true;
        assert_eq!(label(&s), "Solver Running");
        s.has_solutions = true;
        assert!(!buttons(&s).show_next);
        s.selected_tab = DASHBOARD_TAB;
        let b = buttons(&s);
        assert!(!b.show_next && b.show_reset);
    }

    #[test]
    fn a_reload_keeps_the_tabs_a_failed_first_load_does_not() {
        assert!(show_other_tabs(true, false, true));
        assert!(!show_other_tabs(false, false, true));
        assert!(!show_other_tabs(true, false, false));
    }
}
