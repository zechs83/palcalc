//! Connects the screens to the app logic (C# `App`, `MainWindowViewModel`,
//! `LoadSaveViewModel`, `RememberedSettings`): what the window shows comes from
//! `palcalc_app`, and each click or edit changes [`State`] and shows it again.
//!
//! - The Filters tab's boxes (C# `FiltersViewModel`) follow palcalc-app's `filters`
//!   module; the guild and player tree is rebuilt from each loaded world.
//! - The Target tab's form (C# `TargetSelectionViewModel`) follows palcalc-app's `target`
//!   module. It starts empty every launch. Presets go to `data/presets.json` at once.
//! - Saves are read on a background thread, so the window stays responsive; the result
//!   comes back to the window's thread.
//! - Settings are written to `data/settings.json` half a second after the last change, and
//!   when the window closes.
//! - An error that reaches a click or edit goes to the log and shows the "Something went
//!   wrong" box; the app keeps running.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use palcalc_app::files::{DateTime, Store};
use palcalc_app::filters::{
    Bulk, GuildNode, allow_options, allow_status, bulk, container_rows, fresh_tree,
    has_usable_sources, remember_checked, selection, set_container, source_pals,
    summary as filters_summary,
};
use palcalc_app::load_save::{
    PalRow, Summary, add_recent, fill_from_detected, filter_rows, is_showing_selected_save,
    list_status, load_button, pal_rows, recent_entry, relabel, save_choices, summary,
};
use palcalc_app::navigation::{self, NavState};
use palcalc_app::remembered::CONTAINER_KEYS;
use palcalc_app::remembered::{GameBox, Remembered, is_blank, same_path};
use palcalc_app::saves::{DetectedSave, find_saves, home_folder, load_save, normalize_save_path};
use palcalc_app::search::{game_settings_message, grids, processor_count, read_limits};
use palcalc_app::target::{
    ATTACK_HELP, ATTACK_WARNING, Availability, Catalogs, PASSIVE_HELP, PASSIVE_WARNING,
    TargetEditor, add_preset, attack_warning, available_attacks, available_passives,
    passive_warning, preset_summary, rename_preset, validate_preset_name, view as target_view,
};
use palcalc_data::{GameData, Gender};
use palcalc_savegame::LoadedWorld;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::portraits::portrait;
use crate::{
    ContainerItem, Crash, Dialog, DropItem, Filters, LoadSave, MainWindow, Nav, PalCheckItem,
    PalRowItem, PresetItem, SaveChoiceItem, Target, TreeRowItem,
};

/// Where problems are reported.
pub const ISSUES_URL: &str = "https://github.com/zechs83/palcalc/issues";

/// Writes wait this long after the last change, so typing doesn't write on every key.
pub const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Finds Steam saves on this computer.
pub type Detect = Arc<dyn Fn() -> Vec<DetectedSave> + Send + Sync>;
/// Opens the file dialog; `None` when nothing was picked.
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
    presets_open: bool,
    dialog: TargetDialog,
    show_other_tabs: bool,
    tab: usize,
    /// "Start here next time": open the dashboard once the first load works.
    open_dashboard_after_load: bool,
    settings_dirty: bool,
    crash_showing: bool,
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
        ui.set_app_icon(app_icon());
        let mut store = Store::new(&options.data_folder);
        let mut remembered = Remembered::new(db);
        let (settings, targets, presets) = (
            store.load_settings(),
            store.load_targets(),
            store.load_presets(),
        );
        remembered.restore(db, &settings, &targets, &presets);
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
                summary: Summary::default(),
                loaded_path: String::new(),
                rows: Vec::new(),
                search: String::new(),
                tree: Vec::new(),
                pal_queries: [String::new(), String::new()],
                target: TargetEditor::default(),
                skills_tab: 0,
                open_picker: -1,
                presets_open: false,
                dialog: TargetDialog::None,
                show_other_tabs: false,
                tab: navigation::LOAD_SAVE_TAB,
                open_dashboard_after_load: false,
                settings_dirty: false,
                crash_showing: false,
            }),
            save_timer: Timer::default(),
            tree_model: Rc::new(VecModel::default()),
            container_model: Rc::new(VecModel::default()),
            pal_models: [Rc::new(VecModel::default()), Rc::new(VecModel::default())],
            catalogs: Catalogs::new(db),
            picker_model: Rc::new(VecModel::default()),
        });
        let filters = ui.global::<Filters>();
        filters.set_tree(ModelRc::from(inner.tree_model.clone()));
        filters.set_containers(ModelRc::from(inner.container_model.clone()));
        filters.set_wild_pals(ModelRc::from(inner.pal_models[0].clone()));
        filters.set_bred_pals(ModelRc::from(inner.pal_models[1].clone()));
        ui.global::<Target>()
            .set_picker_items(ModelRc::from(inner.picker_model.clone()));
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
}

/// The window icon (the C# app's egg-and-tree icon).
fn app_icon() -> slint::Image {
    // When the C# app is removed, the icon moves into this crate.
    let bytes = include_bytes!("../../../../PalCalc.UI.Avalonia/Assets/icon.png");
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
    on!(target, on_species_typed, |me, text| me.species_typed(&text));
    on!(target, on_species_picked, |me, index| me
        .species_picked(index));
    on!(target, on_slot_typed, |me, which, text| me
        .slot_typed(which, &text));
    on!(target, on_slot_picked, |me, which, index| me
        .slot_picked(which, index));
    on!(target, on_gender_picked, |me, index| me
        .gender_picked(index));
    on!(target, on_iv_edited, |me, which, text| me
        .iv_edited(which, &text));
    on!(target, on_reset, |me| me.target_reset());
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
    on!(crash, on_open_log_folder, |me| {
        let _ = open::that_detached(&me.options.data_folder);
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
        }
        self.push();
    }

    // --- Loading ---

    /// "Start here next time": load the last save, then open the dashboard.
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
            if s.loading || is_blank(&s.remembered.save_path) {
                return;
            }
            s.loading = true;
            s.error.clear();
            s.world = None;
            s.rows.clear();
            s.tree.clear();
            s.summary = Summary::default();
            s.remembered.world_folder = None;
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, false, true);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
            // The box drops quotes, spaces, and the file name.
            let path = normalize_save_path(Some(&s.remembered.save_path), &self.options.home);
            path.clone_into(&mut s.remembered.save_path);
            path
        };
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
                    s.world = Some(Rc::new(world));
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
        if self.state.borrow().loading {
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

    // --- Edits ---

    fn game_text_edited(self: &Rc<Self>, which: i32, text: &str) {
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
    }

    fn farms_toggled(self: &Rc<Self>, checked: bool) {
        self.state
            .borrow_mut()
            .remembered
            .game
            .multiple_breeding_farms = checked;
        self.mark_settings();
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
        {
            let mut s = self.state.borrow_mut();
            if let Some(tab) = navigation::next_tab(&nav_state(&s, &self.catalogs)) {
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
        text.clone_into(&mut self.state.borrow_mut().pal_queries[usize::from(!wild)]);
        self.push_filters();
    }

    fn pal_clicked(self: &Rc<Self>, wild: bool, index: i32) {
        {
            let mut s = self.state.borrow_mut();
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
        self.state.borrow_mut().open_picker = which;
        self.push_picker();
    }

    fn species_typed(self: &Rc<Self>, text: &str) {
        self.state
            .borrow_mut()
            .target
            .species_typed(&self.catalogs, text);
        self.target_changed();
    }

    fn species_picked(self: &Rc<Self>, index: i32) {
        if let Ok(i) = usize::try_from(index) {
            self.state
                .borrow_mut()
                .target
                .pick_species(&self.catalogs, i);
        }
        self.state.borrow_mut().open_picker = -1;
        self.target_changed();
    }

    fn slot_typed(self: &Rc<Self>, which: i32, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            match which {
                1..=4 => s
                    .target
                    .passive_typed(&self.catalogs, true, (which - 1) as usize, text),
                5..=8 => s
                    .target
                    .passive_typed(&self.catalogs, false, (which - 5) as usize, text),
                9..=14 => s
                    .target
                    .attack_typed(&self.catalogs, (which - 9) as usize, text),
                _ => {}
            }
        }
        self.target_changed();
    }

    fn slot_picked(self: &Rc<Self>, which: i32, index: i32) {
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
                _ => {}
            }
            s.open_picker = -1;
        }
        self.target_changed();
    }

    fn gender_picked(self: &Rc<Self>, index: i32) {
        let gender = match index {
            1 => Gender::Male,
            2 => Gender::Female,
            _ => Gender::Wildcard,
        };
        self.state.borrow_mut().target.set_gender(gender);
        self.target_changed();
    }

    fn iv_edited(self: &Rc<Self>, which: i32, text: &str) {
        if let Ok(i) = usize::try_from(which) {
            self.state.borrow_mut().target.set_iv(i, text);
        }
        self.target_changed();
    }

    fn target_reset(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.target.reset();
            s.open_picker = -1;
        }
        self.target_changed();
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
        let mut s = self.state.borrow_mut();
        s.presets_open = !s.presets_open;
        drop(s);
        self.push_target();
    }

    fn preset_apply(self: &Rc<Self>, index: i32) {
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
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn preset_delete(self: &Rc<Self>, index: i32) {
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
        };
        s.presets_open = false;
        drop(s);
        self.push_target();
    }

    fn preset_save_new(self: &Rc<Self>) {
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
                overwrite, delete, ..
            } = s.dialog.clone()
            else {
                return;
            };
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
        self.push_picker();
        self.push_target();
        self.push();
    }

    fn save_presets(&self) {
        let mut s = self.state.borrow_mut();
        let file = s.remembered.capture_presets(self.db);
        s.store.save_presets(&file);
    }

    /// The open picker's rows, filtered the way the C# dropdown filters.
    fn push_picker(&self) {
        let s = self.state.borrow();
        let items = picker_rows(&s, &self.catalogs, self.db);
        drop(s);
        update_model(&self.picker_model, items);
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
        ls.set_can_edit_path(!s.loading);
        ls.set_can_browse(!s.loading);
        ls.set_can_load(!s.loading && !is_blank(&r.save_path));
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
        ls.set_world_folder(sm.world_folder.as_str().into());
        ls.set_modified_line(sm.modified_line.as_str().into());
        ls.set_can_filter(has_save && !s.loading);

        let nav = ui.global::<Nav>();
        let buttons = navigation::buttons(&nav_state(&s, &self.catalogs));
        nav.set_show_other_tabs(s.show_other_tabs);
        nav.set_current_tab(s.tab as i32);
        nav.set_show_next(buttons.show_next);
        nav.set_next_ready(buttons.next_ready);
        nav.set_next_label(buttons.next_label.into());
        nav.set_show_reset(buttons.show_reset);

        ui.global::<Crash>().set_visible(s.crash_showing);
    }
}

/// What the tab bar depends on. Solve isn't built yet, so it reports nothing ready.
fn nav_state(s: &State, catalogs: &Catalogs) -> NavState {
    let world = s.world.as_ref().map(|w| &w.contents);
    let filters = &s.remembered.filters;
    let sources = source_pals(world, &s.tree, filters).len();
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
        ..NavState::default()
    }
}

/// Rows the open Target picker shows. Same filter as the C# searchable dropdown:
/// while the box still shows the chosen label, every row is listed.
fn picker_rows(s: &State, catalogs: &Catalogs, db: &GameData) -> Vec<DropItem> {
    let which = s.open_picker;
    if which < 0 {
        return Vec::new();
    }
    let world = s.world.as_ref().map(|w| &w.contents);
    let av = Availability {
        db,
        world,
        tree: &s.tree,
        filters: &s.remembered.filters,
        surgery: &s.remembered.surgery,
        solver: &s.remembered.solver,
    };
    let passives = available_passives(&av);
    let attacks = available_attacks(&av);
    if which == 0 {
        let query = s.target.species_query.trim();
        let chosen = s
            .target
            .species
            .and_then(|p| catalogs.species_index(p))
            .map(|i| catalogs.species[i].display.as_str());
        let filter = if chosen.is_some_and(|d| palcalc_app::remembered::eq_ignore_case(query, d)) {
            ""
        } else {
            query
        };
        return catalogs
            .species
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                filter.is_empty()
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
        let required = which <= 4;
        let slot = if required { which - 1 } else { which - 5 } as usize;
        let entry = if required {
            &s.target.required[slot]
        } else {
            &s.target.optional[slot]
        };
        let chosen = entry
            .selected
            .and_then(|i| catalogs.passives.get(i))
            .map(|o| o.name.as_str());
        let query = entry.query.trim();
        let filter = if chosen.is_some_and(|n| palcalc_app::remembered::eq_ignore_case(query, n)) {
            ""
        } else {
            query
        };
        return catalogs
            .passives
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                filter.is_empty() || palcalc_app::load_save::contains_ignore_case(&o.name, filter)
            })
            .map(|(i, o)| {
                let warning = passive_warning(db, &passives, o.skill).is_some();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: SharedString::new(),
                    warning,
                    warning_text: if warning {
                        PASSIVE_WARNING.into()
                    } else {
                        SharedString::new()
                    },
                }
            })
            .collect();
    }
    if (9..=14).contains(&which) {
        let slot = (which - 9) as usize;
        let entry = &s.target.attacks[slot];
        let chosen = entry
            .selected
            .and_then(|i| catalogs.attacks.get(i))
            .map(|o| o.name.as_str());
        let query = entry.query.trim();
        let filter = if chosen.is_some_and(|n| palcalc_app::remembered::eq_ignore_case(query, n)) {
            ""
        } else {
            query
        };
        return catalogs
            .attacks
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                filter.is_empty() || palcalc_app::load_save::contains_ignore_case(&o.name, filter)
            })
            .map(|(i, o)| {
                let warning = attack_warning(db, attacks.as_ref(), o.skill).is_some();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: o.element.as_str().into(),
                    warning,
                    warning_text: if warning {
                        ATTACK_WARNING.into()
                    } else {
                        SharedString::new()
                    },
                }
            })
            .collect();
    }
    Vec::new()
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
