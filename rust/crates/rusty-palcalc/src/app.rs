//! Connects the screens to the app logic (C# `App`, `MainWindowViewModel`,
//! `LoadSaveViewModel`, `RememberedSettings`): what the window shows comes from
//! `palcalc_app`, and each click or edit changes [`State`] and shows it again.
//!
//! - The Filters tab's boxes (C# `FiltersViewModel`) follow palcalc-app's `filters`
//!   module; the guild and player tree is rebuilt from each loaded world.
//! - The Target tab's form (C# `TargetSelectionViewModel`) follows palcalc-app's `target`
//!   module. It starts empty every launch. Presets go to `data/presets.json` at once.
//! - The Solve tab (C# `SolverResultsViewModel`) follows palcalc-app's `solve` module for
//!   the sentences. The search itself runs here, on a background thread, with Pause and
//!   Cancel. Clearing the Pal on Target stops a running search and drops its paths,
//!   unless that search belongs to another Target Pal card.
//! - The Breeding Dashboard (C# `TargetPalListViewModel` and
//!   `BreedingTreeViewModel`) uses the same Target editor, Filters, and Solve objects.
//!   Cards go to `data/targets.json` half a second after a change. Each card's last
//!   search goes to `data/paths.json` when it finishes (palcalc-app's `saved_paths`) and
//!   comes back when that world is loaded again, until the card is run again. Which card
//!   is selected stays in memory. After a search the center pane draws the selected path
//!   as a left-to-right tree.
//! - Saves are read on a background thread, so the window stays responsive; the result
//!   comes back to the window's thread.
//! - Settings are written to `data/settings.json` half a second after the last change, and
//!   when the window closes.
//! - An error that reaches a click or edit goes to the log and shows the "Something went
//!   wrong" box; the app keeps running.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use palcalc_app::Grids;
use palcalc_app::about::{self, AboutContent, AboutLine};
use palcalc_app::csv_export;
use palcalc_app::dashboard::{
    EMPTY_MESSAGE, EMPTY_TITLE, RESET_CONFIRM, RESET_MESSAGE, RESET_TITLE, SEARCH_STOPPED_DELETED,
    TargetPals, card_view, reset_all_settings,
};
use palcalc_app::files::{DateTime, Store};
use palcalc_app::filters::{
    Bulk, GuildNode, allow_options, allow_status, avoids_philanthropist, bulk, container_rows,
    fresh_tree, has_usable_sources, remember_checked, search_pals, selection, set_container,
    source_pals, summary as filters_summary,
};
use palcalc_app::load_save::{
    PalRow, Summary, add_recent, fill_from_detected, filter_rows, is_showing_selected_save,
    list_status, load_button, pal_rows, recent_entry, relabel, save_choices, summary,
};
use palcalc_app::navigation::{self, NavState};
use palcalc_app::passive_search;
use palcalc_app::remembered::CONTAINER_KEYS;
use palcalc_app::remembered::{
    GameBox, GameSettingsBoxes, Remembered, SolverBoxes, SurgeryChoices, is_blank, same_path,
};
use palcalc_app::results::{self, ResultRow, format_results_header};
use palcalc_app::saved_paths::{self, OLDER_SAVE_NOTE, PathsFile, SavedPaths};
use palcalc_app::saves::{DetectedSave, find_saves, home_folder, load_save, normalize_save_path};
use palcalc_app::search::{
    check_settings, game_settings_message, grids, processor_count, read_limits, search_settings,
};
use palcalc_app::solve::{
    self, CANCELED_OUTCOME, EMPTY_OUTCOME, MAX_SHOWN_PATHS, RUNNING_NOTE, SELECT_A_PATH,
    SolveInputs, error_outcome, format_elapsed, found_outcome, owned_hint, progress_text,
    search_target, surgery_bulk,
};
use palcalc_app::target::{
    ATTACK_HELP, Availability, Catalogs, PASSIVE_HELP, SkillAvailability, TargetEditor, add_preset,
    preset_summary, rename_preset, skill_availability, validate_preset_name, view as target_view,
};
use palcalc_app::tree::{
    self, PassiveRole, PassiveTier, TreeInput, TreeLayout, TreeSource, ViewState,
};
use palcalc_app::{crash_log, log_file};
use palcalc_data::{AttackIdx, GameData, Gender, PassiveIdx};
use palcalc_savegame::LoadedWorld;
use palcalc_solver::native::{Prepared, SolverData, StepKind};
use palcalc_solver::solve::{Control, Host, Status};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::portraits::portrait;
use crate::{
    About, AboutLineItem, AboutPartItem, AboutTranslationItem, ContainerItem, Crash, Dashboard,
    Dialog, DropItem, Filters, HelpMenu, LicenseItem, LoadSave, MainWindow, Nav, PalCheckItem,
    PalRowItem, PassiveSearch, PassiveSearchRow, PathItem, PlayerFilesItem, PresetItem,
    ResultTableItem, SaveChoiceItem, Solve, SurgeryItem, Target, TargetCardItem, TreeCardItem,
    TreePairItem, TreePassiveItem, TreeRowItem,
};

/// One fade of the results highlight. The same time as `GlowBorder` in `ui/widgets.slint`.
const GLOW_FADE: Duration = Duration::from_millis(500);

const LICENSE_PROGRAM: &str = include_str!("../Licenses/RUSTY-PALCALC.txt");
const LICENSE_NOTICES: &str = include_str!("../Licenses/THIRD-PARTY-NOTICES.txt");
const LICENSE_GPL: &str = include_str!("../../palcalc-ooz/COPYING");

/// Where problems are reported.
pub const ISSUES_URL: &str = "https://github.com/zechs83/palcalc/issues";

/// Writes wait this long after the last change, so typing doesn't write on every key.
pub const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Finds Steam saves on this computer.
pub type Detect = Arc<dyn Fn() -> Vec<DetectedSave> + Send + Sync>;
/// Opens a file dialog; `None` when nothing was picked.
pub type Pick = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// How slow work (reading a save, finding saves, the file dialog) runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    /// On another thread; the result comes back through Slint's event loop.
    Threads,
    /// Right away, on the window's thread (tests and screenshots, which have no event loop).
    Inline,
}

/// What the app needs from the computer; tests give made-up ones.
#[derive(Clone)]
pub struct Options {
    /// Where `settings.json` and the other files go.
    pub data_folder: PathBuf,
    /// The user's home folder, for `~` in typed paths.
    pub home: String,
    pub detect: Detect,
    pub pick: Pick,
    /// Asks where to write Export Save CSV's file.
    pub pick_csv: Pick,
    /// Asks where to write Export Crash Log's ZIP.
    pub pick_crash_log: Pick,
    pub background: Background,
    /// [`SAVE_DELAY`]; zero writes at once.
    pub save_delay: Duration,
}

impl Options {
    /// The real computer: `data/` beside the program, Steam saves, the system's file dialog.
    pub fn for_this_computer() -> Options {
        Options {
            data_folder: Store::default_data_folder(),
            home: home_folder(),
            detect: Arc::new(find_saves),
            pick: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title("Select Palworld save (Level.sav)")
                    .add_filter("Palworld save", &["sav"])
                    .add_filter("All files", &["*"])
                    .pick_file()
            }),
            pick_csv: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title("Export Save CSV")
                    .set_file_name(csv_export::DEFAULT_FILE_NAME)
                    .add_filter("CSV", &["csv"])
                    .save_file()
            }),
            pick_crash_log: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title("Export Crash Log")
                    .set_file_name(crash_log::DEFAULT_FILE_NAME)
                    .add_filter("ZIP", &["zip"])
                    .save_file()
            }),
            background: Background::Threads,
            save_delay: SAVE_DELAY,
        }
    }
}

/// The four Game Settings boxes, in the order the screen numbers them.
const GAME_BOXES: [GameBox; 4] = [
    GameBox::BreedingSeconds,
    GameBox::IncubationMinutes,
    GameBox::PalboxWidth,
    GameBox::PalboxHeight,
];

/// Everything the window shows that isn't on screen yet in a ready form.
struct State {
    remembered: Remembered,
    store: Store,
    detected: Vec<DetectedSave>,
    loading: bool,
    error: String,
    world: Option<Rc<LoadedWorld>>,
    /// What the last Export Save CSV did, and whether it failed. Cleared by the next load.
    export_note: String,
    export_failed: bool,
    summary: Summary,
    /// The cleaned-up path the shown save was read from.
    loaded_path: String,
    rows: Vec<PalRow>,
    search: String,
    /// The Filters tab's guild and player boxes for the loaded world.
    tree: Vec<GuildNode>,
    /// The Filters checklists' search boxes: wild, then bred.
    pal_queries: [String; 2],
    /// The Target tab's form. Never saved; empty every launch.
    target: TargetEditor,
    /// Required / Optional / Attack Skills.
    skills_tab: usize,
    /// Which Target picker is open, or -1.
    open_picker: i32,
    /// Text in the open picker's search field. Not the chosen Pal or skill.
    picker_query: String,
    presets_open: bool,
    dialog: TargetDialog,
    show_other_tabs: bool,
    tab: usize,
    /// The start-here checkbox: open the dashboard once the first load works.
    open_dashboard_after_load: bool,
    settings_dirty: bool,
    crash_showing: bool,
    /// The saves loaded this session, for Export Crash Log. Not saved.
    recent_saves: crash_log::RecentSaves,
    /// Export Crash Log: running, and what the last one did (red when it failed).
    crash_log_exporting: bool,
    crash_log_notice: String,
    crash_log_failed: bool,
    /// The surgery list's search box. Not saved.
    surgery_query: String,
    /// A search is running or paused. Option boxes stay locked until it ends.
    solve_running: bool,
    solve_paused: bool,
    /// Bumped when a search starts and when the Pal is cleared, so a late result is dropped.
    solve_run: u64,
    solve_started: Option<Instant>,
    solve_control: Option<Arc<AtomicI32>>,
    /// Save, target, and settings from the moment Run was pressed.
    solve_captured: Option<SolveStamp>,
    solve_rows: Vec<ResultRow>,
    solve_selected: i32,
    solve_outcome: String,
    solve_outcome_error: bool,
    solve_status: String,
    solve_step_detail: String,
    solve_show_step: bool,
    solve_overall: f32,
    solve_step: f32,
    solve_elapsed: String,
    /// Bumped to scroll the Solve page to Run, or down to the breeding steps.
    scroll_run: i32,
    scroll_steps: i32,
    /// Dashboard Target Pals. Restored with no card selected.
    target_pals: TargetPals,
    /// Last finished search for each card, this session only.
    sessions: HashMap<String, CardSession>,
    targets_dirty: bool,
    /// Each card's last breeding paths, kept in `paths.json` across restarts.
    paths: PathsFile,
    /// A picked path row changed `paths`; it's written with the next save.
    paths_dirty: bool,
    /// Kept so the dashboard can draw the selected path.
    solve_solution: Option<palcalc_solver::native::Solution>,
    /// The Pals that search used, so owned cards can show nickname, place, and IVs.
    solve_pals: Vec<palcalc_savegame::PalInstance>,
    /// Container sizes from the Game Settings at the moment of that search.
    solve_grids: Grids,
    /// Last laid-out tree, rebuilt when the selected path or the highlight inputs change.
    tree_layout: TreeLayout,
    tree_stamp: Option<TreeStamp>,
    tree_view: ViewState,
    tree_user_adjusted: bool,
    tree_needs_fit: bool,
    tree_viewport_w: f64,
    tree_viewport_h: f64,
    /// Cards marked done on the tree now on screen. Cleared when the path changes.
    tree_checked: HashSet<i32>,
    /// The circle a press landed on, until the button comes up.
    tree_check_press: Option<i32>,
    tree_tip: String,
    tree_tip_x: f32,
    tree_tip_y: f32,
    /// The pointer is over a completion circle (regular pointer instead of the hand).
    tree_over_check: bool,
    about_open: bool,
    licenses_open: bool,
    license_index: usize,
    /// The Search Passive Skills panel: open, its search text, and its column sort.
    passive_search_open: bool,
    passive_search_query: String,
    passive_search_sort: passive_search::Sort,
}

/// What the tree last drew, so a later push can skip the layout.
#[derive(Clone, PartialEq)]
struct TreeStamp {
    root: usize,
    required: Vec<PassiveIdx>,
    optional: Vec<PassiveIdx>,
    attacks: Vec<AttackIdx>,
    grids: Grids,
}

/// One card's last solve, held in memory until the app closes.
#[derive(Clone, Default)]
struct CardSession {
    rows: Vec<ResultRow>,
    selected: i32,
    outcome: String,
    outcome_error: bool,
    status: String,
    elapsed: String,
    solution: Option<palcalc_solver::native::Solution>,
    pals: Vec<palcalc_savegame::PalInstance>,
    grids: Grids,
}

/// What Run captured, so a later edit can say the search is still using the old ones.
#[derive(Clone, PartialEq)]
struct SolveStamp {
    save_summary: String,
    target_summary: String,
    solver: SolverBoxes,
    surgery: SurgeryChoices,
    game: GameSettingsBoxes,
    containers: Vec<(&'static str, bool)>,
    wild: Vec<bool>,
    bred: Vec<bool>,
    players: Vec<bool>,
}

struct Inner {
    ui: slint::Weak<MainWindow>,
    db: &'static GameData,
    options: Options,
    state: RefCell<State>,
    save_timer: Timer,
    /// Filters' lists, kept so a click changes rows in place (the lists keep their scroll).
    tree_model: Rc<VecModel<TreeRowItem>>,
    container_model: Rc<VecModel<ContainerItem>>,
    pal_models: [Rc<VecModel<PalCheckItem>>; 2],
    catalogs: Catalogs,
    picker_model: Rc<VecModel<DropItem>>,
    /// Every standard passive for the Search Passive Skills panel, in name order.
    passive_rows: Vec<passive_search::PassiveRow>,
    passive_search_model: Rc<VecModel<PassiveSearchRow>>,
    /// Built once from the embedded game data. `None` if that build failed.
    solver: Option<Arc<SolverData>>,
    surgery_model: Rc<VecModel<SurgeryItem>>,
    path_model: Rc<VecModel<PathItem>>,
    card_model: Rc<VecModel<TargetCardItem>>,
    result_model: Rc<VecModel<ResultTableItem>>,
    tree_card_model: Rc<VecModel<TreeCardItem>>,
    /// Ticks the run clock while a search is going.
    solve_timer: Timer,
    /// Fades the results highlight in and out after a search with an owned-Pal hint.
    glow_timer: Timer,
}

/// The name or yes/no box over the Target tab.
#[derive(Clone, Debug, Default)]
enum TargetDialog {
    #[default]
    None,
    Name {
        title: String,
        text: String,
        rename: Option<usize>,
    },
    Confirm {
        title: String,
        message: String,
        label: String,
        overwrite: Option<usize>,
        delete: Option<usize>,
        reset: bool,
    },
}

/// The running app: the window and what it shows.
pub struct App {
    pub ui: MainWindow,
    inner: Rc<Inner>,
}

impl App {
    /// Opens the window's state: reads the files in `data/`, starts looking for Steam saves,
    /// and with "Start here next time" loads the last save.
    pub fn new(options: Options) -> Result<App, slint::PlatformError> {
        let db = GameData::embedded();
        let ui = MainWindow::new()?;
        // The desktop matches this id to a desktop file, when a package installs one.
        // We don't write one ourselves (nothing goes outside data/), so on Wayland the
        // title bar shows a generic icon. It has to be set before the window is shown.
        if let Err(e) = slint::set_xdg_app_id(APP_ID) {
            log::warn!("Could not set the window app id: {e}");
        }
        ui.set_app_icon(app_icon());
        let mut store = Store::new(&options.data_folder);
        let mut remembered = Remembered::new(db);
        let (settings, targets, presets, paths) = (
            store.load_settings(),
            store.load_targets(),
            store.load_presets_or_builtin(),
            store.load_paths(),
        );
        remembered.restore(db, &settings, &targets, &presets);
        let target_pals = TargetPals::restore(db, &remembered.targets);
        let inner = Rc::new(Inner {
            ui: ui.as_weak(),
            db,
            options,
            state: RefCell::new(State {
                remembered,
                store,
                detected: Vec::new(),
                loading: false,
                error: String::new(),
                world: None,
                export_note: String::new(),
                export_failed: false,
                summary: Summary::default(),
                loaded_path: String::new(),
                rows: Vec::new(),
                search: String::new(),
                tree: Vec::new(),
                pal_queries: [String::new(), String::new()],
                target: TargetEditor::default(),
                skills_tab: 0,
                open_picker: -1,
                picker_query: String::new(),
                presets_open: false,
                dialog: TargetDialog::None,
                show_other_tabs: false,
                tab: navigation::LOAD_SAVE_TAB,
                open_dashboard_after_load: false,
                settings_dirty: false,
                crash_showing: false,
                recent_saves: crash_log::RecentSaves::default(),
                crash_log_exporting: false,
                crash_log_notice: String::new(),
                crash_log_failed: false,
                surgery_query: String::new(),
                solve_running: false,
                solve_paused: false,
                solve_run: 0,
                solve_started: None,
                solve_control: None,
                solve_captured: None,
                solve_rows: Vec::new(),
                solve_selected: -1,
                solve_outcome: String::new(),
                solve_outcome_error: false,
                solve_status: String::new(),
                solve_step_detail: String::new(),
                solve_show_step: false,
                solve_overall: 0.0,
                solve_step: 0.0,
                solve_elapsed: String::new(),
                scroll_run: 0,
                scroll_steps: 0,
                target_pals,
                sessions: HashMap::new(),
                targets_dirty: false,
                paths,
                paths_dirty: false,
                solve_solution: None,
                solve_pals: Vec::new(),
                solve_grids: Grids::default(),
                tree_layout: TreeLayout::default(),
                tree_stamp: None,
                tree_view: ViewState::IDENTITY,
                tree_user_adjusted: false,
                tree_needs_fit: true,
                tree_viewport_w: 0.0,
                tree_viewport_h: 0.0,
                tree_checked: HashSet::new(),
                tree_check_press: None,
                tree_tip: String::new(),
                tree_tip_x: 0.0,
                tree_tip_y: 0.0,
                tree_over_check: false,
                about_open: false,
                licenses_open: false,
                license_index: 0,
                passive_search_open: false,
                passive_search_query: String::new(),
                passive_search_sort: passive_search::Sort::default(),
            }),
            save_timer: Timer::default(),
            tree_model: Rc::new(VecModel::default()),
            container_model: Rc::new(VecModel::default()),
            pal_models: [Rc::new(VecModel::default()), Rc::new(VecModel::default())],
            catalogs: Catalogs::new(db),
            picker_model: Rc::new(VecModel::default()),
            passive_rows: passive_search::rows(db),
            passive_search_model: Rc::new(VecModel::default()),
            solver: match SolverData::new(db) {
                Ok(solver) => Some(Arc::new(solver)),
                Err(error) => {
                    log::error!("The solver's game data didn't load: {error}");
                    None
                }
            },
            surgery_model: Rc::new(VecModel::default()),
            path_model: Rc::new(VecModel::default()),
            card_model: Rc::new(VecModel::default()),
            result_model: Rc::new(VecModel::default()),
            tree_card_model: Rc::new(VecModel::default()),
            solve_timer: Timer::default(),
            glow_timer: Timer::default(),
        });
        APP.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(&inner)));
        let filters = ui.global::<Filters>();
        filters.set_tree(ModelRc::from(inner.tree_model.clone()));
        filters.set_containers(ModelRc::from(inner.container_model.clone()));
        filters.set_wild_pals(ModelRc::from(inner.pal_models[0].clone()));
        filters.set_bred_pals(ModelRc::from(inner.pal_models[1].clone()));
        ui.global::<Target>()
            .set_picker_items(ModelRc::from(inner.picker_model.clone()));
        let solve = ui.global::<Solve>();
        solve.set_surgery(ModelRc::from(inner.surgery_model.clone()));
        solve.set_paths(ModelRc::from(inner.path_model.clone()));
        let dashboard = ui.global::<Dashboard>();
        dashboard.set_cards(ModelRc::from(inner.card_model.clone()));
        dashboard.set_results(ModelRc::from(inner.result_model.clone()));
        dashboard.set_tree_cards(ModelRc::from(inner.tree_card_model.clone()));
        dashboard.set_empty_title(EMPTY_TITLE.into());
        dashboard.set_empty_message(EMPTY_MESSAGE.into());
        fill_about(&ui);
        connect(&ui, &inner);
        inner.push_game_texts();
        inner.push();
        inner.push_rows();
        inner.push_filters();
        inner.push_target();

        inner.clone().guard(|| inner.detect());
        inner.clone().guard(|| inner.start());
        Ok(App { ui, inner })
    }

    /// Shows the window and runs until it closes; settings still waiting are written then.
    pub fn run(&self) -> Result<(), slint::PlatformError> {
        self.ui.run()?;
        self.flush();
        Ok(())
    }

    /// Writes settings still waiting for the delay.
    pub fn flush(&self) {
        self.inner.flush();
    }

    /// Puts `path` in the save box and loads it, as picking it with Browse does.
    pub fn load_path(&self, path: &str) {
        let me = self.inner.clone();
        self.inner.guard(|| {
            let folder = normalize_save_path(Some(path), &me.options.home);
            me.state.borrow_mut().remembered.save_path = folder;
            me.start_load();
        });
    }

    /// Runs `f` as a click would: an error in it shows the "Something went wrong" box.
    pub fn run_guarded(&self, f: impl FnOnce()) {
        self.inner.guard(f);
    }

    /// Scrolls the Solve page to the Breeding steps once the new section has been laid out.
    pub fn scroll_solve_after_layout(&self) {
        self.inner.scroll_solve_after_layout();
    }
}

/// The window's app id. A packaged install's `rusty-palcalc.desktop` would match it.
pub const APP_ID: &str = "rusty-palcalc";

/// The window icon: the rusty calculator the user chose for Rusty PalCalc. Windows and
/// X11 show it; Wayland ignores it.
fn app_icon() -> slint::Image {
    let bytes = include_bytes!("../assets/icon.png");
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map(|decoded| {
            let rgba = decoded.into_rgba8();
            slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
            ))
        })
        .unwrap_or_default()
}

/// Answers the window's callbacks.
fn connect(ui: &MainWindow, inner: &Rc<Inner>) {
    let ls = ui.global::<LoadSave>();
    let nav = ui.global::<Nav>();
    let crash = ui.global::<Crash>();

    macro_rules! on {
        ($target:expr, $method:ident, |$me:ident $(, $arg:ident)*| $body:expr) => {{
            let weak = Rc::downgrade(inner);
            $target.$method(move |$($arg),*| {
                if let Some($me) = weak.upgrade() {
                    let me2 = $me.clone();
                    me2.guard(|| $body);
                }
            });
        }};
    }

    on!(ls, on_choose, |me, index| me.choose(index));
    on!(ls, on_browse, |me| me.browse());
    on!(ls, on_load, |me| me.start_load());
    on!(ls, on_export_csv, |me| me.export_csv());
    on!(ls, on_game_text_edited, |me, which, text| me
        .game_text_edited(which, &text));
    on!(ls, on_farms_toggled, |me, checked| me
        .farms_toggled(checked));
    on!(ls, on_search_edited, |me, text| me.search_edited(&text));
    let filters = ui.global::<Filters>();
    on!(filters, on_tree_clicked, |me, guild, player| me
        .tree_clicked(guild, player));
    on!(filters, on_container_clicked, |me, index| me
        .container_clicked(index));
    on!(filters, on_query_edited, |me, wild, text| me
        .pal_query_edited(wild, &text));
    on!(filters, on_pal_clicked, |me, wild, index| me
        .pal_clicked(wild, index));
    on!(filters, on_bulk, |me, wild, what| me.pal_bulk(wild, what));
    let target = ui.global::<Target>();
    on!(target, on_picker_opened, |me, which| me
        .picker_opened(which));
    on!(target, on_picker_searched, |me, text| me
        .picker_searched(&text));
    on!(target, on_picker_dismissed, |me| me.picker_dismissed());
    on!(target, on_species_picked, |me, index| me
        .species_picked(index));
    on!(target, on_species_cleared, |me| me.species_cleared());
    on!(target, on_slot_picked, |me, which, index| me
        .slot_picked(which, index));
    on!(target, on_slot_cleared, |me, which| me.slot_cleared(which));
    on!(target, on_gender_picked, |me, index| me
        .gender_picked(index));
    on!(target, on_iv_edited, |me, which, text| me
        .iv_edited(which, &text));
    on!(target, on_reset, |me| me.target_reset());
    on!(target, on_ivs_reset, |me| me
        .section_reset(TargetEditor::clear_ivs));
    on!(target, on_skills_reset, |me| me
        .section_reset(TargetEditor::clear_skills));
    on!(target, on_skills_tab_picked, |me, index| me
        .skills_tab_picked(index));
    on!(target, on_presets_toggled, |me| me.presets_toggled());
    on!(target, on_preset_apply, |me, index| me.preset_apply(index));
    on!(target, on_preset_rename, |me, index| me
        .preset_rename(index));
    on!(target, on_preset_overwrite, |me, index| me
        .preset_overwrite(index));
    on!(target, on_preset_delete, |me, index| me
        .preset_delete(index));
    on!(target, on_preset_save_new, |me| me.preset_save_new());
    let dialog = ui.global::<Dialog>();
    on!(dialog, on_name_edited, |me, text| me
        .dialog_name_edited(&text));
    on!(dialog, on_save, |me| me.dialog_save());
    on!(dialog, on_confirm, |me| me.dialog_confirm());
    on!(dialog, on_cancel, |me| me.dialog_cancel());
    on!(nav, on_select_tab, |me, index| me.select_tab(index));
    on!(nav, on_next, |me| me.next());
    on!(nav, on_reset, |me| me.ask_reset());
    let dashboard = ui.global::<Dashboard>();
    on!(dashboard, on_new_target, |me| me.new_target());
    on!(dashboard, on_select_card, |me, index| me.select_card(index));
    on!(dashboard, on_delete_card, |me, index| me.delete_card(index));
    on!(dashboard, on_start_here_toggled, |me| me
        .start_here_toggled());
    on!(dashboard, on_tree_viewport, |me, width, height| me
        .tree_viewport(width, height));
    on!(dashboard, on_tree_wheel, |me, delta, x, y| me
        .tree_wheel(delta, x, y));
    on!(dashboard, on_tree_pan, |me, dx, dy| me.tree_pan(dx, dy));
    on!(dashboard, on_tree_fit, |me| me.tree_fit());
    on!(dashboard, on_tree_zoom_in, |me| me.tree_zoom_in());
    on!(dashboard, on_tree_zoom_out, |me| me.tree_zoom_out());
    on!(dashboard, on_tree_release, |me, x, y| me.tree_release(x, y));
    on!(dashboard, on_tree_hover, |me, x, y| me.tree_hover(x, y));
    on!(dashboard, on_tree_leave, |me| me.tree_leave());
    {
        let weak = Rc::downgrade(inner);
        dashboard.on_tree_press(move |x, y| {
            let Some(me) = weak.upgrade() else {
                return false;
            };
            let mut hit = false;
            me.clone().guard(|| hit = me.tree_press(x, y));
            hit
        });
    }
    let about = ui.global::<About>();
    on!(about, on_open, |me| me.open_about());
    on!(about, on_close, |me| me.close_about());
    on!(about, on_open_licenses, |me| me.open_licenses());
    on!(about, on_close_licenses, |me| me.close_licenses());
    on!(about, on_pick_license, |me, index| me.pick_license(index));
    on!(about, on_open_link, |me, url| me.open_link(&url));
    let passives = ui.global::<PassiveSearch>();
    on!(passives, on_open, |me| me.open_passive_search());
    on!(passives, on_close, |me| me.close_passive_search());
    on!(passives, on_searched, |me, text| me
        .passive_search_typed(&text));
    on!(passives, on_header_clicked, |me, column| me
        .passive_search_sorted(column));
    let solve = ui.global::<Solve>();
    on!(solve, on_box_edited, |me, which, text| me
        .box_edited(which, &text));
    on!(solve, on_cakes_toggled, |me| me.cakes_toggled());
    on!(solve, on_avoid_philanthropist_toggled, |me| me
        .avoid_philanthropist_toggled());
    on!(solve, on_reversers_toggled, |me| me.reversers_toggled());
    on!(solve, on_skip_toggled, |me| me.skip_toggled());
    on!(solve, on_gold_edited, |me, text| me.gold_edited(&text));
    on!(solve, on_surgery_query_edited, |me, text| me
        .surgery_query_edited(&text));
    on!(solve, on_surgery_clicked, |me, index| me
        .surgery_clicked(index));
    on!(solve, on_surgery_bulk, |me, what| me.surgery_bulk(what));
    on!(solve, on_run, |me| me.run_solver());
    on!(solve, on_pause, |me| me.pause_solver());
    on!(solve, on_resume, |me| me.resume_solver());
    on!(solve, on_cancel, |me| me.cancel_solver());
    on!(solve, on_path_picked, |me, index| me.path_picked(index));
    on!(solve, on_open_tree, |me| me
        .select_tab(navigation::DASHBOARD_TAB as i32));
    on!(crash, on_open_log_folder, |me| {
        let _ = open::that_detached(&me.options.data_folder);
    });
    let help = ui.global::<HelpMenu>();
    on!(help, on_debug_logging_toggled, |me| me
        .toggle_debug_logging());
    on!(help, on_export_crash_log, |me| me.export_crash_log());
    on!(help, on_notice_closed, |me| {
        me.state.borrow_mut().crash_log_notice.clear();
        me.push();
    });
    on!(crash, on_report, |_me| {
        let _ = open::that_detached(ISSUES_URL);
    });
    on!(crash, on_close, |me| {
        me.state.borrow_mut().crash_showing = false;
        me.push();
    });

    let weak = Rc::downgrade(inner);
    ui.window().on_close_requested(move || {
        if let Some(me) = weak.upgrade() {
            me.flush();
        }
        slint::CloseRequestResponse::HideWindow
    });
}

/// What to do with a finished job's result, on the window's thread.
type Finish = Box<dyn FnOnce(Box<dyn Any + Send>)>;

thread_local! {
    /// Work sent to other threads, waiting for its result: id → what to do with it.
    static WAITING: RefCell<HashMap<u64, Finish>> = RefCell::new(HashMap::new());
    static NEXT_JOB: Cell<u64> = const { Cell::new(0) };
    /// The open window, so a search's progress (which arrives on this thread) can find it.
    /// The worker never touches this: it only asks the event loop to.
    static APP: RefCell<Option<std::rc::Weak<Inner>>> = const { RefCell::new(None) };
}

/// Pause and Cancel for one search, and where its progress goes.
///
/// The worker can't hold the window (`Rc` stays on this thread), so a progress tick is
/// copied and handed back here. `control` is 0 run, 1 pause, 2 cancel.
struct SearchHost {
    control: Arc<AtomicI32>,
    run_id: u64,
}

impl Host for SearchHost {
    fn status(&self, status: &Status) {
        let status = *status;
        let run_id = self.run_id;
        let _ = slint::invoke_from_event_loop(move || {
            let me = APP.with(|slot| slot.borrow().clone().and_then(|weak| weak.upgrade()));
            if let Some(me) = me {
                me.apply_status(run_id, status);
            }
        });
    }

    fn control(&self) -> Control {
        match self.control.load(Ordering::Relaxed) {
            1 => Control::Pause,
            2 => Control::Cancel,
            _ => Control::Run,
        }
    }
}

/// A panic's message.
pub fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        String::new()
    }
}

impl Inner {
    fn ui(&self) -> MainWindow {
        self.ui.upgrade().expect("the window is open")
    }

    /// Runs `f`; if it fails, logs it and shows the "Something went wrong" box (once at a
    /// time; later errors are only logged).
    fn guard(self: &Rc<Self>, f: impl FnOnce()) {
        let Err(payload) = catch_unwind(AssertUnwindSafe(f)) else {
            return;
        };
        let text = panic_text(payload.as_ref());
        log::error!("Unhandled error on the UI thread: {text}");
        let show = {
            let mut s = self.state.borrow_mut();
            !std::mem::replace(&mut s.crash_showing, true)
        };
        if show {
            let ui = self.ui();
            let crash = ui.global::<Crash>();
            let text = dotnet_trim_or(&text, "No details were given.");
            crash.set_error_text(text.into());
            crash.set_log_path(
                palcalc_app::log_file::log_path(&self.options.data_folder)
                    .to_string_lossy()
                    .as_ref()
                    .into(),
            );
        }
        self.push();
    }

    /// Runs `job` (on another thread unless [`Background::Inline`]), then `done` with its
    /// result on the window's thread.
    fn spawn<T: Send + 'static>(
        self: &Rc<Self>,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&Rc<Inner>, T) + 'static,
    ) {
        match self.options.background {
            Background::Inline => {
                let result = job();
                done(self, result);
            }
            Background::Threads => {
                let id = NEXT_JOB.with(|n| {
                    n.set(n.get() + 1);
                    n.get()
                });
                let me = self.clone();
                WAITING.with(|w| {
                    w.borrow_mut().insert(
                        id,
                        Box::new(move |any: Box<dyn Any + Send>| {
                            let result = *any.downcast::<T>().expect("the job's own result");
                            let me2 = me.clone();
                            me2.guard(|| done(&me, result));
                        }),
                    )
                });
                std::thread::spawn(move || {
                    let result = job();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(f) = WAITING.with(|w| w.borrow_mut().remove(&id)) {
                            f(Box::new(result));
                        }
                    });
                });
            }
        }
    }

    // --- Saving settings ---

    fn mark_settings(self: &Rc<Self>) {
        self.state.borrow_mut().settings_dirty = true;
        self.schedule_save();
    }

    /// Cards go to `targets.json` on the same delay as settings.
    fn mark_targets(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.remembered.targets = s.target_pals.saved_targets();
            s.targets_dirty = true;
        }
        self.schedule_save();
    }

    fn schedule_save(self: &Rc<Self>) {
        if self.options.save_delay.is_zero() {
            self.flush();
            return;
        }
        let weak = Rc::downgrade(self);
        // Starting again restarts the wait, so the write comes once the changes stop.
        self.save_timer
            .start(TimerMode::SingleShot, self.options.save_delay, move || {
                if let Some(me) = weak.upgrade() {
                    me.flush();
                }
            });
    }

    fn flush(&self) {
        self.save_timer.stop();
        {
            let mut s = self.state.borrow_mut();
            if s.settings_dirty {
                s.settings_dirty = false;
                let file = s.remembered.capture_settings(self.db);
                s.store.save_settings(&file);
            }
            if s.targets_dirty {
                s.targets_dirty = false;
                s.remembered.targets = s.target_pals.saved_targets();
                let file = s.remembered.capture_targets(self.db);
                s.store.save_targets(&file);
            }
            if s.paths_dirty {
                Self::save_paths_now(&mut s);
            }
        }
        self.push();
    }

    /// Writes `paths.json` now, keeping only cards still in the Target Pals list.
    fn save_paths_now(s: &mut State) {
        let ids: Vec<String> = s.target_pals.cards.iter().map(|c| c.id.clone()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        s.paths.keep_cards(&ids);
        s.paths_dirty = false;
        let State { store, paths, .. } = s;
        store.save_paths(paths);
    }

    /// Keeps a card's finished search in `paths.json`, or forgets it when that run left
    /// no paths (canceled, none found, or an error): a card's paths last until its next run.
    fn store_card_paths(s: &mut State, card: &str, session: &CardSession) {
        match (&session.solution, s.world.as_deref()) {
            (Some(solution), Some(world)) if !session.rows.is_empty() => {
                let roots: Vec<usize> = session.rows.iter().map(|r| r.root).collect();
                let (solution, pals) = saved_paths::compact(solution, &session.pals, &roots);
                let saved = SavedPaths {
                    world_folder: world.world_folder.to_string_lossy().into_owned(),
                    save_modified_ms: saved_paths::modified_ms(world.last_modified),
                    selected: session.selected,
                    outcome: session.outcome.clone(),
                    status: session.status.clone(),
                    elapsed: session.elapsed.clone(),
                    grids: session.grids.clone(),
                    solution,
                    pals,
                };
                s.paths.cards.insert(card.to_owned(), saved);
            }
            _ => {
                s.paths.cards.remove(card);
            }
        }
        Self::save_paths_now(s);
    }

    /// After a world loads: each card's saved paths from that world come back. Paths from
    /// another world stay in the file for when that world is loaded again. If the save
    /// changed since the search, the outcome says so.
    fn restore_saved_sessions(db: &'static GameData, s: &mut State) {
        let Some(world) = s.world.clone() else {
            return;
        };
        let folder = world.world_folder.to_string_lossy().into_owned();
        let modified = saved_paths::modified_ms(world.last_modified);
        let ids: Vec<String> = s.target_pals.cards.iter().map(|c| c.id.clone()).collect();
        for id in ids {
            let Some(saved) = s.paths.cards.get(&id) else {
                continue;
            };
            if saved.world_folder != folder {
                continue;
            }
            let ctx = palcalc_app::Context {
                db,
                pals: &saved.pals,
                grids: &saved.grids,
            };
            let rows: Vec<ResultRow> = results::rows(&saved.solution, &ctx)
                .into_iter()
                .take(MAX_SHOWN_PATHS)
                .collect();
            let Some(last) = rows.len().checked_sub(1) else {
                continue;
            };
            let mut outcome = saved.outcome.clone();
            if saved.save_modified_ms != modified {
                outcome = format!("{outcome} {OLDER_SAVE_NOTE}");
            }
            let session = CardSession {
                selected: saved.selected.clamp(0, i32::try_from(last).unwrap_or(0)),
                rows,
                outcome,
                outcome_error: false,
                status: saved.status.clone(),
                elapsed: saved.elapsed.clone(),
                solution: Some(saved.solution.clone()),
                pals: saved.pals.clone(),
                grids: saved.grids.clone(),
            };
            s.sessions.insert(id, session);
        }
        if s.target_pals.selected_card().is_some() && !s.solve_running {
            Self::restore_selected_session(s);
        }
    }

    // --- Loading ---

    /// The start-here checkbox: load the last save, then open the dashboard.
    fn start(self: &Rc<Self>) {
        let wanted = {
            let s = self.state.borrow();
            s.remembered.start_on_dashboard && !is_blank(&s.remembered.save_path)
        };
        if wanted {
            self.state.borrow_mut().open_dashboard_after_load = true;
            self.start_load();
        }
    }

    /// Looks for Steam saves; an empty save box gets the newest.
    fn detect(self: &Rc<Self>) {
        let detect = self.options.detect.clone();
        self.spawn(
            move || catch_unwind(AssertUnwindSafe(|| detect())).unwrap_or_default(),
            |me, found| {
                {
                    let mut s = me.state.borrow_mut();
                    let loading = s.loading;
                    fill_from_detected(&mut s.remembered.save_path, loading, &found);
                    s.detected = found;
                }
                me.push();
            },
        );
    }

    /// The Load button: reads the save in the box.
    fn start_load(self: &Rc<Self>) {
        let path = {
            let mut s = self.state.borrow_mut();
            if s.loading || s.solve_running || is_blank(&s.remembered.save_path) {
                return;
            }
            s.loading = true;
            s.error.clear();
            s.world = None;
            s.export_note.clear();
            s.export_failed = false;
            s.rows.clear();
            s.tree.clear();
            s.summary = Summary::default();
            // Paths belong to the save that was on screen. Cards stay, and once the save
            // loads, each card's saved paths from that world come back from paths.json.
            s.sessions.clear();
            Self::drop_tree_inputs(&mut s);
            s.remembered.world_folder = None;
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, false, true);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
            // The box drops quotes, spaces, and the file name.
            let path = normalize_save_path(Some(&s.remembered.save_path), &self.options.home);
            path.clone_into(&mut s.remembered.save_path);
            path
        };
        self.abandon_solve();
        self.push();
        self.push_rows();
        let (home, db) = (self.options.home.clone(), self.db);
        let read = path.clone();
        self.spawn(
            move || {
                catch_unwind(AssertUnwindSafe(|| load_save(&read, &home, db))).unwrap_or_else(|p| {
                    Err(format!(
                        "Something went wrong while loading that save. {}",
                        panic_text(p.as_ref())
                    ))
                })
            },
            move |me, result| me.finish_load(path, result),
        );
    }

    fn finish_load(self: &Rc<Self>, path: String, result: Result<LoadedWorld, String>) {
        let loaded = {
            let mut s = self.state.borrow_mut();
            s.loading = false;
            let loaded = match result {
                Ok(world) => {
                    for warning in &world.warnings {
                        log::warn!("{warning}");
                    }
                    s.loaded_path = path;
                    s.summary = summary(&world);
                    s.rows = pal_rows(&world.contents, self.db, &grids(&s.remembered.game));
                    s.remembered.world_folder = Some(s.summary.world_folder.clone());
                    // The boxes remembered for this world come back.
                    s.tree = fresh_tree(
                        Some(&world.contents),
                        s.remembered.world_folder.as_deref(),
                        &s.remembered.filters,
                    );
                    s.remembered.recent_saves = add_recent(
                        &s.remembered.recent_saves,
                        recent_entry(&world, DateTime::now_utc()),
                    );
                    s.recent_saves.note(&world.world_folder);
                    s.world = Some(Rc::new(world));
                    Self::restore_saved_sessions(self.db, &mut s);
                    true
                }
                Err(message) => {
                    s.error = message;
                    false
                }
            };
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, loaded, false);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
            if std::mem::take(&mut s.open_dashboard_after_load) && loaded {
                s.tab = navigation::DASHBOARD_TAB;
            }
            loaded
        };
        if loaded {
            self.mark_settings();
        }
        self.push();
        self.push_rows();
        self.push_filters();
        self.push_target();
    }

    /// A save picked from the dropdown loads at once (unless it's the one on screen).
    fn choose(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let (choices, _) = save_choices(
                &s.remembered.recent_saves,
                &s.detected,
                &s.remembered.save_path,
            );
            let Some(choice) = usize::try_from(index).ok().and_then(|i| choices.get(i)) else {
                return;
            };
            if same_path(&choice.path, &s.remembered.save_path) && (s.world.is_some() || s.loading)
            {
                return;
            }
            choice.path.clone_into(&mut s.remembered.save_path);
        }
        self.start_load();
    }

    /// Browse: the file dialog, then a load of the folder holding the picked file.
    fn browse(self: &Rc<Self>) {
        if self.state.borrow().loading || self.state.borrow().solve_running {
            return;
        }
        let pick = self.options.pick.clone();
        self.spawn(
            move || catch_unwind(AssertUnwindSafe(|| pick())).ok().flatten(),
            |me, picked| {
                let Some(file) = picked else {
                    return;
                };
                let folder = normalize_save_path(Some(&file.to_string_lossy()), &me.options.home);
                if folder.is_empty() {
                    return;
                }
                me.state.borrow_mut().remembered.save_path = folder;
                me.push();
                me.start_load();
            },
        );
    }

    /// Export Save CSV: every Pal in the loaded save, written where the user picks (".csv"
    /// added when the name has no extension, as the original's dialog does). The text is
    /// made here, since the world stays on this thread; the dialog and the write run in
    /// the background.
    /// Help > Debug Logging. Only the log changes; the window shows the new state.
    fn toggle_debug_logging(self: &Rc<Self>) {
        let on = !log_file::debug_logging();
        log::info!("Debug logging turned {}", if on { "on" } else { "off" });
        log_file::set_debug_logging(on);
        self.push();
    }

    /// Help > Export Crash Log (also on the crash box): asks where, then writes the ZIP
    /// in the background, since a save folder can be big.
    fn export_crash_log(self: &Rc<Self>) {
        let saves = {
            let mut s = self.state.borrow_mut();
            if s.crash_log_exporting {
                return;
            }
            s.crash_log_exporting = true;
            s.recent_saves.folders().to_vec()
        };
        self.push();
        let pick = self.options.pick_crash_log.clone();
        let data_folder = self.options.data_folder.clone();
        self.spawn(
            move || {
                let mut out = catch_unwind(AssertUnwindSafe(|| pick())).ok().flatten()?;
                if out.extension().is_none() {
                    out.set_extension("zip");
                }
                let entries = crash_log::entries(&data_folder, &saves, &out);
                log::debug!(
                    "Writing a crash log with {} files to {}",
                    entries.len(),
                    out.display()
                );
                Some(crash_log::write_zip(&out, &entries).map(|()| out))
            },
            |me, outcome| {
                {
                    let mut s = me.state.borrow_mut();
                    s.crash_log_exporting = false;
                    match outcome {
                        None => {}
                        Some(Ok(path)) => {
                            s.crash_log_notice = format!("Crash log saved to {}.", path.display());
                            s.crash_log_failed = false;
                        }
                        Some(Err(e)) => {
                            log::warn!("Couldn't write the crash log: {e}");
                            s.crash_log_notice = format!("{} {e}", crash_log::FAILED);
                            s.crash_log_failed = true;
                        }
                    }
                }
                me.push();
            },
        );
    }

    fn export_csv(self: &Rc<Self>) {
        let (text, count) = {
            let s = self.state.borrow();
            let Some(world) = s.world.as_ref().filter(|_| !s.loading) else {
                return;
            };
            let grids = grids(&s.remembered.game);
            let text = csv_export::export(&world.contents, self.db, &grids, csv_export::NEWLINE);
            (text, world.contents.pals.len())
        };
        let pick = self.options.pick_csv.clone();
        self.spawn(
            move || {
                let mut path = catch_unwind(AssertUnwindSafe(|| pick())).ok().flatten()?;
                if path.extension().is_none() {
                    path.set_extension("csv");
                }
                Some(match std::fs::write(&path, text) {
                    Ok(()) => Ok(path),
                    Err(e) => Err((path, e.to_string())),
                })
            },
            move |me, outcome| {
                let Some(outcome) = outcome else {
                    return;
                };
                {
                    let mut s = me.state.borrow_mut();
                    (s.export_note, s.export_failed) = match outcome {
                        Ok(path) => (csv_export::done_note(count, &path), false),
                        Err((path, e)) => (format!("Couldn't write {}: {e}", path.display()), true),
                    };
                }
                me.push();
            },
        );
    }

    // --- Edits ---

    fn game_text_edited(self: &Rc<Self>, which: i32, text: &str) {
        if self.state.borrow().solve_running {
            return;
        }
        let Some(&which) = usize::try_from(which).ok().and_then(|i| GAME_BOXES.get(i)) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            let before = (s.remembered.game.numbers[2], s.remembered.game.numbers[3]);
            s.remembered.game.set_text(which, text);
            let after = (s.remembered.game.numbers[2], s.remembered.game.numbers[3]);
            // A new Palbox size renumbers the slots in the list.
            if before != after {
                let grids = grids(&s.remembered.game);
                let world = s.world.clone();
                if let Some(world) = world {
                    relabel(&mut s.rows, &world.contents, &grids);
                }
            }
        }
        self.push_game_texts();
        self.push_rows();
        self.mark_settings();
        self.push();
    }

    fn farms_toggled(self: &Rc<Self>, checked: bool) {
        if self.state.borrow().solve_running {
            return;
        }
        self.state
            .borrow_mut()
            .remembered
            .game
            .multiple_breeding_farms = checked;
        self.mark_settings();
        self.push();
    }

    fn search_edited(self: &Rc<Self>, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().search);
        self.push_rows();
        self.push();
    }

    fn select_tab(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            s.tab = navigation::allowed_tab(usize::try_from(index).unwrap_or(0), s.show_other_tabs);
        }
        self.push();
    }

    fn next(self: &Rc<Self>) {
        let scroll_to_run = {
            let s = self.state.borrow();
            s.tab == navigation::SOLVE_TAB
                && navigation::buttons(&nav_state(&s, &self.catalogs, self.db)).next_label
                    == "Run Solver First"
        };
        if scroll_to_run {
            self.state.borrow_mut().scroll_run += 1;
            self.push_solve();
            // The page is already tall; bring Run up from below the surgery list.
            self.ui().invoke_scroll_solve();
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            if let Some(tab) = navigation::next_tab(&nav_state(&s, &self.catalogs, self.db)) {
                s.tab = tab;
            }
        }
        self.push();
    }

    // --- Filters ---

    /// A guild's box (`player` < 0) or a player's box.
    fn tree_clicked(self: &Rc<Self>, guild: i32, player: i32) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let s = &mut *s;
            let Some(g) = usize::try_from(guild).ok().and_then(|g| s.tree.get_mut(g)) else {
                return;
            };
            match usize::try_from(player) {
                Err(_) => g.click(),
                Ok(p) => {
                    let Some(node) = g.players.get_mut(p) else {
                        return;
                    };
                    node.checked = !node.checked;
                }
            }
            let folder = s.remembered.world_folder.clone();
            remember_checked(&mut s.remembered.filters, folder.as_deref(), &s.tree);
        }
        self.filters_changed();
    }

    fn container_clicked(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let Some(&key) = usize::try_from(index)
                .ok()
                .and_then(|i| CONTAINER_KEYS.get(i))
            else {
                return;
            };
            let filters = &mut s.remembered.filters;
            let on = filters.containers.iter().any(|&(k, on)| k == key && on);
            set_container(filters, key, !on);
        }
        self.filters_changed();
    }

    fn pal_query_edited(self: &Rc<Self>, wild: bool, text: &str) {
        if self.state.borrow().solve_running {
            return;
        }
        text.clone_into(&mut self.state.borrow_mut().pal_queries[usize::from(!wild)]);
        self.push_filters();
    }

    fn pal_clicked(self: &Rc<Self>, wild: bool, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let filters = &mut s.remembered.filters;
            let list = if wild {
                &mut filters.wild_pals
            } else {
                &mut filters.bred_pals
            };
            let Some(entry) = usize::try_from(index).ok().and_then(|i| list.get_mut(i)) else {
                return;
            };
            entry.1 = !entry.1;
        }
        self.filters_changed();
    }

    fn pal_bulk(self: &Rc<Self>, wild: bool, what: i32) {
        let what = match what {
            0 => Bulk::SelectAll,
            1 => Bulk::Clear,
            _ => Bulk::ResetToDefaults,
        };
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let filters = &mut s.remembered.filters;
            let list = if wild {
                &mut filters.wild_pals
            } else {
                &mut filters.bred_pals
            };
            bulk(self.db, list, wild, what);
        }
        self.filters_changed();
    }

    fn filters_changed(self: &Rc<Self>) {
        self.mark_settings();
        self.push_filters();
        self.push_target();
        self.push();
    }

    // --- Target ---

    fn picker_opened(self: &Rc<Self>, which: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            s.open_picker = which;
            // A fresh list. The previous search must not hide rows the next time it opens.
            s.picker_query.clear();
        }
        self.push_picker();
    }

    /// The search field changed. Filters the open list and leaves the choice alone.
    fn picker_searched(self: &Rc<Self>, text: &str) {
        self.state.borrow_mut().picker_query = text.to_owned();
        self.push_picker();
    }

    /// The list closed. Drops the filter so the next open starts from the full catalog.
    fn picker_dismissed(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if s.open_picker < 0 && s.picker_query.is_empty() {
                return;
            }
            s.open_picker = -1;
            s.picker_query.clear();
        }
        self.push_picker();
    }

    fn species_picked(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        if let Ok(i) = usize::try_from(index) {
            self.state
                .borrow_mut()
                .target
                .pick_species(&self.catalogs, i);
        }
        // Don't rebuild the open list here. The popup is destroyed when it closes, and
        // replacing its rows before `close()` drops the rest of the click.
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn slot_picked(self: &Rc<Self>, which: i32, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            match which {
                1..=4 => s
                    .target
                    .pick_passive(&self.catalogs, true, (which - 1) as usize, i),
                5..=8 => s
                    .target
                    .pick_passive(&self.catalogs, false, (which - 5) as usize, i),
                9..=14 => s
                    .target
                    .pick_attack(&self.catalogs, (which - 9) as usize, i),
                _ => return,
            }
        }
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn species_cleared(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        self.state.borrow_mut().target.blank_species();
        self.clear_because_target_cleared();
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn slot_cleared(self: &Rc<Self>, which: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            match which {
                1..=4 => s.target.blank_passive(true, (which - 1) as usize),
                5..=8 => s.target.blank_passive(false, (which - 5) as usize),
                9..=14 => s.target.blank_attack((which - 9) as usize),
                _ => return,
            }
        }
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn gender_picked(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let gender = match index {
            1 => Gender::Male,
            2 => Gender::Female,
            _ => Gender::Wildcard,
        };
        self.state.borrow_mut().target.set_gender(gender);
        self.target_changed();
    }

    fn iv_edited(self: &Rc<Self>, which: i32, text: &str) {
        if self.state.borrow().solve_running {
            return;
        }
        if let Ok(i) = usize::try_from(which) {
            self.state.borrow_mut().target.set_iv(i, text);
        }
        self.target_changed();
    }

    /// The Minimum IVs or skills box's Reset: an edit like emptying those boxes by hand.
    fn section_reset(self: &Rc<Self>, clear: fn(&mut TargetEditor)) {
        if self.clear_target(clear) {
            self.target_changed();
        }
    }

    /// Reset All: the whole form empties, which also drops a search for it.
    fn target_reset(self: &Rc<Self>) {
        if self.clear_target(TargetEditor::reset) {
            self.clear_because_target_cleared();
            self.target_changed();
        }
    }

    /// Runs one of the Reset buttons' clears and closes the open picker. False while a
    /// search runs (the editor is locked then), so nothing changed.
    fn clear_target(&self, clear: fn(&mut TargetEditor)) -> bool {
        let mut s = self.state.borrow_mut();
        if s.solve_running {
            return false;
        }
        clear(&mut s.target);
        s.open_picker = -1;
        s.picker_query.clear();
        true
    }

    fn skills_tab_picked(self: &Rc<Self>, index: i32) {
        if let Ok(i) = usize::try_from(index)
            && i <= 2
        {
            self.state.borrow_mut().skills_tab = i;
        }
        self.push_target();
    }

    fn presets_toggled(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        let mut s = self.state.borrow_mut();
        s.presets_open = !s.presets_open;
        drop(s);
        self.push_target();
    }

    fn preset_apply(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let Some(preset) = usize::try_from(index)
                .ok()
                .and_then(|i| s.remembered.presets.get(i).cloned())
            else {
                return;
            };
            s.target.apply_preset(&self.catalogs, &preset);
            s.presets_open = false;
        }
        self.target_changed();
    }

    fn preset_rename(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Name {
            title: format!("Rename Preset '{}'", preset.name),
            text: preset.name.clone(),
            rename: Some(i),
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn preset_overwrite(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Confirm {
            title: "Overwrite Preset".into(),
            message: format!(
                "Overwrite the preset '{}' with the current selection of required and optional passive skills?",
                preset.name
            ),
            label: "Overwrite".into(),
            overwrite: Some(i),
            delete: None,
            reset: false,
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn preset_delete(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Confirm {
            title: "Delete Preset".into(),
            message: format!("Delete the preset '{}'?", preset.name),
            label: "Delete".into(),
            overwrite: None,
            delete: Some(i),
            reset: false,
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn preset_save_new(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        let mut s = self.state.borrow_mut();
        s.dialog = TargetDialog::Name {
            title: "New Preset Name".into(),
            text: String::new(),
            rename: None,
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn dialog_name_edited(self: &Rc<Self>, text: &str) {
        if let TargetDialog::Name { text: current, .. } = &mut self.state.borrow_mut().dialog {
            text.clone_into(current);
        }
        self.push_target();
    }

    fn dialog_save(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let TargetDialog::Name { text, rename, .. } = s.dialog.clone() else {
                return;
            };
            if !validate_preset_name(&s.remembered.presets, &text, rename).is_empty() {
                return;
            }
            match rename {
                Some(i) => rename_preset(&mut s.remembered.presets, i, &text),
                None => {
                    let required = s.target.required_passives(&self.catalogs);
                    let optional = s.target.optional_passives(&self.catalogs);
                    add_preset(&mut s.remembered.presets, &text, required, optional);
                }
            }
            s.dialog = TargetDialog::None;
        }
        self.save_presets();
        self.push_target();
    }

    fn dialog_confirm(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let TargetDialog::Confirm {
                overwrite,
                delete,
                reset,
                ..
            } = s.dialog.clone()
            else {
                return;
            };
            if reset {
                s.dialog = TargetDialog::None;
                drop(s);
                self.apply_reset();
                return;
            }
            if let Some(i) = overwrite {
                let required = s.target.required_passives(&self.catalogs);
                let optional = s.target.optional_passives(&self.catalogs);
                if let Some(preset) = s.remembered.presets.get_mut(i) {
                    preset.required = required;
                    preset.optional = optional;
                }
            }
            if let Some(i) = delete
                && i < s.remembered.presets.len()
            {
                s.remembered.presets.remove(i);
            }
            s.dialog = TargetDialog::None;
        }
        self.save_presets();
        self.push_target();
    }

    fn dialog_cancel(self: &Rc<Self>) {
        self.state.borrow_mut().dialog = TargetDialog::None;
        self.push_target();
    }

    fn target_changed(self: &Rc<Self>) {
        self.cards_from_editor();
        self.push_picker();
        self.push_target();
        self.push();
    }

    /// Writes the editor onto the open card, or starts a card on the first species pick.
    fn cards_from_editor(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            target_pals.editor_changed(self.db, target, &self.catalogs);
        }
        self.mark_targets();
    }

    // --- Dashboard ---

    fn visible_session(s: &State) -> CardSession {
        CardSession {
            rows: s.solve_rows.clone(),
            selected: s.solve_selected,
            outcome: s.solve_outcome.clone(),
            outcome_error: s.solve_outcome_error,
            status: s.solve_status.clone(),
            elapsed: s.solve_elapsed.clone(),
            solution: s.solve_solution.clone(),
            pals: s.solve_pals.clone(),
            grids: s.solve_grids.clone(),
        }
    }

    fn show_session(s: &mut State, session: CardSession) {
        s.solve_rows = session.rows;
        s.solve_selected = session.selected;
        s.solve_outcome = session.outcome;
        s.solve_outcome_error = session.outcome_error;
        s.solve_status = session.status;
        s.solve_elapsed = session.elapsed;
        s.solve_solution = session.solution;
        s.solve_pals = session.pals;
        s.solve_grids = session.grids;
        s.solve_show_step = false;
        s.solve_step_detail.clear();
        // Drop the drawn tree too. A card without paths has no tree stamp, the same
        // as the cleared one, so the refresh wouldn't redraw and the last card's tree
        // would stay on screen. A card with paths gets its tree rebuilt.
        s.tree_layout = TreeLayout::default();
        s.tree_stamp = None;
        s.tree_needs_fit = true;
        s.tree_user_adjusted = false;
    }

    /// Drops the last search's answer and the Pals the tree would need to draw it.
    fn drop_tree_inputs(s: &mut State) {
        s.solve_solution = None;
        s.solve_pals.clear();
        s.solve_grids = Grids::default();
        s.tree_layout = TreeLayout::default();
        s.tree_checked.clear();
        s.tree_check_press = None;
        s.tree_tip.clear();
        s.tree_over_check = false;
        s.tree_stamp = None;
        s.tree_view = ViewState::IDENTITY;
        s.tree_user_adjusted = false;
        s.tree_needs_fit = true;
    }

    fn remember_visible_session(s: &mut State) {
        let Some(id) = s.target_pals.selected_card().map(|c| c.id.clone()) else {
            return;
        };
        // A running search still belongs to its card. Don't overwrite that card's last
        // finished session with the in-progress screen.
        if s.solve_running && s.target_pals.running_id.as_deref() == Some(id.as_str()) {
            return;
        }
        let session = Self::visible_session(s);
        s.sessions.insert(id, session);
    }

    fn restore_selected_session(s: &mut State) {
        let session = s
            .target_pals
            .selected_card()
            .and_then(|c| s.sessions.get(&c.id).cloned())
            .unwrap_or_default();
        Self::show_session(s, session);
    }

    /// C# `New`: keep the open card, clear the editor, leave a running search alone.
    fn new_target(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        let keep_search = {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            target_pals.new_target(self.db, target, &self.catalogs);
            s.open_picker = -1;
            s.picker_query.clear();
            // New deselects, so a running search now belongs to another card.
            // C# ClearBecauseTargetWasCleared then leaves that search going.
            s.solve_running && s.target_pals.search_is_for_another_target()
        };
        if keep_search {
            // Only the paths on screen clear. The run still writes onto the card
            // that started it when it finishes.
            let mut s = self.state.borrow_mut();
            Self::show_session(&mut s, CardSession::default());
        } else {
            self.abandon_solve();
        }
        self.mark_targets();
        self.push_target();
        self.push();
    }

    fn select_card(self: &Rc<Self>, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let selected = {
                let State {
                    target_pals,
                    target,
                    ..
                } = &mut *s;
                target_pals.select(self.db, index, target, &self.catalogs)
            };
            if !selected {
                return;
            }
            s.open_picker = -1;
            s.picker_query.clear();
            if !(s.solve_running && !s.target_pals.search_is_for_another_target()) {
                Self::restore_selected_session(&mut s);
            }
        }
        self.mark_targets();
        self.push_target();
        self.push();
    }

    fn delete_card(self: &Rc<Self>, index: i32) {
        if self.state.borrow().solve_running {
            return;
        }
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let stop_search = {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let id = s.target_pals.cards.get(index).map(|c| c.id.clone());
            let result = {
                let State {
                    target_pals,
                    target,
                    ..
                } = &mut *s;
                target_pals.delete(index, target, &self.catalogs)
            };
            if let Some(id) = id {
                s.sessions.remove(&id);
                if s.paths.cards.remove(&id).is_some() {
                    Self::save_paths_now(&mut s);
                }
            }
            if result.load_selected {
                Self::restore_selected_session(&mut s);
            } else if result.cleared_editor {
                Self::show_session(&mut s, CardSession::default());
            }
            s.open_picker = -1;
            s.picker_query.clear();
            result.stop_search
        };
        if stop_search {
            // Stop the run, but keep whatever session is now on screen (the neighbor
            // card, or an empty editor). C# StopSearchWithoutResults does the same.
            self.stop_running_search();
            let mut s = self.state.borrow_mut();
            s.solve_status = SEARCH_STOPPED_DELETED.into();
            s.solve_outcome = SEARCH_STOPPED_DELETED.into();
            s.solve_outcome_error = false;
        }
        self.mark_targets();
        self.push_target();
        self.push();
    }

    fn start_here_toggled(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            s.remembered.start_on_dashboard = !s.remembered.start_on_dashboard;
        }
        self.mark_settings();
        self.push();
    }

    fn ask_reset(self: &Rc<Self>) {
        if self.state.borrow().solve_running {
            return;
        }
        self.state.borrow_mut().dialog = TargetDialog::Confirm {
            title: RESET_TITLE.into(),
            message: RESET_MESSAGE.into(),
            label: RESET_CONFIRM.into(),
            overwrite: None,
            delete: None,
            reset: true,
        };
        self.push_target();
    }

    /// C# `ResetSettingsToDefaults`. Target Pals, their paths, presets, the editor, the
    /// loaded save, and recent saves stay.
    fn apply_reset(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            reset_all_settings(self.db, &mut s.remembered);
            let world = s.world.clone();
            s.tree = fresh_tree(
                world.as_ref().map(|w| &w.contents),
                s.remembered.world_folder.as_deref(),
                &s.remembered.filters,
            );
            s.pal_queries = [String::new(), String::new()];
            s.surgery_query.clear();
        }
        self.push_game_texts();
        self.push_filters();
        self.push_target();
        self.mark_settings();
        self.push();
    }

    /// Clearing the Pal or Reset Target. A search for another card keeps going.
    fn clear_because_target_cleared(&self) {
        let another = {
            let s = self.state.borrow();
            s.solve_running && s.target_pals.search_is_for_another_target()
        };
        if another {
            let mut s = self.state.borrow_mut();
            s.solve_rows.clear();
            s.solve_selected = -1;
            s.solve_outcome.clear();
            s.solve_outcome_error = false;
            Self::drop_tree_inputs(&mut s);
            return;
        }
        self.abandon_solve();
    }

    fn save_presets(&self) {
        let mut s = self.state.borrow_mut();
        let file = s.remembered.capture_presets(self.db);
        s.store.save_presets(&file);
    }

    /// The open picker's rows. The search field filters them; the closed box does not.
    fn push_picker(&self) {
        let s = self.state.borrow();
        let which = s.open_picker;
        let items = picker_rows(&s, &self.catalogs, self.db);
        drop(s);
        update_model(&self.picker_model, items);
        self.ui().global::<Target>().set_open_picker(which);
    }

    /// Why each chosen Target skill can't be used, shown on its closed box. Filters, the
    /// Solve tab, and surgery change this too, so [`Self::push`] calls it as well.
    fn push_slot_warnings(&self) {
        let s = self.state.borrow();
        let skills = skills_now(&s, &self.catalogs, self.db);
        let passive = |slot: &palcalc_app::target::Slot| {
            slot.selected.map_or_else(SharedString::new, |i| {
                slot_warning_text(skills.passive_warnings(self.catalogs.passives[i].skill))
            })
        };
        let attack = |slot: &palcalc_app::target::Slot| {
            slot.selected.map_or_else(SharedString::new, |i| {
                slot_warning_text(skills.attack_warnings(self.catalogs.attacks[i].skill))
            })
        };
        let required: Vec<SharedString> = s.target.required.iter().map(passive).collect();
        let optional: Vec<SharedString> = s.target.optional.iter().map(passive).collect();
        let attacks: Vec<SharedString> = s.target.attacks.iter().map(attack).collect();
        drop(s);
        let ui = self.ui();
        let t = ui.global::<Target>();
        t.set_required_warnings(ModelRc::new(VecModel::from(required)));
        t.set_optional_warnings(ModelRc::new(VecModel::from(optional)));
        t.set_attack_warnings(ModelRc::new(VecModel::from(attacks)));
    }

    fn push_target(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let t = ui.global::<Target>();
        let editor = &s.target;
        let v = target_view(editor, &self.catalogs);
        t.set_species_query(editor.species_query.as_str().into());
        t.set_gender_index(match editor.gender {
            Gender::Male => 1,
            Gender::Female => 2,
            _ => 0,
        });
        t.set_required_queries(ModelRc::new(VecModel::from(
            editor
                .required
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_optional_queries(ModelRc::new(VecModel::from(
            editor
                .optional
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_attack_queries(ModelRc::new(VecModel::from(
            editor
                .attacks
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_min_hp(editor.min_hp.as_str().into());
        t.set_min_attack(editor.min_attack.as_str().into());
        t.set_min_defense(editor.min_defense.as_str().into());
        t.set_hp_ok(v.hp_ok);
        t.set_attack_ok(v.attack_ok);
        t.set_defense_ok(v.defense_ok);
        t.set_hp_hint(v.hp_hint.into());
        t.set_attack_hint(v.attack_hint.into());
        t.set_defense_hint(v.defense_hint.into());
        t.set_passive_message(editor.passive_message.as_str().into());
        t.set_attack_message(editor.attack_message.as_str().into());
        t.set_passive_help(PASSIVE_HELP.into());
        t.set_attack_help(ATTACK_HELP.into());
        t.set_skills_tab(s.skills_tab as i32);
        t.set_open_picker(s.open_picker);
        t.set_presets_open(s.presets_open);
        t.set_presets(ModelRc::new(VecModel::from(
            s.remembered
                .presets
                .iter()
                .map(|p| PresetItem {
                    name: p.name.as_str().into(),
                    summary: preset_summary(self.db, p).into(),
                })
                .collect::<Vec<_>>(),
        )));
        t.set_readiness(v.readiness.into());
        t.set_summary(v.summary.into());
        t.set_validation(v.validation.into());
        t.set_details(v.details.into());
        t.set_can_edit(!s.solve_running);

        let d = ui.global::<Dialog>();
        match &s.dialog {
            TargetDialog::None => {
                d.set_visible(false);
            }
            TargetDialog::Name {
                title,
                text,
                rename,
            } => {
                let error = validate_preset_name(&s.remembered.presets, text, *rename);
                d.set_visible(true);
                d.set_asking_name(true);
                d.set_title(title.as_str().into());
                d.set_name_text(text.as_str().into());
                d.set_name_error(if text.trim().is_empty() {
                    SharedString::new()
                } else {
                    error.clone().into()
                });
                d.set_can_save(error.is_empty());
            }
            TargetDialog::Confirm {
                title,
                message,
                label,
                ..
            } => {
                d.set_visible(true);
                d.set_asking_name(false);
                d.set_title(title.as_str().into());
                d.set_message(message.as_str().into());
                d.set_confirm_label(label.as_str().into());
            }
        }
        drop(s);
        self.push_slot_warnings();
    }

    // --- Showing ---

    /// Puts the Game Settings boxes on screen where they differ (a box being typed in only
    /// changes when its number was put back in range).
    fn push_game_texts(&self) {
        let ui = self.ui();
        let ls = ui.global::<LoadSave>();
        let s = self.state.borrow();
        let texts = &s.remembered.game.texts;
        let set = |now: SharedString, wanted: &str, write: &dyn Fn(SharedString)| {
            if now.as_str() != wanted {
                write(wanted.into());
            }
        };
        set(ls.get_breeding_seconds(), &texts[0], &|t| {
            ls.set_breeding_seconds(t)
        });
        set(ls.get_incubation_minutes(), &texts[1], &|t| {
            ls.set_incubation_minutes(t)
        });
        set(ls.get_palbox_width(), &texts[2], &|t| {
            ls.set_palbox_width(t)
        });
        set(ls.get_palbox_height(), &texts[3], &|t| {
            ls.set_palbox_height(t)
        });
        ls.set_multiple_farms(s.remembered.game.multiple_breeding_farms);
        ls.set_game_message(game_settings_message(&s.remembered.game).into());
    }

    /// The Pal list as the search box filters it.
    fn push_rows(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let kept: Vec<PalRowItem> = filter_rows(&s.rows, &s.search)
            .into_iter()
            .map(|r| PalRowItem {
                species: r.species.as_str().into(),
                nickname: r.nickname.as_str().into(),
                gender: r.gender.into(),
                level: r.level.to_string().into(),
                passives: r.passives.as_str().into(),
                hp: r.hp.to_string().into(),
                attack: r.attack.to_string().into(),
                defense: r.defense.to_string().into(),
                owner: r.owner.as_str().into(),
                location: r.location.as_str().into(),
            })
            .collect();
        let ls = ui.global::<LoadSave>();
        ls.set_list_status(if s.world.is_some() {
            list_status(s.summary.pal_count, kept.len()).into()
        } else {
            SharedString::new()
        });
        ls.set_rows(ModelRc::new(VecModel::from(kept)));
    }

    /// The Filters tab.
    fn push_filters(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let f = ui.global::<Filters>();
        let world = s.world.as_ref().map(|w| &w.contents);
        let choices = &s.remembered.filters;

        let sources = source_pals(world, &s.tree, choices);
        let summary = filters_summary(world, sources.len());
        f.set_summary(summary.included.into());
        f.set_player_help(summary.player_help.into());
        f.set_can_edit(!s.solve_running);

        let mut tree = Vec::new();
        for (g, guild) in s.tree.iter().enumerate() {
            tree.push(TreeRowItem {
                label: guild.label.as_str().into(),
                state: match guild.state() {
                    Some(false) => 0,
                    Some(true) => 1,
                    None => 2,
                },
                guild: g as i32,
                player: -1,
            });
            for (p, player) in guild.players.iter().enumerate() {
                tree.push(TreeRowItem {
                    label: player.label.as_str().into(),
                    state: i32::from(player.checked),
                    guild: g as i32,
                    player: p as i32,
                });
            }
        }
        update_model(&self.tree_model, tree);

        let filter = selection(&s.tree, choices);
        let containers = container_rows(world, &filter, choices)
            .into_iter()
            .map(|c| ContainerItem {
                label: c.label.into(),
                count: c.count_label.into(),
                hint: c.hint.into(),
                included: c.included,
            })
            .collect();
        update_model(&self.container_model, containers);

        for (i, wild) in [true, false].into_iter().enumerate() {
            let list = if wild {
                &choices.wild_pals
            } else {
                &choices.bred_pals
            };
            let query = &s.pal_queries[i];
            let options = allow_options(self.db, list, wild);
            let shown: Vec<PalCheckItem> = options
                .iter()
                .enumerate()
                .filter(|(_, o)| o.matches(query))
                .map(|(k, o)| PalCheckItem {
                    index: k as i32,
                    display: o.display.as_str().into(),
                    detail: o.detail.as_str().into(),
                    allowed: list[k].1,
                    portrait: portrait(&o.internal_name),
                })
                .collect();
            let allowed = list.iter().filter(|(_, on)| *on).count();
            let status = allow_status(wild, allowed, list.len(), shown.len());
            if wild {
                f.set_wild_status(status.into());
            } else {
                f.set_bred_status(status.into());
            }
            update_model(&self.pal_models[i], shown);
        }
    }

    // --- Solve ---

    /// The sentences for the boxes and the surgery list, from the current save and target.
    /// Takes the fields it needs so a caller can already be borrowing `state`.
    fn solve_view(db: &GameData, catalogs: &Catalogs, s: &State) -> palcalc_app::solve::SolveView {
        let world = s.world.as_ref();
        let included = searched_pals(s, catalogs, db).len();
        let target = target_view(&s.target, catalogs);
        let inputs = SolveInputs {
            has_save: world.is_some(),
            world_name: world.map(|w| w.world_name.as_str()).unwrap_or(""),
            pal_count: world.map(|w| w.contents.pals.len()).unwrap_or(0),
            included,
            target_summary: &target.summary,
            target_valid: target.is_valid,
            running: s.solve_running,
            cores: solve::cores(),
        };
        solve::view(db, &s.remembered, &inputs, &s.surgery_query)
    }

    /// Save, target, and settings, to notice a change after Run.
    fn solve_stamp(db: &GameData, catalogs: &Catalogs, s: &State) -> SolveStamp {
        let shown = Self::solve_view(db, catalogs, s);
        let filters = &s.remembered.filters;
        SolveStamp {
            save_summary: shown.save_summary,
            target_summary: shown.target_summary,
            solver: s.remembered.solver.clone(),
            surgery: s.remembered.surgery.clone(),
            game: s.remembered.game.clone(),
            containers: filters.containers.clone(),
            wild: filters.wild_pals.iter().map(|(_, on)| *on).collect(),
            bred: filters.bred_pals.iter().map(|(_, on)| *on).collect(),
            players: s
                .tree
                .iter()
                .flat_map(|g| g.players.iter().map(|p| p.checked))
                .collect(),
        }
    }

    fn box_edited(self: &Rc<Self>, which: i32, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let solver = &mut s.remembered.solver;
            match which {
                0 => solver.set_max_breeding_steps(text),
                1 => solver.set_max_wild_pals(text),
                2 => text.clone_into(&mut solver.max_solver_iterations),
                3 => text.clone_into(&mut solver.max_threads),
                4 => text.clone_into(&mut solver.max_effort_days),
                5 => text.clone_into(&mut solver.max_input_irrelevant_passives),
                6 => text.clone_into(&mut solver.max_bred_irrelevant_passives),
                _ => return,
            }
        }
        self.mark_settings();
        self.push();
    }

    fn cakes_toggled(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let on = &mut s.remembered.solver.allow_special_cakes_for_passives;
            *on = !*on;
        }
        self.mark_settings();
        self.push();
    }

    fn avoid_philanthropist_toggled(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let on = &mut s.remembered.solver.avoid_philanthropist;
            *on = !*on;
        }
        self.mark_settings();
        self.push();
    }

    fn reversers_toggled(self: &Rc<Self>) {
        self.flip_surgery(|surgery| surgery.use_gender_reversers = !surgery.use_gender_reversers);
    }

    fn skip_toggled(self: &Rc<Self>) {
        self.flip_surgery(|surgery| surgery.skip_surgery_search = !surgery.skip_surgery_search);
    }

    fn flip_surgery(self: &Rc<Self>, flip: impl FnOnce(&mut SurgeryChoices)) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            flip(&mut s.remembered.surgery);
        }
        self.mark_settings();
        self.push();
    }

    fn gold_edited(self: &Rc<Self>, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            s.remembered.surgery.set_max_gold_cost(text);
        }
        self.mark_settings();
        self.push();
    }

    fn surgery_query_edited(self: &Rc<Self>, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            text.clone_into(&mut s.surgery_query);
        }
        self.push_solve();
    }

    fn surgery_clicked(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            let Some(row) = usize::try_from(index)
                .ok()
                .and_then(|i| s.remembered.surgery.passives.get_mut(i))
            else {
                return;
            };
            row.1 = !row.1;
        }
        self.mark_settings();
        self.push();
    }

    fn surgery_bulk(self: &Rc<Self>, what: i32) {
        {
            let mut s = self.state.borrow_mut();
            if s.solve_running {
                return;
            }
            surgery_bulk(self.db, &mut s.remembered.surgery, what);
        }
        self.mark_settings();
        self.push();
    }

    /// Stops a running search and drops its paths. Clearing the Pal, or Reset, does this.
    fn abandon_solve(&self) {
        let mut s = self.state.borrow_mut();
        s.solve_run += 1;
        if let Some(control) = &s.solve_control {
            control.store(2, Ordering::Relaxed);
        }
        s.solve_running = false;
        s.solve_paused = false;
        s.solve_control = None;
        s.solve_started = None;
        s.solve_captured = None;
        s.solve_rows.clear();
        s.solve_selected = -1;
        s.solve_outcome.clear();
        s.solve_outcome_error = false;
        // Clearing the Pal drops the whole session, including a clock left on screen.
        s.solve_status.clear();
        s.solve_step_detail.clear();
        s.solve_show_step = false;
        s.solve_overall = 0.0;
        s.solve_step = 0.0;
        s.solve_elapsed.clear();
        Self::drop_tree_inputs(&mut s);
        s.target_pals.running_id = None;
        drop(s);
        self.solve_timer.stop();
    }

    /// Stops a running search without dropping the session now on screen.
    fn stop_running_search(&self) {
        let mut s = self.state.borrow_mut();
        s.solve_run += 1;
        if let Some(control) = &s.solve_control {
            control.store(2, Ordering::Relaxed);
        }
        s.solve_running = false;
        s.solve_paused = false;
        s.solve_control = None;
        s.solve_started = None;
        s.solve_captured = None;
        s.solve_show_step = false;
        s.solve_step_detail.clear();
        s.target_pals.running_id = None;
        drop(s);
        self.solve_timer.stop();
    }

    fn run_solver(self: &Rc<Self>) {
        let started = self.start_search();
        let Some(started) = started else {
            return;
        };
        self.push();
        self.start_clock();
        let solver = started.solver;
        let control = Arc::clone(&started.control);
        let run_id = started.run_id;
        let prepared = started.prepared;
        let pals = started.pals;
        let grids = started.grids;
        self.spawn(
            move || {
                let host = SearchHost { control, run_id };
                solver.solve(&prepared, &host)
            },
            move |me, result| me.finish_search(run_id, result, pals, grids),
        );
    }

    /// Snapshots the save, target, and settings, and marks the search running.
    /// `None` when Run isn't allowed. A request the solver refuses is shown as an error.
    fn start_search(self: &Rc<Self>) -> Option<StartedSearch> {
        let mut s = self.state.borrow_mut();
        if s.solve_running || !Self::solve_view(self.db, &self.catalogs, &s).can_run {
            return None;
        }
        let Some(solver) = self.solver.clone() else {
            drop(s);
            self.fail_solve("The solver's game data didn't load.");
            return None;
        };
        let world = s.world.clone()?;
        let target = search_target(&s.target, &self.catalogs)?;
        let Ok(limits) = check_settings(&s.remembered, solve::cores()) else {
            return None;
        };
        let settings = search_settings(&s.remembered, &limits);
        let indexes = searched_pals(&s, &self.catalogs, self.db);
        let pals: Vec<_> = indexes
            .iter()
            .map(|&i| world.contents.pals[i].clone())
            .collect();
        let sources = palcalc_app::source_pals(&pals);
        log::debug!(
            "Search starting for {} ({:?}): {} required and {} optional passives, {} attacks; {} source Pals; limits {:?}",
            self.db.pal(target.pal).name,
            target.gender,
            target.required_passives.len(),
            target.optional_passives.len(),
            target.required_attacks.len(),
            pals.len(),
            limits
        );
        let prepared = match solver.request(
            self.db,
            &target,
            &settings,
            &sources,
            Duration::from_millis(150),
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                drop(s);
                self.fail_solve(&error);
                return None;
            }
        };
        let grids = grids(&s.remembered.game);
        // Captured before the running flag flips, so the note compares with what Run used.
        let captured = Self::solve_stamp(self.db, &self.catalogs, &s);
        // Run uses the live editor. Make sure that Pal has a card for the paths to land on.
        {
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            target_pals.search_started(self.db, target, &self.catalogs);
        }
        s.solve_run += 1;
        let run_id = s.solve_run;
        let control = Arc::new(AtomicI32::new(0));
        s.solve_control = Some(Arc::clone(&control));
        s.solve_running = true;
        s.solve_paused = false;
        s.solve_started = Some(Instant::now());
        s.solve_captured = Some(captured);
        s.solve_rows.clear();
        s.solve_selected = -1;
        s.solve_outcome.clear();
        s.solve_outcome_error = false;
        s.solve_status = "Starting the search...".into();
        s.solve_step_detail.clear();
        s.solve_show_step = false;
        s.solve_overall = 0.0;
        s.solve_step = 0.0;
        s.solve_elapsed = format_elapsed(0);
        Self::drop_tree_inputs(&mut s);
        drop(s);
        self.mark_targets();
        Some(StartedSearch {
            solver,
            prepared,
            pals,
            grids,
            run_id,
            control,
        })
    }

    fn fail_solve(&self, detail: &str) {
        let mut s = self.state.borrow_mut();
        s.solve_running = false;
        s.solve_paused = false;
        s.solve_rows.clear();
        s.solve_selected = -1;
        s.solve_outcome = error_outcome(detail);
        s.solve_outcome_error = true;
        s.solve_status = "Stopped because of an error.".into();
        s.solve_step_detail.clear();
        s.solve_show_step = false;
        Self::drop_tree_inputs(&mut s);
        s.target_pals.running_id = None;
        drop(s);
        self.push();
    }

    fn start_clock(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.solve_timer
            .start(TimerMode::Repeated, Duration::from_millis(500), move || {
                if let Some(me) = weak.upgrade() {
                    me.tick_clock();
                }
            });
    }

    fn tick_clock(&self) {
        let mut s = self.state.borrow_mut();
        let Some(start) = s.solve_started else {
            return;
        };
        if !s.solve_running {
            return;
        }
        let text = format_elapsed(start.elapsed().as_secs());
        if s.solve_elapsed == text {
            return;
        }
        s.solve_elapsed = text;
        drop(s);
        self.push_solve();
    }

    fn apply_status(self: &Rc<Self>, run_id: u64, status: Status) {
        let me = self.clone();
        self.guard(move || me.show_status(run_id, status));
    }

    fn show_status(&self, run_id: u64, status: Status) {
        let mut s = self.state.borrow_mut();
        if s.solve_run != run_id || !s.solve_running {
            return;
        }
        let Some(text) = progress_text(&status, s.solve_paused) else {
            return;
        };
        if let Some(paused) = text.paused {
            s.solve_paused = paused;
        }
        s.solve_status = text.status;
        s.solve_step_detail = text.step_detail;
        s.solve_show_step = text.show_step;
        s.solve_overall = text.overall;
        s.solve_step = text.step;
        if let Some(start) = s.solve_started {
            s.solve_elapsed = format_elapsed(start.elapsed().as_secs());
        }
        drop(s);
        self.push();
    }

    fn pause_solver(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        if !s.solve_running || s.solve_paused {
            return;
        }
        if let Some(control) = &s.solve_control {
            control.store(1, Ordering::Relaxed);
        }
        s.solve_paused = true;
        s.solve_status = "Paused. Resume to keep searching, or cancel to stop.".into();
        drop(s);
        self.push();
    }

    fn resume_solver(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        if !s.solve_running || !s.solve_paused {
            return;
        }
        if let Some(control) = &s.solve_control {
            control.store(0, Ordering::Relaxed);
        }
        s.solve_paused = false;
        s.solve_status = "Searching again...".into();
        drop(s);
        self.push();
    }

    fn cancel_solver(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        if !s.solve_running {
            return;
        }
        // Cancel is noticed even while paused, so this doesn't have to resume first.
        if let Some(control) = &s.solve_control {
            control.store(2, Ordering::Relaxed);
        }
        s.solve_status = "Canceling the search...".into();
        s.solve_step_detail.clear();
        s.solve_show_step = false;
        drop(s);
        self.push();
    }

    fn finish_search(
        self: &Rc<Self>,
        run_id: u64,
        result: Result<palcalc_solver::native::Solution, String>,
        pals: Vec<palcalc_savegame::PalInstance>,
        grids: palcalc_app::Grids,
    ) {
        let glow;
        let scroll_to_steps = {
            let mut s = self.state.borrow_mut();
            if s.solve_run != run_id || !s.solve_running {
                return;
            }
            if let Some(start) = s.solve_started {
                s.solve_elapsed = format_elapsed(start.elapsed().as_secs());
            }
            s.solve_running = false;
            s.solve_paused = false;
            s.solve_control = None;
            s.solve_started = None;
            s.solve_captured = None;
            s.solve_show_step = false;
            s.solve_step_detail.clear();
            match &result {
                Ok(solution) => log::debug!(
                    "Search {} after {}: {} paths",
                    if solution.is_canceled {
                        "canceled"
                    } else {
                        "finished"
                    },
                    s.solve_elapsed,
                    solution.paths.len()
                ),
                Err(error) => log::debug!("Search failed after {}: {error}", s.solve_elapsed),
            }
            let scroll = match result {
                Ok(solution) if solution.is_canceled => {
                    s.solve_rows.clear();
                    s.solve_selected = -1;
                    s.solve_outcome = CANCELED_OUTCOME.into();
                    s.solve_outcome_error = false;
                    s.solve_status = "Canceled.".into();
                    Self::drop_tree_inputs(&mut s);
                    false
                }
                Ok(solution) if solution.paths.is_empty() => {
                    s.solve_rows.clear();
                    s.solve_selected = -1;
                    s.solve_outcome = EMPTY_OUTCOME.into();
                    s.solve_outcome_error = false;
                    s.solve_status = "Finished with no path.".into();
                    Self::drop_tree_inputs(&mut s);
                    false
                }
                Ok(solution) => {
                    let ctx = palcalc_app::Context {
                        db: self.db,
                        pals: &pals,
                        grids: &grids,
                    };
                    let all = results::rows(&solution, &ctx);
                    let total = all.len();
                    let shown: Vec<_> = all.into_iter().take(MAX_SHOWN_PATHS).collect();
                    let count = shown.len();
                    s.solve_outcome = found_outcome(total, count);
                    s.solve_outcome_error = false;
                    s.solve_rows = shown;
                    s.solve_selected = 0;
                    s.solve_status = "Finished.".into();
                    s.solve_overall = 100.0;
                    s.solve_solution = Some(solution);
                    s.solve_pals = pals;
                    s.solve_grids = grids;
                    s.tree_stamp = None;
                    s.tree_needs_fit = true;
                    s.tree_user_adjusted = false;
                    s.scroll_steps += 1;
                    // Asked again after push, once the path list is on the page.
                    s.scroll_run += 1;
                    true
                }
                Err(error) => {
                    s.solve_rows.clear();
                    s.solve_selected = -1;
                    s.solve_outcome = error_outcome(&error);
                    s.solve_outcome_error = true;
                    s.solve_status = "Stopped because of an error.".into();
                    Self::drop_tree_inputs(&mut s);
                    false
                }
            };
            // Paths land on the card that started the search, even if New or another
            // card is on screen now.
            let finished = s.target_pals.search_finished();
            if let Some(owner) = finished.owner {
                let session = Self::visible_session(&s);
                Self::store_card_paths(&mut s, &owner, &session);
                s.sessions.insert(owner, session);
            }
            if finished.restore_selected {
                Self::restore_selected_session(&mut s);
            }
            // Only the finished search's own results are highlighted, not another card's.
            glow = !finished.restore_selected && !Self::owned_hint_shown(&s).is_empty();
            scroll
        };
        self.solve_timer.stop();
        self.push();
        if glow {
            self.start_glow();
        }
        if scroll_to_steps {
            // The steps section is new. Scrolling now still sees the page without it.
            self.scroll_solve_after_layout();
        }
    }

    /// The owned-Pal note for the results on screen. Worked out from them each time, so
    /// it's also right for another card's results and for ones saved last time.
    fn owned_hint_shown(s: &State) -> &'static str {
        // (the first row, as listed, not the solver's order)
        let first_is_owned = s
            .solve_rows
            .first()
            .zip(s.solve_solution.as_ref())
            .is_some_and(|(row, solution)| {
                matches!(
                    solution.steps[row.root].kind,
                    StepKind::Owned(_) | StepKind::CompositeOwned { .. }
                )
            });
        owned_hint(s.solve_rows.len(), first_is_owned)
    }

    /// Fades a border around the results in and out twice. Each tick starts one fade;
    /// `GlowBorder` animates it. The first waits a tick, so the results are drawn by then.
    fn start_glow(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let mut ticks = 0;
        self.glow_timer
            .start(TimerMode::Repeated, GLOW_FADE, move || {
                let Some(me) = weak.upgrade() else {
                    return;
                };
                ticks += 1;
                me.ui().global::<Solve>().set_glow(ticks % 2 == 1);
                if ticks >= 4 {
                    me.glow_timer.stop();
                }
            });
    }

    fn stop_glow(&self) {
        self.glow_timer.stop();
        self.ui().global::<Solve>().set_glow(false);
    }

    /// A finished search adds the steps section. `ensure-visible` before that section is
    /// laid out does nothing, so the scroll waits until the next frame.
    fn scroll_solve_after_layout(&self) {
        let ui = self.ui.clone();
        Timer::single_shot(Duration::from_millis(32), move || {
            if let Some(ui) = ui.upgrade() {
                ui.invoke_scroll_solve();
            }
        });
    }

    fn path_picked(&self, index: i32) {
        let mut s = self.state.borrow_mut();
        if usize::try_from(index)
            .ok()
            .is_some_and(|i| i < s.solve_rows.len())
        {
            s.solve_selected = index;
        }
        // A different path is a new diagram, so Fit runs again.
        s.tree_stamp = None;
        s.tree_needs_fit = true;
        s.tree_user_adjusted = false;
        Self::remember_visible_session(&mut s);
        let selected = s.solve_selected;
        let card = s.target_pals.selected_card().map(|c| c.id.clone());
        if let Some(saved) = card.and_then(|id| s.paths.cards.get_mut(&id)) {
            saved.selected = selected;
            s.paths_dirty = true;
        }
        drop(s);
        self.push_solve();
        self.push();
    }

    /// The Solve tab. Doesn't call [`Self::push`]: `push` calls this.
    fn push_solve(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let shown = Self::solve_view(self.db, &self.catalogs, &s);
        let g = ui.global::<Solve>();
        g.set_save_summary(shown.save_summary.as_str().into());
        g.set_target_summary(shown.target_summary.as_str().into());
        g.set_readiness(shown.readiness.as_str().into());
        g.set_settings_help(shown.settings_help.as_str().into());
        g.set_settings_valid(shown.settings_valid);
        g.set_time_assumption(shown.time_assumption.as_str().into());
        let note = s.solve_running
            && s.solve_captured.as_ref().is_some_and(|captured| {
                captured != &Self::solve_stamp(self.db, &self.catalogs, &s)
            });
        g.set_has_running_note(note);
        g.set_running_note(if note { RUNNING_NOTE } else { "" }.into());
        g.set_can_edit(shown.can_edit);
        g.set_can_run(shown.can_run);
        g.set_show_run(!s.solve_running);
        g.set_show_pause(s.solve_running && !s.solve_paused);
        g.set_show_resume(s.solve_running && s.solve_paused);
        g.set_show_cancel(s.solve_running);
        g.set_show_progress(s.solve_running || !s.solve_elapsed.is_empty());
        g.set_status(s.solve_status.as_str().into());
        g.set_step_detail(s.solve_step_detail.as_str().into());
        g.set_show_step(s.solve_show_step);
        g.set_overall(s.solve_overall);
        g.set_step_progress(s.solve_step);
        g.set_elapsed(s.solve_elapsed.as_str().into());
        g.set_has_outcome(!s.solve_outcome.is_empty());
        g.set_outcome_is_error(s.solve_outcome_error);
        g.set_outcome(s.solve_outcome.as_str().into());
        let hint = Self::owned_hint_shown(&s);
        g.set_owned_hint(hint.into());
        if hint.is_empty() {
            // New search, or another card: nothing to point at any more.
            self.stop_glow();
        }
        g.set_has_paths(!s.solve_rows.is_empty());
        g.set_selected(s.solve_selected);
        let path_text = s
            .solve_selected
            .try_into()
            .ok()
            .and_then(|i: usize| s.solve_rows.get(i))
            .map(|row| row.path_text.as_str())
            .unwrap_or(SELECT_A_PATH);
        g.set_path_text(path_text.into());
        let solver = &s.remembered.solver;
        g.set_breeding(solver.max_breeding_steps.as_str().into());
        g.set_wild(solver.max_wild_pals.as_str().into());
        g.set_solver_steps(solver.max_solver_iterations.as_str().into());
        g.set_threads(solver.max_threads.as_str().into());
        g.set_days(solver.max_effort_days.as_str().into());
        g.set_input_passives(solver.max_input_irrelevant_passives.as_str().into());
        g.set_bred_passives(solver.max_bred_irrelevant_passives.as_str().into());
        g.set_cakes(solver.allow_special_cakes_for_passives);
        g.set_avoid_philanthropist(solver.avoid_philanthropist);
        g.set_reversers(s.remembered.surgery.use_gender_reversers);
        g.set_skip_surgery(s.remembered.surgery.skip_surgery_search);
        g.set_gold(s.remembered.surgery.max_gold_cost_text.as_str().into());
        g.set_surgery_help(shown.surgery_help.as_str().into());
        g.set_surgery_query(s.surgery_query.as_str().into());
        g.set_surgery_status(shown.surgery_status.as_str().into());
        g.set_scroll_run(s.scroll_run);
        g.set_scroll_steps(s.scroll_steps);
        let surgery: Vec<SurgeryItem> = shown
            .surgery_rows
            .iter()
            .map(|row| SurgeryItem {
                index: row.index as i32,
                name: row.name.as_str().into(),
                detail: row.detail.as_str().into(),
                allowed: row.allowed,
            })
            .collect();
        let paths: Vec<PathItem> = s
            .solve_rows
            .iter()
            .enumerate()
            .map(|(i, row)| PathItem {
                index: i as i32,
                title: row.title_line.as_str().into(),
                effort: row.effort_label.as_str().into(),
                meta: row.meta_line().into(),
                passives: row.passives_line().into(),
                ivs: row.ivs_line().into(),
            })
            .collect();
        drop(s);
        update_model(&self.surgery_model, surgery);
        update_model(&self.path_model, paths);
    }

    /// Everything else on screen.
    fn push(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let r = &s.remembered;
        let ls = ui.global::<LoadSave>();

        let (choices, selected) = save_choices(&r.recent_saves, &s.detected, &r.save_path);
        let items: Vec<SaveChoiceItem> = choices
            .iter()
            .map(|c| SaveChoiceItem {
                label: c.label.as_str().into(),
                detail: c.detail().into(),
            })
            .collect();
        if !same_items(&ls.get_choices(), &items) {
            ls.set_choices(ModelRc::new(VecModel::from(items)));
        }
        ls.set_selected_choice(selected.map_or(-1, |i| i as i32));
        ls.set_can_edit_path(!s.loading && !s.solve_running);
        ls.set_can_browse(!s.loading && !s.solve_running);
        ls.set_can_load(!s.loading && !s.solve_running && !is_blank(&r.save_path));
        ls.set_can_edit_settings(!s.solve_running);
        let has_save = s.world.is_some();
        let showing = is_showing_selected_save(
            has_save,
            &r.save_path,
            &s.loaded_path,
            &s.summary.world_folder,
            &self.options.home,
        );
        let (label, tip) = load_button(showing);
        ls.set_load_label(label.into());
        ls.set_load_tip(tip.into());
        ls.set_settings_notice(s.store.notice().into());

        ls.set_loading(s.loading);
        ls.set_error(s.error.as_str().into());
        ls.set_has_save(has_save);
        let sm = &s.summary;
        ls.set_world_name(sm.world_name.as_str().into());
        ls.set_detail_line(sm.detail_line.as_str().into());
        ls.set_counts_line(sm.counts_line.as_str().into());
        ls.set_players_line(sm.players_line.as_str().into());
        ls.set_guilds_line(sm.guilds_line.as_str().into());
        ls.set_global_palbox(sm.global_palbox.into());
        let files: Vec<PlayerFilesItem> = sm
            .player_files
            .iter()
            .map(|f| PlayerFilesItem {
                name: f.name.as_str().into(),
                player_file: f.player_file.into(),
                dps_file: f.dps_file.into(),
            })
            .collect();
        // (push runs on every change; only rebuild the list when it differs)
        if !ls.get_player_files().iter().eq(files.iter().cloned()) {
            ls.set_player_files(ModelRc::new(VecModel::from(files)));
        }
        ls.set_missing_files(sm.missing_files.as_str().into());
        ls.set_world_folder(sm.world_folder.as_str().into());
        ls.set_modified_line(sm.modified_line.as_str().into());
        ls.set_can_filter(has_save && !s.loading);
        ls.set_can_export(has_save && !s.loading);
        ls.set_export_note(s.export_note.as_str().into());
        ls.set_export_failed(s.export_failed);

        let nav = ui.global::<Nav>();
        let buttons = navigation::buttons(&nav_state(&s, &self.catalogs, self.db));
        nav.set_show_other_tabs(s.show_other_tabs);
        nav.set_current_tab(s.tab as i32);
        nav.set_show_next(buttons.show_next);
        nav.set_next_ready(buttons.next_ready);
        nav.set_next_label(buttons.next_label.into());
        nav.set_show_reset(buttons.show_reset);
        nav.set_reset_enabled(!s.solve_running);
        // Every editor locks while a search runs. Set here too, not only in the editors'
        // own pushes, so starting, finishing, or canceling a search updates them all.
        ui.global::<Filters>().set_can_edit(!s.solve_running);
        ui.global::<Target>().set_can_edit(!s.solve_running);

        ui.global::<Crash>().set_visible(s.crash_showing);
        let help = ui.global::<HelpMenu>();
        help.set_debug_logging(log_file::debug_logging());
        help.set_exporting(s.crash_log_exporting);
        help.set_notice(s.crash_log_notice.as_str().into());
        help.set_notice_failed(s.crash_log_failed);
        drop(s);
        self.push_slot_warnings();
        self.push_about();
        self.push_solve();
        self.push_dashboard();
    }

    /// The Breeding Dashboard workspace. Doesn't call [`Self::push`].
    fn push_dashboard(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        d.set_save_label(s.summary.save_panel_label.as_str().into());
        d.set_start_here(s.remembered.start_on_dashboard);
        d.set_can_reset(!s.solve_running);
        d.set_results_header(format_results_header(s.solve_rows.len()).into());
        drop(s);
        self.refresh_tree();
        if self.state.borrow().tree_needs_fit && !self.state.borrow().tree_layout.nodes.is_empty() {
            self.fit_tree_after_layout();
        }
        let s = self.state.borrow();
        let has_path = !s.tree_layout.nodes.is_empty();
        d.set_has_path(has_path);
        let cards: Vec<TargetCardItem> = s
            .target_pals
            .cards
            .iter()
            .enumerate()
            .map(|(i, card)| {
                let view = card_view(self.db, card, s.target_pals.selected == Some(i));
                let image = portrait(&card.species_internal);
                TargetCardItem {
                    index: i as i32,
                    species: view.species_name.into(),
                    passives: view.passives_summary.into(),
                    initials: view.initials.into(),
                    has_portrait: card.pal.is_some(),
                    portrait: image,
                    selected: view.selected,
                }
            })
            .collect();
        let results: Vec<ResultTableItem> = s
            .solve_rows
            .iter()
            .enumerate()
            .map(|(i, row)| ResultTableItem {
                index: i as i32,
                effort: row.effort_clock.as_str().into(),
                steps: row.steps_count.as_str().into(),
                cakes: row.cakes_count.as_str().into(),
                passives: row.passives_label.as_str().into(),
                locations: row.input_locations.as_str().into(),
            })
            .collect();
        drop(s);
        update_model(&self.card_model, cards);
        update_model(&self.result_model, results);
    }

    /// Lays out the selected path when the path or the highlight inputs changed, then
    /// fits or clamps the view and copies it onto the canvas.
    fn refresh_tree(&self) {
        {
            let mut s = self.state.borrow_mut();
            let stamp = Self::tree_stamp(&self.catalogs, &s);
            if stamp != s.tree_stamp {
                s.tree_layout = Self::build_tree(self.db, &self.catalogs, &s);
                s.tree_stamp = stamp;
                s.tree_needs_fit = true;
                s.tree_user_adjusted = false;
                // A new path starts with every step unmarked.
                s.tree_checked.clear();
                s.tree_check_press = None;
                s.tree_tip.clear();
                s.tree_over_check = false;
            }
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_stamp(catalogs: &Catalogs, s: &State) -> Option<TreeStamp> {
        let row = usize::try_from(s.solve_selected)
            .ok()
            .and_then(|i| s.solve_rows.get(i))?;
        s.solve_solution.as_ref()?;
        Some(TreeStamp {
            root: row.root,
            required: s.target.required_passives(catalogs),
            optional: s.target.optional_passives(catalogs),
            attacks: s.target.selected_attacks(catalogs),
            grids: grids(&s.remembered.game),
        })
    }

    fn build_tree(db: &'static GameData, catalogs: &Catalogs, s: &State) -> TreeLayout {
        let Some(solution) = s.solve_solution.as_ref() else {
            return TreeLayout::default();
        };
        let Some(row) = usize::try_from(s.solve_selected)
            .ok()
            .and_then(|i| s.solve_rows.get(i))
        else {
            return TreeLayout::default();
        };
        if row.root >= solution.steps.len() {
            return TreeLayout::default();
        }
        let live_grids = grids(&s.remembered.game);
        let ctx = palcalc_app::Context {
            db,
            pals: &s.solve_pals,
            grids: &live_grids,
        };
        let required = s.target.required_passives(catalogs);
        let optional = s.target.optional_passives(catalogs);
        let attacks = s.target.selected_attacks(catalogs);
        let owners = owner_names(s.world.as_deref());
        tree::layout(&TreeInput {
            solution,
            root: row.root,
            ctx: &ctx,
            required_passives: &required,
            optional_passives: &optional,
            required_attacks: &attacks,
            owner_names: &owners,
        })
    }

    /// Fit waits for a real pane. After the user pans or zooms, a resize only clamps.
    fn apply_tree_view(s: &mut State) {
        if s.tree_layout.nodes.is_empty() {
            s.tree_view = ViewState::IDENTITY;
            s.tree_needs_fit = true;
            s.tree_user_adjusted = false;
            return;
        }
        if s.tree_viewport_w <= 1.0 || s.tree_viewport_h <= 1.0 {
            s.tree_needs_fit = true;
            return;
        }
        if s.tree_needs_fit || !s.tree_user_adjusted {
            s.tree_view = ViewState::fit(
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_needs_fit = false;
        } else {
            s.tree_view = s.tree_view.clamp_to(
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
        }
    }

    fn push_tree(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        let (pad_x, pad_y) = tree::pad(
            s.tree_layout.width,
            s.tree_layout.height,
            s.tree_viewport_w,
            s.tree_viewport_h,
            s.tree_view.zoom,
        );
        d.set_tree_width(s.tree_layout.width as f32);
        d.set_tree_height(s.tree_layout.height as f32);
        d.set_tree_zoom(s.tree_view.zoom as f32);
        d.set_tree_scroll_x(s.tree_view.scroll_x as f32);
        d.set_tree_scroll_y(s.tree_view.scroll_y as f32);
        d.set_tree_pad_x(pad_x as f32);
        d.set_tree_pad_y(pad_y as f32);
        d.set_tree_zoom_label(tree::zoom_label(s.tree_view.zoom).into());
        let edges = tree::edge_commands(&s.tree_layout.edges);
        let arrows = tree::arrow_commands(&s.tree_layout.edges);
        d.set_tree_edges(
            if edges.is_empty() {
                "M 0 0"
            } else {
                edges.as_str()
            }
            .into(),
        );
        d.set_tree_arrows(
            if arrows.is_empty() {
                "M 0 0"
            } else {
                arrows.as_str()
            }
            .into(),
        );
        let complete = tree::complete_ids(&s.tree_layout, &s.tree_checked);
        let cards: Vec<TreeCardItem> = s
            .tree_layout
            .nodes
            .iter()
            .map(|node| {
                let mut item = tree_card_item(node);
                item.checked = s.tree_checked.contains(&node.id);
                item.complete = complete.contains(&node.id);
                item
            })
            .collect();
        d.set_tree_tip(s.tree_tip.as_str().into());
        d.set_tree_tip_x(s.tree_tip_x);
        d.set_tree_tip_y(s.tree_tip_y);
        d.set_tree_over_check(s.tree_over_check);
        drop(s);
        update_model(&self.tree_card_model, cards);
    }

    fn tree_point(&self, x: f32, y: f32) -> (f64, f64) {
        let s = self.state.borrow();
        let (pad_x, pad_y) = tree::pad(
            s.tree_layout.width,
            s.tree_layout.height,
            s.tree_viewport_w,
            s.tree_viewport_h,
            s.tree_view.zoom,
        );
        let zoom = s.tree_view.zoom.max(0.01);
        (
            (f64::from(x) - (pad_x - s.tree_view.scroll_x)) / zoom,
            (f64::from(y) - (pad_y - s.tree_view.scroll_y)) / zoom,
        )
    }

    fn tree_press(&self, x: f32, y: f32) -> bool {
        let (tx, ty) = self.tree_point(x, y);
        let hit = tree::hit_check(&self.state.borrow().tree_layout, tx, ty);
        self.state.borrow_mut().tree_check_press = hit;
        hit.is_some()
    }

    fn tree_release(&self, x: f32, y: f32) {
        let pressed = self.state.borrow().tree_check_press;
        self.state.borrow_mut().tree_check_press = None;
        let Some(id) = pressed else {
            return;
        };
        let (tx, ty) = self.tree_point(x, y);
        if tree::hit_check(&self.state.borrow().tree_layout, tx, ty) != Some(id) {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            if !s.tree_checked.remove(&id) {
                s.tree_checked.insert(id);
            }
        }
        self.push_tree();
    }

    /// Hover text for the pill, picture or name under the pointer, and whether it is on a completion circle.
    fn tree_hover(&self, x: f32, y: f32) {
        let (tx, ty) = self.tree_point(x, y);
        let (tip, over_check) = {
            let s = self.state.borrow();
            (
                tree::hit_pill(&s.tree_layout, tx, ty)
                    .or_else(|| tree::hit_dex(&s.tree_layout, tx, ty))
                    .unwrap_or("")
                    .to_string(),
                tree::hit_check(&s.tree_layout, tx, ty).is_some(),
            )
        };
        {
            let mut s = self.state.borrow_mut();
            if s.tree_tip == tip
                && s.tree_over_check == over_check
                && (s.tree_tip_x - x).abs() < 0.5
                && (s.tree_tip_y - y).abs() < 0.5
            {
                return;
            }
            s.tree_tip = tip;
            s.tree_over_check = over_check;
            s.tree_tip_x = x;
            s.tree_tip_y = y;
        }
        self.push_tree_hover();
    }

    fn tree_leave(&self) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_tip.is_empty() && !s.tree_over_check {
                return;
            }
            s.tree_tip.clear();
            s.tree_over_check = false;
        }
        self.push_tree_hover();
    }

    /// Only the hover text and pointer flag: a mouse move leaves the cards alone.
    fn push_tree_hover(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        d.set_tree_tip(s.tree_tip.as_str().into());
        d.set_tree_tip_x(s.tree_tip_x);
        d.set_tree_tip_y(s.tree_tip_y);
        d.set_tree_over_check(s.tree_over_check);
    }

    fn open_about(&self) {
        self.state.borrow_mut().about_open = true;
        self.push_about();
    }

    fn close_about(&self) {
        let mut s = self.state.borrow_mut();
        s.about_open = false;
        s.licenses_open = false;
        drop(s);
        self.push_about();
    }

    fn open_licenses(&self) {
        let mut s = self.state.borrow_mut();
        s.about_open = true;
        s.licenses_open = true;
        drop(s);
        self.push_about();
    }

    fn close_licenses(&self) {
        self.state.borrow_mut().licenses_open = false;
        self.push_about();
    }

    fn pick_license(&self, index: i32) {
        let index = usize::try_from(index).unwrap_or(0).min(2);
        self.state.borrow_mut().license_index = index;
        self.push_about();
    }

    fn open_link(&self, url: &str) {
        if url.starts_with("https://") {
            let _ = open::that_detached(url);
        }
    }

    /// Opens Search Passive Skills fresh, like the original's new window: empty search,
    /// name order.
    fn open_passive_search(&self) {
        let mut s = self.state.borrow_mut();
        s.passive_search_open = true;
        s.passive_search_query.clear();
        s.passive_search_sort = passive_search::Sort::default();
        drop(s);
        self.push_passive_search();
    }

    fn close_passive_search(&self) {
        self.state.borrow_mut().passive_search_open = false;
        self.push_passive_search();
    }

    fn passive_search_typed(&self, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().passive_search_query);
        self.push_passive_search();
    }

    fn passive_search_sorted(&self, column: i32) {
        let column = match column {
            0 => passive_search::Column::Tier,
            1 => passive_search::Column::Name,
            2 => passive_search::Column::Description,
            _ => return,
        };
        let mut s = self.state.borrow_mut();
        s.passive_search_sort = s.passive_search_sort.clicked(column);
        drop(s);
        self.push_passive_search();
    }

    fn push_passive_search(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let g = ui.global::<PassiveSearch>();
        g.set_visible(s.passive_search_open);
        if !s.passive_search_open {
            return;
        }
        let rows = &self.passive_rows;
        let shown = passive_search::shown(rows, &s.passive_search_query, s.passive_search_sort);
        let items: Vec<PassiveSearchRow> = shown
            .iter()
            .map(|&i| {
                let row = &rows[i];
                PassiveSearchRow {
                    name: row.name.as_str().into(),
                    description: row.description.as_str().into(),
                    rank: row.rank,
                }
            })
            .collect();
        update_model(&self.passive_search_model, items);
        g.set_rows(ModelRc::from(self.passive_search_model.clone()));
        g.set_query(s.passive_search_query.as_str().into());
        g.set_sort_column(match s.passive_search_sort.column {
            None => -1,
            Some(passive_search::Column::Tier) => 0,
            Some(passive_search::Column::Name) => 1,
            Some(passive_search::Column::Description) => 2,
        });
        g.set_descending(s.passive_search_sort.descending);
        g.set_count_line(
            match shown.len() {
                1 => "1 passive skill".to_owned(),
                n => format!("{n} passive skills"),
            }
            .into(),
        );
    }

    fn push_about(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let about = ui.global::<About>();
        about.set_visible(s.about_open);
        about.set_licenses_visible(s.licenses_open);
        about.set_license_index(s.license_index as i32);
        about.set_license_text(license_text(s.license_index).into());
    }

    /// The canvas reports its size from `changed width`. A newly shown tree can
    /// still be 0×0 on the first push, so Fit is asked again after layout.
    fn fit_tree_after_layout(&self) {
        let ui = self.ui.clone();
        Timer::single_shot(Duration::from_millis(32), move || {
            if ui.upgrade().is_some()
                && let Some(inner) = APP
                    .with(|slot| slot.borrow().clone())
                    .and_then(|w| w.upgrade())
            {
                inner.ui().invoke_measure_tree();
            }
        });
    }

    fn tree_viewport(&self, width: f32, height: f32) {
        let width = f64::from(width);
        let height = f64::from(height);
        if width <= 1.0 || height <= 1.0 {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let changed =
                (width - s.tree_viewport_w).abs() > 0.5 || (height - s.tree_viewport_h).abs() > 0.5;
            s.tree_viewport_w = width;
            s.tree_viewport_h = height;
            if !changed && !s.tree_needs_fit {
                return;
            }
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_wheel(&self, delta: f32, x: f32, y: f32) {
        self.zoom_tree(
            tree::wheel_factor(f64::from(delta)),
            f64::from(x),
            f64::from(y),
        );
    }

    fn tree_pan(&self, dx: f32, dy: f32) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_layout.nodes.is_empty()
                || s.tree_viewport_w <= 1.0
                || s.tree_viewport_h <= 1.0
            {
                return;
            }
            s.tree_view = s.tree_view.pan(
                f64::from(dx),
                f64::from(dy),
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_user_adjusted = true;
            s.tree_needs_fit = false;
        }
        self.push_tree();
    }

    fn tree_fit(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.tree_user_adjusted = false;
            s.tree_needs_fit = true;
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_zoom_in(&self) {
        let (x, y) = {
            let s = self.state.borrow();
            (s.tree_viewport_w / 2.0, s.tree_viewport_h / 2.0)
        };
        self.zoom_tree(1.15, x, y);
    }

    fn tree_zoom_out(&self) {
        let (x, y) = {
            let s = self.state.borrow();
            (s.tree_viewport_w / 2.0, s.tree_viewport_h / 2.0)
        };
        self.zoom_tree(1.0 / 1.15, x, y);
    }

    fn zoom_tree(&self, factor: f64, x: f64, y: f64) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_layout.nodes.is_empty()
                || s.tree_viewport_w <= 1.0
                || s.tree_viewport_h <= 1.0
            {
                return;
            }
            s.tree_view = s.tree_view.zoom_at(
                factor,
                x,
                y,
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_user_adjusted = true;
            s.tree_needs_fit = false;
        }
        self.push_tree();
    }
}

/// One search handed to the background thread: the request, and the Pals its text names.
struct StartedSearch {
    solver: Arc<SolverData>,
    prepared: Prepared,
    pals: Vec<palcalc_savegame::PalInstance>,
    grids: palcalc_app::Grids,
    run_id: u64,
    control: Arc<AtomicI32>,
}

/// The passives the Target asks for, required then optional.
fn wanted_passives(s: &State, catalogs: &Catalogs) -> Vec<PassiveIdx> {
    let mut wanted = s.target.required_passives(catalogs);
    wanted.extend(s.target.optional_passives(catalogs));
    wanted
}

/// The places (in the world's Pals) of the owned Pals the next search uses.
fn searched_pals(s: &State, catalogs: &Catalogs, db: &GameData) -> Vec<usize> {
    search_pals(
        db,
        s.world.as_ref().map(|w| &w.contents),
        &s.tree,
        &s.remembered.filters,
        avoids_philanthropist(db, &s.remembered.solver, &wanted_passives(s, catalogs)),
    )
}

/// What the tab bar depends on.
fn nav_state(s: &State, catalogs: &Catalogs, db: &GameData) -> NavState {
    let filters = &s.remembered.filters;
    let sources = searched_pals(s, catalogs, db).len();
    let max_wild = read_limits(&s.remembered.solver, processor_count())
        .ok()
        .map(|l| l.max_wild_pals);
    let wild_allowed = filters.wild_pals.iter().filter(|(_, on)| *on).count();
    let target = target_view(&s.target, catalogs);
    NavState {
        show_other_tabs: s.show_other_tabs,
        selected_tab: s.tab,
        has_sources: has_usable_sources(&s.tree, sources, max_wild, wild_allowed),
        target_is_valid: target.is_valid,
        target_has_problem: target.has_problem,
        target_has_pal: target.has_species,
        has_solutions: !s.solve_rows.is_empty(),
        solver_running: s.solve_running,
    }
}

/// Which passives and attacks can reach the current target, from the loaded world, the
/// Filters, the Solve tab's limits, and the surgery list.
fn skills_now(s: &State, catalogs: &Catalogs, db: &GameData) -> SkillAvailability {
    let av = Availability {
        db,
        target: s.target.species,
        world: s.world.as_ref().map(|w| &w.contents),
        tree: &s.tree,
        filters: &s.remembered.filters,
        surgery: &s.remembered.surgery,
        solver: &s.remembered.solver,
        wanted: &wanted_passives(s, catalogs),
    };
    skill_availability(&av, catalogs)
}

/// A skill's warning lines as tooltip text: one paragraph per reason (the tooltip reads
/// Markdown), or empty when it can be used.
fn slot_warning_text(warnings: Vec<&str>) -> SharedString {
    warnings.join("\n\n").into()
}

/// Rows the open Target picker shows. `picker_query` is the search field in the list,
/// not the name already chosen: opening the list starts empty and shows everything.
fn picker_rows(s: &State, catalogs: &Catalogs, db: &GameData) -> Vec<DropItem> {
    let which = s.open_picker;
    if which < 0 {
        return Vec::new();
    }
    let skills = skills_now(s, catalogs, db);
    // The original's picker rule (palcalc-app `target::picker_matches`): untrimmed, and an
    // empty search lists everything.
    let filter = s.picker_query.as_str();
    if which == 0 {
        return catalogs
            .species
            .iter()
            .enumerate()
            // Also the row's own text ("#1  Lamball"), so typing what the list shows works.
            .filter(|(_, o)| {
                o.matches(filter)
                    || palcalc_app::load_save::contains_ignore_case(&o.display, filter)
            })
            .map(|(i, o)| DropItem {
                index: i as i32,
                label: o.display.as_str().into(),
                detail: SharedString::new(),
                warning: false,
                warning_text: SharedString::new(),
            })
            .collect();
    }
    if (1..=8).contains(&which) {
        return catalogs
            .passives
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .map(|(i, o)| {
                let warnings = skills.passive_warnings(o.skill);
                let warning = !warnings.is_empty();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: SharedString::new(),
                    warning,
                    warning_text: slot_warning_text(warnings),
                }
            })
            .collect();
    }
    if (9..=14).contains(&which) {
        return catalogs
            .attacks
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .map(|(i, o)| {
                let warnings = skills.attack_warnings(o.skill);
                let warning = !warnings.is_empty();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: o.element.as_str().into(),
                    warning,
                    warning_text: slot_warning_text(warnings),
                }
            })
            .collect();
    }
    Vec::new()
}

/// Player id → name, ignoring blanks, first name wins, like C# `LoadSaveViewModel.OwnerNames`.
fn owner_names(world: Option<&LoadedWorld>) -> Vec<(String, String)> {
    let Some(world) = world else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for player in &world.contents.players {
        if player.player_id.trim().is_empty() || player.name.trim().is_empty() {
            continue;
        }
        if names
            .iter()
            .any(|(id, _): &(String, String)| id.eq_ignore_ascii_case(&player.player_id))
        {
            continue;
        }
        names.push((player.player_id.clone(), player.name.clone()));
    }
    names
}

fn tree_card_item(node: &tree::TreeNode) -> TreeCardItem {
    let image = portrait(&node.internal_name);
    TreeCardItem {
        x: node.x as f32,
        y: node.y as f32,
        width: node.width as f32,
        height: node.height as f32,
        source: match node.source {
            TreeSource::Owned => 0,
            TreeSource::Wild => 1,
            TreeSource::Bred => 2,
            TreeSource::Surgery => 3,
            TreeSource::Composite => 4,
            TreeSource::Other => 5,
        },
        title: node.title_text.as_str().into(),
        gender_symbol: node.gender_symbol.as_str().into(),
        gender_label: node.gender_label.as_str().into(),
        reverser: node.reverser_symbol.as_str().into(),
        owner: node.owner_text.as_str().into(),
        location: node.location_text.as_str().into(),
        detail: node.detail_text.as_str().into(),
        iv_hp: node.iv_hp.as_str().into(),
        iv_attack: node.iv_attack.as_str().into(),
        iv_defense: node.iv_defense.as_str().into(),
        passives: ModelRc::new(VecModel::from(
            node.passives
                .iter()
                .map(|pill| TreePassiveItem {
                    name: pill.name.as_str().into(),
                    role: match pill.role {
                        PassiveRole::Normal => 0,
                        PassiveRole::Required => 1,
                        PassiveRole::Optional => 2,
                        PassiveRole::Random => 3,
                    },
                    tier: match pill.tier {
                        PassiveTier::Silver => 0,
                        PassiveTier::Gold => 1,
                        PassiveTier::Rainbow => 2,
                        PassiveTier::Negative => 3,
                        PassiveTier::Random => 4,
                    },
                    rank: pill.rank,
                    description: pill.description.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )),
        attacks: node.attacks_text.as_str().into(),
        initials: node.initials.as_str().into(),
        has_portrait: image.size().width > 0,
        portrait: image,
        target: node.is_target,
        id: node.id,
        checkable: node.checkable,
        checked: false,
        complete: false,
        pills_top: node.pills_top as f32,
        uses: node.uses,
        pair: ModelRc::new(VecModel::from(
            node.pair
                .iter()
                .map(|side| TreePairItem {
                    gender_label: side.gender_label.as_str().into(),
                    gender_symbol: side.gender_symbol.as_str().into(),
                    owner: side.owner_text.as_str().into(),
                    location: side.location_text.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn license_text(index: usize) -> &'static str {
    match index {
        1 => LICENSE_NOTICES,
        2 => LICENSE_GPL,
        _ => LICENSE_PROGRAM,
    }
}

fn about_line(line: &AboutLine) -> AboutLineItem {
    let text = line
        .parts
        .iter()
        .map(|part| part.text.as_str())
        .collect::<String>();
    AboutLineItem {
        text: text.into(),
        parts: ModelRc::new(VecModel::from(
            line.parts
                .iter()
                .map(|part| AboutPartItem {
                    text: part.text.as_str().into(),
                    url: part.url.as_deref().unwrap_or("").into(),
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn fill_about(ui: &MainWindow) {
    let content: AboutContent = about::content(env!("CARGO_PKG_VERSION"));
    let about = ui.global::<About>();
    about.set_title(content.title.into());
    about.set_version_label(content.version_label.into());
    about.set_edition_author(content.edition_author.into());
    about.set_author(content.author.into());
    about.set_links(ModelRc::new(VecModel::from(
        content.links.iter().map(about_line).collect::<Vec<_>>(),
    )));
    about.set_disclaimer(ModelRc::new(VecModel::from(
        content
            .disclaimer
            .iter()
            .map(|line| SharedString::from(line.as_str()))
            .collect::<Vec<_>>(),
    )));
    about.set_references(ModelRc::new(VecModel::from(
        content
            .references
            .iter()
            .map(about_line)
            .collect::<Vec<_>>(),
    )));
    about.set_libraries(ModelRc::new(VecModel::from(
        content.libraries.iter().map(about_line).collect::<Vec<_>>(),
    )));
    about.set_translations(ModelRc::new(VecModel::from(
        content
            .translations
            .iter()
            .map(|translation| AboutTranslationItem {
                language: translation.language.as_str().into(),
                translators: ModelRc::new(VecModel::from(
                    translation
                        .translators
                        .iter()
                        .map(about_line)
                        .collect::<Vec<_>>(),
                )),
            })
            .collect::<Vec<_>>(),
    )));
    about.set_translations_note(content.translations_note.into());
    about.set_made_with_slint(content.made_with_slint.into());
    about.set_license_titles(ModelRc::new(VecModel::from(
        about::LICENSE_TITLES
            .iter()
            .map(|title| LicenseItem {
                title: (*title).into(),
            })
            .collect::<Vec<_>>(),
    )));
    about.set_license_text(LICENSE_PROGRAM.into());
}

/// Shows `items` in a list: rows that changed are replaced in place when the length is
/// the same (so the list keeps its scroll position), otherwise the list is refilled.
fn update_model<T: Clone + PartialEq + 'static>(model: &VecModel<T>, items: Vec<T>) {
    if model.row_count() == items.len() {
        for (i, item) in items.into_iter().enumerate() {
            if model.row_data(i).as_ref() != Some(&item) {
                model.set_row_data(i, item);
            }
        }
    } else {
        model.set_vec(items);
    }
}

/// Whether the dropdown already lists these entries (so an open list isn't rebuilt).
fn same_items(model: &ModelRc<SaveChoiceItem>, items: &[SaveChoiceItem]) -> bool {
    model.row_count() == items.len() && model.iter().zip(items).all(|(a, b)| &a == b)
}

fn dotnet_trim_or(text: &str, fallback: &str) -> String {
    if is_blank(text) {
        fallback.to_owned()
    } else {
        palcalc_app::remembered::dotnet_trim(text).to_owned()
    }
}
