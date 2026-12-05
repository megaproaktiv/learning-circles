//! The mind map screen: the set's map (its core is the set's name) and the
//! small maps of single cards. Headlines in a tree with named branches, free
//! connections with titles, and cards attached to headlines.

use super::*;
use crate::model::MindMap;
use egui::epaint::CubicBezierShape;

/// Colours of the first-level branches.
const BRANCH: [Color32; 7] = [
    Color32::from_rgb(240, 140, 40),
    Color32::from_rgb(150, 95, 215),
    Color32::from_rgb(22, 158, 160),
    Color32::from_rgb(214, 80, 140),
    Color32::from_rgb(58, 120, 230),
    Color32::from_rgb(46, 160, 92),
    Color32::from_rgb(196, 150, 20),
];
const NEW_HEADLINE: &str = "New headline";
const LINK: Color32 = Color32::from_rgb(120, 110, 160);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum MapTarget {
    Set,
    Card(u32),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edit {
    Node(u32),
    Branch(u32),
    Link(u32, u32),
}

pub(super) struct MapView {
    pub target: MapTarget,
    pub pan: Vec2,
    pub selected: Option<u32>,
    pub connect_from: Option<u32>,
    pub editing: Option<(Edit, String)>,
    pub focus: bool,
    /// Centred on its headlines yet.
    pub fitted: bool,
}

impl MapView {
    pub fn new(target: MapTarget) -> MapView {
        MapView { target, pan: Vec2::ZERO, selected: None, connect_from: None, editing: None, focus: false, fitted: false }
    }

    fn edit(&mut self, e: Edit, text: &str) {
        // A headline still called NEW_HEADLINE opens with an empty field.
        let text = if matches!(e, Edit::Node(_)) && text == NEW_HEADLINE { "" } else { text };
        self.editing = Some((e, text.to_string()));
        self.focus = true;
    }
}

enum MapAct {
    Close,
    Go(MapTarget),
    Study(u32),
    CardMap(u32),
    Detach(u32, u32),
    RenameCore(String),
    Tick(u32),
    /// Learn every card of a headline and the headlines under it.
    /// The cards, whether it is a practice exam headline, and its timer.
    LearnAll(String, Vec<u32>, bool, Option<u32>),
    /// Make a headline a practice exam headline (or a normal one again).
    SetExam(u32, bool),
}

/// One headline laid out on the screen.
pub(super) struct Laid {
    pub id: u32,
    pub rect: Rect,
    pub depth: usize,
    pub color: Color32,
    pub title: String,
    pub font: f32,
}

fn font_size(depth: usize) -> f32 {
    match depth {
        0 => 20.0,
        1 => 18.0,
        2 => 15.0,
        _ => 13.0,
    }
}

fn branch_color(m: &MindMap, id: u32) -> Color32 {
    let Some(core) = m.core().map(|c| c.id) else { return BLUE };
    match m.top_branch(id) {
        None => Color32::from_rgb(40, 60, 110),
        Some(top) => {
            let i = m.children(core).iter().position(|c| *c == top).unwrap_or(0);
            BRANCH[i % BRANCH.len()]
        }
    }
}

pub(super) fn layout(p: &Painter, m: &MindMap, core_title: &str, origin: Pos2, scale: f32) -> Vec<Laid> {
    m.nodes
        .iter()
        .map(|n| {
            let depth = m.depth(n.id);
            let title = if n.parent.is_none() { core_title.to_string() } else { n.title.clone() };
            let title = if title.trim().is_empty() { "…".to_string() } else { short(&title, 40) };
            let font = font_size(depth) * scale;
            let g = p.layout_no_wrap(title.clone(), FontId::proportional(font), INK);
            let pad = match depth {
                0 => vec2(18.0, 11.0),
                1 => vec2(13.0, 7.0),
                _ => vec2(9.0, 5.0),
            } * scale;
            let center = origin + vec2(n.x, n.y) * scale;
            Laid { id: n.id, rect: Rect::from_center_size(center, g.size() + pad * 2.0), depth, color: branch_color(m, n.id), title, font }
        })
        .collect()
}

/// Where the straight line from `inside` towards `outside` leaves `r`.
fn border_point(r: Rect, outside: Pos2) -> Pos2 {
    let c = r.center();
    let d = outside - c;
    if d.length() < 1.0 {
        return c;
    }
    let tx = if d.x.abs() > 0.01 { (r.width() / 2.0) / d.x.abs() } else { f32::INFINITY };
    let ty = if d.y.abs() > 0.01 { (r.height() / 2.0) / d.y.abs() } else { f32::INFINITY };
    c + d * tx.min(ty).min(1.0)
}

fn pill(p: &Painter, at: Pos2, text: &str, size: f32, color: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(size), color);
    let r = Rect::from_center_size(at, g.size() + vec2(10.0, 4.0));
    p.rect_filled(r, 8.0, Color32::from_white_alpha(235));
    p.rect_stroke(r, 8.0, Stroke::new(1.0, mix(color, Color32::WHITE, 0.6)), StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, color);
    r
}

pub(super) struct Painted {
    pub branches: Vec<(u32, Rect)>,
    pub links: Vec<((u32, u32), Rect)>,
}

/// Draw the branches, connections and headlines.
pub(super) fn paint_map(p: &Painter, m: &MindMap, laid: &[Laid], scale: f32, selected: Option<u32>, hovered: Option<u32>) -> Painted {
    let mut out = Painted { branches: Vec::new(), links: Vec::new() };
    let at = |id: u32| laid.iter().find(|l| l.id == id);
    // Branches: smooth curves from the parent to each child.
    for n in &m.nodes {
        let (Some(pid), Some(me)) = (n.parent, at(n.id)) else { continue };
        let Some(par) = at(pid) else { continue };
        let a = par.rect.center();
        let b = me.rect.center();
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let (c1, c2) = if dx.abs() >= dy.abs() * 0.6 {
            (a + vec2(dx * 0.5, 0.0), b - vec2(dx * 0.5, 0.0))
        } else {
            (a + vec2(0.0, dy * 0.5), b - vec2(0.0, dy * 0.5))
        };
        let w = match me.depth {
            1 => 5.0,
            2 => 3.0,
            _ => 2.0,
        } * scale;
        let col = mix(me.color, Color32::WHITE, 0.15);
        let curve = CubicBezierShape::from_points_stroke([a, c1, c2, b], false, Color32::TRANSPARENT, Stroke::new(w, col));
        let mid = curve.sample(0.5);
        p.add(curve);
        if !n.branch.trim().is_empty() {
            let r = pill(p, mid, &short(&n.branch, 28), 11.5 * scale.max(0.7), dark_of(me.color));
            out.branches.push((n.id, r));
        }
    }
    // Free connections: dashed, with an arrow and their title.
    for l in &m.links {
        let (Some(a), Some(b)) = (at(l.from), at(l.to)) else { continue };
        let pa = border_point(a.rect, b.rect.center());
        let pb = border_point(b.rect, a.rect.center());
        for s in Shape::dashed_line(&[pa, pb], Stroke::new(1.8 * scale.max(0.6), LINK), 8.0 * scale, 5.0 * scale) {
            p.add(s);
        }
        let d = (pb - pa).normalized();
        if d.length() > 0.5 {
            let n = vec2(-d.y, d.x);
            let s = 9.0 * scale.max(0.6);
            p.add(Shape::convex_polygon(vec![pb, pb - d * s + n * s * 0.5, pb - d * s - n * s * 0.5], LINK, Stroke::NONE));
        }
        if !l.label.trim().is_empty() {
            let r = pill(p, pa + (pb - pa) / 2.0, &short(&l.label, 28), 11.5 * scale.max(0.7), LINK);
            out.links.push(((l.from, l.to), r));
        }
    }
    // Headlines on top.
    for l in laid {
        let r = l.rect;
        let rad = (if l.depth == 0 { 14.0 } else { 9.0 }) * scale;
        p.rect_filled(r.translate(vec2(1.5, 2.5) * scale), rad, Color32::from_black_alpha(22));
        let (fill, text, stroke) = match l.depth {
            0 => (l.color, Color32::WHITE, Stroke::NONE),
            1 => (mix(Color32::WHITE, l.color, 0.18), INK, Stroke::new(2.0 * scale, l.color)),
            _ => (Color32::WHITE, INK, Stroke::new(1.3 * scale, mix(l.color, Color32::WHITE, 0.2))),
        };
        p.rect_filled(r, rad, fill);
        if stroke.width > 0.0 {
            p.rect_stroke(r, rad, stroke, StrokeKind::Inside);
        }
        let g = p.layout_no_wrap(l.title.clone(), FontId::proportional(l.font), text);
        p.galley(r.center() - g.size() / 2.0, g, text);
        // Practice exam headlines and timers get a small tag above the corner.
        if let Some(n) = m.node(l.id) {
            let tag = match (n.exam, n.minutes) {
                (true, Some(x)) => Some(format!("Exam · {x} min")),
                (true, None) => Some("Exam".to_string()),
                (false, Some(x)) => Some(format!("{x} min")),
                (false, None) => None,
            };
            if let Some(tag) = tag {
                let col = if n.exam { Color32::from_rgb(196, 70, 120) } else { BLUE };
                let g = p.layout_no_wrap(tag, FontId::proportional(10.5 * scale.max(0.7)), Color32::WHITE);
                let tr = Rect::from_min_size(pos2(r.max.x - g.size().x - 10.0 * scale, r.min.y - g.size().y * 0.7), g.size() + vec2(10.0, 3.0) * scale.max(0.7));
                p.rect_filled(tr, tr.height() / 2.0, col);
                p.galley(tr.center() - g.size() / 2.0, g, Color32::WHITE);
            }
        }
        if selected == Some(l.id) {
            p.rect_stroke(r.expand(3.0), rad + 3.0, Stroke::new(2.5, BLUE), StrokeKind::Outside);
        } else if hovered == Some(l.id) {
            p.rect_stroke(r.expand(2.0), rad + 2.0, Stroke::new(1.5, mix(BLUE, Color32::WHITE, 0.4)), StrokeKind::Outside);
        }
    }
    out
}

fn dark_of(c: Color32) -> Color32 {
    mix(c, Color32::BLACK, 0.35)
}

/// A card's mind map as a still picture, scaled to fit (used on the card's back).
pub(super) fn map_picture(ui: &mut egui::Ui, m: &MindMap, core_title: &str, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, Color32::from_rgb(250, 251, 255));
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, RULE), StrokeKind::Inside);
    let first = layout(&p, m, core_title, Pos2::ZERO, 1.0);
    let Some(bounds) = first.iter().map(|l| l.rect).reduce(|a, b| a.union(b)) else { return };
    let bounds = bounds.expand(16.0);
    let scale = (rect.width() / bounds.width()).min(rect.height() / bounds.height()).min(1.0);
    let origin = rect.center() - bounds.center().to_vec2() * scale;
    let laid = layout(&p, m, core_title, origin, scale);
    paint_map(&p, m, &laid, scale, None, None);
}

/// A tiny mind-map mark (a dot with three branches).
pub(super) fn map_mark(p: &Painter, c: Pos2, s: f32, col: Color32) {
    for a in [-0.5f32, 1.3, 2.9] {
        let q = c + vec2(a.cos(), a.sin()) * s;
        p.line_segment([c, q], Stroke::new(1.0, col));
        p.circle_filled(q, s * 0.32, col);
    }
    p.circle_filled(c, s * 0.42, col);
}

fn tick_box(p: &Painter, r: Rect, ticked: bool) {
    p.rect_filled(r, 3.0, if ticked { GREEN } else { Color32::WHITE });
    p.rect_stroke(r, 3.0, Stroke::new(1.5, if ticked { mix(GREEN, Color32::BLACK, 0.2) } else { MUTED }), StrokeKind::Inside);
    if ticked {
        let s = Stroke::new(2.0, Color32::WHITE);
        p.line_segment([r.min + vec2(3.0, r.height() * 0.52), r.min + vec2(r.width() * 0.42, r.height() - 3.5)], s);
        p.line_segment([r.min + vec2(r.width() * 0.42, r.height() - 3.5), r.min + vec2(r.width() - 3.0, 3.5)], s);
    }
}

impl LearnApp {
    /// Open the mind map of the set or of one card (creating the card's map if needed).
    pub(super) fn open_map(&mut self, target: MapTarget) {
        if let MapTarget::Card(id) = target {
            let Some(c) = self.store.get_mut(id) else { return };
            if c.mindmap.is_none() {
                c.mindmap = Some(MindMap::with_core(&c.title));
                let msg = format!("Card #{} has its own mind map now", c.number);
                self.dirty = true;
                self.say(msg);
            }
        }
        self.viewer = None;
        self.editor = None;
        self.map_view = Some(MapView::new(target));
    }

    /// Attach dropped cards to a headline of the open map.
    pub(super) fn attach_cards(&mut self, node: u32, ids: &[u32]) {
        let Some(mv) = &self.map_view else { return };
        let target = mv.target;
        let map = match target {
            MapTarget::Set => Some(&mut self.store.mindmap),
            MapTarget::Card(id) => self.store.get_mut(id).and_then(|c| c.mindmap.as_mut()),
        };
        let Some(map) = map else { return };
        // A practice exam headline only takes multiple-choice cards.
        let exam = map.node(node).is_some_and(|x| x.exam);
        let choice: Vec<u32> = self.store.cards.iter().filter(|c| c.kind == Kind::Choice).map(|c| c.id).collect();
        let map = match target {
            MapTarget::Set => Some(&mut self.store.mindmap),
            MapTarget::Card(id) => self.store.get_mut(id).and_then(|c| c.mindmap.as_mut()),
        };
        let Some(map) = map else { return };
        let mut n = 0;
        let mut refused = 0;
        for id in ids {
            if exam && !choice.contains(id) {
                refused += 1;
                continue;
            }
            if map.attach_card(node, *id) {
                n += 1;
            }
        }
        let title = map.node(node).map(|x| x.title.clone()).unwrap_or_default();
        if refused > 0 {
            let what = if refused == 1 { "This card is" } else { "These cards are" };
            self.say(format!("{what} not multiple choice — \"{}\" is a practice exam headline and only takes multiple-choice cards", short(&title, 24)));
            if n > 0 {
                self.dirty = true;
            }
            return;
        }
        if n > 0 {
            self.dirty = true;
            let what = if n == 1 { "1 card".to_string() } else { format!("{n} cards") };
            let title = if map.node(node).is_some_and(|x| x.parent.is_none()) { "the core".to_string() } else { format!("\"{}\"", short(&title, 24)) };
            self.say(format!("{what} attached to {title}"));
        }
    }

    pub(super) fn map_screen(&mut self, ui: &mut egui::Ui) {
        let Some(mut mv) = self.map_view.take() else { return };
        let set_name = self.set_name();
        let (mut map, core_title, card_number) = match mv.target {
            MapTarget::Set => {
                let mut m = self.store.mindmap.clone();
                m.ensure_core(&set_name);
                (m, set_name.clone(), None)
            }
            MapTarget::Card(id) => match self.store.get(id) {
                Some(c) => {
                    let mut m = c.mindmap.clone().unwrap_or_else(|| MindMap::with_core(&c.title));
                    m.ensure_core(&c.title);
                    (m, c.title.clone(), Some(c.number))
                }
                None => return,
            },
        };
        let before = map.clone();
        let core_id = map.core().map(|c| c.id).unwrap_or(0);
        let t = now();
        let time = ui.input(|i| i.time);
        let mut acts: Vec<MapAct> = Vec::new();
        let full = ui.max_rect();
        let learning = self.session_end.is_some();
        let tick_key = match mv.target {
            MapTarget::Set => None,
            MapTarget::Card(id) => Some(id),
        };

        // ---------------------------------------------------------------- toolbar
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 46.0));
        ui.painter().rect_filled(bar, 0.0, Color32::WHITE);
        ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, Color32::from_rgb(226, 230, 238)));
        ui.scope_builder(UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 6.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            if ui.button(RichText::new("◀  Circles").strong()).on_hover_text("Back to the learning circles").clicked() {
                acts.push(MapAct::Close);
            }
            ui.add_space(6.0);
            match card_number {
                None => {
                    ui.label(RichText::new("Mind map").color(MUTED));
                    ui.label(RichText::new(short(&set_name, 26)).size(16.0).strong().color(INK));
                }
                Some(n) => {
                    if ui.link(RichText::new(short(&set_name, 20)).size(15.0)).on_hover_text("The set's main mind map").clicked() {
                        acts.push(MapAct::Go(MapTarget::Set));
                    }
                    ui.label(RichText::new("›").size(16.0).color(MUTED));
                    ui.label(RichText::new(format!("Card #{n}: {}", short(&core_title, 22))).size(16.0).strong().color(INK));
                }
            }
            ui.add_space(6.0);
            let cards_with_maps: Vec<(u32, u32, String)> =
                self.store.cards.iter().filter(|c| c.mindmap.is_some()).map(|c| (c.id, c.number, c.title.clone())).collect();
            egui::ComboBox::from_id_salt("diagrams")
                .selected_text("Diagrams")
                .width(110.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(mv.target == MapTarget::Set, format!("Set map: {}", short(&set_name, 24))).clicked() {
                        acts.push(MapAct::Go(MapTarget::Set));
                    }
                    if cards_with_maps.is_empty() {
                        ui.label(RichText::new("No card has its own map yet.\nRight-click a card to add one.").size(12.5).color(MUTED));
                    }
                    for (id, n, title) in &cards_with_maps {
                        if ui.selectable_label(mv.target == MapTarget::Card(*id), format!("#{n}  {}", short(title, 28))).clicked() {
                            acts.push(MapAct::Go(MapTarget::Card(*id)));
                        }
                    }
                });
            ui.separator();
            let sel = mv.selected.filter(|s| map.node(*s).is_some());
            let parent = sel.unwrap_or(core_id);
            if ui.button("+ Headline").on_hover_text("Add a headline under the selected one (or under the core)").clicked() {
                if let Some(id) = map.add_child(parent, NEW_HEADLINE, "") {
                    mv.selected = Some(id);
                    mv.edit(Edit::Node(id), "");
                }
            }
            ui.add_enabled_ui(sel.is_some(), |ui| {
                if ui.button("Rename").clicked() {
                    if let Some(s) = sel {
                        let title = if s == core_id { core_title.clone() } else { map.node(s).map(|n| n.title.clone()).unwrap_or_default() };
                        mv.edit(Edit::Node(s), &title);
                    }
                }
                let not_core = sel.is_some_and(|s| s != core_id);
                if ui.add_enabled(not_core, egui::Button::new("Name branch")).on_hover_text("Name the connection from its parent, like \"contains\"").clicked() {
                    if let Some(s) = sel {
                        let b = map.node(s).map(|n| n.branch.clone()).unwrap_or_default();
                        mv.edit(Edit::Branch(s), &b);
                    }
                }
                if ui.button("Connect to…").on_hover_text("Then click another headline to draw a connection").clicked() {
                    mv.connect_from = sel;
                }
                if ui.add_enabled(not_core, egui::Button::new("🗑 Delete")).on_hover_text("Delete the headline and everything under it").clicked() {
                    if let Some(s) = sel {
                        map.remove(s);
                        mv.selected = None;
                    }
                }
            });
        });

        // ---------------------------------------------------------------- card strip
        let strip = Rect::from_min_size(pos2(full.min.x, bar.max.y), vec2(full.width(), 56.0));
        ui.painter().rect_filled(strip, 0.0, Color32::from_rgb(250, 250, 253));
        ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, Color32::from_rgb(226, 230, 238)));
        let attached: BTreeSet<u32> = map.nodes.iter().flat_map(|n| n.cards.iter().copied()).collect();
        let mut cards: Vec<Card> = self.store.cards.clone();
        cards.sort_by_key(|c| c.number);
        let mut strip_drag = None;
        let mut strip_act: Option<CardAct> = None;
        ui.scope_builder(UiBuilder::new().max_rect(strip.shrink2(vec2(12.0, 4.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.label(RichText::new("Cards").strong().color(INK))
                .on_hover_text("Drag a card onto a headline to attach it. Right-click a card to give it its own mind map.");
            egui::ScrollArea::horizontal().id_salt("map_strip").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if cards.is_empty() {
                        ui.label(RichText::new("No cards in this set yet.").color(MUTED));
                    }
                    for c in &cards {
                        let (r, resp) = ui.allocate_exact_size(CHIP + vec2(6.0, 14.0), Sense::click_and_drag());
                        let chip = Rect::from_center_size(r.center() - vec2(0.0, 4.0), CHIP);
                        draw_chip(ui.painter(), chip, c, t, false, resp.hovered(), time);
                        if attached.contains(&c.id) {
                            ui.painter().circle_filled(pos2(chip.center().x, chip.max.y + 6.0), 3.0, GREEN);
                        }
                        if c.mindmap.is_some() {
                            map_mark(ui.painter(), chip.left_bottom() + vec2(3.0, -4.0), 4.0, dark(c.stage));
                        }
                        let resp = resp.on_hover_text(format!(
                            "#{} {}\n{}Drag onto a headline to attach · click to study · right-click for more",
                            c.number,
                            c.title,
                            if attached.contains(&c.id) { "Attached in this map. " } else { "" }
                        ));
                        if resp.drag_started() {
                            strip_drag = Some(c.id);
                        } else if resp.clicked() {
                            strip_act = Some(CardAct::Study(c.id));
                        }
                        resp.context_menu(|ui| card_menu(ui, c, &mut strip_act));
                    }
                });
            });
        });
        if let Some(id) = strip_drag {
            self.begin_drag(id);
        }
        if let Some(a) = strip_act {
            match a {
                CardAct::Study(id) => acts.push(MapAct::Study(id)),
                CardAct::Map(id) => acts.push(MapAct::CardMap(id)),
            }
        }

        // ---------------------------------------------------------------- canvas
        let canvas = Rect::from_min_max(pos2(full.min.x, strip.max.y), full.max);
        let bg = ui.interact(canvas, Id::new(("map_canvas", mv.target == MapTarget::Set)), Sense::click_and_drag());
        if bg.dragged() {
            mv.pan += bg.drag_delta();
        }
        let painter = ui.painter_at(canvas);
        // A soft dot grid.
        let step = 28.0;
        let off = vec2(mv.pan.x.rem_euclid(step), mv.pan.y.rem_euclid(step));
        let mut y = canvas.min.y + off.y;
        while y < canvas.max.y {
            let mut x = canvas.min.x + off.x;
            while x < canvas.max.x {
                painter.circle_filled(pos2(x, y), 1.0, Color32::from_rgb(214, 218, 228));
                x += step;
            }
            y += step;
        }
        if !mv.fitted {
            mv.fitted = true;
            let first = layout(&painter, &map, &core_title, canvas.center(), 1.0);
            if let Some(b) = first.iter().map(|l| l.rect).reduce(|a, b| a.union(b)) {
                mv.pan = canvas.center() - b.center() + vec2(0.0, 6.0);
            }
        }
        let origin = canvas.center() + mv.pan;
        let laid = layout(&painter, &map, &core_title, origin, 1.0);
        self.map_drop = laid.iter().map(|l| (l.id, l.rect)).collect();

        // Headlines: click to select, drag to move with their branch, double-click to rename.
        let mut hovered = None;
        for l in &laid {
            let resp = ui.interact(l.rect, Id::new(("map_node", l.id)), Sense::click_and_drag());
            if resp.hovered() {
                hovered = Some(l.id);
            }
            if resp.dragged() {
                let d = resp.drag_delta();
                for k in map.subtree(l.id) {
                    if let Some(n) = map.node_mut(k) {
                        n.x += d.x;
                        n.y += d.y;
                    }
                }
            }
            if resp.clicked() {
                match mv.connect_from {
                    Some(f) if f != l.id => {
                        if map.connect(f, l.id, "") {
                            mv.edit(Edit::Link(f, l.id), "");
                        } else {
                            self.say("These two headlines are already connected");
                        }
                        mv.connect_from = None;
                    }
                    _ => {
                        mv.connect_from = None;
                        mv.selected = Some(l.id);
                    }
                }
            }
            if resp.double_clicked() {
                mv.selected = Some(l.id);
                mv.edit(Edit::Node(l.id), &l.title);
            }
            let is_core = l.id == core_id;
            let (exam, minutes) = map.node(l.id).map(|n| (n.exam, n.minutes)).unwrap_or((false, None));
            let mut under: Vec<u32> = Vec::new();
            for k in map.subtree(l.id) {
                for c in map.node(k).map(|n| n.cards.clone()).unwrap_or_default() {
                    // A practice exam asks multiple-choice cards only.
                    if !under.contains(&c) && self.store.get(c).is_some_and(|x| !exam || x.kind == Kind::Choice) {
                        under.push(c);
                    }
                }
            }
            resp.context_menu(|ui| {
                mv.selected = Some(l.id);
                if !under.is_empty() {
                    let label = match (exam, under.len()) {
                        (true, n) => format!("▶ Start the practice exam ({n} questions)"),
                        (false, 1) => "▶ Learn this card".to_string(),
                        (false, n) => format!("▶ Learn all these cards ({n})"),
                    };
                    let hint = if exam {
                        "The multiple-choice cards of this headline and the headlines under it are asked one after the other. You see the result at the end."
                    } else {
                        "Every card on this headline and the headlines under it goes into \"Learn now\", and you go through them one after the other"
                    };
                    if ui.button(RichText::new(label).strong().color(BLUE)).on_hover_text(hint).clicked() {
                        acts.push(MapAct::LearnAll(l.title.clone(), under.clone(), exam, minutes));
                        ui.close();
                    }
                    ui.separator();
                }
                let exam_label = if exam { "✔ Practice exam headline" } else { "Make it a practice exam headline" };
                if ui
                    .button(exam_label)
                    .on_hover_text(if exam {
                        "Click to make it a normal headline again"
                    } else {
                        "Only multiple-choice cards can be attached, and learning its cards is always a practice exam"
                    })
                    .clicked()
                {
                    acts.push(MapAct::SetExam(l.id, !exam));
                    ui.close();
                }
                ui.menu_button(
                    match minutes {
                        Some(m) => format!("Timer: {m} min"),
                        None => "Timer: none".to_string(),
                    },
                    |ui| {
                        ui.label(RichText::new("How long learning these cards may take").size(12.5).color(MUTED));
                        for m in [None, Some(5), Some(10), Some(15), Some(20), Some(30), Some(45), Some(60), Some(90)] {
                            let text = match m {
                                Some(m) => format!("{m} minutes"),
                                None => "No timer (the normal clock)".to_string(),
                            };
                            if ui.selectable_label(minutes == m, text).clicked() {
                                if let Some(nd) = map.node_mut(l.id) {
                                    nd.minutes = m;
                                }
                                ui.close();
                            }
                        }
                    },
                );
                ui.separator();
                if ui.button("+ Add a headline under it").clicked() {
                    if let Some(id) = map.add_child(l.id, NEW_HEADLINE, "") {
                        mv.selected = Some(id);
                        mv.edit(Edit::Node(id), "");
                    }
                    ui.close();
                }
                if ui.button("Rename").clicked() {
                    mv.edit(Edit::Node(l.id), &l.title);
                    ui.close();
                }
                if !is_core && ui.button("Name the branch to it").clicked() {
                    let b = map.node(l.id).map(|n| n.branch.clone()).unwrap_or_default();
                    mv.edit(Edit::Branch(l.id), &b);
                    ui.close();
                }
                if ui.button("Connect to another headline…").clicked() {
                    mv.connect_from = Some(l.id);
                    ui.close();
                }
                if !is_core {
                    ui.separator();
                    if ui.button(RichText::new("🗑 Delete with everything under it").color(RED)).clicked() {
                        map.remove(l.id);
                        mv.selected = None;
                        ui.close();
                    }
                }
            });
        }

        let painted = paint_map(&painter, &map, &laid, 1.0, mv.selected, hovered);

        // Branch names and connection titles: double-click to edit, right-click for more.
        for (id, r) in &painted.branches {
            let resp = ui.interact(*r, Id::new(("map_branch", *id)), Sense::click()).on_hover_text("Branch name · double-click to change");
            if resp.double_clicked() {
                let b = map.node(*id).map(|n| n.branch.clone()).unwrap_or_default();
                mv.edit(Edit::Branch(*id), &b);
            }
            resp.context_menu(|ui| {
                if ui.button("Rename the branch").clicked() {
                    let b = map.node(*id).map(|n| n.branch.clone()).unwrap_or_default();
                    mv.edit(Edit::Branch(*id), &b);
                    ui.close();
                }
                if ui.button("Remove the name").clicked() {
                    if let Some(n) = map.node_mut(*id) {
                        n.branch.clear();
                    }
                    ui.close();
                }
            });
        }
        let mut drop_link = None;
        for ((f, to), r) in &painted.links {
            let resp = ui.interact(*r, Id::new(("map_link", *f, *to)), Sense::click()).on_hover_text("Connection · double-click to rename");
            if resp.double_clicked() {
                let label = map.links.iter().find(|l| l.from == *f && l.to == *to).map(|l| l.label.clone()).unwrap_or_default();
                mv.edit(Edit::Link(*f, *to), &label);
            }
            resp.context_menu(|ui| {
                if ui.button("Rename the connection").clicked() {
                    let label = map.links.iter().find(|l| l.from == *f && l.to == *to).map(|l| l.label.clone()).unwrap_or_default();
                    mv.edit(Edit::Link(*f, *to), &label);
                    ui.close();
                }
                if ui.button(RichText::new("Delete the connection").color(RED)).clicked() {
                    drop_link = Some((*f, *to));
                    ui.close();
                }
            });
        }
        // Connections without a title still get a small handle to remove them.
        for l in map.links.iter().filter(|l| l.label.trim().is_empty()) {
            let (Some(a), Some(b)) = (laid.iter().find(|x| x.id == l.from), laid.iter().find(|x| x.id == l.to)) else { continue };
            let mid = border_point(a.rect, b.rect.center()) + (border_point(b.rect, a.rect.center()) - border_point(a.rect, b.rect.center())) / 2.0;
            let r = Rect::from_center_size(mid, vec2(14.0, 14.0));
            painter.circle_filled(mid, 5.0, LINK);
            let resp = ui.interact(r, Id::new(("map_link_dot", l.from, l.to)), Sense::click()).on_hover_text("Connection · double-click to give it a title");
            let (f, to) = (l.from, l.to);
            if resp.double_clicked() {
                mv.edit(Edit::Link(f, to), "");
            }
            resp.context_menu(|ui| {
                if ui.button("Give it a title").clicked() {
                    mv.edit(Edit::Link(f, to), "");
                    ui.close();
                }
                if ui.button(RichText::new("Delete the connection").color(RED)).clicked() {
                    drop_link = Some((f, to));
                    ui.close();
                }
            });
        }
        if let Some((f, to)) = drop_link {
            map.links.retain(|l| !(l.from == f && l.to == to));
        }

        // Attached cards under their headline, and the to-do ticks while learning.
        let small = CHIP * 0.78;
        for l in &laid {
            let Some(node) = map.node(l.id).cloned() else { continue };
            let list: Vec<Card> = node.cards.iter().filter_map(|id| self.store.get(*id).cloned()).collect();
            if !list.is_empty() {
                let gap = 5.0;
                let w = list.len() as f32 * small.x + (list.len() as f32 - 1.0) * gap;
                for (i, c) in list.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(l.rect.center().x - w / 2.0 + i as f32 * (small.x + gap), l.rect.max.y + 6.0), small);
                    let resp = ui.interact(r, Id::new(("map_card", l.id, c.id)), Sense::click()).on_hover_text(format!(
                        "#{} {}\nClick to study{} · right-click for more",
                        c.number,
                        c.title,
                        if c.mindmap.is_some() { " · double-click for its mind map" } else { "" }
                    ));
                    draw_chip(&painter, r, c, t, false, resp.hovered(), time);
                    if c.mindmap.is_some() {
                        map_mark(&painter, r.left_bottom() + vec2(3.0, -3.0), 3.5, dark(c.stage));
                    }
                    if resp.double_clicked() && c.mindmap.is_some() {
                        acts.push(MapAct::CardMap(c.id));
                    } else if resp.clicked() {
                        acts.push(MapAct::Study(c.id));
                    }
                    let (cid, has_map) = (c.id, c.mindmap.is_some());
                    resp.context_menu(|ui| {
                        if ui.button("Study this card").clicked() {
                            acts.push(MapAct::Study(cid));
                            ui.close();
                        }
                        if ui.button(if has_map { "Open its mind map" } else { "Add a small mind map" }).clicked() {
                            acts.push(MapAct::CardMap(cid));
                            ui.close();
                        }
                        if ui.button("Detach from this headline").clicked() {
                            acts.push(MapAct::Detach(l.id, cid));
                            ui.close();
                        }
                    });
                }
            }
            if learning {
                let ticked = if list.is_empty() {
                    self.manual_ticks.contains(&(tick_key, l.id))
                } else {
                    list.iter().all(|c| c.ticked())
                };
                let b = Rect::from_center_size(l.rect.left_top() + vec2(2.0, 2.0), vec2(16.0, 16.0));
                tick_box(&painter, b, ticked);
                let tip = if list.is_empty() {
                    "To do: click to tick it off when you know this headline"
                } else if ticked {
                    "Done: every card here is learned"
                } else {
                    "To do: ticked when every card here is learned"
                };
                let resp = ui.interact(b.expand(2.0), Id::new(("map_tick", l.id)), Sense::click()).on_hover_text(tip);
                if list.is_empty() && resp.clicked() {
                    acts.push(MapAct::Tick(l.id));
                }
            }
        }

        // Double-click on empty space: a new headline right there.
        if bg.double_clicked() {
            if let Some(pp) = bg.interact_pointer_pos() {
                let parent = mv.selected.filter(|s| map.node(*s).is_some()).unwrap_or(core_id);
                if let Some(id) = map.add_child(parent, NEW_HEADLINE, "") {
                    if let Some(n) = map.node_mut(id) {
                        n.x = pp.x - origin.x;
                        n.y = pp.y - origin.y;
                    }
                    mv.selected = Some(id);
                    mv.edit(Edit::Node(id), "");
                }
            }
        } else if bg.clicked() {
            mv.selected = None;
            mv.connect_from = None;
        }

        // Help line, or what "connect" mode expects.
        let hint_pos = pos2(canvas.center().x, canvas.max.y - 16.0);
        let toast = match &self.toast {
            Some((m, until)) if *until > t => Some(m.clone()),
            _ => None,
        };
        let (hint, strong) = if mv.connect_from.is_some() {
            ("Now click the headline to connect to (Esc to cancel)".to_string(), true)
        } else if let Some(m) = toast {
            (m, true)
        } else if learning {
            ("While learning, every headline has a to-do box. It is ticked when its cards are learned.".to_string(), false)
        } else {
            (
                "Double-click empty space for a new headline · drag headlines to move them · right-click for more · drag cards onto headlines".to_string(),
                false,
            )
        };
        if strong {
            let g = painter.layout_no_wrap(hint, FontId::proportional(14.0), Color32::WHITE);
            let r = Rect::from_center_size(hint_pos, g.size() + vec2(24.0, 10.0));
            painter.rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(40, 44, 58, 230));
            painter.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
        } else {
            painter.text(hint_pos, Align2::CENTER_CENTER, hint, FontId::proportional(13.0), MUTED);
        }
        if mv.connect_from.is_some() {
            if let (Some(f), Some(pp)) = (laid.iter().find(|l| Some(l.id) == mv.connect_from), ui.ctx().pointer_latest_pos()) {
                for s in Shape::dashed_line(&[f.rect.center(), pp], Stroke::new(1.8, LINK), 8.0, 5.0) {
                    painter.add(s);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                mv.connect_from = None;
            }
        }

        // The little text field for renaming.
        if let Some((what, mut text)) = mv.editing.take() {
            let anchor = match what {
                Edit::Node(id) => laid.iter().find(|l| l.id == id).map(|l| l.rect.center_bottom() + vec2(0.0, 4.0)),
                Edit::Branch(id) => laid.iter().find(|l| l.id == id).map(|l| l.rect.center_top() - vec2(0.0, 40.0)),
                Edit::Link(f, to) => {
                    let a = laid.iter().find(|l| l.id == f).map(|l| l.rect.center());
                    let b = laid.iter().find(|l| l.id == to).map(|l| l.rect.center());
                    a.zip(b).map(|(a, b)| a + (b - a) / 2.0)
                }
            };
            if let Some(anchor) = anchor {
                let prompt = match what {
                    Edit::Node(_) => "Headline",
                    Edit::Branch(_) => "Branch name (e.g. \"contains\")",
                    Edit::Link(..) => "Title of the connection",
                };
                let mut done = false;
                let mut cancel = false;
                egui::Area::new(Id::new("map_edit"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(anchor - vec2(130.0, 0.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_width(240.0);
                            ui.label(RichText::new(prompt).size(12.5).color(MUTED));
                            let hint = if matches!(what, Edit::Node(_)) { "Type the headline" } else { "" };
                            let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(236.0));
                            if mv.focus {
                                r.request_focus();
                                mv.focus = false;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel = true;
                            } else if r.lost_focus() {
                                done = true;
                            }
                            ui.label(RichText::new("Enter to keep · Esc to cancel").size(11.5).color(MUTED));
                        });
                    });
                if done {
                    let v = text.trim().to_string();
                    match what {
                        Edit::Node(id) if id == core_id => {
                            if !v.is_empty() && v != core_title {
                                acts.push(MapAct::RenameCore(v));
                            }
                        }
                        Edit::Node(id) => {
                            if let Some(n) = map.node_mut(id) {
                                if !v.is_empty() {
                                    n.title = v;
                                } else if n.title.is_empty() {
                                    n.title = NEW_HEADLINE.into();
                                }
                            }
                        }
                        Edit::Branch(id) => {
                            if let Some(n) = map.node_mut(id) {
                                n.branch = v;
                            }
                        }
                        Edit::Link(f, to) => {
                            if let Some(l) = map.links.iter_mut().find(|l| l.from == f && l.to == to) {
                                l.label = v;
                            }
                        }
                    }
                } else if !cancel {
                    mv.editing = Some((what, text));
                }
            }
        }

        // Keep the changes.
        if map != before {
            match mv.target {
                MapTarget::Set => self.store.mindmap = map,
                MapTarget::Card(id) => {
                    if let Some(c) = self.store.get_mut(id) {
                        c.mindmap = Some(map);
                    }
                }
            }
            self.dirty = true;
        }
        self.map_view = Some(mv);
        for a in acts {
            match a {
                MapAct::Close => self.map_view = None,
                MapAct::Go(target) => self.open_map(target),
                MapAct::Study(id) => self.open_card(id),
                MapAct::CardMap(id) => self.open_map(MapTarget::Card(id)),
                MapAct::Detach(node, card) => {
                    let target = self.map_view.as_ref().map(|m| m.target);
                    let map = match target {
                        Some(MapTarget::Set) => Some(&mut self.store.mindmap),
                        Some(MapTarget::Card(id)) => self.store.get_mut(id).and_then(|c| c.mindmap.as_mut()),
                        None => None,
                    };
                    if let Some(n) = map.and_then(|m| m.node_mut(node)) {
                        n.cards.retain(|c| *c != card);
                        self.dirty = true;
                    }
                }
                MapAct::RenameCore(name) => match self.map_view.as_ref().map(|m| m.target) {
                    Some(MapTarget::Set) => {
                        let cur = self.library.current;
                        if let Some(set) = self.library.sets.get_mut(cur) {
                            set.name = name;
                            self.dirty = true;
                        }
                    }
                    Some(MapTarget::Card(id)) => {
                        if let Some(c) = self.store.get_mut(id) {
                            c.title = name;
                            self.dirty = true;
                        }
                    }
                    None => {}
                },
                MapAct::LearnAll(title, ids, exam, minutes) => self.learn_cards(&title, &ids, exam, minutes),
                MapAct::SetExam(node, on) => {
                    let target = self.map_view.as_ref().map(|m| m.target);
                    let choice: Vec<u32> = self.store.cards.iter().filter(|c| c.kind == Kind::Choice).map(|c| c.id).collect();
                    let map = match target {
                        Some(MapTarget::Set) => Some(&mut self.store.mindmap),
                        Some(MapTarget::Card(id)) => self.store.get_mut(id).and_then(|c| c.mindmap.as_mut()),
                        None => None,
                    };
                    if let Some(n) = map.and_then(|m| m.node_mut(node)) {
                        n.exam = on;
                        let before = n.cards.len();
                        if on {
                            n.cards.retain(|c| choice.contains(c));
                        }
                        let off = before - n.cards.len();
                        self.dirty = true;
                        let mut msg = if on {
                            "Practice exam headline: only multiple-choice cards can be attached, and learning it is a practice exam".to_string()
                        } else {
                            "Normal headline again".to_string()
                        };
                        if off > 0 {
                            msg += &format!(" · {off} card{} that {} not multiple choice taken off", if off == 1 { "" } else { "s" }, if off == 1 { "is" } else { "are" });
                        }
                        self.say(msg);
                    }
                }
                MapAct::Tick(node) => {
                    let key = (tick_key, node);
                    if !self.manual_ticks.remove(&key) {
                        self.manual_ticks.insert(key);
                    }
                }
            }
        }
    }
}
