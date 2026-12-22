//! A solved path as a left-to-right diagram (C# `BreedingTreeLayoutBuilder`,
//! `BreedingTreeMetrics`, and `BreedingTreeViewState`). Shared Pals are drawn once.
//! Columns keep a gap so cards never overlap.

use std::collections::{HashMap, HashSet};

use palcalc_data::{AttackIdx, AttackRef, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_savegame::PalInstance;
use palcalc_solver::native::{
    BredStep, IvRange, Loadout, OwnedStep, Solution, Step, StepKind, SurgeryOp,
};
use palcalc_solver::ticks::{TICKS_PER_MINUTE, Ticks};

use crate::location::format_tree_location;
use crate::{Context, clean, thousands};

/// Wide enough for a circular portrait and two passive pills side by side.
pub const NODE_WIDTH: f64 = 320.0;
pub const COLUMN_GAP: f64 = 84.0;
pub const ROW_GAP: f64 = 22.0;
pub const MARGIN: f64 = 28.0;
pub const MIN_ZOOM: f64 = 0.35;
pub const MAX_ZOOM: f64 = 2.0;
/// Fit may enlarge a short path so it fills the tab, but stops at 1.5x.
pub const FIT_MAX_ZOOM: f64 = 1.5;
pub const FIT_PADDING: f64 = 28.0;

/// What kind of Pal a card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeSource {
    Owned,
    Wild,
    Bred,
    Surgery,
    Composite,
    Other,
}

/// How a passive pill is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassiveTier {
    Silver,
    Gold,
    Rainbow,
    Negative,
    Random,
}

/// Whether a pill is one the target asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassiveRole {
    Normal,
    Required,
    Optional,
    Random,
}

/// One passive pill on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePassive {
    pub name: String,
    pub role: PassiveRole,
    pub rank: i32,
    pub tier: PassiveTier,
    pub chevron_count: i32,
    pub points_down: bool,
    /// Shown when the pointer is over the pill. A random skill says it is random.
    pub description: String,
}

/// A positioned card. X grows to the right: leaves have the small X values and
/// the target Pal is the rightmost card.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub source: TreeSource,
    pub source_label: String,
    pub species_name: String,
    pub internal_name: String,
    pub gender_label: String,
    pub gender_symbol: String,
    pub uses_gender_reverser: bool,
    pub reverser_symbol: String,
    pub title_text: String,
    pub nickname: String,
    pub owner_text: String,
    pub location_text: String,
    pub detail_text: String,
    pub ivs_text: String,
    pub iv_hp: String,
    pub iv_attack: String,
    pub iv_defense: String,
    pub passives: Vec<TreePassive>,
    /// "Equip: …" on a parent, or "Attacks: …" on the target.
    pub attacks_text: String,
    pub initials: String,
    pub is_target: bool,
    pub gold_cost: i32,
    /// Bred, wild, and surgery cards can be marked done. Owned cards cannot.
    pub checkable: bool,
    /// Unzoomed Y of the first passive pill, from the top of the card.
    pub pills_top: f64,
}

impl TreeNode {
    pub fn input_x(&self) -> f64 {
        self.x
    }
    pub fn input_y(&self) -> f64 {
        self.y + self.height / 2.0
    }
    pub fn output_x(&self) -> f64 {
        self.x + self.width
    }
    pub fn output_y(&self) -> f64 {
        self.y + self.height / 2.0
    }
}

/// A connector from a parent's output to a child's input. The cubic controls
/// bow horizontally so the line reads left to right.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeEdge {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub control1_x: f64,
    pub control1_y: f64,
    pub control2_x: f64,
    pub control2_y: f64,
    /// The parent card this connector leaves.
    pub parent: i32,
    /// The child card this connector enters.
    pub child: i32,
}

/// The completion circle is 16px, inset from the card's top-right corner.
pub const CHECK_SIZE: f64 = 16.0;
pub const CHECK_INSET: f64 = 8.0;
/// Passive pills are drawn in two columns, 20px tall, 24px apart.
pub const PILL_HEIGHT: f64 = 20.0;
pub const PILL_ROW: f64 = 24.0;
pub const CARD_PAD_X: f64 = 10.0;
pub const CARD_PAD_TOP: f64 = 8.0;

/// One solved path turned into cards and connectors.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TreeLayout {
    pub nodes: Vec<TreeNode>,
    pub edges: Vec<TreeEdge>,
    pub width: f64,
    pub height: f64,
}

/// What the tree needs besides the search's answer.
pub struct TreeInput<'a> {
    pub solution: &'a Solution,
    pub root: usize,
    pub ctx: &'a Context<'a>,
    pub required_passives: &'a [PassiveIdx],
    pub optional_passives: &'a [PassiveIdx],
    pub required_attacks: &'a [AttackIdx],
    /// Player id → name, ignoring case, like C# `LoadSaveViewModel.OwnerNames`.
    pub owner_names: &'a [(String, String)],
}

/// Turns the path ending at `input.root` into cards and connectors.
pub fn layout(input: &TreeInput<'_>) -> TreeLayout {
    let mut drafts: HashMap<Key, Draft> = HashMap::new();
    let mut walk_order = Vec::new();
    let mut order = 0;
    walk(
        Key::Step(input.root),
        input,
        &mut drafts,
        &mut walk_order,
        &mut order,
    );
    assign_depths(&mut drafts);
    let equipped = equipped_attacks(input, &drafts);
    for draft in drafts.values_mut() {
        let is_target = draft.key == Key::Step(input.root);
        let attacks = equipped.get(&draft.key).cloned().unwrap_or_default();
        draft.content = describe(draft.key, input, is_target, &attacks);
    }
    place(&mut drafts);
    emit(drafts, &walk_order)
}

/// "Zoom: 150%" — C# `BreedingTreeViewModel.ZoomOverlayLabel`.
pub fn zoom_label(zoom: f64) -> String {
    format!("Zoom: {}%", (zoom * 100.0).round_ties_even() as i32)
}

/// One mouse-wheel notch. Slint reports a line notch as 60 logical pixels
/// (winit `LineDelta` × 60). C# zooms by `1.1` per notch.
pub fn wheel_factor(delta_y: f64) -> f64 {
    1.1_f64.powf(delta_y / 60.0)
}

/// Where a tree smaller than the pane sits: the leftover space is split evenly.
pub fn pad(
    content_width: f64,
    content_height: f64,
    viewport_width: f64,
    viewport_height: f64,
    zoom: f64,
) -> (f64, f64) {
    let host = host(
        content_width,
        content_height,
        viewport_width,
        viewport_height,
        zoom,
    );
    (host.2, host.3)
}

/// Cubic connectors, in unzoomed tree pixels, for a Slint `Path`.
pub fn edge_commands(edges: &[TreeEdge]) -> String {
    let mut out = String::new();
    for edge in edges {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!(
            "M {} {} C {} {}, {} {}, {} {}",
            edge.start_x,
            edge.start_y,
            edge.control1_x,
            edge.control1_y,
            edge.control2_x,
            edge.control2_y,
            edge.end_x,
            edge.end_y
        ));
    }
    out
}

/// The 8×4 arrow that points into each child card.
pub fn arrow_commands(edges: &[TreeEdge]) -> String {
    let mut out = String::new();
    for edge in edges {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!(
            "M {} {} L {} {} L {} {} Z",
            edge.end_x,
            edge.end_y,
            edge.end_x - 8.0,
            edge.end_y - 4.0,
            edge.end_x - 8.0,
            edge.end_y + 4.0
        ));
    }
    out
}

/// Stroked chevrons for one passive pill, in a 22×16 box.
pub fn chevron_commands(count: i32, down: bool, rainbow: bool) -> String {
    let count = count.clamp(1, 5);
    let slot = 16.0 / f64::from(count);
    let mut out = String::new();
    for i in 0..count {
        let y = f64::from(i) * slot;
        if !out.is_empty() {
            out.push(' ');
        }
        if down {
            out.push_str(&format!(
                "M 2 {} L 11 {} L 20 {}",
                y + 1.0,
                y + slot - 1.0,
                y + 1.0
            ));
        } else {
            out.push_str(&format!(
                "M 2 {} L 11 {} L 20 {}",
                y + slot - 1.0,
                y + 1.0,
                y + slot - 1.0
            ));
        }
    }
    if rainbow {
        out.push_str(" M 17 2 L 17 8 M 14 5 L 20 5");
    }
    out
}

/// Zoom and scroll for the tree. Scroll is the offset of the scaled canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewState {
    pub zoom: f64,
    pub scroll_x: f64,
    pub scroll_y: f64,
}

impl ViewState {
    pub const IDENTITY: ViewState = ViewState {
        zoom: 1.0,
        scroll_x: 0.0,
        scroll_y: 0.0,
    };

    pub fn clamp_zoom(zoom: f64) -> f64 {
        if !zoom.is_finite() {
            return 1.0;
        }
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    }

    pub fn clamp_fit_zoom(zoom: f64) -> f64 {
        if !zoom.is_finite() {
            return 1.0;
        }
        zoom.clamp(MIN_ZOOM, FIT_MAX_ZOOM)
    }

    /// Scale the tree so it fills the viewport with [`FIT_PADDING`] on each side,
    /// then center it. A 0-sized viewport is left alone.
    pub fn fit(
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        if content_width <= 0.0
            || content_height <= 0.0
            || viewport_width <= 1.0
            || viewport_height <= 1.0
        {
            return Self::IDENTITY;
        }
        let available_width = (viewport_width - FIT_PADDING * 2.0).max(1.0);
        let available_height = (viewport_height - FIT_PADDING * 2.0).max(1.0);
        let fit = (available_width / content_width).min(available_height / content_height);
        let zoom = Self::clamp_fit_zoom(fit);
        Self::centered(
            zoom,
            content_width,
            content_height,
            viewport_width,
            viewport_height,
        )
    }

    pub fn centered(
        zoom: f64,
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        let scaled_width = content_width * zoom;
        let scaled_height = content_height * zoom;
        let scroll_x = if scaled_width > viewport_width {
            (scaled_width - viewport_width) / 2.0
        } else {
            0.0
        };
        let scroll_y = if scaled_height > viewport_height {
            (scaled_height - viewport_height) / 2.0
        } else {
            0.0
        };
        ViewState {
            zoom,
            scroll_x,
            scroll_y,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn zoom_at(
        self,
        factor: f64,
        anchor_x: f64,
        anchor_y: f64,
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        if factor <= 0.0 || !factor.is_finite() || self.zoom <= 0.0 {
            return self;
        }
        let next = Self::clamp_zoom(self.zoom * factor);
        if (next - self.zoom).abs() < 0.0000001 {
            return self;
        }
        let before = host(
            content_width,
            content_height,
            viewport_width,
            viewport_height,
            self.zoom,
        );
        let content_x = (self.scroll_x + anchor_x - before.2) / self.zoom;
        let content_y = (self.scroll_y + anchor_y - before.3) / self.zoom;
        let after = host(
            content_width,
            content_height,
            viewport_width,
            viewport_height,
            next,
        );
        let scroll_x = content_x * next + after.2 - anchor_x;
        let scroll_y = content_y * next + after.3 - anchor_y;
        Self::clamp_scroll(
            next,
            scroll_x,
            scroll_y,
            content_width,
            content_height,
            viewport_width,
            viewport_height,
        )
    }

    pub fn pan(
        self,
        delta_x: f64,
        delta_y: f64,
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        // Dragging right moves the cards right, which lowers the scroll offset.
        Self::clamp_scroll(
            self.zoom,
            self.scroll_x - delta_x,
            self.scroll_y - delta_y,
            content_width,
            content_height,
            viewport_width,
            viewport_height,
        )
    }

    pub fn clamp_to(
        self,
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        Self::clamp_scroll(
            self.zoom,
            self.scroll_x,
            self.scroll_y,
            content_width,
            content_height,
            viewport_width,
            viewport_height,
        )
    }

    pub fn clamp_scroll(
        zoom: f64,
        scroll_x: f64,
        scroll_y: f64,
        content_width: f64,
        content_height: f64,
        viewport_width: f64,
        viewport_height: f64,
    ) -> ViewState {
        let host = host(
            content_width,
            content_height,
            viewport_width,
            viewport_height,
            zoom,
        );
        let max_x = (host.0 - viewport_width).max(0.0);
        let max_y = (host.1 - viewport_height).max(0.0);
        ViewState {
            zoom,
            scroll_x: scroll_x.clamp(0.0, max_x),
            scroll_y: scroll_y.clamp(0.0, max_y),
        }
    }
}

/// Card height from the text the card actually shows (C# `BreedingTreeMetrics.CardHeight`).
pub fn card_height(
    owner_text: &str,
    location_text: &str,
    detail_text: &str,
    passive_count: usize,
    show_ivs: bool,
    attacks_text: &str,
) -> f64 {
    let mut text_lines = 1;
    if !owner_text.is_empty() {
        text_lines += 1;
    }
    text_lines += wrapped_lines(location_text, 36);
    text_lines += wrapped_lines(detail_text, 36);
    let header = (text_lines * 16).max(52);
    let mut height = 16 + header;
    if show_ivs {
        height += 36;
    }
    if passive_count > 0 {
        let rows = passive_count.div_ceil(2);
        height += 8 + rows * 24;
    }
    if !attacks_text.is_empty() {
        height += 6 + wrapped_lines(attacks_text, 44) * 16;
    }
    (height + 18) as f64
}

/// Initials for a missing portrait (C# `PalIconLookup.Initials`).
pub fn initials(display_name: &str, internal_name: &str) -> String {
    let source = if display_name.trim().is_empty() {
        internal_name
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

fn wrapped_lines(text: &str, characters_per_line: usize) -> usize {
    if text.is_empty() {
        return 0;
    }
    text.split('\n')
        .map(|part| part.len().div_ceil(characters_per_line).max(1))
        .sum()
}

fn host(
    content_width: f64,
    content_height: f64,
    viewport_width: f64,
    viewport_height: f64,
    zoom: f64,
) -> (f64, f64, f64, f64) {
    let scaled_width = (content_width * zoom).max(0.0);
    let scaled_height = (content_height * zoom).max(0.0);
    let width = viewport_width.max(scaled_width);
    let height = viewport_height.max(scaled_height);
    (
        width,
        height,
        (width - scaled_width) / 2.0,
        (height - scaled_height) / 2.0,
    )
}

/// A card in the diagram. Composite children are not always their own solver step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Step(usize),
    CompositeMale(usize),
    CompositeFemale(usize),
}

struct Draft {
    key: Key,
    inputs: Vec<Key>,
    order: i32,
    depth: i32,
    depth_ready: bool,
    y: f64,
    content: Described,
}

#[derive(Clone)]
struct Described {
    node: TreeNode,
    height: f64,
}

fn walk(
    key: Key,
    input: &TreeInput<'_>,
    drafts: &mut HashMap<Key, Draft>,
    walk_order: &mut Vec<Key>,
    order: &mut i32,
) {
    if drafts.contains_key(&key) {
        return;
    }
    drafts.insert(
        key,
        Draft {
            key,
            inputs: Vec::new(),
            order: 0,
            depth: 0,
            depth_ready: false,
            y: 0.0,
            content: Described {
                node: empty_node(),
                height: 0.0,
            },
        },
    );
    walk_order.push(key);
    for child in inputs_of(key, input) {
        walk(child, input, drafts, walk_order, order);
        // The same Pal can be passed as both parents. One card, one connector.
        if let Some(draft) = drafts.get_mut(&key)
            && !draft.inputs.contains(&child)
        {
            draft.inputs.push(child);
        }
    }
    if let Some(draft) = drafts.get_mut(&key) {
        draft.order = *order;
        *order += 1;
    }
}

fn inputs_of(key: Key, input: &TreeInput<'_>) -> Vec<Key> {
    match key {
        Key::CompositeMale(_) | Key::CompositeFemale(_) => Vec::new(),
        Key::Step(i) => match &input.solution.steps[i].kind {
            StepKind::Bred(bred) => vec![Key::Step(bred.parent1), Key::Step(bred.parent2)],
            StepKind::Surgery { input: parent, .. } => vec![Key::Step(*parent)],
            // The composite is the pair. Show both owned Pals to its left.
            StepKind::CompositeOwned { male, female } => vec![
                owned_key(input, i, male, true),
                owned_key(input, i, female, false),
            ],
            _ => Vec::new(),
        },
    }
}

fn owned_key(input: &TreeInput<'_>, composite: usize, owned: &OwnedStep, male: bool) -> Key {
    if let Some(i) = input
        .solution
        .steps
        .iter()
        .position(|step| matches!(&step.kind, StepKind::Owned(o) if o.source == owned.source))
    {
        Key::Step(i)
    } else if male {
        Key::CompositeMale(composite)
    } else {
        Key::CompositeFemale(composite)
    }
}

fn assign_depths(drafts: &mut HashMap<Key, Draft>) {
    let keys: Vec<Key> = drafts.keys().copied().collect();
    for key in keys {
        let mut visiting = HashSet::new();
        depth_of(key, drafts, &mut visiting);
    }
}

fn depth_of(key: Key, drafts: &mut HashMap<Key, Draft>, visiting: &mut HashSet<Key>) -> i32 {
    if drafts.get(&key).is_some_and(|d| d.depth_ready) {
        return drafts[&key].depth;
    }
    if !visiting.insert(key) {
        return 0;
    }
    let inputs = drafts[&key].inputs.clone();
    let mut depth = 0;
    for input in inputs {
        depth = depth.max(depth_of(input, drafts, visiting) + 1);
    }
    visiting.remove(&key);
    if let Some(draft) = drafts.get_mut(&key) {
        draft.depth = depth;
        draft.depth_ready = true;
    }
    depth
}

fn place(drafts: &mut HashMap<Key, Draft>) {
    let mut depths: Vec<i32> = drafts.values().map(|d| d.depth).collect();
    depths.sort_unstable();
    depths.dedup();
    for depth in depths {
        let mut rows: Vec<Key> = drafts
            .values()
            .filter(|d| d.depth == depth)
            .map(|d| d.key)
            .collect();
        rows.sort_by_key(|k| drafts[k].order);
        if depth == 0 {
            let mut y = MARGIN;
            for key in rows {
                let height = drafts[&key].content.height;
                drafts.get_mut(&key).unwrap().y = y;
                y += height + ROW_GAP;
            }
            continue;
        }
        let desired: Vec<(Key, f64)> = rows
            .iter()
            .map(|&key| {
                let draft = &drafts[&key];
                let placed: Vec<&Draft> = draft
                    .inputs
                    .iter()
                    .filter_map(|k| drafts.get(k))
                    .filter(|input| input.depth < draft.depth)
                    .collect();
                let want = if placed.is_empty() {
                    MARGIN
                } else {
                    let center = placed
                        .iter()
                        .map(|input| input.y + input.content.height / 2.0)
                        .sum::<f64>()
                        / placed.len() as f64;
                    center - draft.content.height / 2.0
                };
                (key, want)
            })
            .collect();
        let mut packed = desired;
        packed.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(drafts[&a.0].order.cmp(&drafts[&b.0].order))
        });
        let mut cursor = MARGIN;
        for (key, want) in packed {
            let height = drafts[&key].content.height;
            let top = cursor.max(want);
            drafts.get_mut(&key).unwrap().y = top;
            cursor = top + height + ROW_GAP;
        }
    }
}

fn emit(drafts: HashMap<Key, Draft>, walk_order: &[Key]) -> TreeLayout {
    let mut ordered: Vec<&Draft> = drafts.values().collect();
    ordered.sort_by(|a, b| {
        a.depth
            .cmp(&b.depth)
            .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.order.cmp(&b.order))
    });
    let mut nodes = Vec::new();
    let mut by_key = HashMap::new();
    for (id, draft) in ordered.into_iter().enumerate() {
        let mut node = draft.content.node.clone();
        node.id = id as i32;
        node.x = MARGIN + f64::from(draft.depth) * (NODE_WIDTH + COLUMN_GAP);
        node.y = draft.y;
        node.width = NODE_WIDTH;
        node.height = draft.content.height;
        by_key.insert(draft.key, node.clone());
        nodes.push(node);
    }
    let mut edges = Vec::new();
    // Same connector order as C#: each card, then its parents, in the order the walk found them.
    for key in walk_order {
        let draft = &drafts[key];
        let child = &by_key[&draft.key];
        for input in &draft.inputs {
            edges.push(connect(&by_key[input], child));
        }
    }
    let width = nodes.iter().map(|n| n.x + n.width).fold(0.0, f64::max)
        + if nodes.is_empty() { 0.0 } else { MARGIN };
    let height = nodes.iter().map(|n| n.y + n.height).fold(0.0, f64::max)
        + if nodes.is_empty() { 0.0 } else { MARGIN };
    TreeLayout {
        nodes,
        edges,
        width,
        height,
    }
}

fn connect(parent: &TreeNode, child: &TreeNode) -> TreeEdge {
    let start_x = parent.output_x();
    let start_y = parent.output_y();
    let end_x = child.input_x();
    let end_y = child.input_y();
    let mid_x = (start_x + end_x) / 2.0;
    TreeEdge {
        start_x,
        start_y,
        end_x,
        end_y,
        control1_x: mid_x,
        control1_y: start_y,
        control2_x: mid_x,
        control2_y: end_y,
        parent: parent.id,
        child: child.id,
    }
}

/// Cards marked done: each checked card, and every parent behind it.
/// A parent stays done while any card that uses it is still checked.
pub fn complete_ids(layout: &TreeLayout, checked: &HashSet<i32>) -> HashSet<i32> {
    let mut parents: HashMap<i32, Vec<i32>> = HashMap::new();
    for edge in &layout.edges {
        parents.entry(edge.child).or_default().push(edge.parent);
    }
    let mut complete = HashSet::new();
    let mut stack: Vec<i32> = checked.iter().copied().collect();
    while let Some(id) = stack.pop() {
        if !complete.insert(id) {
            continue;
        }
        if let Some(behind) = parents.get(&id) {
            stack.extend(behind.iter().copied());
        }
    }
    complete
}

/// Where the completion circle sits on a checkable card, in tree pixels.
pub fn check_rect(node: &TreeNode) -> Option<(f64, f64, f64, f64)> {
    if !node.checkable {
        return None;
    }
    Some((
        node.x + node.width - CHECK_INSET - CHECK_SIZE,
        node.y + CHECK_INSET,
        CHECK_SIZE,
        CHECK_SIZE,
    ))
}

/// Where one passive pill sits, in tree pixels.
pub fn pill_rect(node: &TreeNode, index: usize) -> (f64, f64, f64, f64) {
    let inner = node.width - CARD_PAD_X * 2.0;
    let col = index % 2;
    let row = index / 2;
    let width = inner / 2.0 - 4.0;
    let x = node.x + CARD_PAD_X + if col == 0 { 0.0 } else { inner / 2.0 };
    let y = node.y + node.pills_top + row as f64 * PILL_ROW;
    (x, y, width, PILL_HEIGHT)
}

/// The card under a tree point, and what on it was hit.
pub fn hit_card(layout: &TreeLayout, x: f64, y: f64) -> Option<&TreeNode> {
    layout.nodes.iter().rev().find(|node| {
        x >= node.x && x <= node.x + node.width && y >= node.y && y <= node.y + node.height
    })
}

fn contains(rect: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
    x >= rect.0 && x <= rect.0 + rect.2 && y >= rect.1 && y <= rect.1 + rect.3
}

/// The checkable card whose circle contains this tree point.
pub fn hit_check(layout: &TreeLayout, x: f64, y: f64) -> Option<i32> {
    layout.nodes.iter().find_map(|node| {
        check_rect(node)
            .filter(|rect| contains(*rect, x, y))
            .map(|_| node.id)
    })
}

/// Hover text for a random passive pill.
pub fn random_passive_description() -> &'static str {
    "This skill is random."
}

/// The passive description under this tree point, if the pointer is on a pill.
pub fn hit_pill(layout: &TreeLayout, x: f64, y: f64) -> Option<&str> {
    let node = hit_card(layout, x, y)?;
    node.passives.iter().enumerate().find_map(|(index, pill)| {
        contains(pill_rect(node, index), x, y).then_some(pill.description.as_str())
    })
}

/// Unzoomed Y of the passive pills. Matches the card drawing: padding, header,
/// IVs, then the pills. Text lines follow the same wrap counts as the card height.
pub fn pills_top(owner: &str, location: &str, detail: &str) -> f64 {
    let mut text_lines = 1;
    if !owner.is_empty() {
        text_lines += 1;
    }
    text_lines += wrapped_lines(location, 36);
    text_lines += wrapped_lines(detail, 36);
    let header = (text_lines as f64 * 16.0).max(52.0);
    // Padding, header, the gap before the IVs, the IV block, and the gap before the pills.
    CARD_PAD_TOP + header + 6.0 + 36.0 + 6.0
}

fn equipped_attacks(
    input: &TreeInput<'_>,
    drafts: &HashMap<Key, Draft>,
) -> HashMap<Key, Vec<String>> {
    let mut result = HashMap::new();
    if input.required_attacks.is_empty() {
        return result;
    }
    result.insert(
        Key::Step(input.root),
        input
            .required_attacks
            .iter()
            .map(|&i| attack_name(input.ctx, AttackRef::Known(i)))
            .filter(|n| !n.is_empty())
            .collect(),
    );
    for key in drafts.keys() {
        let Key::Step(i) = key else { continue };
        let StepKind::Bred(bred) = &input.solution.steps[*i].kind else {
            continue;
        };
        let Some(inheritance) = &bred.inheritance else {
            continue;
        };
        result.insert(
            Key::Step(bred.parent1),
            loadout_names(input.ctx, &inheritance.parent1_loadout),
        );
        result.insert(
            Key::Step(bred.parent2),
            loadout_names(input.ctx, &inheritance.parent2_loadout),
        );
    }
    result
}

fn loadout_names(ctx: &Context<'_>, loadout: &[Loadout]) -> Vec<String> {
    loadout
        .iter()
        .filter_map(|slot| match slot {
            Loadout::Attack(attack) => {
                let name = attack_name(ctx, attack.clone());
                (!name.is_empty()).then_some(name)
            }
            Loadout::Any => Some("Any Attack".into()),
            Loadout::NoOp => None,
        })
        .collect()
}

fn attacks_line(names: &[String], is_target: bool) -> String {
    if names.is_empty() {
        String::new()
    } else if is_target {
        format!("Attacks: {}", names.join(", "))
    } else {
        format!("Equip: {}", names.join(", "))
    }
}

fn describe(key: Key, input: &TreeInput<'_>, is_target: bool, attacks: &[String]) -> Described {
    let attacks_text = attacks_line(attacks, is_target);
    let (step, owned, composite_side) = resolve(key, input);
    let pal = pal_of(key, input, step, owned);
    let species = name_of(input.ctx, pal);
    let internal_name = clean(&input.ctx.db.pal(pal).internal_name);
    let passives = passives_of(key, input, step, owned);
    let reverser = gender_reverser(key, input, step, owned);
    let (source, label, location, detail, gold) =
        kind_of(key, input, step, owned, composite_side, reverser);
    let nickname = nickname_of(owned);
    let owner = owner_of(owned, input);
    let (iv_hp, iv_attack, iv_defense) = iv_parts(step, owned);
    let ivs = format!("HP {iv_hp}, ATK {iv_attack}, DEF {iv_defense}");
    let height = card_height(
        &owner,
        &location,
        &detail,
        passives.len(),
        true,
        &attacks_text,
    );
    let gender = gender_of(key, input, step, owned);
    let pill_y = pills_top(&owner, &location, &detail);
    let node = TreeNode {
        id: 0,
        x: 0.0,
        y: 0.0,
        width: NODE_WIDTH,
        height,
        source,
        source_label: label,
        species_name: species.clone(),
        internal_name: internal_name.clone(),
        gender_label: gender_label(gender, source),
        gender_symbol: gender_symbol(gender),
        uses_gender_reverser: reverser,
        reverser_symbol: if reverser {
            "⇄".into()
        } else {
            String::new()
        },
        title_text: if nickname.is_empty() {
            species.clone()
        } else {
            nickname.clone()
        },
        nickname,
        owner_text: owner,
        location_text: location,
        detail_text: detail,
        ivs_text: ivs,
        iv_hp,
        iv_attack,
        iv_defense,
        passives,
        attacks_text,
        initials: initials(&species, &internal_name),
        is_target,
        gold_cost: gold,
        checkable: matches!(
            source,
            TreeSource::Wild | TreeSource::Bred | TreeSource::Surgery
        ),
        pills_top: pill_y,
    };
    Described { node, height }
}

fn passive_description(passive: &palcalc_data::PassiveSkill) -> String {
    if let Some(text) = passive
        .description
        .as_deref()
        .filter(|text| !text.is_empty())
    {
        return text.to_string();
    }
    passive
        .localized_descriptions
        .as_ref()
        .and_then(|names| names.get("en"))
        .unwrap_or("")
        .to_string()
}

fn resolve<'a>(
    key: Key,
    input: &'a TreeInput<'_>,
) -> (Option<&'a Step>, Option<&'a PalInstance>, Option<bool>) {
    match key {
        Key::Step(i) => {
            let step = &input.solution.steps[i];
            let owned = match &step.kind {
                StepKind::Owned(o) => input.ctx.pals.get(o.source),
                _ => None,
            };
            (Some(step), owned, None)
        }
        Key::CompositeMale(i) => {
            let step = &input.solution.steps[i];
            let owned = match &step.kind {
                StepKind::CompositeOwned { male, .. } => input.ctx.pals.get(male.source),
                _ => None,
            };
            (Some(step), owned, Some(true))
        }
        Key::CompositeFemale(i) => {
            let step = &input.solution.steps[i];
            let owned = match &step.kind {
                StepKind::CompositeOwned { female, .. } => input.ctx.pals.get(female.source),
                _ => None,
            };
            (Some(step), owned, Some(false))
        }
    }
}

fn pal_of(
    key: Key,
    input: &TreeInput<'_>,
    step: Option<&Step>,
    owned: Option<&PalInstance>,
) -> PalIdx {
    if matches!(key, Key::CompositeMale(_) | Key::CompositeFemale(_)) {
        // The nested owned Pal is the card; the composite step is only the pair.
        return owned.map(|p| p.pal).unwrap_or_else(|| step.unwrap().pal);
    }
    step.map(|s| s.pal)
        .or_else(|| owned.map(|p| p.pal))
        .unwrap_or(input.solution.steps[input.root].pal)
}

fn kind_of(
    _key: Key,
    input: &TreeInput<'_>,
    step: Option<&Step>,
    owned: Option<&PalInstance>,
    composite_side: Option<bool>,
    reverser: bool,
) -> (TreeSource, String, String, String, i32) {
    if composite_side.is_some() {
        return (
            TreeSource::Owned,
            "Owned".into(),
            owned
                .map(|p| format_tree_location(&p.location, input.ctx.grids))
                .unwrap_or_default(),
            if reverser {
                format!(
                    "Save gender: {}.",
                    gender_word_tree(owned.map(|p| p.gender).unwrap_or(Gender::None))
                )
            } else {
                String::new()
            },
            0,
        );
    }
    let Some(step) = step else {
        return (
            TreeSource::Other,
            "Pal".into(),
            String::new(),
            String::new(),
            0,
        );
    };
    match &step.kind {
        StepKind::Owned(_) => (
            TreeSource::Owned,
            "Owned".into(),
            owned
                .map(|p| format_tree_location(&p.location, input.ctx.grids))
                .unwrap_or_else(|| "Unknown place".into()),
            if reverser {
                format!(
                    "Save gender: {}.",
                    gender_word_tree(owned.map(|p| p.gender).unwrap_or(Gender::None))
                )
            } else {
                String::new()
            },
            0,
        ),
        StepKind::Wild { captures, .. } => (
            TreeSource::Wild,
            "Wild".into(),
            "Wild catch".into(),
            wild_detail(step, *captures, reverser),
            0,
        ),
        StepKind::Bred(bred) => (
            TreeSource::Bred,
            "Bred".into(),
            "Breeding farm".into(),
            bred_detail(step, bred),
            0,
        ),
        StepKind::Surgery { operations, .. } => (
            TreeSource::Surgery,
            "Surgery".into(),
            "Surgery Table".into(),
            surgery_detail(input.ctx, step.gold, operations),
            step.gold,
        ),
        StepKind::CompositeOwned { male, female } => (
            TreeSource::Composite,
            "Owned".into(),
            composite_location(input, male, female),
            "Use whichever owned pal has the gender this child needs.".into(),
            0,
        ),
    }
}

fn wild_detail(step: &Step, captures: i32, reverser: bool) -> String {
    let attempts = captures.max(1);
    let line = format!("{attempts} attempts - {}", clock(step.effort));
    if reverser {
        format!("{line} · reverser for {}", gender_word_tree(step.gender))
    } else {
        line
    }
}

fn bred_detail(step: &Step, bred: &BredStep) -> String {
    let mut line = format!("{} attempts - {}", bred.eggs, clock(step.self_effort));
    if step.effort != step.self_effort {
        line.push_str(&format!(" ({})", clock(step.effort)));
    }
    line
}

fn surgery_detail(ctx: &Context<'_>, gold: i32, operations: &[SurgeryOp]) -> String {
    let gold_text = if gold <= 0 {
        "0g".into()
    } else {
        format!("{}g", thousands(gold.into()))
    };
    if operations.is_empty() {
        return format!("Surgery • {gold_text}");
    }
    let changes: Vec<String> = operations
        .iter()
        .map(|op| match &op.removed {
            Some(removed) => format!(
                "{} → {}",
                passive_name(ctx, removed),
                passive_name(ctx, &op.added)
            ),
            None => format!("+ {}", passive_name(ctx, &op.added)),
        })
        .collect();
    format!("Surgery • {gold_text}: {}", changes.join("; "))
}

fn composite_location(input: &TreeInput<'_>, male: &OwnedStep, female: &OwnedStep) -> String {
    let male_text = match input.ctx.pals.get(male.source) {
        Some(pal) => format!(
            "Male: {}",
            format_tree_location(&pal.location, input.ctx.grids)
        ),
        None => "Male: missing.".into(),
    };
    let female_text = match input.ctx.pals.get(female.source) {
        Some(pal) => format!(
            "Female: {}",
            format_tree_location(&pal.location, input.ctx.grids)
        ),
        None => "Female: missing.".into(),
    };
    format!("{male_text}\n{female_text}")
}

fn passives_of(
    key: Key,
    input: &TreeInput<'_>,
    step: Option<&Step>,
    owned: Option<&PalInstance>,
) -> Vec<TreePassive> {
    let skills: Vec<PassiveRef> = if matches!(key, Key::CompositeMale(_) | Key::CompositeFemale(_))
    {
        owned.map(|p| p.passives.clone()).unwrap_or_default()
    } else if let Some(step) = step {
        match &step.kind {
            StepKind::Owned(_) | StepKind::CompositeOwned { .. } => {
                if !step.actual_passives.is_empty() {
                    step.actual_passives.clone()
                } else {
                    step.passives.clone()
                }
            }
            _ => {
                if !step.passives.is_empty() {
                    step.passives.clone()
                } else {
                    step.actual_passives.clone()
                }
            }
        }
    } else {
        Vec::new()
    };
    let required: HashSet<String> = input
        .required_passives
        .iter()
        .map(|&i| input.ctx.db.passive(i).internal_name.to_ascii_lowercase())
        .collect();
    let optional: HashSet<String> = input
        .optional_passives
        .iter()
        .map(|&i| input.ctx.db.passive(i).internal_name.to_ascii_lowercase())
        .collect();
    skills
        .iter()
        .map(|skill| match skill {
            PassiveRef::Random => TreePassive {
                name: "(Random)".into(),
                role: PassiveRole::Random,
                rank: 0,
                tier: PassiveTier::Random,
                chevron_count: 1,
                points_down: false,
                description: random_passive_description().into(),
            },
            other => {
                let (name, rank, internal, description) = match other {
                    PassiveRef::Known(i) => {
                        let p = input.ctx.db.passive(*i);
                        (
                            passive_display(&p.name, &p.internal_name),
                            p.rank,
                            p.internal_name.clone(),
                            passive_description(p),
                        )
                    }
                    PassiveRef::Unrecognized(n) => {
                        (passive_display("", n), 0, n.clone(), String::new())
                    }
                    PassiveRef::Random => unreachable!(),
                };
                let key = internal.to_ascii_lowercase();
                let role = if required.contains(&key) {
                    PassiveRole::Required
                } else if optional.contains(&key) {
                    PassiveRole::Optional
                } else {
                    PassiveRole::Normal
                };
                TreePassive {
                    name,
                    role,
                    rank,
                    tier: classify(rank),
                    chevron_count: chevron_count(rank, false),
                    points_down: rank < 0,
                    description,
                }
            }
        })
        .collect()
}

fn classify(rank: i32) -> PassiveTier {
    if rank < 0 {
        PassiveTier::Negative
    } else if rank >= 4 {
        PassiveTier::Rainbow
    } else if rank >= 2 {
        PassiveTier::Gold
    } else {
        PassiveTier::Silver
    }
}

fn chevron_count(rank: i32, random: bool) -> i32 {
    if random {
        return 1;
    }
    let count = rank.abs();
    if count == 0 { 1 } else { count.min(5) }
}

fn iv_parts(step: Option<&Step>, owned: Option<&PalInstance>) -> (String, String, String) {
    if let Some(pal) = owned {
        return (
            pal.iv_hp.to_string(),
            pal.iv_shot.to_string(),
            pal.iv_defense.to_string(),
        );
    }
    let Some(step) = step else {
        return ("-".into(), "-".into(), "-".into());
    };
    (
        iv_text(step.ivs[0]),
        iv_text(step.ivs[1]),
        iv_text(step.ivs[2]),
    )
}

fn iv_text(iv: IvRange) -> String {
    if (iv.min < 0 && iv.max < 0) || (!iv.relevant && iv.min < 0) {
        return "-".into();
    }
    if iv.min == iv.max {
        return iv.min.to_string();
    }
    format!("{}–{}", iv.min.min(iv.max), iv.min.max(iv.max))
}

fn nickname_of(owned: Option<&PalInstance>) -> String {
    owned
        .and_then(|p| p.nickname.as_deref())
        .map(clean)
        .unwrap_or_default()
}

fn owner_of(owned: Option<&PalInstance>, input: &TreeInput<'_>) -> String {
    let Some(pal) = owned else {
        return String::new();
    };
    let Some(id) = pal
        .owner_player_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return String::new();
    };
    input
        .owner_names
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(id))
        .map(|(_, name)| name.trim())
        .filter(|name| !name.is_empty())
        .map(|name| format!("Owned by {name}"))
        .unwrap_or_default()
}

fn gender_of(
    key: Key,
    input: &TreeInput<'_>,
    step: Option<&Step>,
    owned: Option<&PalInstance>,
) -> Gender {
    if matches!(key, Key::CompositeMale(_) | Key::CompositeFemale(_)) {
        return owned.map(|p| p.gender).unwrap_or(Gender::None);
    }
    step.map(|s| s.gender)
        .or_else(|| owned.map(|p| p.gender))
        .unwrap_or(input.solution.steps[input.root].gender)
}

fn gender_reverser(
    key: Key,
    input: &TreeInput<'_>,
    step: Option<&Step>,
    owned: Option<&PalInstance>,
) -> bool {
    if matches!(key, Key::CompositeMale(_) | Key::CompositeFemale(_)) {
        return false;
    }
    let Some(step) = step else {
        return false;
    };
    match &step.kind {
        StepKind::Owned(o) => {
            let actual = owned.map(|p| p.gender).unwrap_or(Gender::None);
            if matches!(actual, Gender::None | Gender::Wildcard) {
                return false;
            }
            o.reversed || step.gender != actual
        }
        StepKind::Wild { captures, .. } => wild_reverser(input.ctx, step, *captures),
        _ => false,
    }
}

fn wild_reverser(ctx: &Context<'_>, step: &Step, captures: i32) -> bool {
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

fn gender_symbol(gender: Gender) -> String {
    match gender {
        Gender::Male => "♂".into(),
        Gender::Female => "♀".into(),
        _ => "⚤".into(),
    }
}

fn gender_label(gender: Gender, source: TreeSource) -> String {
    if source == TreeSource::Wild && !matches!(gender, Gender::Male | Gender::Female) {
        return "Wild".into();
    }
    match gender {
        Gender::Male => "Male".into(),
        Gender::Female => "Female".into(),
        _ => "Any".into(),
    }
}

fn gender_word_tree(gender: Gender) -> &'static str {
    match gender {
        Gender::Male => "male",
        Gender::Female => "female",
        Gender::Wildcard => "either gender",
        _ => "unknown",
    }
}

fn name_of(ctx: &Context<'_>, pal: PalIdx) -> String {
    let pal = ctx.db.pal(pal);
    let name = clean(&pal.name);
    if !name.is_empty() {
        return name;
    }
    let name = clean(&pal.internal_name);
    if name.is_empty() {
        "Unknown pal".into()
    } else {
        name
    }
}

fn passive_name(ctx: &Context<'_>, skill: &PassiveRef) -> String {
    match skill {
        PassiveRef::Known(i) => {
            let p = ctx.db.passive(*i);
            passive_display(&p.name, &p.internal_name)
        }
        PassiveRef::Random => "(Random)".into(),
        PassiveRef::Unrecognized(n) => passive_display("", n),
    }
}

fn passive_display(name: &str, internal: &str) -> String {
    let name = clean(name);
    if !name.is_empty() && name != "(Random)" {
        return name;
    }
    let name = clean(internal);
    if name.is_empty() {
        "Passive".into()
    } else {
        name
    }
}

fn attack_name(ctx: &Context<'_>, attack: AttackRef) -> String {
    match &attack {
        AttackRef::Known(i) => {
            let a = ctx.db.attack(*i);
            let name = clean(&a.name);
            if name.is_empty() {
                clean(&a.internal_name)
            } else {
                name
            }
        }
        AttackRef::Random => "Any Attack".into(),
        AttackRef::Unrecognized(n) => clean(n),
    }
}

/// WPF rounds the estimate to whole minutes and prints a clock.
fn clock(time: Ticks) -> String {
    let ticks = time.0.max(0);
    let minutes = ((ticks as f64) / (TICKS_PER_MINUTE as f64)).round_ties_even();
    let rounded = Ticks::from_minutes_f64(minutes);
    format_timespan(rounded.0.max(0))
}

fn format_timespan(ticks: i64) -> String {
    const TICKS_PER_SECOND: i64 = 10_000_000;
    const TICKS_PER_HOUR: i64 = TICKS_PER_MINUTE * 60;
    const TICKS_PER_DAY: i64 = TICKS_PER_HOUR * 24;
    let days = ticks / TICKS_PER_DAY;
    let hours = (ticks / TICKS_PER_HOUR) % 24;
    let minutes = (ticks / TICKS_PER_MINUTE) % 60;
    let seconds = (ticks / TICKS_PER_SECOND) % 60;
    if days > 0 {
        format!("{days}.{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}

fn empty_node() -> TreeNode {
    TreeNode {
        id: 0,
        x: 0.0,
        y: 0.0,
        width: NODE_WIDTH,
        height: 0.0,
        source: TreeSource::Other,
        source_label: String::new(),
        species_name: String::new(),
        internal_name: String::new(),
        gender_label: String::new(),
        gender_symbol: String::new(),
        uses_gender_reverser: false,
        reverser_symbol: String::new(),
        title_text: String::new(),
        nickname: String::new(),
        owner_text: String::new(),
        location_text: String::new(),
        detail_text: String::new(),
        ivs_text: String::new(),
        iv_hp: String::new(),
        iv_attack: String::new(),
        iv_defense: String::new(),
        passives: Vec::new(),
        attacks_text: String::new(),
        initials: String::new(),
        is_target: false,
        gold_cost: 0,
        checkable: false,
        pills_top: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_small_tree_zooms_in_and_centers() {
        let fit = ViewState::fit(336.0, 180.0, 1280.0, 640.0);
        assert!((fit.zoom - FIT_MAX_ZOOM).abs() < 0.0001);
        assert_eq!(fit.scroll_x, 0.0);
        assert_eq!(fit.scroll_y, 0.0);
    }

    #[test]
    fn fit_large_tree_zooms_out_and_centers_the_scroll() {
        let fit = ViewState::fit(2400.0, 1600.0, 800.0, 500.0);
        assert!(fit.zoom < 1.0);
        assert!(fit.zoom >= MIN_ZOOM);
        let scaled_width = 2400.0 * fit.zoom;
        assert!(scaled_width > 800.0);
        assert!((fit.scroll_x - (scaled_width - 800.0) / 2.0).abs() < 0.01);
    }

    #[test]
    fn zoom_at_keeps_the_point_under_the_cursor() {
        let start = ViewState::centered(1.0, 2000.0, 1200.0, 800.0, 500.0);
        let next = start.zoom_at(2.0, 100.0, 50.0, 2000.0, 1200.0, 800.0, 500.0);
        let content_x = (next.scroll_x + 100.0) / next.zoom;
        let before_x = (start.scroll_x + 100.0) / start.zoom;
        assert!((next.zoom - 2.0).abs() < 0.0001);
        assert!((before_x - content_x).abs() < 0.01);
    }

    #[test]
    fn zoom_stops_at_the_limits() {
        let mut tiny = ViewState::IDENTITY;
        for _ in 0..40 {
            tiny = tiny.zoom_at(0.5, 0.0, 0.0, 2000.0, 1200.0, 800.0, 500.0);
        }
        assert!((tiny.zoom - MIN_ZOOM).abs() < 0.0001);
        let mut huge = ViewState::IDENTITY;
        for _ in 0..40 {
            huge = huge.zoom_at(2.0, 10.0, 10.0, 400.0, 200.0, 800.0, 500.0);
        }
        assert!((huge.zoom - MAX_ZOOM).abs() < 0.0001);
    }

    #[test]
    fn initials_match_the_icon_lookup() {
        assert_eq!(initials("Lamball", "SheepBall"), "L");
        assert_eq!(initials("Mystery Beast", "NoSuchPal"), "MB");
        assert_eq!(initials(" ", ""), "?");
    }

    #[test]
    fn one_wheel_notch_zooms_by_a_tenth() {
        assert!((wheel_factor(60.0) - 1.1).abs() < 0.0001);
        assert!((wheel_factor(-60.0) - 1.0 / 1.1).abs() < 0.0001);
    }

    fn card(id: i32, source: TreeSource) -> TreeNode {
        let mut node = empty_node();
        node.id = id;
        node.source = source;
        node.checkable = matches!(
            source,
            TreeSource::Wild | TreeSource::Bred | TreeSource::Surgery
        );
        node.x = f64::from(id) * 40.0;
        node.y = 10.0;
        node.width = NODE_WIDTH;
        node.height = 120.0;
        node.pills_top = 80.0;
        node
    }

    #[test]
    fn checking_a_card_marks_every_parent_behind_it() {
        let layout = TreeLayout {
            nodes: vec![
                card(0, TreeSource::Owned),
                card(1, TreeSource::Wild),
                card(2, TreeSource::Bred),
            ],
            edges: vec![
                TreeEdge {
                    start_x: 0.0,
                    start_y: 0.0,
                    end_x: 0.0,
                    end_y: 0.0,
                    control1_x: 0.0,
                    control1_y: 0.0,
                    control2_x: 0.0,
                    control2_y: 0.0,
                    parent: 0,
                    child: 2,
                },
                TreeEdge {
                    start_x: 0.0,
                    start_y: 0.0,
                    end_x: 0.0,
                    end_y: 0.0,
                    control1_x: 0.0,
                    control1_y: 0.0,
                    control2_x: 0.0,
                    control2_y: 0.0,
                    parent: 1,
                    child: 2,
                },
            ],
            width: 400.0,
            height: 200.0,
        };
        let checked = HashSet::from([2]);
        let complete = complete_ids(&layout, &checked);
        assert!(complete.contains(&0) && complete.contains(&1) && complete.contains(&2));
        assert!(check_rect(&layout.nodes[0]).is_none());
        assert!(check_rect(&layout.nodes[1]).is_some());
        let circle = check_rect(&layout.nodes[2]).unwrap();
        assert_eq!(hit_check(&layout, circle.0 + 2.0, circle.1 + 2.0), Some(2));
    }

    #[test]
    fn a_random_pill_says_the_skill_is_random() {
        let mut node = card(0, TreeSource::Bred);
        node.passives.push(TreePassive {
            name: "(Random)".into(),
            role: PassiveRole::Random,
            rank: 0,
            tier: PassiveTier::Random,
            chevron_count: 1,
            points_down: false,
            description: random_passive_description().into(),
        });
        assert_eq!(random_passive_description(), "This skill is random.");
        let layout = TreeLayout {
            nodes: vec![node],
            edges: Vec::new(),
            width: 400.0,
            height: 200.0,
        };
        let pill = pill_rect(&layout.nodes[0], 0);
        assert_eq!(
            hit_pill(&layout, pill.0 + 4.0, pill.1 + 4.0),
            Some("This skill is random.")
        );
    }
}
