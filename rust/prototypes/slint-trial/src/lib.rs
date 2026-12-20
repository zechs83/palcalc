//! The Slint trial: the screens in `ui/app.slint`, fed from Rust. Pal names come from the
//! game data (`PalCalc.Model/db.json`) and portraits from `PalCalc.UI/Resources/Pals`, both
//! packed into the program. [`headless`] draws the window without a screen, for
//! screenshots and tests.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

slint::include_modules!();

mod portraits {
    include!(concat!(env!("OUT_DIR"), "/portraits.rs"));
}

/// The game data file the real app will read too.
const DB_JSON: &str = include_str!("../../../../PalCalc.Model/db.json");

/// Card size and spacing in unzoomed pixels; the card size matches `TreeMetrics` in app.slint.
pub const CARD_WIDTH: f32 = 220.0;
pub const CARD_HEIGHT: f32 = 76.0;
pub const COLUMN_GAP: f32 = 90.0;
pub const ROW_GAP: f32 = 22.0;

/// A Pal from the game data: its English name and the internal name portraits use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PalEntry {
    pub name: String,
    pub internal: String,
}

#[derive(serde::Deserialize)]
struct Db {
    #[serde(rename = "Pals")]
    pals: Vec<DbPal>,
}

#[derive(serde::Deserialize)]
struct DbPal {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "InternalName")]
    internal: String,
}

/// Every Pal in the game data, sorted by name.
pub fn pals() -> Vec<PalEntry> {
    let db: Db = serde_json::from_str(DB_JSON).expect("db.json parses");
    let mut pals: Vec<PalEntry> = db
        .pals
        .into_iter()
        .map(|pal| PalEntry {
            name: pal.name,
            internal: pal.internal,
        })
        .collect();
    pals.sort_by_key(|pal| pal.name.to_lowercase());
    pals
}

/// Pals whose name contains `query` (ignoring case), in list order. Empty means all.
pub fn filter<'a>(pals: &'a [PalEntry], query: &str) -> Vec<&'a PalEntry> {
    let query = query.trim().to_lowercase();
    pals.iter()
        .filter(|pal| query.is_empty() || pal.name.to_lowercase().contains(&query))
        .collect()
}

thread_local! {
    static PORTRAIT_CACHE: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new());
}

/// The portrait for a Pal's internal name, decoded once. Unknown names get an empty image.
pub fn portrait(internal: &str) -> Image {
    PORTRAIT_CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(internal) {
            return image.clone();
        }
        let image = portraits::PORTRAITS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(internal))
            .and_then(|(_, bytes)| {
                image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()
            })
            .map(|decoded| {
                let rgba = decoded.into_rgba8();
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                );
                Image::from_rgba8(buffer)
            })
            .unwrap_or_default();
        cache
            .borrow_mut()
            .insert(internal.to_string(), image.clone());
        image
    })
}

/// How many portraits are packed into the program.
pub fn portrait_count() -> usize {
    portraits::PORTRAITS.len()
}

/// A node of the sample tree: a Pal and, unless it's a starting Pal, its two parents.
pub struct SampleNode {
    pub internal: &'static str,
    pub gender: &'static str,
    pub detail: &'static str,
    pub parents: Option<Box<(SampleNode, SampleNode)>>,
}

fn leaf(internal: &'static str, gender: &'static str, detail: &'static str) -> SampleNode {
    SampleNode {
        internal,
        gender,
        detail,
        parents: None,
    }
}

fn bred(
    internal: &'static str,
    gender: &'static str,
    detail: &'static str,
    a: SampleNode,
    b: SampleNode,
) -> SampleNode {
    SampleNode {
        internal,
        gender,
        detail,
        parents: Some(Box::new((a, b))),
    }
}

/// A sample tree with real portraits. It is not a real breeding path.
pub fn sample_tree() -> SampleNode {
    bred(
        "Anubis",
        "♂",
        "Target · Swift, Runner · about 2 days",
        bred(
            "Alpaca",
            "♂",
            "Bred · Swift · 6 eggs",
            leaf("SheepBall", "♂", "Owned · Palbox 1 · Swift"),
            leaf("PinkCat", "♀", "Owned · Palbox 2 · Runner"),
        ),
        bred(
            "Kitsunebi",
            "♀",
            "Bred · Runner · 4 eggs",
            leaf("ChickenPal", "♂", "Wild · catch one"),
            bred(
                "AmaterasuWolf",
                "♀",
                "Bred · Runner · 3 eggs",
                leaf("CaptainPenguin", "♂", "Owned · Party"),
                leaf("Ronin", "♀", "Owned · Base · Runner"),
            ),
        ),
    )
}

/// The laid-out tree: cards, line commands, and the tree's size, all unzoomed.
pub struct TreeLayout {
    pub cards: Vec<TreeCard>,
    pub edges: String,
    pub width: f32,
    pub height: f32,
}

/// Lays a tree out left to right: starting Pals in the first columns, the target on the
/// right. Leaves are stacked top to bottom; a bred Pal sits level with its parents' middle.
pub fn layout(root: &SampleNode, names: &HashMap<String, String>) -> TreeLayout {
    fn depth(node: &SampleNode) -> usize {
        node.parents
            .as_ref()
            .map_or(0, |pair| 1 + depth(&pair.0).max(depth(&pair.1)))
    }

    struct State<'a> {
        names: &'a HashMap<String, String>,
        max_depth: usize,
        next_leaf: usize,
        cards: Vec<TreeCard>,
        edges: String,
    }

    // Returns the card's top-left corner.
    fn place(node: &SampleNode, level: usize, state: &mut State) -> (f32, f32) {
        let x = (state.max_depth - level) as f32 * (CARD_WIDTH + COLUMN_GAP);
        let y = match &node.parents {
            None => {
                let y = state.next_leaf as f32 * (CARD_HEIGHT + ROW_GAP);
                state.next_leaf += 1;
                y
            }
            Some(pair) => {
                let a = place(&pair.0, level + 1, state);
                let b = place(&pair.1, level + 1, state);
                let y = (a.1 + b.1) / 2.0;
                for parent in [a, b] {
                    let (x1, y1) = (parent.0 + CARD_WIDTH, parent.1 + CARD_HEIGHT / 2.0);
                    let (x2, y2) = (x, y + CARD_HEIGHT / 2.0);
                    let mid = (x1 + x2) / 2.0;
                    state
                        .edges
                        .push_str(&format!("M {x1} {y1} C {mid} {y1} {mid} {y2} {x2} {y2} "));
                }
                y
            }
        };
        let name = state
            .names
            .get(node.internal)
            .cloned()
            .unwrap_or_else(|| node.internal.to_string());
        state.cards.push(TreeCard {
            x,
            y,
            name: name.into(),
            gender: node.gender.into(),
            detail: node.detail.into(),
            portrait: portrait(node.internal),
            target: level == 0,
        });
        (x, y)
    }

    let max_depth = depth(root);
    let mut state = State {
        names,
        max_depth,
        next_leaf: 0,
        cards: Vec::new(),
        edges: String::new(),
    };
    place(root, 0, &mut state);
    let width = (max_depth as f32 + 1.0) * CARD_WIDTH + max_depth as f32 * COLUMN_GAP;
    let height = state.next_leaf as f32 * (CARD_HEIGHT + ROW_GAP) - ROW_GAP;
    TreeLayout {
        cards: state.cards,
        edges: state.edges.trim_end().to_string(),
        width,
        height,
    }
}

fn option(pal: &PalEntry) -> PalOption {
    PalOption {
        name: pal.name.as_str().into(),
        internal: pal.internal.as_str().into(),
        portrait: portrait(&pal.internal),
    }
}

/// Builds the window and connects it to the data. Call after the Slint platform is ready
/// (the normal one, or [`headless::install`]).
pub fn build() -> Result<AppWindow, slint::PlatformError> {
    let ui = AppWindow::new()?;
    let pals = Rc::new(pals());

    let options = Rc::new(VecModel::from(pals.iter().map(option).collect::<Vec<_>>()));
    ui.set_pal_options(ModelRc::from(options.clone()));
    let all = pals.clone();
    ui.on_search_pals(move |text: SharedString| {
        options.set_vec(
            filter(&all, &text)
                .into_iter()
                .map(option)
                .collect::<Vec<_>>(),
        );
    });

    let names: HashMap<String, String> = pals
        .iter()
        .map(|pal| (pal.internal.clone(), pal.name.clone()))
        .collect();
    let tree = layout(&sample_tree(), &names);
    ui.set_tree_cards(ModelRc::from(Rc::new(VecModel::from(tree.cards))));
    ui.set_tree_edges(tree.edges.into());
    ui.set_tree_width(tree.width);
    ui.set_tree_height(tree.height);
    Ok(ui)
}

/// Runs the window without a screen: the software renderer draws into memory, time only
/// moves when told to, and input is sent as events. For screenshots and tests.
pub mod headless {
    use std::cell::Cell;
    use std::path::Path;
    use std::rc::Rc;
    use std::time::Duration;

    use slint::Rgb8Pixel;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
    use slint::{LogicalPosition, PhysicalSize, PlatformError, SharedString};

    struct HeadlessPlatform {
        window: Rc<MinimalSoftwareWindow>,
        clock: Rc<Cell<Duration>>,
    }

    impl Platform for HeadlessPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.window.clone())
        }

        fn duration_since_start(&self) -> Duration {
            self.clock.get()
        }
    }

    /// The one headless window of this process.
    pub struct Screen {
        window: Rc<MinimalSoftwareWindow>,
        clock: Rc<Cell<Duration>>,
    }

    /// Makes Slint draw off screen. Call once per process, before [`crate::build`].
    pub fn install(width: u32, height: u32) -> Screen {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        window.set_size(PhysicalSize::new(width, height));
        let clock = Rc::new(Cell::new(Duration::ZERO));
        slint::platform::set_platform(Box::new(HeadlessPlatform {
            window: window.clone(),
            clock: clock.clone(),
        }))
        .expect("the headless platform is installed once");
        Screen { window, clock }
    }

    impl Screen {
        /// Lets `ms` milliseconds pass, so animations and timers move on.
        pub fn advance(&self, ms: u64) {
            self.clock.set(self.clock.get() + Duration::from_millis(ms));
            slint::platform::update_timers_and_animations();
        }

        fn send(&self, event: WindowEvent) {
            self.window.window().dispatch_event(event);
            self.advance(16);
        }

        pub fn click(&self, x: f32, y: f32) {
            let position = LogicalPosition::new(x, y);
            self.send(WindowEvent::PointerMoved { position });
            self.send(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            self.send(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
        }

        /// Presses at `from`, moves to `to` in small steps, and lets go.
        pub fn drag(&self, from: (f32, f32), to: (f32, f32)) {
            let start = LogicalPosition::new(from.0, from.1);
            self.send(WindowEvent::PointerMoved { position: start });
            self.send(WindowEvent::PointerPressed {
                position: start,
                button: PointerEventButton::Left,
            });
            for step in 1..=10 {
                let t = step as f32 / 10.0;
                let position = LogicalPosition::new(
                    from.0 + (to.0 - from.0) * t,
                    from.1 + (to.1 - from.1) * t,
                );
                self.send(WindowEvent::PointerMoved { position });
            }
            let end = LogicalPosition::new(to.0, to.1);
            self.send(WindowEvent::PointerMoved { position: end });
            self.send(WindowEvent::PointerReleased {
                position: end,
                button: PointerEventButton::Left,
            });
            // If anything glided on after letting go, it would show by now.
            self.advance(2000);
        }

        /// One mouse-wheel notch at (x, y); positive `delta_y` is the wheel turned away from you.
        pub fn scroll(&self, x: f32, y: f32, delta_y: f32) {
            let position = LogicalPosition::new(x, y);
            self.send(WindowEvent::PointerMoved { position });
            self.send(WindowEvent::PointerScrolled {
                position,
                delta_x: 0.0,
                delta_y,
            });
        }

        pub fn type_text(&self, text: &str) {
            for ch in text.chars() {
                let text: SharedString = ch.to_string().into();
                self.send(WindowEvent::KeyPressed { text: text.clone() });
                self.send(WindowEvent::KeyReleased { text });
            }
        }

        pub fn press_enter(&self) {
            let text: SharedString = slint::platform::Key::Return.into();
            self.send(WindowEvent::KeyPressed { text: text.clone() });
            self.send(WindowEvent::KeyReleased { text });
        }

        /// Draws the window as it is now into a PNG file.
        pub fn screenshot(&self, path: &Path) -> Result<(), String> {
            let size = self.window.window().size();
            let (width, height) = (size.width, size.height);
            let mut pixels = vec![Rgb8Pixel { r: 0, g: 0, b: 0 }; (width * height) as usize];
            self.window.request_redraw();
            self.window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            });
            let bytes: Vec<u8> = pixels
                .iter()
                .flat_map(|pixel| [pixel.r, pixel.g, pixel.b])
                .collect();
            let image = image::RgbImage::from_raw(width, height, bytes)
                .ok_or("the buffer has the window's size")?;
            image.save(path).map_err(|error| error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pal_has_a_portrait() {
        let pals = pals();
        assert!(pals.len() > 200, "db.json has {} Pals", pals.len());
        let missing: Vec<&str> = pals
            .iter()
            .filter(|pal| {
                !portraits::PORTRAITS
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(&pal.internal))
            })
            .map(|pal| pal.internal.as_str())
            .collect();
        assert!(missing.is_empty(), "no portrait for {missing:?}");
    }

    #[test]
    fn filter_ignores_case_and_keeps_order() {
        let pals = pals();
        let found: Vec<&str> = filter(&pals, "LAMBA")
            .iter()
            .map(|pal| pal.name.as_str())
            .collect();
        assert_eq!(found, ["Lamball"]);
        assert_eq!(filter(&pals, "  ").len(), pals.len());
    }

    #[test]
    fn tree_puts_the_target_right_and_parents_level_with_their_middle() {
        let tree = layout(&sample_tree(), &HashMap::new());
        let target = tree.cards.iter().find(|card| card.target).unwrap();
        assert!(tree.cards.iter().all(|card| card.x <= target.x));
        assert_eq!(target.x + CARD_WIDTH, tree.width);
        assert_eq!(tree.cards.len(), 9);
        assert_eq!(tree.edges.matches('M').count(), 8);
    }
}
