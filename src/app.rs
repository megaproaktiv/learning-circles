//! The window: card stack on the left, learning circles in the middle,
//! the learning clock and the card-set archive on top, and the card viewer / editor.

use crate::model::{self, now, Card, CardSet, Choice, EventKind, Kind, Library, Pair, Stage, Store, WAITING};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Painter, Pos2, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, UiBuilder, Vec2,
};
use std::collections::{BTreeSet, HashMap};
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

mod cardlist;
mod exam;
mod mindmap;
mod stats;
use mindmap::{MapTarget, MapView};

/// The small card symbol: landscape, like an index card.
const CHIP: Vec2 = vec2(48.0, 30.0);
const BG: Color32 = Color32::from_rgb(244, 245, 249);
const PAPER: Color32 = Color32::from_rgb(255, 254, 247);
const RULE: Color32 = Color32::from_rgb(196, 212, 236);
const INK: Color32 = Color32::from_rgb(40, 44, 58);
const MUTED: Color32 = Color32::from_rgb(110, 116, 132);
const GREEN: Color32 = Color32::from_rgb(46, 160, 92);
const RED: Color32 = Color32::from_rgb(220, 70, 70);
const BLUE: Color32 = Color32::from_rgb(58, 120, 230);
const SESSION_CHOICES: [u32; 4] = [15, 30, 45, 60];

/// The app icon as a texture for the logo at the top.
fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory_with_format(include_bytes!("../assets/icon-64.png"), image::ImageFormat::Png).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("app_logo", pixels, egui::TextureOptions::LINEAR))
}

pub fn stage_color(s: Stage) -> Color32 {
    match s {
        Stage::New => Color32::from_rgb(150, 156, 170),
        Stage::Learning => BLUE,
        Stage::Min10 => Color32::from_rgb(240, 140, 40),
        Stage::Day => Color32::from_rgb(214, 172, 20),
        Stage::Week => Color32::from_rgb(150, 95, 215),
        Stage::Month => Color32::from_rgb(22, 158, 160),
        Stage::HalfYear => Color32::from_rgb(214, 80, 140),
        Stage::Learned => GREEN,
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn tint(s: Stage, amount: f32) -> Color32 {
    mix(Color32::WHITE, stage_color(s), amount)
}

fn dark(s: Stage) -> Color32 {
    mix(stage_color(s), Color32::BLACK, 0.35)
}

fn short(text: &str, max: usize) -> String {
    let t: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        format!("{}…", t.trim_end())
    } else {
        t
    }
}

fn when(at: f64) -> String {
    chrono::DateTime::from_timestamp(at as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%a %d %b %Y, %H:%M").to_string())
        .unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Stage(Stage),
    Stack,
}

struct Viewer {
    id: u32,
    flipped: bool,
    /// A practice exam question (no flipping; "submit" instead).
    exam: bool,
    confirm_delete: bool,
    /// Multiple choice: which choices are clicked.
    picked: Vec<bool>,
    /// Matching: the order the right-hand items are shown in (pair indices).
    order: Vec<usize>,
    /// Matching: left item i was joined to the right side of pair `links[i]`.
    links: Vec<Option<usize>>,
    /// Matching: a left item clicked and waiting for a right item.
    armed: Option<usize>,
    /// Multiple choice: the order the choices are shown in (new every time).
    choice_order: Vec<usize>,
    /// When the card was opened, to measure how long the answer took.
    opened: f64,
    /// How the card is laid out so all its text shows (worked out again on flip).
    fit: Option<CardFit>,
    fit_for: (u8, Vec2),
    was_flipped: bool,
}

impl Viewer {
    fn new(card: &Card) -> Viewer {
        let n = card.pairs.len();
        let mut order: Vec<usize> = (0..n).collect();
        let mut seed = (now() * 1000.0) as u64 ^ (card.id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for i in (1..n).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            order.swap(i, (seed % (i as u64 + 1)) as usize);
        }
        if n > 1 && order.iter().enumerate().all(|(i, j)| i == *j) {
            order.rotate_left(1);
        }
        // Choices in a new order each time, so you read them instead of remembering "it's the first one".
        let m = card.choices.len();
        let mut choice_order: Vec<usize> = (0..m).collect();
        for i in (1..m).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            choice_order.swap(i, (seed % (i as u64 + 1)) as usize);
        }
        Viewer {
            id: card.id,
            flipped: false,
            exam: false,
            confirm_delete: false,
            picked: vec![false; card.choices.len()],
            order,
            links: vec![None; n],
            armed: None,
            choice_order,
            opened: now(),
            fit: None,
            fit_for: (0, Vec2::ZERO),
            was_flipped: false,
        }
    }

    fn link(&mut self, left: usize, pair: usize) {
        for l in self.links.iter_mut() {
            if *l == Some(pair) {
                *l = None;
            }
        }
        if let Some(slot) = self.links.get_mut(left) {
            *slot = Some(pair);
        }
    }
}

struct Editor {
    id: Option<u32>,
    kind: Kind,
    title: String,
    front: String,
    back: String,
    choices: Vec<Choice>,
    pairs: Vec<Pair>,
    image: Option<String>,
    original_image: Option<String>,
    on_back: bool,
    learn_now: bool,
    size: u8,
    error: Option<String>,
}

impl Editor {
    fn blank() -> Editor {
        Editor {
            id: None,
            kind: Kind::Basic,
            title: String::new(),
            front: String::new(),
            back: String::new(),
            choices: Vec::new(),
            pairs: Vec::new(),
            image: None,
            original_image: None,
            on_back: false,
            learn_now: false,
            size: 1,
            error: None,
        }
    }

    fn of(c: &Card) -> Editor {
        Editor {
            id: Some(c.id),
            kind: c.kind,
            title: c.title.clone(),
            front: c.front.clone(),
            back: c.back.clone(),
            choices: c.choices.clone(),
            pairs: c.pairs.clone(),
            image: c.image.clone(),
            original_image: c.image.clone(),
            on_back: false,
            learn_now: false,
            size: c.size,
            error: None,
        }
    }

    fn set_kind(&mut self, k: Kind) {
        self.kind = k;
        if k == Kind::Choice && self.choices.is_empty() {
            self.choices = vec![Choice::default(); 3];
        }
        if k == Kind::Match && self.pairs.is_empty() {
            self.pairs = vec![Pair::default(); 3];
        }
        self.error = None;
    }

    /// Check the card can be saved; returns a message if not.
    fn problem(&self) -> Option<String> {
        if self.title.trim().is_empty() && self.front.trim().is_empty() {
            return Some("Write a headline or a question on the front.".into());
        }
        match self.kind {
            Kind::Basic => None,
            Kind::Choice => {
                let filled: Vec<&Choice> = self.choices.iter().filter(|c| !c.text.trim().is_empty()).collect();
                if filled.len() < 2 {
                    Some("Write at least two choices on the back.".into())
                } else if !filled.iter().any(|c| c.correct) {
                    Some("Tick at least one choice as right.".into())
                } else {
                    None
                }
            }
            Kind::Match => {
                let filled: Vec<&Pair> = self
                    .pairs
                    .iter()
                    .filter(|p| !p.left.trim().is_empty() || !p.right.trim().is_empty())
                    .collect();
                if filled.iter().any(|p| p.left.trim().is_empty() || p.right.trim().is_empty()) {
                    return Some("Every pair needs a left and a right item.".into());
                }
                if filled.len() < 2 {
                    return Some("Write at least two pairs on the back.".into());
                }
                let lefts: BTreeSet<String> = filled.iter().map(|p| p.left.trim().to_lowercase()).collect();
                let rights: BTreeSet<String> = filled.iter().map(|p| p.right.trim().to_lowercase()).collect();
                if lefts.len() < filled.len() || rights.len() < filled.len() {
                    return Some("Each item may appear only once, so there is one clear solution.".into());
                }
                None
            }
        }
    }
}

/// What a right-click on a card asks for.
#[derive(Clone, Copy)]
enum CardAct {
    Study(u32),
    Map(u32),
}

fn card_menu(ui: &mut egui::Ui, c: &Card, act: &mut Option<CardAct>) {
    ui.label(RichText::new(format!("#{} {}", c.number, short(&c.title, 30))).size(12.5).color(MUTED));
    if ui.button("Study this card").clicked() {
        *act = Some(CardAct::Study(c.id));
        ui.close();
    }
    let label = if c.mindmap.is_some() { "Open its mind map" } else { "Add a small mind map" };
    if ui.button(label).clicked() {
        *act = Some(CardAct::Map(c.id));
        ui.close();
    }
}

/// While a card is open for learning, the app behind it is shown blurred.
enum Backdrop {
    None,
    /// A picture of the app was asked for at this time.
    Asked(f64),
    /// The blurred picture (None: it never came, so the app is only faded).
    Ready(Option<egui::TextureHandle>),
}

/// Marks the picture taken for the blurred background.
struct BlurShot;

fn is_blur_shot(d: &egui::UserData) -> bool {
    d.data.as_ref().is_some_and(|x| x.is::<BlurShot>())
}

/// Shrink the picture and smooth it: a soft, blurred copy of the app.
fn blur_texture(ctx: &egui::Context, img: &egui::ColorImage) -> egui::TextureHandle {
    let [w, h] = img.size;
    let f = (w / 220).max(1);
    let (sw, sh) = ((w / f).max(1), (h / f).max(1));
    let mut px = vec![[0f32; 3]; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = [0f32; 3];
            let mut n = 0f32;
            for yy in (y * f)..((y + 1) * f).min(h) {
                for xx in (x * f)..((x + 1) * f).min(w) {
                    let c = img.pixels[yy * w + xx];
                    acc[0] += c.r() as f32;
                    acc[1] += c.g() as f32;
                    acc[2] += c.b() as f32;
                    n += 1.0;
                }
            }
            let n = n.max(1.0);
            px[y * sw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
        }
    }
    // A few passes of a small box blur, across and down.
    let r: isize = 2;
    for _ in 0..3 {
        let mut tmp = px.clone();
        for y in 0..sh {
            for x in 0..sw {
                let mut acc = [0f32; 3];
                let mut n = 0f32;
                for d in -r..=r {
                    let xx = (x as isize + d).clamp(0, sw as isize - 1) as usize;
                    let c = px[y * sw + xx];
                    acc[0] += c[0];
                    acc[1] += c[1];
                    acc[2] += c[2];
                    n += 1.0;
                }
                tmp[y * sw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
        for y in 0..sh {
            for x in 0..sw {
                let mut acc = [0f32; 3];
                let mut n = 0f32;
                for d in -r..=r {
                    let yy = (y as isize + d).clamp(0, sh as isize - 1) as usize;
                    let c = tmp[yy * sw + x];
                    acc[0] += c[0];
                    acc[1] += c[1];
                    acc[2] += c[2];
                    n += 1.0;
                }
                px[y * sw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    let bytes: Vec<u8> = px.iter().flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255]).collect();
    let small = egui::ColorImage::from_rgba_unmultiplied([sw, sh], &bytes);
    ctx.load_texture("blur_backdrop", small, egui::TextureOptions::LINEAR)
}

enum ViewerAction {
    /// Practice exam: keep the answer without showing whether it is right.
    Submit,
    Map,
    None,
    Flip,
    Grade(bool),
    Edit,
    Delete,
    Close,
    /// Go to another card of the learning run (back or forth).
    Go(u32),
}

pub struct LearnApp {
    /// The database with every card set.
    library: Library,
    /// The open set's cards (written back into the library when saving).
    store: Store,
    dirty: bool,
    selected: BTreeSet<u32>,
    dragging: Option<Vec<u32>>,
    viewer: Option<Viewer>,
    editor: Option<Editor>,
    /// When the running learning session ends (seconds since 1970).
    session_end: Option<f64>,
    /// After answering, open the next card from the centre circle.
    review: bool,
    /// The break just ended: show "you can learn again".
    break_over: bool,
    toast: Option<(String, f64)>,
    pictures: HashMap<String, Option<egui::TextureHandle>>,
    // The card-set archive window.
    archive_open: bool,
    new_set_name: String,
    rename: Option<(usize, String)>,
    confirm_delete_set: Option<usize>,
    // Geometry of this frame, for dropping.
    circle: Option<(Pos2, [f32; 6])>,
    learned_rect: Rect,
    stack_rect: Rect,
    /// The settings window (learning time, connecting an AI model).
    settings_open: bool,
    /// The statistics window.
    stats: stats::StatsView,
    /// The mind map screen, shown instead of the circles.
    map_view: Option<MapView>,
    /// The card list with its search, shown instead of the circles.
    list_view: Option<cardlist::CardList>,
    /// Headlines of the open mind map this frame, for dropping cards on them.
    map_drop: Vec<(u32, Rect)>,
    /// Headlines without cards ticked off by hand in this learning session.
    manual_ticks: BTreeSet<(Option<u32>, u32)>,
    /// When the database file last changed (to notice changes from the MCP server).
    file_mtime: Option<std::time::SystemTime>,
    /// The database as this window last read or wrote it (for merging outside changes).
    base: Library,
    last_check: f64,
    /// Cards to go through first (chosen with "Learn all these cards" in a mind map).
    focus: Vec<u32>,
    /// The result of a practice exam run, shown in its own window.
    exam_view: Option<exam::ExamView>,
    /// This run is a practice exam because it was started from a practice
    /// exam headline in the mind map (no setting needed).
    exam_run: bool,
    /// The length of this run's clock when a headline has its own timer (seconds).
    run_total: Option<f64>,
    /// The learning session's own end, to go back to after a headline's practice exam.
    before_run: Option<f64>,
    /// The cards of this learning run in their order. Answered cards keep
    /// their place, so you can go back to them; a practice exam is shuffled.
    run_order: Vec<u32>,
    /// The blurred picture of the app shown behind a card while learning.
    backdrop: Backdrop,
    /// The app icon, shown as the logo at the top (made on first use).
    logo: Option<egui::TextureHandle>,
    /// The MCP server inside the window, while it is switched on.
    mcp_http: Option<crate::mcp::HttpServer>,
    mcp_error: Option<String>,
    // Screenshot mode.
    screenshot: Option<PathBuf>,
    frames: u32,
    shot_asked: bool,
}

impl LearnApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = Color32::WHITE;
        style.visuals.window_corner_radius = CornerRadius::same(12);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.5));
        cc.egui_ctx.set_style(style);

        let preview = std::env::var("LEARNING_CIRCLES_PREVIEW").ok();
        let (library, dirty) = match (preview.is_some(), model::load_library()) {
            (false, Some(l)) => (l, false),
            _ => {
                let mut l = Library::fresh();
                if preview.is_some() {
                    for name in ["Spanish words", "History dates"] {
                        l.sets.push(CardSet { name: name.into(), created: now(), store: Store::default() });
                    }
                    l.fix();
                }
                (l, true)
            }
        };
        let mut library = library;
        let base = library.clone();
        let mut dirty = dirty;
        // Answers kept from a session that has ended count now; a session of
        // the open set that is still running goes on.
        let cur = library.current;
        for (i, set) in library.sets.iter_mut().enumerate() {
            let running = i == cur && set.store.session_end.is_some_and(|e| e > now());
            if running {
                continue;
            }
            if set.store.session_end.take().is_some() {
                dirty = true;
            }
            if set.store.finish_session(now()) > 0 {
                dirty = true;
            }
        }
        let store = library.sets[library.current].store.clone();
        let mut app = LearnApp {
            library,
            store,
            dirty,
            selected: BTreeSet::new(),
            dragging: None,
            viewer: None,
            editor: None,
            session_end: None,
            review: false,
            break_over: false,
            toast: None,
            pictures: HashMap::new(),
            archive_open: false,
            new_set_name: String::new(),
            rename: None,
            confirm_delete_set: None,
            circle: None,
            learned_rect: Rect::NOTHING,
            stack_rect: Rect::NOTHING,
            settings_open: false,
            stats: stats::StatsView::default(),
            map_view: None,
            list_view: None,
            map_drop: Vec::new(),
            manual_ticks: BTreeSet::new(),
            file_mtime: library_mtime(),
            base,
            last_check: now(),
            focus: Vec::new(),
            exam_view: None,
            exam_run: false,
            run_total: None,
            before_run: None,
            run_order: Vec::new(),
            backdrop: Backdrop::None,
            logo: None,
            mcp_http: None,
            mcp_error: None,
            screenshot,
            frames: 0,
            shot_asked: false,
        };
        // A learning session still running when the app was closed goes on.
        if let Some(end) = app.store.session_end.filter(|e| *e > now()) {
            app.session_end = Some(end);
        }
        if app.screenshot.is_none() {
            app.mcp_apply();
        }
        if preview.is_some() {
            app.store.last_session = Some(now() - 22.5 * 3600.0);
        }
        // Preview states for checking the look (used with --screenshot).
        let find = |app: &LearnApp, k: Kind| app.store.cards.iter().find(|c| c.kind == k).cloned();
        match preview.as_deref() {
            Some("card") => {
                if let Some(c) = app.store.cards.iter().find(|c| c.kind == Kind::Basic && c.stage == Stage::Min10).cloned() {
                    let mut v = Viewer::new(&c);
                    v.flipped = true;
                    app.viewer = Some(v);
                }
            }
            Some("choice") => {
                if let Some(c) = find(&app, Kind::Choice) {
                    let mut v = Viewer::new(&c);
                    v.picked = vec![true, true, false, false];
                    v.flipped = true;
                    app.viewer = Some(v);
                }
            }
            Some("match") => {
                if let Some(c) = find(&app, Kind::Match) {
                    let mut v = Viewer::new(&c);
                    v.link(0, 0);
                    v.link(1, 2);
                    v.link(2, 1);
                    app.viewer = Some(v);
                }
            }
            Some("matchflip") => {
                if let Some(c) = find(&app, Kind::Match) {
                    let mut v = Viewer::new(&c);
                    v.link(0, 0);
                    v.link(1, 2);
                    v.link(2, 1);
                    v.link(3, 3);
                    v.flipped = true;
                    app.viewer = Some(v);
                }
            }
            Some("editor") => {
                if let Some(c) = find(&app, Kind::Choice) {
                    let mut e = Editor::of(&c);
                    e.on_back = true;
                    app.editor = Some(e);
                }
            }
            Some("editorfront") => {
                let mut e = Editor::blank();
                e.title = "Capital of Italy".into();
                e.front = "What is the capital of Italy?".into();
                app.editor = Some(e);
            }
            Some("archive") => app.archive_open = true,
            Some("break") => app.library.break_end = Some(now() + 6.0 * 60.0 + 42.0),
            Some("breakover") => app.break_over = true,
            Some("settings") => app.settings_open = true,
            Some("exam") | Some("examresult") | Some("examreview") | Some("examhistory") => {
                app.store.exam_mode = true;
                let t = now();
                let quiz: [(&str, &str, [(&str, bool); 4]); 6] = [
                    ("Largest ocean", "Which is the largest ocean on Earth?", [("A) Atlantic", false), ("B) Pacific", true), ("C) Indian", false), ("D) Arctic", false)]),
                    ("Noble gases", "Which of these are noble gases?", [("Helium", true), ("Oxygen", false), ("Neon", true), ("Nitrogen", false)]),
                    ("Mammals", "Which of these animals are mammals?", [("Dolphin", true), ("Shark", false), ("Bat", true), ("Penguin", false)]),
                    ("Primary colours", "Which are primary colours of light?", [("Red", true), ("Yellow", false), ("Green", true), ("Blue", true)]),
                    ("Continents", "Which of these are continents?", [("Australia", true), ("Greenland", false), ("Africa", true), ("Arabia", false)]),
                    ("Even numbers", "Which numbers are even?", [("14", true), ("21", false), ("38", true), ("45", false)]),
                ];
                for (title, q, ch) in quiz {
                    let mut c = Card::new(title, q, "");
                    c.kind = Kind::Choice;
                    c.choices = ch.iter().map(|(t, k)| Choice { text: t.to_string(), correct: *k }).collect();
                    c.stage = Stage::Learning;
                    app.store.add(c);
                }
                app.session_end = Some(t + 38.0 * 60.0 + 20.0);
                let choice: Vec<Card> = app.store.cards.iter().filter(|c| c.kind == Kind::Choice).cloned().collect();
                if preview.as_deref() == Some("exam") {
                    // Three answered already, the fourth on screen.
                    let mut run = model::ExamRun { at: t - 120.0, ..Default::default() };
                    for c in choice.iter().filter(|c| c.stage == Stage::Learning).take(3) {
                        let picked: Vec<bool> = c.choices.iter().map(|x| x.correct).collect();
                        run.add(c, &picked, Some(12.0));
                        if let Some(cc) = app.store.get_mut(c.id) {
                            cc.pending = Some(model::Pending { right: true, at: t, detail: String::new(), secs: Some(12.0) });
                        }
                    }
                    app.store.exam_open = Some(run);
                    app.review = true;
                    app.open_next(None);
                } else {
                    let mut older = model::ExamRun { at: t - 3.0 * 86400.0, finished: t - 3.0 * 86400.0 + 300.0, items: Vec::new() };
                    let mut run = model::ExamRun { at: t - 400.0, finished: t, items: Vec::new() };
                    for (k, c) in choice.iter().enumerate() {
                        let mut picked: Vec<bool> = c.choices.iter().map(|x| x.correct).collect();
                        if k == 2 {
                            picked[0] = !picked[0]; // one wrong answer
                        }
                        run.add(c, &picked, Some(9.0 + (k * 5 % 17) as f64));
                        let mut p2 = picked.clone();
                        if k % 3 == 0 {
                            p2[0] = !p2[0];
                        }
                        older.add(c, &p2, Some(15.0));
                    }
                    app.store.exams = vec![older, run];
                    app.session_end = None;
                    match preview.as_deref() {
                        Some("examhistory") => {
                            app.stats.open = true;
                            app.stats.exams = true;
                        }
                        Some("examreview") => app.exam_view = Some(exam::ExamView { run: 1, item: Some(2), fresh: false }),
                        _ => app.exam_view = Some(exam::ExamView { run: 1, item: None, fresh: true }),
                    }
                }
            }
            Some("list") => app.list_view = Some(cardlist::CardList { query: "water".into(), focus: false }),
            Some("listall") => app.list_view = Some(cardlist::CardList::default()),
            Some("statsmany") => {
                for i in 0..40 {
                    let mut c = Card::new(&format!("Practice card {}", i + 1), "Question", "Answer");
                    c.history.push(model::Event {
                        at: now() - 600.0 * i as f64,
                        kind: if i % 3 == 0 { EventKind::Wrong } else { EventKind::Right },
                        from: Stage::Learning,
                        to: Stage::Min10,
                        detail: String::new(),
                        secs: Some(3.0 + (i * 7 % 29) as f64),
                    });
                    app.store.add(c);
                }
                app.stats.open = true;
            }
            Some("settingsmcp") => {
                app.library.mcp_on = true;
                app.settings_open = true;
            }
            Some("labels") => {
                let mut c = Card::new("Solar system quiz", "Which planet is closest to the Sun?", "");
                c.kind = Kind::Choice;
                c.choices = [("A) Venus", false), ("B) Mercury", true), ("C) Mars", false), ("D) Earth", false)]
                    .iter()
                    .map(|(t, k)| Choice { text: t.to_string(), correct: *k })
                    .collect();
                c.stage = Stage::Learning;
                let id = app.store.add(c);
                if let Some(c) = app.store.get(id) {
                    let mut v = Viewer::new(c);
                    v.choice_order = vec![3, 1, 0, 2];
                    app.viewer = Some(v);
                }
            }
            Some("stats") => {
                // Some answers with times, for the look.
                let t = now();
                let mut k = 0u32;
                for c in app.store.cards.iter_mut() {
                    if c.stage == Stage::New {
                        continue;
                    }
                    for j in 0..(1 + k % 3) {
                        let right = (k + j) % 4 != 1;
                        c.history.push(model::Event {
                            at: t - 3600.0 * (k + j + 1) as f64,
                            kind: if right { EventKind::Right } else { EventKind::Wrong },
                            from: c.stage,
                            to: c.stage,
                            detail: String::new(),
                            secs: Some(4.0 + ((k * 7 + j * 5) % 23) as f64 + 0.5),
                        });
                        if right { c.right += 1 } else { c.wrong += 1 }
                    }
                    k += 1;
                }
                app.stats.open = true;
            }
            Some("big") => {
                if let Some(c) = app.store.cards.iter_mut().find(|c| c.title == "Mitochondria") {
                    c.size = 2;
                    c.front = "What is the job of mitochondria in a cell, where in the cell are they found, how do they make energy from food and oxygen, and why do muscle cells have so many more of them than skin cells?".into();
                    c.back = "They are the cell's power plants: they burn sugar with oxygen and store the energy as ATP. Muscle cells need a lot of energy, so they have many more of them.".into();
                    let mut v = Viewer::new(c);
                    v.flipped = true;
                    app.viewer = Some(v);
                }
            }
            Some("long") | Some("longchoice") => {
                let t = now();
                if preview.as_deref() == Some("long") {
                    let mut c = Card::new(
                        "Why the sky is blue and sunsets are red: scattering of sunlight in the atmosphere",
                        "Explain in your own words why the sky looks blue during the day, why sunsets and sunrises look red or orange, and what this has to do with the size of the particles in the air and the wavelength of the light.",
                        "Sunlight contains all colours. Air molecules are much smaller than the wavelength of light, so they scatter short wavelengths (blue and violet) far more strongly than long ones (Rayleigh scattering: about 1/wavelength to the fourth power). Blue light is scattered all over the sky, so wherever you look you see blue. Our eyes are less sensitive to violet and part of it is absorbed high up, so the sky looks blue rather than violet. At sunrise and sunset the light travels a much longer way through the atmosphere. Most of the blue is scattered out of the direct beam before it reaches you, so the light that is left is mostly red and orange. Dust, smoke and larger droplets scatter all colours more evenly (Mie scattering), which is why clouds look white and hazy skies look pale.",
                    );
                    c.stage = Stage::Learning;
                    let id = app.store.add(c);
                    if let Some(c) = app.store.get(id) {
                        let mut v = Viewer::new(c);
                        v.flipped = true;
                        app.viewer = Some(v);
                    }
                } else {
                    let mut c = Card::new("Healthy habits", "Which of these habits are widely recommended for a healthy, long life?", "");
                    c.kind = Kind::Choice;
                    c.choices = [
                        ("Sleeping seven to nine hours most nights, at about the same time, in a dark and quiet room", true),
                        ("Skipping breakfast and lunch every day and eating one very large meal late in the evening instead", false),
                        ("Moving for at least 150 minutes a week, for example brisk walking, cycling or swimming", true),
                        ("Eating plenty of vegetables, fruit, whole grains and beans, and not much processed meat or sugar", true),
                        ("Sitting still for most of the day as long as you go to the gym once a month", false),
                    ]
                    .iter()
                    .map(|(t, k)| Choice { text: t.to_string(), correct: *k })
                    .collect();
                    c.stage = Stage::Learning;
                    let id = app.store.add(c);
                    if let Some(c) = app.store.get(id) {
                        let mut v = Viewer::new(c);
                        v.picked = vec![true, true, false, true, false];
                        v.flipped = true;
                        app.viewer = Some(v);
                    }
                }
                let _ = t;
            }
            Some("select") => {
                app.selected = app.store.cards.iter().filter(|c| c.stage == Stage::New).map(|c| c.id).collect();
                app.session_end = Some(now() + 52.0 * 60.0);
            }
            Some("map") => app.map_view = Some(MapView::new(MapTarget::Set)),
            Some("examnote") | Some("examnoterun") => {
                // A practice exam headline with a timer, and a headline with only a timer.
                let ids: Vec<u32> = app.store.mindmap.nodes.iter().filter(|n| n.parent.is_some()).map(|n| n.id).collect();
                if let Some(n) = ids.first().and_then(|id| app.store.mindmap.node_mut(*id)) {
                    n.exam = true;
                    n.minutes = Some(15);
                }
                if let Some(n) = ids.get(1).and_then(|id| app.store.mindmap.node_mut(*id)) {
                    n.minutes = Some(10);
                }
                app.map_view = Some(MapView::new(MapTarget::Set));
                if preview.as_deref() == Some("examnoterun") {
                    let choice: Vec<u32> = app.store.cards.iter().filter(|c| c.kind == Kind::Choice).map(|c| c.id).collect();
                    if let Some(first) = ids.first().copied() {
                        let title = app.store.mindmap.node(first).map(|n| n.title.clone()).unwrap_or_default();
                        app.learn_cards(&title, &choice, true, Some(15));
                    }
                }
            }
            Some("maplearn") | Some("answered") | Some("learncount") => {
                // A learning session in progress: a few cards answered already.
                let t = now();
                for c in app.store.cards.iter_mut() {
                    if c.is_due(t) {
                        c.move_to(Stage::Learning, t);
                    }
                }
                let mut n = 0;
                for c in app.store.cards.iter_mut().filter(|c| c.stage == Stage::Learning) {
                    if n < 3 {
                        c.pending = Some(model::Pending { right: n != 1, at: t, detail: String::new(), secs: Some(8.0 + 5.0 * n as f64) });
                    }
                    n += 1;
                }
                app.session_end = Some(t + 41.0 * 60.0 + 12.0);
                app.review = true;
                if preview.as_deref() == Some("maplearn") {
                    app.map_view = Some(MapView::new(MapTarget::Set));
                }
                if preview.as_deref() == Some("learncount") {
                    app.open_next(None);
                }
            }
            Some("cardmap") | Some("cardmaptask") => {
                if let Some(c) = app.store.cards.iter().find(|c| c.mindmap.is_some()).cloned() {
                    if preview.as_deref() == Some("cardmap") {
                        app.map_view = Some(MapView::new(MapTarget::Card(c.id)));
                    } else {
                        let mut v = Viewer::new(&c);
                        v.flipped = true;
                        v.link(0, 0);
                        v.link(1, 1);
                        v.link(2, 2);
                        v.link(3, 3);
                        app.viewer = Some(v);
                    }
                }
            }
            _ => {}
        }
        app
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), now() + 4.0));
    }

    fn due_count(&self, t: f64) -> usize {
        self.store.cards.iter().filter(|c| c.is_due(t)).count()
    }

    fn set_name(&self) -> String {
        self.library.sets.get(self.library.current).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// Write the open set into the database and save it.
    fn save_now(&mut self) {
        self.sync_current();
        // Never write at the same moment as the MCP server; if it changed the
        // database since we last looked, merge its changes in first.
        let _lock = model::lock_library();
        let on_disk = library_mtime();
        if on_disk.is_some() && on_disk != self.file_mtime {
            if let Some(disk) = model::load_library() {
                self.library = model::merge_libraries(&self.base, &self.library, disk);
                self.store = self.library.sets[self.library.current].store.clone();
            }
        }
        match model::save_library(&self.library) {
            Ok(()) => {
                self.base = self.library.clone();
                self.file_mtime = library_mtime();
                self.dirty = false;
            }
            Err(e) => {
                // Try again on the next frame.
                self.say(format!("Could not save yet, trying again: {e}"));
            }
        }
    }

    /// The database was changed from outside (by the MCP server): load it.
    fn reload_from_disk(&mut self) {
        let Some(lib) = model::load_library() else { return };
        self.base = lib.clone();
        self.library = lib;
        self.store = self.library.sets[self.library.current].store.clone();
        let ids: BTreeSet<u32> = self.store.cards.iter().map(|c| c.id).collect();
        self.selected.retain(|i| ids.contains(i));
        if self.viewer.as_ref().is_some_and(|v| !ids.contains(&v.id)) {
            self.viewer = None;
        }
        if self.editor.as_ref().is_some_and(|e| e.id.is_some_and(|i| !ids.contains(&i))) {
            self.editor = None;
        }
        if let Some(MapTarget::Card(id)) = self.map_view.as_ref().map(|m| m.target) {
            if self.store.get(id).is_none_or(|c| c.mindmap.is_none()) {
                self.map_view = None;
            }
        }
        if self.session_end.is_some() && self.store.session_end.is_none() {
            // The assistant moved the set to the next day, which ends the session.
            self.session_end = None;
            self.review = false;
        }
        self.say("Changes made from outside (by an AI assistant) were loaded");
    }

    fn card_act(&mut self, a: CardAct) {
        match a {
            CardAct::Study(id) => self.open_card(id),
            CardAct::Map(id) => self.open_map(MapTarget::Card(id)),
        }
    }

    fn sync_current(&mut self) {
        let cur = self.library.current;
        if let Some(set) = self.library.sets.get_mut(cur) {
            set.store = self.store.clone();
        }
    }

    fn switch_set(&mut self, i: usize) {
        if i >= self.library.sets.len() {
            return;
        }
        self.store.finish_exam(now());
        self.exam_view = None;
        self.exam_run = false;
        self.run_total = None;
        self.before_run = None;
        self.run_order.clear();
        self.store.finish_session(now());
        self.store.session_end = None;
        self.sync_current();
        self.library.current = i;
        self.store = self.library.sets[i].store.clone();
        self.map_view = None;
        self.list_view = None;
        self.viewer = None;
        self.editor = None;
        self.dragging = None;
        self.selected.clear();
        self.review = false;
        self.session_end = None;
        self.dirty = true;
        self.say(format!("Opened the card set \"{}\"", self.library.sets[i].name));
    }

    fn picture(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.pictures.get(name) {
            return t.clone();
        }
        let tex = image::open(model::pictures_dir().join(name)).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture(name, ci, egui::TextureOptions::LINEAR)
        });
        self.pictures.insert(name.to_string(), tex.clone());
        tex
    }

    fn open_card(&mut self, id: u32) {
        if let Some(c) = self.store.get(id) {
            self.viewer = Some(Viewer::new(c));
        }
    }

    fn move_cards(&mut self, ids: &[u32], zone: Zone) {
        let t = now();
        let stage = match zone {
            Zone::Stage(s) => s,
            Zone::Stack => Stage::New,
        };
        for id in ids {
            if let Some(c) = self.store.get_mut(*id) {
                c.pending = None;
                if c.stage != stage {
                    c.move_to(stage, t);
                }
            }
        }
        let n = ids.len();
        let what = if n == 1 { "1 card".to_string() } else { format!("{n} cards") };
        let msg = match stage {
            Stage::New => format!("{what} put back in the stack as new"),
            Stage::Learning => format!("{what} in \"Learn now\" — click a card to study it"),
            Stage::Learned => format!("{what} marked as learned"),
            s => format!("{what}: repeat in {}", s.label()),
        };
        self.say(msg);
        self.dirty = true;
    }

    fn start_learning(&mut self) {
        let t = now();
        let mut pulled = 0;
        let exam = self.exam_on();
        for c in self.store.cards.iter_mut() {
            if c.is_due(t) && (!exam || c.kind == Kind::Choice) {
                c.move_to(Stage::Learning, t);
                pulled += 1;
            }
        }
        self.session_end = Some(t + self.store.session_minutes as f64 * 60.0);
        self.store.session_end = self.session_end;
        self.store.last_session = Some(t);
        self.manual_ticks.clear();
        self.run_order.clear();
        self.break_over = false;
        self.review = true;
        self.dirty = true;
        if self.open_next(None) {
            if pulled > 0 {
                self.say(format!("{pulled} cards to repeat were moved into \"Learn now\""));
            }
        } else if exam {
            self.say("Practice exam: no multiple-choice card in \"Learn now\" — drag some into the centre circle");
        } else {
            self.say("Nothing to learn yet — drag cards from the stack into the centre circle");
        }
    }

    /// "Learn" during a session: gather what is due and go through every card in Learn now.
    fn learn_now(&mut self) {
        let t = now();
        let exam = self.exam_on();
        for c in self.store.cards.iter_mut() {
            if c.is_due(t) && (!exam || c.kind == Kind::Choice) {
                c.move_to(Stage::Learning, t);
                self.dirty = true;
            }
        }
        self.review = true;
        if !self.open_next(None) {
            self.review = false;
            self.say("Every card in \"Learn now\" is answered — drag more cards into the centre, or end learning");
        }
    }

    /// End learning (by the button or when the clock runs out): the break starts
    /// and the app is blocked until it is over.
    fn end_learning(&mut self) {
        self.close_exam();
        self.exam_run = false;
        self.run_order.clear();
        self.run_total = None;
        self.before_run = None;
        let n = self.store.finish_session(now());
        if n > 0 {
            self.say(format!("{n} answered cards moved on to their next circle"));
        }
        self.session_end = None;
        self.store.session_end = None;
        self.focus.clear();
        self.review = false;
        self.viewer = None;
        self.editor = None;
        self.archive_open = false;
        self.dragging = None;
        self.library.break_end = Some(now() + model::BREAK_SECS);
        self.dirty = true;
    }

    /// "Next day": the answers of this session move into their circles, and
    /// everything moves one day on (cards waiting a day are due, cards
    /// waiting a week have one day less to go).
    fn next_day(&mut self) {
        self.close_exam();
        self.exam_run = false;
        self.run_order.clear();
        self.run_total = None;
        self.before_run = None;
        let (moved, due) = self.store.next_day(now());
        self.session_end = None;
        self.review = false;
        self.viewer = None;
        self.editor = None;
        self.dragging = None;
        self.manual_ticks.clear();
        self.library.break_end = None;
        self.break_over = false;
        self.dirty = true;
        let mut msg = String::from("One day later: ");
        if moved > 0 {
            msg += &format!("{moved} answers moved into their circles, ");
        }
        msg += &match due {
            0 => "nothing is due yet".to_string(),
            1 => "1 card is due to repeat".to_string(),
            n => format!("{n} cards are due to repeat"),
        };
        self.say(msg);
    }

    /// Practice exam: from the setting, or because this run was started from
    /// a practice exam headline.
    fn exam_on(&self) -> bool {
        self.store.exam_mode || self.exam_run
    }

    /// A headline's practice exam is over (its last question was answered, or
    /// its timer ran out): the result is shown at once. The learning session
    /// that was running before goes on; otherwise learning stops, without a break.
    fn end_exam_run(&mut self) {
        let t = now();
        self.exam_run = false;
        self.run_total = None;
        self.focus.clear();
        self.run_order.clear();
        self.review = false;
        self.viewer = None;
        self.editor = None;
        self.dragging = None;
        self.close_exam();
        if self.exam_view.is_none() {
            self.say("Practice exam over — no question was answered, so there is no result to keep");
        }
        match self.before_run.take().filter(|e| *e > t) {
            Some(end) => {
                self.session_end = Some(end);
                self.store.session_end = Some(end);
            }
            None => {
                self.store.finish_session(t);
                self.session_end = None;
                self.store.session_end = None;
            }
        }
        self.dirty = true;
    }

    /// The practice exam run is over: keep it and show its result.
    fn close_exam(&mut self) {
        if let Some(i) = self.store.finish_exam(now()) {
            self.exam_view = Some(exam::ExamView { run: i, item: None, fresh: true });
            self.dirty = true;
        }
    }

    /// Start or stop the MCP server inside the window to match the setting.
    fn mcp_apply(&mut self) {
        if self.library.mcp_on {
            if self.mcp_http.is_none() {
                match crate::mcp::HttpServer::start() {
                    Ok(srv) => {
                        self.mcp_http = Some(srv);
                        self.mcp_error = None;
                    }
                    Err(e) => self.mcp_error = Some(e),
                }
            }
        } else {
            self.mcp_http = None;
            self.mcp_error = None;
        }
    }

    /// "Learn all these cards" (from a mind map headline): they go into Learn
    /// now and are shown one after the other, first of all. A practice exam
    /// headline makes this a practice exam (multiple-choice cards only, the
    /// result at the end); a headline's timer sets the clock.
    fn learn_cards(&mut self, title: &str, ids: &[u32], exam: bool, minutes: Option<u32>) {
        let t = now();
        let ids: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|id| self.store.get(*id).is_some_and(|c| !exam || c.kind == Kind::Choice))
            .collect();
        if exam && ids.is_empty() {
            self.say("This practice exam headline has no multiple-choice cards yet — drag some onto it");
            return;
        }
        let mut n = 0;
        for id in &ids {
            if let Some(c) = self.store.get_mut(*id) {
                if c.pending.is_some() {
                    if !exam {
                        continue; // already answered in this session
                    }
                    // A practice exam asks every question again: the answer
                    // given earlier in this session counts first.
                    if let Some(p) = c.pending.take() {
                        c.answer_timed(p.right, p.at, p.detail, p.secs);
                    }
                }
                if c.stage != Stage::Learning {
                    c.move_to(Stage::Learning, t);
                }
                n += 1;
            }
        }
        if n == 0 {
            self.say("These cards were all answered in this session already");
            return;
        }
        let running = self.session_end.is_some();
        if exam {
            // An exam still open from the setting is kept as it is.
            if self.store.exam_open.is_some() {
                self.store.finish_exam(t);
            }
            self.exam_view = None;
            self.before_run = if running { self.session_end } else { None };
            self.exam_run = true;
        }
        self.focus = ids.clone();
        self.run_order.clear();
        self.dirty = true;
        if !running && !exam {
            self.start_learning();
        } else if !running {
            // A headline's practice exam starts the clock without gathering due cards.
            self.session_end = Some(t + self.store.session_minutes as f64 * 60.0);
            self.store.session_end = self.session_end;
            self.store.last_session = Some(t);
            self.manual_ticks.clear();
            self.break_over = false;
        }
        self.run_total = None;
        if let Some(m) = minutes {
            let secs = m as f64 * 60.0;
            self.session_end = Some(t + secs);
            self.store.session_end = self.session_end;
            self.run_total = Some(secs);
        }
        self.review = true;
        self.open_next(None);
        let what = if n == 1 { "1 card".to_string() } else { format!("{n} cards") };
        let clock = minutes.map(|m| format!(" · {m} minutes")).unwrap_or_default();
        if exam {
            let q = if n == 1 { "1 question".to_string() } else { format!("{n} questions") };
            self.say(format!("Practice exam \"{}\": {q}{clock}", short(title, 30)));
        } else {
            self.say(format!("Learning {what} of \"{}\"{clock}", short(title, 30)));
        }
    }

    /// Bring the order of this learning run up to date: cards that left
    /// "Learn now" drop out, new ones are added at the end (shuffled in a
    /// practice exam, oldest first otherwise). Answered cards keep their place.
    fn refresh_run(&mut self) {
        let exam = self.exam_on();
        let focus = &self.focus;
        let eligible: Vec<&Card> = self
            .store
            .cards
            .iter()
            .filter(|c| c.stage == Stage::Learning && (!exam || c.kind == Kind::Choice) && (focus.is_empty() || focus.contains(&c.id)))
            .collect();
        let keep: BTreeSet<u32> = eligible.iter().map(|c| c.id).collect();
        self.run_order.retain(|id| keep.contains(id));
        let mut new: Vec<&Card> = eligible.into_iter().filter(|c| !self.run_order.contains(&c.id)).collect();
        if exam {
            // A practice exam asks its questions in a new random order every time.
            let mut seed = (now() * 1_000_000.0) as u64 | 1;
            for i in (1..new.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                new.swap(i, (seed % (i as u64 + 1)) as usize);
            }
        } else {
            new.sort_by(|a, b| a.seen.total_cmp(&b.seen).then(a.number.cmp(&b.number)));
        }
        let ids: Vec<u32> = new.iter().map(|c| c.id).collect();
        self.run_order.extend(ids);
    }

    /// Open the next card waiting in the centre circle. Returns false if it's empty.
    fn open_next(&mut self, after: Option<u32>) -> bool {
        self.refresh_run();
        let waiting = |app: &LearnApp| -> Vec<u32> {
            app.run_order.iter().copied().filter(|id| app.store.get(*id).is_some_and(|c| c.pending.is_none())).collect()
        };
        let mut list = waiting(self);
        // Cards chosen from a mind map come first; then the rest of "Learn now".
        if list.is_empty() && !self.focus.is_empty() {
            self.focus.clear();
            self.refresh_run();
            list = waiting(self);
        }
        // The next waiting card after this one in the run's order.
        let pick = match after.and_then(|a| self.run_order.iter().position(|x| *x == a)) {
            Some(p) => self.run_order[p + 1..].iter().chain(self.run_order[..p].iter()).copied().find(|id| list.contains(id)),
            None => list.iter().copied().find(|id| Some(*id) != after),
        }
        .or_else(|| list.first().copied());
        match pick {
            Some(id) => {
                self.open_card(id);
                true
            }
            None => {
                self.viewer = None;
                false
            }
        }
    }

    // ------------------------------------------------------------- main views

    /// Above the main area: circles, mind map or card list; and import / export.
    fn view_strip(&mut self, ui: &mut egui::Ui, strip: Rect) {
        ui.painter().rect_filled(strip, 0.0, Color32::from_rgb(250, 250, 253));
        ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, Color32::from_rgb(226, 230, 238)));
        let current = if self.map_view.is_some() { 1 } else if self.list_view.is_some() { 2 } else { 0 };
        let seg_w = 330.0;
        let seg = Rect::from_center_size(strip.center(), vec2(seg_w, 30.0));
        let p = ui.painter();
        p.rect_filled(seg, 9.0, Color32::from_rgb(232, 236, 244));
        let mut pick = None;
        for (i, (label, tip)) in [
            ("Circles", "The learning circles"),
            ("Mind map", "The set's mind map"),
            ("Card list", "Every card as a list, with a search"),
        ]
        .iter()
        .enumerate()
        {
            let r = Rect::from_min_size(seg.min + vec2(3.0 + i as f32 * (seg_w - 6.0) / 3.0, 3.0), vec2((seg_w - 6.0) / 3.0, 24.0));
            let resp = ui.interact(r, Id::new(("view_tab", i)), Sense::click()).on_hover_text(*tip);
            let on = current == i;
            let p = ui.painter();
            if on {
                p.rect_filled(r, 7.0, Color32::WHITE);
                p.rect_stroke(r, 7.0, Stroke::new(1.0, Color32::from_rgb(210, 216, 230)), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(r, 7.0, Color32::from_rgb(242, 244, 250));
            }
            // A small sign for each view.
            let ic = r.left_center() + vec2(15.0, 0.0);
            let col = if on { BLUE } else { MUTED };
            match i {
                0 => {
                    for k in 0..3 {
                        p.circle_stroke(ic, 3.0 + k as f32 * 2.5, Stroke::new(1.2, col));
                    }
                }
                1 => {
                    p.circle_filled(ic, 2.6, col);
                    for d in [vec2(-6.0, -4.0), vec2(6.0, -4.0), vec2(0.0, 6.0)] {
                        p.line_segment([ic, ic + d], Stroke::new(1.2, col));
                        p.circle_filled(ic + d, 1.8, col);
                    }
                }
                _ => {
                    for k in 0..3 {
                        let y = ic.y - 4.0 + k as f32 * 4.0;
                        p.line_segment([pos2(ic.x - 6.0, y), pos2(ic.x + 6.0, y)], Stroke::new(1.4, col));
                    }
                }
            }
            p.text(
                r.center() + vec2(10.0, 0.0),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(14.0),
                if on { INK } else { MUTED },
            );
            if resp.clicked() && !on {
                pick = Some(i);
            }
        }
        match pick {
            Some(0) => {
                self.map_view = None;
                self.list_view = None;
            }
            Some(1) => {
                self.list_view = None;
                self.open_map(MapTarget::Set);
            }
            Some(_) => {
                self.map_view = None;
                self.list_view = Some(cardlist::CardList { query: String::new(), focus: true });
            }
            None => {}
        }
        // Right: import and export.
        let right = Rect::from_min_max(pos2(seg.max.x + 10.0, strip.min.y), strip.max - vec2(12.0, 0.0));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.menu_button(RichText::new("Import / Export").color(INK), |ui| {
                ui.label(RichText::new(format!("This set: {}", short(&self.set_name(), 28))).size(12.5).color(MUTED));
                if ui
                    .button("Export as card set file (.cl)…")
                    .on_hover_text("Cards, mind maps and pictures in one file, without your learning statistics")
                    .clicked()
                {
                    ui.close();
                    self.export_set_file();
                }
                if ui
                    .button("Export as PDF to print…")
                    .on_hover_text("All questions first, then all answers from a new page, to practise on paper")
                    .clicked()
                {
                    ui.close();
                    self.export_set_pdf();
                }
                ui.separator();
                if ui.button("Import a card set file (.cl)…").on_hover_text("Adds it as a new card set").clicked() {
                    ui.close();
                    self.import_set_file();
                }
            });
        });
    }

    fn file_name_for_set(&self) -> String {
        let n: String = self
            .set_name()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let n = n.trim().to_string();
        if n.is_empty() {
            "cards".into()
        } else {
            n
        }
    }

    fn export_set_file(&mut self) {
        self.sync_current();
        let Some(set) = self.library.sets.get(self.library.current).cloned() else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export the card set")
            .set_file_name(format!("{}.{}", self.file_name_for_set(), crate::transfer::EXTENSION))
            .add_filter("Circle Learning card set", &[crate::transfer::EXTENSION])
            .save_file()
        else {
            return;
        };
        let path = path.with_extension(crate::transfer::EXTENSION);
        match crate::transfer::export_set(&set, &path) {
            Ok(n) => self.say(format!("Exported {n} cards to {}", path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())),
            Err(e) => self.say(format!("Could not export: {e}")),
        }
    }

    fn export_set_pdf(&mut self) {
        self.sync_current();
        let Some(set) = self.library.sets.get(self.library.current).cloned() else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export the card set as PDF")
            .set_file_name(format!("{}.pdf", self.file_name_for_set()))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let path = path.with_extension("pdf");
        match crate::pdf::export_pdf(&set, &path) {
            Ok(n) => self.say(format!("PDF with {n} cards saved: questions first, then the answers")),
            Err(e) => self.say(format!("Could not make the PDF: {e}")),
        }
    }

    fn import_set_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import a card set")
            .add_filter("Circle Learning card set", &[crate::transfer::EXTENSION])
            .pick_file()
        else {
            return;
        };
        match crate::transfer::import_set(&path) {
            Ok(mut set) => {
                let base = set.name.clone();
                let mut k = 1;
                while self.library.sets.iter().any(|s| s.name == set.name) {
                    k += 1;
                    set.name = format!("{base} ({k})");
                }
                let n = set.store.cards.len();
                let name = set.name.clone();
                self.sync_current();
                self.library.sets.push(set);
                self.dirty = true;
                self.switch_set(self.library.sets.len() - 1);
                self.say(format!("Imported \"{name}\" with {n} cards as a new card set"));
            }
            Err(e) => self.say(format!("Could not import: {e}")),
        }
    }

    // ------------------------------------------------------------------ top bar

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let t = now();
        ui.set_min_height(40.0);
        let full = ui.available_rect_before_wrap();
        let full = Rect::from_min_size(full.min, vec2(full.width(), 40.0));

        // Left: the app's name, and when the last learning session was.
        let session_line = match (self.session_end, self.store.last_session) {
            (Some(_), Some(start)) => format!("Learning since {}", when_text(start, t)),
            (Some(_), None) => "Learning now".to_string(),
            (None, Some(start)) => format!("Last session: {}", when_text(start, t)),
            (None, None) => "No learning session yet".to_string(),
        };
        let left = ui
            .scope_builder(UiBuilder::new().max_rect(full).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                if self.logo.is_none() {
                    self.logo = logo_texture(ui.ctx());
                }
                match &self.logo {
                    Some(tex) => {
                        ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        for (i, st) in [Stage::HalfYear, Stage::Week, Stage::Min10, Stage::Learning].iter().enumerate() {
                            ui.painter().circle_filled(r.center(), 14.0 - i as f32 * 3.5, stage_color(*st));
                        }
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new("Learning Circles").size(18.0).strong().color(INK));
                    ui.label(RichText::new(&session_line).size(11.5).color(MUTED))
                        .on_hover_text("The program remembers your last learning session");
                });
            })
            .response
            .rect;

        // Right: the learning clock.
        let right = ui
            .scope_builder(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)), |ui| {
                ui.add_space(2.0);
                let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                let resp = resp.on_hover_text("Settings: learning time, connect an AI model");
                if resp.hovered() || self.settings_open {
                    ui.painter().circle_filled(r.center(), 16.0, Color32::from_rgb(232, 236, 245));
                }
                draw_gear(ui.painter(), r.center(), if resp.hovered() || self.settings_open { INK } else { MUTED });
                if resp.clicked() {
                    self.settings_open = !self.settings_open;
                }
                let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                let resp = resp.on_hover_text("Statistics: every card with its answers and how long they took");
                if resp.hovered() || self.stats.open {
                    ui.painter().circle_filled(r.center(), 16.0, Color32::from_rgb(232, 236, 245));
                }
                stats::draw_chart_icon(ui.painter(), r.center(), if resp.hovered() || self.stats.open { INK } else { MUTED });
                if resp.clicked() {
                    self.stats.open = !self.stats.open;
                }
                ui.add_space(6.0);
                let nd = egui::Button::new(RichText::new("Next day  »").size(13.5).color(INK))
                    .fill(Color32::from_rgb(238, 241, 248))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(214, 220, 232)))
                    .min_size(vec2(0.0, 28.0));
                if ui
                    .add(nd)
                    .on_hover_text(
                        "Go on to the next day: the answers of this session move into their circles, the cards waiting a day \
                         are due now, and the cards waiting a week wait one day less (so what you learned on a Monday comes back \
                         the next Monday).",
                    )
                    .clicked()
                {
                    self.next_day();
                }
                ui.add_space(4.0);
                let due = self.due_count(t);
                if due > 0 {
                    ui.label(RichText::new(format!("🔔 {due} to repeat")).color(RED).strong());
                } else {
                    ui.label(RichText::new("Nothing due").color(MUTED));
                }
                ui.add_space(8.0);
                if self.session_end.is_some() {
                    let b = egui::Button::new(RichText::new("■  End learning").size(15.0).color(Color32::WHITE).strong())
                        .fill(Color32::from_rgb(232, 120, 40))
                        .min_size(vec2(150.0, 32.0));
                    if ui.add(b).on_hover_text("Stop now and take a 10-minute break").clicked() {
                        self.end_learning();
                    }
                    let exam = self.exam_on();
                    let waiting = self
                        .store
                        .cards
                        .iter()
                        .filter(|c| (c.stage == Stage::Learning && c.pending.is_none()) || c.is_due(t))
                        .filter(|c| !exam || c.kind == Kind::Choice)
                        .count();
                    let lb = egui::Button::new(RichText::new(format!("▶  Learn · {waiting}")).size(15.0).color(Color32::WHITE).strong())
                        .fill(BLUE)
                        .min_size(vec2(110.0, 32.0));
                    if ui
                        .add_enabled(self.viewer.is_none() || !self.review, lb)
                        .on_hover_text("Go through all the cards in \"Learn now\", one after the other")
                        .clicked()
                    {
                        self.learn_now();
                    }
                } else {
                    let start = if self.exam_on() { "▶  Start practice exam" } else { "▶  Start learning" };
                    let b = egui::Button::new(RichText::new(start).size(15.0).color(Color32::WHITE).strong())
                        .fill(BLUE)
                        .min_size(vec2(150.0, 32.0));
                    if ui.add(b).on_hover_text("Starts the clock and gathers every card that is due to be repeated. When you end learning, a 10-minute break follows.").clicked() {
                        self.start_learning();
                    }
                }
                let total = self.run_total.unwrap_or(self.store.session_minutes as f64 * 60.0);
                let (remaining, frac) = match self.session_end {
                    Some(end) => {
                        let r = (end - t).max(0.0);
                        (r, (r / total.max(1.0)) as f32)
                    }
                    None => (total, 1.0),
                };
                let mins = (remaining / 60.0).floor() as i64;
                let secs = (remaining % 60.0).floor() as i64;
                let color = if self.session_end.is_some() { BLUE } else { MUTED };
                ui.label(RichText::new(format!("{mins:02}:{secs:02}")).font(FontId::monospace(24.0)).color(color));
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                draw_clock(ui.painter(), rect.center(), 17.0, frac, self.session_end.is_some());
            })
            .response
            .rect;

        // Centre: the open card set and the archive button.
        let width = (right.min.x - left.max.x - 16.0).clamp(300.0, 440.0);
        let mid_x = (left.max.x + right.min.x) / 2.0;
        let x = mid_x.clamp(left.max.x + width / 2.0 + 8.0, (right.min.x - width / 2.0 - 8.0).max(left.max.x + width / 2.0 + 8.0));
        let mid = Rect::from_center_size(pos2(x, full.center().y), vec2(width, 36.0));
        ui.scope_builder(UiBuilder::new().max_rect(mid).layout(Layout::left_to_right(Align::Center)), |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(243, 245, 250))
                .stroke(Stroke::new(1.0, Color32::from_rgb(220, 224, 234)))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.set_width(width - 22.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Set:").color(MUTED));
                        ui.label(RichText::new(short(&self.set_name(), if width < 380.0 { 12 } else { 18 })).strong().color(INK))
                            .on_hover_text("The card set you are learning now");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .button(RichText::new("🗄 Archive").strong())
                                .on_hover_text("All your card sets: open, add, rename")
                                .clicked()
                            {
                                self.archive_open = !self.archive_open;
                            }
                        });
                    });
                });
        });
        ui.allocate_rect(full, Sense::hover());
    }

    // ------------------------------------------------------------------ the archive

    fn archive_window(&mut self, ctx: &egui::Context) {
        if !self.archive_open {
            return;
        }
        self.sync_current();
        let mut open = true;
        let mut switch_to = None;
        let mut delete = None;
        let mut add = false;
        let mut rename_done = None;
        let mut import = false;
        let mut export = false;
        let backups = model::backup_names();
        egui::Window::new(RichText::new("🗄  Archive: your card sets").size(17.0).strong())
            .id(Id::new("archive"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 70.0])
            .fixed_size([520.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    egui::Grid::new("sets").num_columns(4).spacing(vec2(12.0, 8.0)).striped(true).show(ui, |ui| {
                        for (i, set) in self.library.sets.iter().enumerate() {
                            let current = i == self.library.current;
                            match &mut self.rename {
                                Some((ri, text)) if *ri == i => {
                                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(170.0));
                                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                        rename_done = Some(true);
                                    }
                                }
                                _ => {
                                    let mut name = RichText::new(short(&set.name, 24)).size(15.0);
                                    if current {
                                        name = name.strong().color(BLUE);
                                    }
                                    ui.label(name);
                                }
                            }
                            let n = set.store.cards.len();
                            let p = set.store.progress();
                            ui.label(RichText::new(format!("{n} cards · {:.0}% learned", p * 100.0)).size(12.5).color(MUTED));
                            if current {
                                ui.label(RichText::new("open now").size(12.5).color(BLUE));
                            } else if ui.button("Open").clicked() {
                                switch_to = Some(i);
                            }
                            ui.horizontal(|ui| {
                                if self.rename.as_ref().is_some_and(|(ri, _)| *ri == i) {
                                    if ui.small_button("✔ Save name").clicked() {
                                        rename_done = Some(true);
                                    }
                                } else if ui.small_button("✏ Rename").clicked() {
                                    rename_done = Some(false);
                                    delete = None;
                                    self.confirm_delete_set = None;
                                    // Start renaming after the loop.
                                    ui.memory_mut(|m| m.data.insert_temp(Id::new("rename_start"), i));
                                }
                                if self.library.sets.len() > 1 {
                                    if self.confirm_delete_set == Some(i) {
                                        if ui.add(egui::Button::new(RichText::new("Really delete?").color(Color32::WHITE)).fill(RED).small()).clicked() {
                                            delete = Some(i);
                                        }
                                    } else if ui.small_button("🗑").on_hover_text("Delete this set").clicked() {
                                        self.confirm_delete_set = Some(i);
                                    }
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.new_set_name)
                            .hint_text("Name of a new card set")
                            .desired_width(300.0),
                    );
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let b = egui::Button::new(RichText::new("+ Add set").color(Color32::WHITE).strong()).fill(GREEN);
                    if ui.add_enabled(!self.new_set_name.trim().is_empty(), b).clicked() || enter {
                        add = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Import a card set file (.cl)…").on_hover_text("Adds it as a new card set").clicked() {
                        import = true;
                    }
                    if ui.button("Export the open set…").on_hover_text("As a card set file (.cl), without your learning statistics").clicked() {
                        export = true;
                    }
                });
                ui.add_space(4.0);
                let last = backups.last().map(|n| backup_label(n)).unwrap_or_else(|| "none yet".into());
                ui.label(
                    RichText::new(format!(
                        "All sets are kept in one database. Each time you close the program a copy is saved \
                         (the last {} copies are kept; {} so far, newest: {}).",
                        model::BACKUPS_KEPT,
                        backups.len(),
                        last
                    ))
                    .size(12.0)
                    .color(MUTED),
                );
            });

        if import {
            self.import_set_file();
        }
        if export {
            self.export_set_file();
        }
        if let Some(i) = ctx.memory_mut(|m| m.data.remove_temp::<usize>(Id::new("rename_start"))) {
            if let Some(set) = self.library.sets.get(i) {
                self.rename = Some((i, set.name.clone()));
            }
        }
        if rename_done == Some(true) {
            if let Some((i, text)) = self.rename.take() {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    if let Some(set) = self.library.sets.get_mut(i) {
                        set.name = name;
                        self.dirty = true;
                    }
                }
            }
        }
        if add {
            let name = self.new_set_name.trim().to_string();
            if !name.is_empty() {
                self.library.sets.push(CardSet {
                    name,
                    created: now(),
                    store: Store { session_minutes: self.store.session_minutes, session_v2: true, ..Default::default() },
                });
                self.new_set_name.clear();
                let i = self.library.sets.len() - 1;
                self.switch_set(i);
            }
        }
        if let Some(i) = delete {
            if self.library.sets.len() > 1 && i < self.library.sets.len() {
                let name = self.library.sets[i].name.clone();
                self.sync_current();
                self.library.sets.remove(i);
                let cur = if self.library.current == i {
                    0
                } else if self.library.current > i {
                    self.library.current - 1
                } else {
                    self.library.current
                };
                self.library.current = cur;
                self.store = self.library.sets[cur].store.clone();
                self.viewer = None;
                self.editor = None;
                self.selected.clear();
                self.confirm_delete_set = None;
                self.dirty = true;
                self.say(format!("Card set \"{name}\" deleted"));
            }
        }
        if let Some(i) = switch_to {
            self.switch_set(i);
        }
        if !open {
            self.archive_open = false;
            self.rename = None;
            self.confirm_delete_set = None;
        }
    }

    // ------------------------------------------------------------------ the stack

    fn stack(&mut self, ui: &mut egui::Ui) {
        let t = now();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Your cards").size(17.0).strong().color(INK));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = egui::Button::new(RichText::new("+ New card").color(Color32::WHITE).strong()).fill(GREEN);
                if ui.add(b).clicked() {
                    self.editor = Some(Editor::blank());
                }
            });
        });

        // Progress bar.
        let p = self.store.progress();
        ui.add_space(4.0);
        {
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(bar, 7.0, Color32::from_rgb(226, 230, 238));
            if p > 0.0 {
                let w = (bar.width() * p).max(14.0);
                painter.rect_filled(Rect::from_min_size(bar.min, vec2(w, bar.height())), 7.0, GREEN);
            }
            let txt = format!("{:.0}% learned", p * 100.0);
            painter.text(bar.center(), Align2::CENTER_CENTER, txt, FontId::proportional(13.5), if p > 0.45 { Color32::WHITE } else { INK });
        }
        let total = self.store.cards.len();
        let learned = self.store.cards.iter().filter(|c| c.stage.fully_learned()).count();
        let new = self.store.cards.iter().filter(|c| c.stage == Stage::New).count();
        ui.label(RichText::new(format!("{total} cards · {new} new · {learned} fully learned")).size(12.5).color(MUTED));

        ui.separator();

        let mut cards: Vec<Card> = self.store.cards.clone();
        cards.sort_by_key(|c| c.number);
        let (done, todo): (Vec<Card>, Vec<Card>) = cards.into_iter().partition(|c| c.is_done(t));
        let mut open: Option<u32> = None;
        let mut drag: Option<u32> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (name, list, empty) in [
                ("To learn", &todo, "Nothing left to learn right now."),
                ("Done", &done, "Cards you have answered show up here."),
            ] {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).size(13.5).strong().color(INK));
                    ui.label(RichText::new(list.len().to_string()).size(12.5).color(MUTED));
                    if name == "To learn" {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let due: BTreeSet<u32> = list.iter().filter(|c| c.is_due(t)).map(|c| c.id).collect();
                            if ui
                                .add_enabled(!due.is_empty(), egui::Button::new("Select due").small())
                                .on_hover_text("Select every card that is due to be repeated")
                                .clicked()
                            {
                                self.selected = due;
                            }
                            let new: BTreeSet<u32> = list.iter().filter(|c| c.stage == Stage::New).map(|c| c.id).collect();
                            if ui
                                .add_enabled(!new.is_empty(), egui::Button::new("Select new").small())
                                .on_hover_text("Select all new cards, then drag one of them into a circle to move them all")
                                .clicked()
                            {
                                self.selected = new;
                            }
                        });
                    }
                });
                if name == "To learn" && !self.selected.is_empty() {
                    let n = self.selected.len();
                    egui::Frame::new()
                        .fill(tint(Stage::Learning, 0.10))
                        .corner_radius(7.0)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let what = if n == 1 { "1 card".to_string() } else { format!("{n} cards") };
                                ui.label(RichText::new(format!("{what} selected")).size(12.5).strong().color(INK));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Clear").clicked() {
                                        self.selected.clear();
                                    }
                                    if ui.add(egui::Button::new(RichText::new("Learn now").color(Color32::WHITE)).small().fill(BLUE)).clicked() {
                                        let ids: Vec<u32> = self.selected.iter().copied().collect();
                                        self.move_cards(&ids, Zone::Stage(Stage::Learning));
                                        self.selected.clear();
                                    }
                                });
                            });
                            ui.label(RichText::new("Drag one of them into a circle to move them all.").size(12.0).color(MUTED));
                        });
                }
                if list.is_empty() {
                    ui.label(RichText::new(empty).size(12.5).color(MUTED));
                }
                for c in list.iter() {
                    let (o, d) = self.stack_row(ui, c, t);
                    if o {
                        open = Some(c.id);
                    }
                    if d {
                        drag = Some(c.id);
                    }
                }
                ui.add_space(8.0);
            }
            ui.add_space(24.0);
        });

        if let Some(id) = drag {
            self.begin_drag(id);
        }
        if let Some(id) = open {
            self.open_card(id);
        }
    }

    /// One line of the stack. Returns (clicked, drag started).
    fn stack_row(&mut self, ui: &mut egui::Ui, c: &Card, t: f64) -> (bool, bool) {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click_and_drag());
        let resp = resp.on_hover_text(format!("{}\nClick to study · drag into a circle · right-click for more", c.kind.label()));
        let mut act = None;
        resp.context_menu(|ui| card_menu(ui, c, &mut act));
        if let Some(a) = act {
            self.card_act(a);
        }
        let sel = self.selected.contains(&c.id);
        let being_dragged = self.dragging.as_ref().is_some_and(|d| d.contains(&c.id));
        let p = ui.painter();
        let fill = if being_dragged || sel {
            tint(Stage::Learning, 0.11)
        } else if resp.hovered() {
            Color32::from_rgb(236, 238, 245)
        } else {
            Color32::WHITE
        };
        let body = rect.shrink2(vec2(0.0, 2.0));
        p.rect_filled(body, 7.0, fill);
        p.rect_filled(
            Rect::from_min_size(body.min, vec2(5.0, body.height())),
            CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 },
            stage_color(c.stage),
        );
        let chip = Rect::from_center_size(pos2(body.min.x + 58.0, body.center().y), vec2(40.0, 26.0));
        draw_chip(p, chip, c, t, false, false, ui.input(|i| i.time));
        let (status, scol) = status_text(c, t);
        let sg = p.layout_no_wrap(status, FontId::proportional(11.5), scol);
        let status_x = body.max.x - 8.0 - sg.size().x;
        p.galley(pos2(status_x, body.center().y - sg.size().y / 2.0), sg, scol);
        // Title, cut to the room left before the status, plus a small type mark.
        let title_x = body.min.x + 86.0;
        let mark_w = if c.kind == Kind::Basic { 0.0 } else { 18.0 };
        let room = (status_x - title_x - 8.0 - mark_w).max(20.0);
        let mut n = c.title.chars().count();
        let mut tg = p.layout_no_wrap(c.title.clone(), FontId::proportional(14.0), INK);
        while tg.size().x > room && n > 1 {
            n -= 1;
            tg = p.layout_no_wrap(short(&c.title, n), FontId::proportional(14.0), INK);
        }
        let tw = tg.size().x;
        p.galley(pos2(title_x, body.center().y - tg.size().y / 2.0), tg, INK);
        let m = pos2(title_x + tw + 10.0, body.center().y);
        match c.kind {
            Kind::Basic => {}
            Kind::Choice => {
                let b = Rect::from_center_size(m, vec2(10.0, 10.0));
                p.rect_stroke(b, 2.0, Stroke::new(1.2, MUTED), StrokeKind::Inside);
                p.line_segment([b.min + vec2(2.0, 5.0), b.min + vec2(4.5, 7.5)], Stroke::new(1.3, MUTED));
                p.line_segment([b.min + vec2(4.5, 7.5), b.min + vec2(8.5, 2.0)], Stroke::new(1.3, MUTED));
            }
            Kind::Match => {
                p.circle_filled(m + vec2(-5.0, -3.0), 2.2, MUTED);
                p.circle_filled(m + vec2(5.0, 3.0), 2.2, MUTED);
                p.line_segment([m + vec2(-5.0, -3.0), m + vec2(5.0, 3.0)], Stroke::new(1.2, MUTED));
            }
        }
        let mut ticked = sel;
        let cb = Rect::from_center_size(pos2(body.min.x + 20.0, body.center().y), vec2(18.0, 18.0));
        if ui.put(cb, egui::Checkbox::without_text(&mut ticked)).changed() {
            if ticked {
                self.selected.insert(c.id);
            } else {
                self.selected.remove(&c.id);
            }
        }
        if resp.drag_started() {
            (false, true)
        } else {
            (resp.clicked(), false)
        }
    }

    fn begin_drag(&mut self, id: u32) {
        if self.selected.contains(&id) {
            self.dragging = Some(self.selected.iter().copied().collect());
        } else {
            self.dragging = Some(vec![id]);
        }
    }

    // ------------------------------------------------------------------ the circles

    fn circles(&mut self, ui: &mut egui::Ui) {
        let t = now();
        let time = ui.input(|i| i.time);
        let full = ui.max_rect();
        let area = Rect::from_min_max(full.min + vec2(10.0, 8.0), full.max - vec2(10.0, 34.0));
        let rmax = (area.width().min(area.height()) / 2.0 - 4.0).max(150.0);
        let center = area.center();
        let radii = [rmax * 0.34, rmax * 0.474, rmax * 0.606, rmax * 0.738, rmax * 0.869, rmax];
        self.circle = Some((center, radii));
        self.learned_rect = Rect::from_min_size(pos2(area.max.x - 170.0, area.max.y - 130.0), vec2(170.0, 130.0));

        let hover_zone = if self.dragging.is_some() {
            ui.ctx().pointer_latest_pos().and_then(|p| self.zone_at(p))
        } else {
            None
        };

        let painter = ui.painter().clone();
        // Rings, from the outside in.
        let rings = [Stage::HalfYear, Stage::Month, Stage::Week, Stage::Day, Stage::Min10, Stage::Learning];
        for (i, s) in rings.iter().enumerate() {
            let r = radii[5 - i];
            let hot = hover_zone == Some(Zone::Stage(*s));
            let amount = if hot { 0.34 } else if *s == Stage::Learning { 0.16 } else { 0.11 };
            painter.circle_filled(center, r, tint(*s, amount));
            painter.circle_stroke(
                center,
                r,
                Stroke::new(if hot { 3.0 } else { 1.5 }, mix(stage_color(*s), Color32::WHITE, if hot { 0.0 } else { 0.35 })),
            );
        }

        // Cards per stage.
        let mut by: HashMap<Stage, Vec<Card>> = HashMap::new();
        for c in &self.store.cards {
            by.entry(c.stage).or_default().push(c.clone());
        }
        for v in by.values_mut() {
            v.sort_by(|a, b| a.due.total_cmp(&b.due).then(a.number.cmp(&b.number)));
        }
        let empty = Vec::new();
        let mut placed: Vec<(Rect, Option<Card>, usize)> = Vec::new();
        let mut labels: Vec<(Rect, Stage)> = Vec::new();

        // Waiting rings.
        for (k, s) in WAITING.iter().enumerate() {
            let (ri, ro) = (radii[k], radii[k + 1]);
            let mid = (ri + ro) / 2.0;
            let list = by.get(s).unwrap_or(&empty);
            let label = format!("{} · {}", s.label(), list.len());
            let galley = painter.layout_no_wrap(label, FontId::proportional(13.0), dark(*s));
            let lw = galley.size().x;
            let lr = Rect::from_center_size(pos2(center.x, center.y - mid), galley.size() + vec2(14.0, 6.0));
            painter.rect_filled(lr, 9.0, Color32::from_white_alpha(225));
            painter.galley(lr.center() - galley.size() / 2.0, galley, dark(*s));
            labels.push((lr, *s));
            let slots = ring_slots(center, ri, ro, lw + 30.0);
            place_spread(&mut placed, &slots, list);
        }

        // Centre: Learn now (top half) and the cards answered in this session (bottom half).
        let r0 = radii[0];
        let (answered, learning): (Vec<Card>, Vec<Card>) =
            by.get(&Stage::Learning).unwrap_or(&empty).iter().cloned().partition(|c| c.pending.is_some());
        let label_y = center.y - r0 + 20.0;
        painter.text(
            pos2(center.x, label_y),
            Align2::CENTER_CENTER,
            format!("Learn now · {}", learning.len()),
            FontId::proportional(15.0),
            dark(Stage::Learning),
        );
        let slots = disc_slots(center, r0, label_y + 12.0, center.y - 2.0);
        place(&mut placed, &slots, &learning);
        let half = (r0 * r0 - 4.0).sqrt() - 6.0;
        for s in Shape::dashed_line(
            &[pos2(center.x - half, center.y + 2.0), pos2(center.x + half, center.y + 2.0)],
            Stroke::new(1.2, mix(BLUE, Color32::WHITE, 0.35)),
            6.0,
            4.0,
        ) {
            painter.add(s);
        }
        painter.text(
            pos2(center.x, center.y + 15.0),
            Align2::CENTER_CENTER,
            format!("Answered · {}", answered.len()),
            FontId::proportional(13.0),
            mix(dark(Stage::Learning), Color32::WHITE, 0.2),
        );
        let slots = disc_slots(center, r0, center.y + 26.0, center.y + r0);
        place(&mut placed, &slots, &answered);
        if learning.is_empty() {
            let msg = if answered.is_empty() { "Drag cards here\nto learn them now" } else { "All answered!\nEnd learning to move them on" };
            painter.text(center - vec2(0.0, r0 * 0.38), Align2::CENTER_CENTER, msg, FontId::proportional(12.5), MUTED);
        } else if answered.is_empty() {
            painter.text(center + vec2(0.0, r0 * 0.5), Align2::CENTER_CENTER, "Cards you answer\nwait here", FontId::proportional(12.0), mix(MUTED, Color32::WHITE, 0.25));
        }
        // Double-click the centre to open the mind map (cards on top still take their clicks).
        let disc = ui.interact(Rect::from_center_size(center, vec2(r0 * 2.0, r0 * 2.0)), Id::new("centre_disc"), Sense::click());
        if disc.double_clicked() && disc.interact_pointer_pos().is_some_and(|p| p.distance(center) <= r0) {
            self.open_map(MapTarget::Set);
        }

        // Learned box.
        let lb = self.learned_rect;
        let hot = hover_zone == Some(Zone::Stage(Stage::Learned));
        painter.rect_filled(lb, 12.0, tint(Stage::Learned, if hot { 0.30 } else { 0.10 }));
        painter.rect_stroke(
            lb,
            12.0,
            Stroke::new(if hot { 3.0 } else { 1.5 }, mix(GREEN, Color32::WHITE, if hot { 0.0 } else { 0.35 })),
            StrokeKind::Inside,
        );
        let learned = by.get(&Stage::Learned).unwrap_or(&empty);
        painter.text(
            pos2(lb.center().x, lb.min.y + 16.0),
            Align2::CENTER_CENTER,
            format!("✔ Learned · {}", learned.len()),
            FontId::proportional(14.5),
            dark(Stage::Learned),
        );
        let mut slots = Vec::new();
        let sx = CHIP.x + 6.0;
        let sy = CHIP.y + 6.0;
        let cols = ((lb.width() - 12.0) / sx).floor() as usize;
        let rows = ((lb.height() - 36.0) / sy).floor() as usize;
        for r in 0..rows {
            for c in 0..cols {
                let x0 = lb.center().x - (cols as f32 * sx) / 2.0 + sx / 2.0 + c as f32 * sx;
                slots.push(pos2(x0, lb.min.y + 36.0 + sy / 2.0 + r as f32 * sy));
            }
        }
        place(&mut placed, &slots, learned);

        // Legend: the 5-step schedule.
        self.legend(ui, area.min + vec2(4.0, 2.0));

        // Ring labels explain the step on hover.
        for (r, s) in labels {
            ui.interact(r, Id::new(("ring_label", s.label())), Sense::hover())
                .on_hover_text(format!("{} ({})\n{}", s.label(), s.duration(), s.tip()));
        }

        // Draw chips and handle clicks / drags.
        let mut open = None;
        let mut drag = None;
        let mut act = None;
        for (rect, card, more) in &placed {
            match card {
                Some(c) => {
                    let resp = ui
                        .interact(*rect, Id::new(("chip", c.id)), Sense::click_and_drag())
                        .on_hover_text(chip_tip(c, t));
                    resp.context_menu(|ui| card_menu(ui, c, &mut act));
                    let dragged = self.dragging.as_ref().is_some_and(|d| d.contains(&c.id));
                    if !dragged {
                        draw_chip(&painter, *rect, c, t, self.selected.contains(&c.id), resp.hovered(), time);
                    } else {
                        painter.rect_stroke(*rect, 4.0, Stroke::new(1.0, MUTED), StrokeKind::Inside);
                    }
                    if resp.drag_started() {
                        drag = Some(c.id);
                    } else if resp.clicked() {
                        open = Some(c.id);
                    }
                }
                None => {
                    painter.circle_filled(rect.center(), 14.0, Color32::from_white_alpha(230));
                    painter.text(rect.center(), Align2::CENTER_CENTER, format!("+{more}"), FontId::proportional(12.0), INK);
                }
            }
        }
        if let Some(id) = drag {
            self.begin_drag(id);
        }
        if let Some(id) = open {
            self.open_card(id);
        }
        if let Some(a) = act {
            self.card_act(a);
        }
        if self.map_view.is_some() {
            return;
        }

        // Hint and messages under the circles.
        let hint_pos = pos2(full.center().x, full.max.y - 16.0);
        let msg = match &self.toast {
            Some((m, until)) if *until > t => Some(m.clone()),
            _ => None,
        };
        match msg {
            Some(m) => {
                let g = painter.layout_no_wrap(m, FontId::proportional(14.0), Color32::WHITE);
                let r = Rect::from_center_size(hint_pos, g.size() + vec2(24.0, 10.0));
                painter.rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(40, 44, 58, 230));
                painter.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            }
            None => {
                painter.text(
                    hint_pos,
                    Align2::CENTER_CENTER,
                    "Drag cards into a circle · click a card to study it · right-click for its mind map · double-click the centre for the set's mind map",
                    FontId::proportional(13.0),
                    MUTED,
                );
            }
        }
    }

    fn legend(&mut self, ui: &mut egui::Ui, at: Pos2) {
        let p = ui.painter();
        p.text(at, Align2::LEFT_TOP, "Repeat schedule", FontId::proportional(13.0), INK);
        let stages = [
            Stage::New,
            Stage::Learning,
            Stage::Min10,
            Stage::Day,
            Stage::Week,
            Stage::Month,
            Stage::HalfYear,
            Stage::Learned,
        ];
        for (i, s) in stages.iter().enumerate() {
            let y = at.y + 26.0 + i as f32 * 21.0;
            let sw = Rect::from_min_size(pos2(at.x, y - 6.0), vec2(18.0, 12.0));
            p.rect_filled(sw, 2.0, stage_color(*s));
            p.rect_filled(sw.shrink(1.5), 1.5, PAPER);
            p.line_segment([pos2(sw.min.x + 2.5, sw.min.y + 4.5), pos2(sw.max.x - 2.5, sw.min.y + 4.5)], Stroke::new(1.0, stage_color(*s)));
            p.line_segment([pos2(sw.min.x + 2.5, sw.min.y + 8.0), pos2(sw.max.x - 2.5, sw.min.y + 8.0)], Stroke::new(0.7, RULE));
            p.text(pos2(at.x + 24.0, y), Align2::LEFT_CENTER, s.label(), FontId::proportional(12.5), INK);
            if !s.duration().is_empty() {
                p.text(pos2(at.x + 92.0, y), Align2::LEFT_CENTER, s.duration(), FontId::proportional(11.5), MUTED);
            }
            let r = Rect::from_min_size(pos2(at.x, y - 9.0), vec2(150.0, 18.0));
            ui.interact(r, Id::new(("legend", i)), Sense::hover()).on_hover_text(s.tip());
        }
    }

    fn zone_at(&self, p: Pos2) -> Option<Zone> {
        if self.learned_rect.contains(p) {
            return Some(Zone::Stage(Stage::Learned));
        }
        if self.stack_rect.contains(p) {
            return Some(Zone::Stack);
        }
        let (c, radii) = self.circle?;
        let d = p.distance(c);
        let stages = [Stage::Learning, Stage::Min10, Stage::Day, Stage::Week, Stage::Month, Stage::HalfYear];
        for (i, r) in radii.iter().enumerate() {
            if d <= *r {
                return Some(Zone::Stage(stages[i]));
            }
        }
        None
    }

    fn drag_overlay(&mut self, ctx: &egui::Context) {
        let Some(ids) = self.dragging.clone() else { return };
        let pointer = ctx.pointer_latest_pos();
        let released = ctx.input(|i| i.pointer.any_released() || !i.pointer.any_down());
        let over_node = if self.map_view.is_some() {
            pointer.and_then(|p| self.map_drop.iter().rev().find(|(_, r)| r.contains(p)).map(|(n, _)| *n))
        } else {
            None
        };
        if released {
            if let Some(node) = over_node {
                self.attach_cards(node, &ids);
                self.dragging = None;
                return;
            }
            if let Some(zone) = pointer.and_then(|p| self.zone_at(p)) {
                self.move_cards(&ids, zone);
                if ids.len() > 1 {
                    self.selected.clear();
                }
            }
            self.dragging = None;
            return;
        }
        let Some(p) = pointer else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("drag_layer")));
        let t = now();
        let time = ctx.input(|i| i.time);
        for (i, id) in ids.iter().enumerate().take(6).rev() {
            if let Some(c) = self.store.get(*id) {
                let r = Rect::from_center_size(p + vec2(i as f32 * 6.0, i as f32 * 5.0), CHIP * 1.1);
                draw_chip(&painter, r, c, t, false, true, time);
            }
        }
        if ids.len() > 1 {
            painter.circle_filled(p + vec2(28.0, -20.0), 11.0, RED);
            painter.text(p + vec2(28.0, -20.0), Align2::CENTER_CENTER, ids.len().to_string(), FontId::proportional(12.0), Color32::WHITE);
        }
        let label = match self.zone_at(p) {
            _ if over_node.is_some() => "Attach to this headline".to_string(),
            Some(Zone::Stage(Stage::Learning)) => "Learn now".to_string(),
            Some(Zone::Stage(Stage::Learned)) => "Learned".to_string(),
            Some(Zone::Stage(s)) => format!("Repeat in {}", s.label()),
            Some(Zone::Stack) => "Back to the stack (new)".to_string(),
            None => String::new(),
        };
        if !label.is_empty() {
            let g = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::WHITE);
            let r = Rect::from_min_size(p + vec2(30.0, 18.0), g.size() + vec2(14.0, 6.0));
            painter.rect_filled(r, 6.0, Color32::from_rgba_unmultiplied(40, 44, 58, 235));
            painter.galley(r.min + vec2(7.0, 3.0), g, Color32::WHITE);
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    }

    // ------------------------------------------------------------------ viewer

    fn viewer_window(&mut self, ctx: &egui::Context) {
        let Some(mut v) = self.viewer.take() else { return };
        let Some(card) = self.store.get(v.id).cloned() else { return };
        if v.picked.len() != card.choices.len() || v.links.len() != card.pairs.len() {
            v = Viewer::new(&card);
        }
        let pic = card.image.clone().and_then(|n| self.picture(ctx, &n));
        let t = now();
        if self.session_end.is_some() && card.stage == Stage::Learning && !self.run_order.contains(&card.id) {
            self.refresh_run();
        }
        let mut action = ViewerAction::None;
        let mut open = true;
        let review = self.review;
        let mut size = card.size;

        // A practice exam question: no flipping, no answers until the run is over.
        let exam_on = self.exam_on();
        let exam_q = exam_on
            && card.kind == Kind::Choice
            && card.stage == Stage::Learning
            && card.pending.is_none()
            && self.session_end.is_some();
        v.exam = exam_q;
        if exam_q {
            v.flipped = false;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            action = if exam_q { ViewerAction::Submit } else { ViewerAction::Flip };
        }

        // Every word must be on the card: smaller text (not below 12 pt) first,
        // then a bigger card (up to double width and double height).
        if v.flipped != v.was_flipped || v.fit.is_none() || v.fit_for != (card.size, ctx.screen_rect().size()) {
            v.fit = Some(plan_card(ctx, &card, &v, pic.is_some()));
            v.fit_for = (card.size, ctx.screen_rect().size());
            v.was_flipped = v.flipped;
        }
        let fit = v.fit.unwrap_or_else(|| plan_card(ctx, &card, &v, pic.is_some()));
        let card_h = fit.card_h;
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, Id::new(("viewer", fit.size))));
        // While learning: "Card 3 of 20" and the time left, in the card's header.
        let left = self.session_end.map(|e| (e - t).max(0.0));
        // Where this card is in the run: (position, how many, answered, how many answered).
        let count = match left {
            Some(_) if card.stage == Stage::Learning => self.run_order.iter().position(|x| *x == card.id).map(|p| {
                let done = self.run_order.iter().filter(|id| self.store.get(**id).is_some_and(|c| c.pending.is_some())).count();
                let n = self.run_order.len();
                let answered = card.pending.is_some();
                // A practice exam counts the questions answered so far (its order is shuffled).
                let k = if exam_on { (if answered { done } else { done + 1 }).clamp(1, n.max(1)) } else { p + 1 };
                (k, n, answered, done)
            }),
            _ => None,
        };
        // Back and forth through the run (not in a practice exam).
        let nav = match count {
            Some((k, n, _, _)) if !exam_on => Some((
                if k > 1 { self.run_order.get(k - 2).copied() } else { None },
                if k < n { self.run_order.get(k).copied() } else { None },
            )),
            _ => None,
        };
        if let Some((prev, next)) = nav {
            let (l, r) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            if let Some(id) = prev.filter(|_| l) {
                action = ViewerAction::Go(id);
            }
            if let Some(id) = next.filter(|_| r) {
                action = ViewerAction::Go(id);
            }
        }
        let header = {
            use egui::text::{LayoutJob, TextFormat};
            let mut job = LayoutJob::default();
            let f = |size: f32, color: Color32| TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
            let sep = |job: &mut LayoutJob| job.append("   ·   ", 0.0, f(14.0, MUTED));
            match count {
                Some((k, n, answered, _)) => {
                    let word = if exam_on { "Question" } else { "Card" };
                    job.append(&format!("{word} {k} of {n}"), 0.0, f(16.0, INK));
                    if answered {
                        job.append("  (answered)", 0.0, f(13.0, MUTED));
                    }
                    sep(&mut job);
                    job.append(&format!("#{}", card.number), 0.0, f(14.0, MUTED));
                }
                None => job.append(&format!("Card #{}", card.number), 0.0, f(16.0, INK)),
            }
            if let Some(r) = left {
                sep(&mut job);
                let col = if r < 5.0 * 60.0 { Color32::from_rgb(232, 120, 40) } else { BLUE };
                job.append(&format!("{:02}:{:02} left", (r / 60.0).floor() as i64, (r % 60.0).floor() as i64), 0.0, f(15.0, col));
            }
            job
        };
        egui::Window::new(header)
            .id(Id::new(("viewer", fit.size)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([fit.win_w, 0.0])
            .show(ctx, |ui| {
                // A thin bar: how far through this round of cards.
                if let Some((_, n, _, done)) = count {
                    let done = done as f32 / n as f32;
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
                    ui.painter().rect_filled(bar, 2.5, Color32::from_rgb(226, 230, 238));
                    if done > 0.0 {
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * done, bar.height())), 2.5, BLUE);
                    }
                }
                let col = stage_color(card.stage);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 6.0, col);
                    let mut s = format!("{} · {}", card.kind.label(), card.stage.label());
                    if card.stage.is_waiting() {
                        s = format!("{} · {}", s, model::until(card.due - t));
                    }
                    if let Some(b) = card.back_to {
                        s = format!("{s} · repeat from {} ({})", b.label(), b.duration());
                    }
                    ui.label(RichText::new(s).color(MUTED));
                    if let Some(p) = &card.pending {
                        let (txt, c) = if p.right { ("answered ✔", GREEN) } else { ("answered ✖", RED) };
                        ui.label(RichText::new(txt).color(c).strong())
                            .on_hover_text("Answered in this learning session. It moves on when you end learning.");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("✔ {}   ✖ {}", card.right, card.wrong)).color(MUTED).size(12.5));
                        if fit.size > card.size {
                            ui.label(RichText::new(format!("shown {}× so all text fits", fit.size)).color(MUTED).size(12.0));
                        }
                    });
                });

                let side = if v.flipped { "BACK" } else { "FRONT" };
                let accent = if v.flipped { mix(col, Color32::BLACK, 0.1) } else { col };
                let mut result: Option<(usize, usize)> = None;
                index_card(ui, accent, &card.title, side, card_h, |ui| {
                  let max_h = if fit.scroll { fit.body } else { f32::INFINITY };
                  egui::ScrollArea::vertical().id_salt(("card_scroll", card.id)).max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                    let w = ui.available_width();
                    let grow = (card_h / 300.0).min(2.0);
                    let basic_back = v.flipped && card.kind == Kind::Basic;
                    let q = question_text(&card);
                    if basic_back {
                        ui.add(egui::Label::new(RichText::new(q).size(fit.q).color(MUTED)).wrap());
                    } else {
                        ui.add(egui::Label::new(RichText::new(q).size(fit.q).color(INK)).wrap());
                    }
                    if let Some(tex) = &pic {
                        if !basic_back {
                            ui.add_space(4.0);
                            ui.add(egui::Image::new(tex).max_size(vec2(w, fit.pic_h.max(60.0))).corner_radius(6.0));
                        }
                    }
                    ui.add_space(6.0);
                    match card.kind {
                        Kind::Basic => {
                            if v.flipped {
                                ui.add_space(6.0);
                                ui.add(egui::Label::new(RichText::new(answer_text(&card)).size(fit.a).strong().color(INK)).wrap());
                            }
                        }
                        Kind::Choice => {
                            result = Some(choice_ui(ui, &card, &mut v, fit.item));
                        }
                        Kind::Match => {
                            result = Some(match_ui(ui, &card, &mut v, fit.item));
                        }
                    }
                    if let Some(m) = card.mindmap.as_ref().filter(|m| m.has_content()) {
                        ui.add_space(8.0);
                        if !v.flipped {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(240, 236, 252))
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(w - 20.0);
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                        mindmap::map_mark(ui.painter(), r.center(), 6.0, Color32::from_rgb(110, 80, 170));
                                        ui.label(
                                            RichText::new(map_task(&card)).size(14.0).color(INK),
                                        );
                                    });
                                });
                        } else {
                            ui.label(RichText::new("The mind map — is your drawing right?").size(13.5).strong().color(Color32::from_rgb(110, 80, 170)));
                            mindmap::map_picture(ui, m, &card.title, vec2(w, fit.map_h.max(140.0).min(230.0 * grow)));
                        }
                    }
                  });
                });

                ui.add_space(8.0);
                if v.flipped {
                    if let Some((good, total)) = result {
                        let txt = match card.kind {
                            Kind::Choice => {
                                let (g, b, m) = model::score_choices(&card.choices, &v.picked);
                                format!("✔ {g} right   ✖ {b} wrong   ○ {m} missed")
                            }
                            _ => format!("{good} of {total} pairs matched right"),
                        };
                        let all = good == total;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(txt).size(15.0).strong().color(if all { GREEN } else { RED }));
                            if all {
                                ui.label(RichText::new("All correct!").color(GREEN));
                            }
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if exam_q {
                        let b = egui::Button::new(RichText::new("Submit answer  ›").size(17.0).color(Color32::WHITE).strong())
                            .fill(BLUE)
                            .min_size(vec2(ui.available_width(), 42.0));
                        if ui.add(b).on_hover_text("Space · you see your result at the end of the practice exam").clicked() {
                            action = ViewerAction::Submit;
                        }
                    } else if !v.flipped {
                        let label = match card.kind {
                            Kind::Basic => "⟳  Flip",
                            _ => "⟳  Flip and check",
                        };
                        let b = egui::Button::new(RichText::new(label).size(17.0).color(Color32::WHITE).strong())
                            .fill(BLUE)
                            .min_size(vec2(ui.available_width(), 42.0));
                        if ui.add(b).on_hover_text("Space").clicked() {
                            action = ViewerAction::Flip;
                        }
                    } else {
                        let w = (ui.available_width() - 70.0) / 2.0;
                        let ok = egui::Button::new(RichText::new("✔  Yes, I have it").size(16.0).color(Color32::WHITE).strong())
                            .fill(GREEN)
                            .min_size(vec2(w, 42.0));
                        if ui.add(ok).on_hover_text(format!("Moves to {}", next_after(&card).label())).clicked() {
                            action = ViewerAction::Grade(true);
                        }
                        let bad = egui::Button::new(RichText::new("✖  I do not").size(16.0).color(Color32::WHITE).strong())
                            .fill(RED)
                            .min_size(vec2(w, 42.0));
                        if ui.add(bad).on_hover_text("Back to \"Learn now\" to learn it again").clicked() {
                            action = ViewerAction::Grade(false);
                        }
                        if ui.add(egui::Button::new("⟳").min_size(vec2(50.0, 42.0))).on_hover_text("Flip back").clicked() {
                            action = ViewerAction::Flip;
                        }
                    }
                });
                if v.flipped {
                    let to = next_after(&card);
                    let hint = if to == Stage::Learned {
                        "Yes: the card counts as learned.".to_string()
                    } else {
                        format!("Yes: repeat in {} ({}).   No: learn it again now.", to.label(), to.duration())
                    };
                    ui.label(RichText::new(hint).size(12.5).color(MUTED));
                }

                if let Some((prev, next)) = nav {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(prev.is_some(), egui::Button::new("‹  Previous card")).on_hover_text("Left arrow key").clicked() {
                            if let Some(id) = prev {
                                action = ViewerAction::Go(id);
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add_enabled(next.is_some(), egui::Button::new("Next card  ›")).on_hover_text("Right arrow key").clicked() {
                                if let Some(id) = next {
                                    action = ViewerAction::Go(id);
                                }
                            }
                            ui.centered_and_justified(|ui| {
                                ui.label(RichText::new("You can go back to a card you answered and answer it again.").size(12.0).color(MUTED));
                            });
                        });
                    });
                }
                if exam_q {
                    ui.label(
                        RichText::new("Practice exam: pick every answer you think is right. You get your result when the run is over.")
                            .size(12.5)
                            .color(MUTED),
                    );
                } else {
                    // Learning history.
                    ui.add_space(2.0);
                    egui::CollapsingHeader::new(RichText::new(format!("Learning history ({})", card.history.len())).size(13.5))
                        .id_salt(("history", card.id))
                        .default_open(false)
                        .show(ui, |ui| history_ui(ui, &card));
                }

                ui.separator();
                ui.horizontal(|ui| {
                    if !exam_q && ui.button("✏ Edit").clicked() {
                        action = ViewerAction::Edit;
                    }
                    if v.confirm_delete {
                        if ui.add(egui::Button::new(RichText::new("Really delete?").color(Color32::WHITE)).fill(RED)).clicked() {
                            action = ViewerAction::Delete;
                        }
                    } else if ui.button("🗑 Delete").clicked() {
                        v.confirm_delete = true;
                    }
                    let label = if card.mindmap.is_some() { "Open mind map" } else { "Add mind map" };
                    if ui.button(label).on_hover_text("This card's own small mind map").clicked() {
                        action = ViewerAction::Map;
                    }
                    ui.add_space(6.0);
                    size_picker(ui, &mut size);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            action = ViewerAction::Close;
                        }
                        if review {
                            let what = if exam_on { "Practice exam" } else { "Learning session" };
                            ui.label(RichText::new(what).color(BLUE).size(12.5));
                        }
                    });
                });
            });

        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = ViewerAction::Close;
        }
        if size != card.size {
            if let Some(c) = self.store.get_mut(card.id) {
                c.size = size;
                self.dirty = true;
            }
        }
        // A practice exam answer is right when exactly the right choices are picked.
        let mut exam_answer = false;
        if matches!(action, ViewerAction::Submit) {
            let (_, bad, missed) = model::score_choices(&card.choices, &v.picked);
            action = ViewerAction::Grade(bad == 0 && missed == 0);
            exam_answer = true;
        }
        match action {
            ViewerAction::Submit => self.viewer = Some(v),
            ViewerAction::Map => {
                self.review = false;
                self.open_map(MapTarget::Card(card.id));
            }
            ViewerAction::None => self.viewer = Some(v),
            ViewerAction::Flip => {
                v.flipped = !v.flipped;
                v.armed = None;
                self.viewer = Some(v);
            }
            ViewerAction::Grade(right) => {
                let t = now();
                let detail = match card.kind {
                    Kind::Basic => String::new(),
                    Kind::Choice => {
                        let (g, b, m) = model::score_choices(&card.choices, &v.picked);
                        format!("{g} right, {b} wrong, {m} missed")
                    }
                    Kind::Match => format!("{} of {} pairs right", model::score_matches(&v.links), card.pairs.len()),
                };
                let mut to = Stage::Learning;
                let in_session = self.session_end.is_some();
                let secs = Some(((t - v.opened).max(0.0) * 10.0).round() / 10.0);
                if let Some(c) = self.store.get_mut(card.id) {
                    if in_session && c.stage == Stage::Learning {
                        c.pending = Some(model::Pending { right, at: t, detail, secs });
                    } else {
                        c.pending = None;
                        c.answer_timed(right, t, detail, secs);
                        to = c.stage;
                    }
                }
                self.dirty = true;
                if exam_answer {
                    let run = self.store.exam_open.get_or_insert_with(|| model::ExamRun { at: t, ..Default::default() });
                    run.add(&card, &v.picked, secs);
                    // A headline's practice exam asks that headline's cards only.
                    let left = self
                        .store
                        .cards
                        .iter()
                        .filter(|c| c.stage == Stage::Learning && c.pending.is_none() && c.kind == Kind::Choice)
                        .filter(|c| !self.exam_run || self.focus.contains(&c.id))
                        .count();
                    if left == 0 {
                        self.review = false;
                        self.viewer = None;
                        if self.exam_run {
                            self.end_exam_run();
                        } else {
                            self.close_exam();
                        }
                    } else {
                        self.say(format!("Answer kept · {left} to go"));
                        if self.review {
                            self.open_next(Some(card.id));
                        }
                    }
                    return;
                }
                let kept = self.store.get(card.id).is_some_and(|c| c.pending.is_some());
                self.say(if kept {
                    format!(
                        "#{} answered {} — it waits in the lower half of the centre until you end learning",
                        card.number,
                        if right { "✔" } else { "✖" }
                    )
                } else if right {
                    if to == Stage::Learned {
                        format!("#{} learned! 🎉", card.number)
                    } else {
                        format!("#{}: repeat in {}", card.number, to.label())
                    }
                } else {
                    format!("#{} stays in \"Learn now\" — try again", card.number)
                });
                if self.review && !self.open_next(Some(card.id)) {
                    self.review = false;
                    self.say(if kept { "Every card in \"Learn now\" is answered — end learning to move them on" } else { "The centre circle is empty — well done!" });
                }
            }
            ViewerAction::Edit => {
                self.editor = Some(Editor::of(&card));
            }
            ViewerAction::Delete => {
                if let Some(img) = &card.image {
                    model::remove_picture(img);
                }
                self.store.delete(card.id);
                self.selected.remove(&card.id);
                if self.map_view.as_ref().is_some_and(|m| m.target == MapTarget::Card(card.id)) {
                    self.map_view = None;
                }
                self.dirty = true;
                self.say(format!("Card #{} deleted", card.number));
            }
            ViewerAction::Close => {
                self.review = false;
            }
            ViewerAction::Go(id) => {
                self.review = true;
                self.open_card(id);
            }
        }
    }

    // ------------------------------------------------------------------ editor

    fn editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.editor.take() else { return };
        let thumb = ed.image.clone().and_then(|n| self.picture(ctx, &n));
        let mut save = false;
        let mut cancel = false;
        let mut open = true;
        let heading = match ed.id {
            Some(id) => format!("Edit card #{}", self.store.get(id).map(|c| c.number).unwrap_or(0)),
            None => format!("New card #{}", self.store.next_number + 1),
        };
        let (win_w, card_h) = card_dims(ed.size, ctx.screen_rect());
        egui::Window::new(RichText::new(heading).strong())
            .id(Id::new("editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Type:").color(MUTED));
                    for k in [Kind::Basic, Kind::Choice, Kind::Match] {
                        if ui.selectable_label(ed.kind == k, k.label()).clicked() {
                            ed.set_kind(k);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut z = ed.size;
                        size_picker(ui, &mut z);
                        ed.size = z;
                    });
                });
                ui.add_space(2.0);
                ui.label(RichText::new("Headline (short title)").color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut ed.title)
                        .hint_text("e.g. Capital of Italy")
                        .desired_width(f32::INFINITY)
                        .font(FontId::proportional(16.0)),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.selectable_label(!ed.on_back, RichText::new("◀ Front").size(15.0)).clicked() {
                        ed.on_back = false;
                    }
                    if ui.selectable_label(ed.on_back, RichText::new("Back ▶").size(15.0)).clicked() {
                        ed.on_back = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("⟳ Flip").clicked() {
                            ed.on_back = !ed.on_back;
                        }
                    });
                });
                let title = if ed.title.trim().is_empty() { "Headline".to_string() } else { ed.title.clone() };
                let side = if ed.on_back { "BACK" } else { "FRONT" };
                index_card(ui, BLUE, &title, side, card_h - 10.0, |ui| {
                    let w = ui.available_width();
                    let body = card_h - 94.0;
                    if !ed.on_back {
                        let fs = fit_font(ui, &ed.front, w - 8.0, body - 130.0, 18.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut ed.front)
                                .hint_text("Write the question…")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .frame(false)
                                .background_color(Color32::TRANSPARENT)
                                .font(FontId::proportional(fs)),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if let Some(tex) = &thumb {
                                ui.add(egui::Image::new(tex).max_size(vec2(220.0, 120.0)).corner_radius(6.0));
                            }
                            ui.vertical(|ui| {
                                let label = if ed.image.is_some() { "🖼  Replace picture" } else { "🖼  Insert picture" };
                                let b = egui::Button::new(RichText::new(label).size(15.0)).min_size(vec2(160.0, 30.0));
                                if ui.add(b).on_hover_text("Inserts the picture you copied (one picture per card)").clicked() {
                                    match model::paste_picture() {
                                        Ok(name) => {
                                            if ed.image.is_some() && ed.image != ed.original_image {
                                                model::remove_picture(ed.image.as_deref().unwrap_or(""));
                                            }
                                            ed.image = Some(name);
                                            ed.error = None;
                                        }
                                        Err(e) => ed.error = Some(e),
                                    }
                                }
                                if ed.image.is_some() {
                                    if ui.button("Remove picture").clicked() {
                                        if ed.image != ed.original_image {
                                            model::remove_picture(ed.image.as_deref().unwrap_or(""));
                                        }
                                        ed.image = None;
                                    }
                                } else {
                                    ui.label(RichText::new("Copy a picture first, then insert it here.").size(12.0).color(MUTED));
                                }
                            });
                        });
                    } else {
                        match ed.kind {
                            Kind::Basic => {
                                let fs = fit_font(ui, &ed.back, w - 8.0, body, 18.0);
                                ui.add(
                                    egui::TextEdit::multiline(&mut ed.back)
                                        .hint_text("Write the answer…")
                                        .desired_rows(5)
                                        .desired_width(f32::INFINITY)
                                        .frame(false)
                                        .background_color(Color32::TRANSPARENT)
                                        .font(FontId::proportional(fs)),
                                );
                            }
                            Kind::Choice => {
                                ui.label(RichText::new("Write the choices and tick the right ones:").color(MUTED));
                                let mut remove = None;
                                for (i, c) in ed.choices.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut c.correct, "").on_hover_text("Tick if this choice is right");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut c.text)
                                                .hint_text(format!("Choice {}", i + 1))
                                                .font(FontId::proportional(16.0))
                                                .desired_width(ui.available_width() - 44.0),
                                        );
                                        if ui.small_button("🗑").on_hover_text("Remove").clicked() {
                                            remove = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = remove {
                                    ed.choices.remove(i);
                                }
                                if ui.button("+ Add choice").clicked() {
                                    ed.choices.push(Choice::default());
                                }
                            }
                            Kind::Match => {
                                ui.label(
                                    RichText::new("Write the pairs that belong together (the right side is shuffled when you study):")
                                        .color(MUTED),
                                );
                                let mut remove = None;
                                for (i, p) in ed.pairs.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        let half = (ui.available_width() - 70.0) / 2.0;
                                        ui.add(egui::TextEdit::singleline(&mut p.left).hint_text(format!("Left {}", i + 1)).font(FontId::proportional(16.0)).desired_width(half));
                                        ui.label(RichText::new("=").strong());
                                        ui.add(egui::TextEdit::singleline(&mut p.right).hint_text(format!("Right {}", i + 1)).font(FontId::proportional(16.0)).desired_width(half));
                                        if ui.small_button("🗑").on_hover_text("Remove").clicked() {
                                            remove = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = remove {
                                    ed.pairs.remove(i);
                                }
                                if ui.button("+ Add pair").clicked() {
                                    ed.pairs.push(Pair::default());
                                }
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                if let Some(e) = &ed.error {
                    ui.label(RichText::new(e).color(RED));
                }
                if ed.id.is_none() {
                    ui.checkbox(&mut ed.learn_now, "Put it straight into \"Learn now\"");
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ed.on_back {
                            let b = egui::Button::new(RichText::new("✔  OK").size(16.0).color(Color32::WHITE).strong())
                                .fill(GREEN)
                                .min_size(vec2(120.0, 36.0));
                            if ui.add(b).clicked() {
                                save = true;
                            }
                        } else {
                            let b = egui::Button::new(RichText::new("Back ▶").size(16.0).color(Color32::WHITE).strong())
                                .fill(BLUE)
                                .min_size(vec2(120.0, 36.0));
                            if ui.add(b).clicked() {
                                ed.on_back = true;
                            }
                            if ui.button("Save").clicked() {
                                save = true;
                            }
                        }
                    });
                });
            });

        if !open || cancel {
            if ed.image.is_some() && ed.image != ed.original_image {
                model::remove_picture(ed.image.as_deref().unwrap_or(""));
            }
            return;
        }
        if !save {
            self.editor = Some(ed);
            return;
        }
        if let Some(p) = ed.problem() {
            ed.error = Some(p);
            self.editor = Some(ed);
            return;
        }
        let mut title = ed.title.trim().to_string();
        if title.is_empty() {
            title = short(ed.front.trim(), 24);
        }
        let choices: Vec<Choice> = ed.choices.into_iter().filter(|c| !c.text.trim().is_empty()).collect();
        let pairs: Vec<Pair> = ed.pairs.into_iter().filter(|p| !p.left.trim().is_empty()).collect();
        if ed.original_image.is_some() && ed.image != ed.original_image {
            model::remove_picture(ed.original_image.as_deref().unwrap_or(""));
        }
        match ed.id {
            Some(id) => {
                if let Some(c) = self.store.get_mut(id) {
                    c.title = title;
                    c.front = ed.front;
                    c.back = ed.back;
                    c.kind = ed.kind;
                    c.choices = choices;
                    c.pairs = pairs;
                    c.image = ed.image;
                    c.size = ed.size;
                }
                self.say("Card saved");
                self.open_card(id);
            }
            None => {
                let mut c = Card::new(&title, &ed.front, &ed.back);
                c.kind = ed.kind;
                c.choices = choices;
                c.pairs = pairs;
                c.image = ed.image;
                c.size = ed.size;
                c.stage = if ed.learn_now { Stage::Learning } else { Stage::New };
                self.store.add(c);
                self.say(format!("Card #{} added to the stack", self.store.next_number));
            }
        }
        self.dirty = true;
    }

    /// Settings: the learning time (1 hour by default) and how to connect an AI model.
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        egui::Window::new(RichText::new("Settings").strong())
            .id(Id::new("settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-10.0, 58.0])
            .fixed_size([400.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new("Learning time").size(16.0).strong().color(INK));
                ui.label(
                    RichText::new("How long one learning session lasts before the 10-minute break. The standard is 1 hour; you can turn it down.")
                        .color(MUTED),
                );
                ui.add_space(4.0);
                let mut m = self.store.session_minutes.clamp(1, 60);
                ui.spacing_mut().slider_width = 260.0;
                ui.add(egui::Slider::new(&mut m, 5..=60).step_by(5.0).suffix(" min"));
                ui.horizontal(|ui| {
                    for c in SESSION_CHOICES {
                        let label = if c == 60 { "1 hour (standard)".to_string() } else { format!("{c} min") };
                        if ui.selectable_label(m == c, label).clicked() {
                            m = c;
                        }
                    }
                });
                if m != self.store.session_minutes {
                    self.store.session_minutes = m;
                    self.dirty = true;
                }
                if self.session_end.is_some() {
                    ui.label(RichText::new("A change counts from the next session.").size(12.5).color(MUTED));
                }
                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("Practice exam").size(16.0).strong().color(INK));
                let mut exam = self.store.exam_mode;
                if ui
                    .checkbox(&mut exam, RichText::new("Practice exam mode").strong().color(INK))
                    .on_hover_text("For this card set")
                    .changed()
                {
                    if !exam {
                        // Switched off in the middle of a run: the run so far gets its result.
                        self.close_exam();
                    }
                    self.store.exam_mode = exam;
                    self.dirty = true;
                }
                ui.label(
                    RichText::new(
                        "Only multiple-choice cards are asked; other cards are left out. You don't see the answers while you go; \
                         when the run is over you get your result, like 14 right out of 15, with every card marked yes or no. \
                         Every run is kept under Statistics › Practice exams. \
                         Without this setting: right-click a headline in the mind map and make it a practice exam headline; \
                         learning its cards is then always a practice exam, with its own timer if you set one.",
                    )
                    .size(12.5)
                    .color(MUTED),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("Connect an AI assistant").size(16.0).strong().color(INK));
                ui.label(
                    RichText::new(
                        "This app has a built-in MCP server. An AI assistant connected to it can create card sets, cards and mind maps, \
                         move cards and record answers.",
                    )
                    .color(MUTED),
                );
                ui.add_space(2.0);
                let mut on = self.library.mcp_on;
                if ui
                    .checkbox(&mut on, RichText::new("Switch on the MCP server in this app").strong().color(INK))
                    .on_hover_text("While the app is open, assistants on this computer can connect to it. Nobody else can.")
                    .changed()
                {
                    self.library.mcp_on = on;
                    self.dirty = true;
                    if self.screenshot.is_none() {
                        self.mcp_apply();
                    }
                }
                if on {
                    let url = crate::mcp::http_url();
                    match &self.mcp_error {
                        Some(e) => {
                            ui.label(RichText::new(format!("It could not start: {e}")).size(12.5).color(RED));
                        }
                        None => {
                            ui.horizontal(|ui| {
                                ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 9.0), 4.5, GREEN);
                                ui.add_space(14.0);
                                ui.label(RichText::new("On while the app is open · this computer only").size(12.5).color(GREEN));
                            });
                        }
                    }
                    egui::Frame::new()
                        .fill(Color32::from_rgb(243, 245, 250))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&url).monospace().size(12.0).color(INK));
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Copy the address").clicked() {
                            ui.ctx().copy_text(url.clone());
                            self.say("Address copied");
                        }
                        if ui.button("Copy for Claude Code").on_hover_text("A command to paste into a terminal").clicked() {
                            ui.ctx().copy_text(format!("claude mcp add --transport http learning-circles {url}"));
                            self.say("Command copied");
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new(if on {
                        "Or let the assistant start its own copy with this command:"
                    } else {
                        "Switch it on above, or let the assistant start its own copy with this command:"
                    })
                    .size(12.5)
                    .color(MUTED),
                );
                let (cmd, args) = mcp_command();
                let line = format!("\"{cmd}\" {args}");
                egui::Frame::new()
                    .fill(Color32::from_rgb(243, 245, 250))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&line).monospace().size(12.0).color(INK));
                    });
                ui.horizontal(|ui| {
                    if ui.button("Copy the command").clicked() {
                        ui.ctx().copy_text(line.clone());
                        self.say("Command copied");
                    }
                    if ui.button("Copy for Claude Desktop").on_hover_text("A block for claude_desktop_config.json").clicked() {
                        let cfg = serde_json::json!({"mcpServers": {"learning-circles": {"command": cmd, "args": [args]}}});
                        ui.ctx().copy_text(serde_json::to_string_pretty(&cfg).unwrap_or_default());
                        self.say("Settings copied");
                    }
                });
                ui.label(
                    RichText::new("Changes the assistant makes show up here within a second.").size(12.5).color(MUTED),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Learning Circles {}", env!("CARGO_PKG_VERSION"))).size(12.0).color(MUTED));
                    ui.hyperlink_to(RichText::new("New versions and help on GitHub").size(12.0), "https://github.com/megaproaktiv/learning-circles/releases");
                });
            });
        if !open {
            self.settings_open = false;
        }
    }

    /// The break: a 10-minute clock that blocks the whole app, then "learn again".
    fn break_window(&mut self, ctx: &egui::Context) {
        let t = now();
        if let Some(end) = self.library.break_end {
            if t >= end {
                self.library.break_end = None;
                self.break_over = true;
                self.dirty = true;
            }
        }
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(16.0)
            .inner_margin(egui::Margin::same(28))
            .shadow(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
        if let Some(end) = self.library.break_end {
            let left = (end - t).max(0.0);
            let frac = (left / model::BREAK_SECS) as f32;
            egui::Modal::new(Id::new("break"))
                .backdrop_color(Color32::from_rgba_unmultiplied(30, 34, 48, 170))
                .frame(frame)
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Break").size(26.0).strong().color(INK));
                        ui.label(RichText::new("Relax for a moment. Learning is paused.").size(15.0).color(MUTED));
                        ui.add_space(14.0);
                        let (r, _) = ui.allocate_exact_size(vec2(170.0, 170.0), Sense::hover());
                        draw_break_clock(ui.painter(), r.center(), 80.0, frac);
                        ui.add_space(10.0);
                        let mins = (left / 60.0).floor() as i64;
                        let secs = (left % 60.0).floor() as i64;
                        ui.label(RichText::new(format!("{mins:02}:{secs:02}")).font(FontId::monospace(40.0)).color(stage_color(Stage::Min10)));
                        let back = chrono::DateTime::from_timestamp(end as i64, 0)
                            .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
                            .unwrap_or_default();
                        ui.label(RichText::new(format!("You can learn again at {back}.")).size(14.0).color(MUTED));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Then the cards in the 10-minute circle are due for their first repeat.")
                                .size(12.5)
                                .color(MUTED),
                        );
                    });
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if !self.break_over {
            return;
        }
        let due = self.due_count(t);
        let mut go = false;
        let mut later = false;
        egui::Modal::new(Id::new("break_over"))
            .backdrop_color(Color32::from_rgba_unmultiplied(30, 34, 48, 120))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("⏰  Break over").size(24.0).strong().color(INK));
                    ui.label(RichText::new("You can learn again.").size(16.0).color(MUTED));
                    ui.add_space(6.0);
                    let txt = if due > 0 {
                        format!("{due} cards are due to be repeated.")
                    } else {
                        "No cards are due yet — pick new ones from the stack.".to_string()
                    };
                    ui.label(RichText::new(txt).size(14.0).color(if due > 0 { RED } else { MUTED }));
                    ui.add_space(12.0);
                    let b = egui::Button::new(RichText::new("▶  Start learning").size(16.0).color(Color32::WHITE).strong())
                        .fill(BLUE)
                        .min_size(vec2(200.0, 38.0));
                    if ui.add(b).clicked() {
                        go = true;
                    }
                    if ui.button("Not now").clicked() {
                        later = true;
                    }
                });
            });
        if go {
            self.break_over = false;
            self.start_learning();
        } else if later {
            self.break_over = false;
        }
    }
}

impl eframe::App for LearnApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = now();

        // The learning clock ran out: the break starts.
        // A headline's practice exam ends when its timer runs out, without a break.
        if let Some(end) = self.session_end {
            if t >= end {
                if self.exam_run {
                    self.end_exam_run();
                } else {
                    self.end_learning();
                }
            }
        }
        // Changes from the MCP server: reload the database when the file changed.
        if self.screenshot.is_none() && !self.dirty && t - self.last_check >= 1.0 {
            self.last_check = t;
            let m = library_mtime();
            if m.is_some() && m != self.file_mtime {
                self.file_mtime = m;
                self.reload_from_disk();
            }
        }
        let on_break = self.library.break_end.is_some_and(|e| e > t);
        if on_break {
            self.settings_open = false;
            self.viewer = None;
            self.editor = None;
            self.archive_open = false;
            self.dragging = None;
        }

        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ctx, |ui| self.top_bar(ui));

        let side = egui::SidePanel::left("stack")
            .resizable(true)
            .default_width(320.0)
            .width_range(260.0..=480.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(250, 250, 253)).inner_margin(egui::Margin::symmetric(12, 6)))
            .show(ctx, |ui| self.stack(ui));
        self.stack_rect = side.response.rect;

        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ctx, |ui| {
            let full = ui.max_rect();
            let strip = Rect::from_min_size(full.min, vec2(full.width(), 42.0));
            self.view_strip(ui, strip);
            let rest = Rect::from_min_max(pos2(full.min.x, strip.max.y), full.max);
            ui.scope_builder(UiBuilder::new().max_rect(rest), |ui| {
                if self.map_view.is_some() {
                    self.circle = None;
                    self.learned_rect = Rect::NOTHING;
                    self.list_view = None;
                    self.map_screen(ui);
                } else if self.list_view.is_some() {
                    self.circle = None;
                    self.learned_rect = Rect::NOTHING;
                    self.map_drop.clear();
                    self.list_screen(ui);
                } else {
                    self.map_drop.clear();
                    self.circles(ui);
                }
            });
        });

        if self.dragging.is_some() {
            let hot = ctx.pointer_latest_pos().and_then(|p| self.zone_at(p)) == Some(Zone::Stack);
            if hot {
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("stack_drop")));
                p.rect_filled(self.stack_rect.shrink(4.0), 10.0, Color32::from_rgba_unmultiplied(150, 156, 170, 60));
                p.rect_stroke(self.stack_rect.shrink(4.0), 10.0, Stroke::new(2.0, MUTED), StrokeKind::Inside);
            }
        }

        // Learning a card: the app behind it is blurred, so only the card counts.
        let mut show_viewer = true;
        if self.viewer.is_none() || self.editor.is_some() || on_break {
            self.backdrop = Backdrop::None;
        } else {
            match self.backdrop {
                Backdrop::None => {
                    // Take a picture of the app without the card, then blur it.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(BlurShot)));
                    self.backdrop = Backdrop::Asked(t);
                    show_viewer = false;
                    ctx.request_repaint();
                }
                Backdrop::Asked(at) => {
                    let shot = ctx.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Screenshot { image, user_data, .. } if is_blur_shot(user_data) => Some(image.clone()),
                            _ => None,
                        })
                    });
                    if let Some(img) = shot {
                        self.backdrop = Backdrop::Ready(Some(blur_texture(ctx, &img)));
                    } else if t - at > 0.6 {
                        self.backdrop = Backdrop::Ready(None);
                    } else {
                        show_viewer = false;
                        ctx.request_repaint();
                    }
                }
                Backdrop::Ready(_) => {}
            }
        }
        if let Backdrop::Ready(tex) = &self.backdrop {
            let screen = ctx.screen_rect();
            egui::Area::new(Id::new("blur_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .interactable(true)
                .show(ctx, |ui| {
                    let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                    let p = ui.painter();
                    match tex {
                        Some(tex) => {
                            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(236, 239, 246, 60));
                        }
                        None => {
                            p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(236, 239, 246, 225));
                        }
                    }
                });
        }

        if self.editor.is_some() {
            self.editor_window(ctx);
        } else if show_viewer {
            self.viewer_window(ctx);
        }
        self.archive_window(ctx);
        self.settings_window(ctx);
        self.stats_window(ctx);
        self.exam_window(ctx);
        self.break_window(ctx);
        self.drag_overlay(ctx);

        if self.dirty && self.screenshot.is_none() {
            self.save_now();
        }

        // Screenshot mode: draw ~120 frames, save the picture, quit.
        if let Some(path) = self.screenshot.clone() {
            self.frames += 1;
            ctx.request_repaint();
            if self.frames >= 120 && !self.shot_asked {
                self.shot_asked = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, user_data, .. } if !is_blur_shot(user_data) => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    Some(buf) => {
                        if let Err(e) = buf.save(&path) {
                            eprintln!("could not save screenshot: {e}");
                        }
                    }
                    None => eprintln!("screenshot had an unexpected size"),
                }
                std::process::exit(0);
            }
            if self.frames > 1200 {
                eprintln!("screenshot never arrived");
                std::process::exit(1);
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// On closing: save, then keep a copy of the database (the last few copies).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.screenshot.is_none() {
            // A running session goes on when the app opens again.
            if self.session_end.is_none() {
                self.store.finish_session(now());
            }
            self.save_now();
            if let Err(e) = model::backup_library() {
                eprintln!("could not copy the database: {e}");
            }
        }
    }
}

/// "today, 14:30", "yesterday, 09:05" or "Fri 4 Dec, 18:20".
fn when_text(at: f64, t: f64) -> String {
    use chrono::{Local, TimeZone};
    let (Some(a), Some(n)) = (Local.timestamp_opt(at as i64, 0).single(), Local.timestamp_opt(t as i64, 0).single()) else {
        return String::new();
    };
    let days = (n.date_naive() - a.date_naive()).num_days();
    let time = a.format("%H:%M");
    match days {
        0 => format!("today, {time}"),
        1 => format!("yesterday, {time}"),
        _ => format!("{}, {time}", a.format("%a %-d %b")),
    }
}

const MIN_FONT: f32 = 12.0;
const TITLE_SIDE: f32 = 70.0;
const CHOICE_HINT: &str = "Click every choice you think is right, then flip.";
const MATCH_HINT: &str = "Drag each item on the left onto the one on the right that belongs to it (or click one, then the other).";

fn question_text(c: &Card) -> &str {
    if c.front.trim().is_empty() {
        "(no question)"
    } else {
        c.front.as_str()
    }
}

fn answer_text(c: &Card) -> &str {
    if c.back.trim().is_empty() {
        "(no answer written)"
    } else {
        c.back.as_str()
    }
}

fn map_task(c: &Card) -> String {
    format!("Task: draw the mind map for \"{}\" on paper, with its headlines and branches. Then flip and check it.", c.title)
}

fn right_pairs_text(card: &Card, v: &Viewer) -> String {
    let list: Vec<String> = (0..card.pairs.len())
        .filter(|i| v.links.get(*i).copied().flatten() != Some(*i))
        .map(|i| format!("{} = {}", card.pairs[i].left, card.pairs[i].right))
        .collect();
    format!("Right pairs: {}", list.join(",  "))
}

fn small_font(fs: f32) -> f32 {
    (fs - 2.0).max(MIN_FONT)
}

fn choice_wrap(w: f32, flipped: bool) -> f32 {
    (w - 36.0 - if flipped { 170.0 } else { 10.0 }).max(60.0)
}

fn choice_row_h(text_h: f32) -> f32 {
    (text_h + 12.0).max(34.0)
}

fn match_row_h(left_h: f32, right_h: f32) -> f32 {
    (left_h.max(right_h) + 16.0).max(38.0)
}

fn text_h(ctx: &egui::Context, text: &str, fs: f32, wrap: f32) -> f32 {
    ctx.fonts(|f| f.layout(text.to_string(), FontId::proportional(fs), INK, wrap.max(20.0)).size().y)
}

/// The headline: 18 pt, a little smaller (down to 15) if it is long, then on more lines.
fn title_fit(ctx: &egui::Context, title: &str, wrap: f32) -> (f32, f32) {
    let mut fs = 18.0;
    while fs > 15.0 {
        let w = ctx.fonts(|f| f.layout_no_wrap(title.to_string(), FontId::proportional(fs), INK).size().x);
        if w <= wrap {
            break;
        }
        fs -= 1.0;
    }
    (fs, text_h(ctx, title, fs, wrap).max(30.0))
}

/// How a card is shown while learning so every word is on it.
#[derive(Clone, Copy)]
struct CardFit {
    /// 1, 2 or 4: the card's own size, or bigger when the text needs it.
    size: u8,
    win_w: f32,
    card_h: f32,
    /// Room for the contents under the headline.
    body: f32,
    q: f32,
    a: f32,
    item: f32,
    pic_h: f32,
    map_h: f32,
    /// Even 4× at 12 pt is too small: the card scrolls (nothing is cut off).
    scroll: bool,
}

/// Smaller text first (down to 12 pt), then a bigger card (2×, then 4×:
/// double width and double height), and only as a last resort scrolling.
fn plan_card(ctx: &egui::Context, card: &Card, v: &Viewer, has_pic: bool) -> CardFit {
    let screen = ctx.screen_rect();
    let flipped = v.flipped;
    let basic_back = flipped && card.kind == Kind::Basic;
    let has_map = card.mindmap.as_ref().is_some_and(|m| m.has_content());
    let sp = 6.0;
    let mut last = None;
    // First try every card size with comfortable text; only then go down to 12 pt.
    for (z, comfy) in [true, false]
        .into_iter()
        .flat_map(|c| [1u8, 2, 4].into_iter().filter(|z| *z >= card.size).map(move |z| (z, c)))
    {
        let (win_w, card_h) = card_dims(z, screen);
        let w = win_w - 40.0;
        let grow = (card_h / 300.0).min(2.0);
        let (_, head) = title_fit(ctx, &card.title, w - TITLE_SIDE);
        let body = card_h - 22.0 - head - 12.0 - 8.0;
        let pic_h = if has_pic && !basic_back { (180.0 * grow).min(body * 0.4) } else { 0.0 };
        let map_need = if !has_map {
            0.0
        } else if flipped {
            8.0 + 22.0 + 140.0 + sp
        } else {
            8.0 + text_h(ctx, &map_task(card), 14.0, w - 66.0).max(18.0) + 14.0 + sp
        };
        let mut s = 1.0f32;
        loop {
            // Comfortable: never more than about a fifth smaller.
            let floor = |base: f32| if comfy { (base * 0.8).max(MIN_FONT) } else { MIN_FONT };
            let f = |base: f32| (base * s).max(floor(base));
            let item_base = if card.kind == Kind::Match { 15.0 } else { 16.0 };
            let mut fit = CardFit {
                size: z,
                win_w,
                card_h,
                body,
                q: f(if basic_back { 14.0 } else { 19.0 }),
                a: f(22.0),
                item: f(item_base),
                pic_h,
                map_h: 0.0,
                scroll: false,
            };
            let mut need = text_h(ctx, question_text(card), fit.q, w) + sp + 6.0;
            if pic_h > 0.0 {
                need += 4.0 + pic_h + sp;
            }
            match card.kind {
                Kind::Basic => {
                    if flipped {
                        need += 6.0 + text_h(ctx, answer_text(card), fit.a, w) + sp;
                    }
                }
                Kind::Choice => {
                    let texts: Vec<&str> = card.choices.iter().map(|c| c.text.as_str()).collect();
                    let ids: Vec<usize> = (0..texts.len()).collect();
                    for text in model::shown_choices(&texts, &ids) {
                        need += choice_row_h(text_h(ctx, &text, fit.item, choice_wrap(w, flipped))) + sp;
                    }
                    if !flipped {
                        need += text_h(ctx, CHOICE_HINT, 12.5, w) + sp;
                    }
                }
                Kind::Match => {
                    let bw = w * 0.38;
                    for p in &card.pairs {
                        // Rows pair a left item with some right item: allow for the tallest right one.
                        let rmax = card.pairs.iter().map(|q| text_h(ctx, &q.right, fit.item, bw - 28.0)).fold(0.0, f32::max);
                        need += match_row_h(text_h(ctx, &p.left, fit.item, bw - 24.0), rmax) + sp;
                    }
                    need += if flipped {
                        text_h(ctx, &right_pairs_text(card, v), small_font(fit.item), w) + 2.0 + sp
                    } else {
                        text_h(ctx, MATCH_HINT, 12.5, w) + sp
                    };
                }
            }
            need += map_need;
            let item_base = if card.kind == Kind::Match { 15.0 } else { 16.0 };
            let at_min = fit.q <= floor(if basic_back { 14.0 } else { 19.0 }) && fit.a <= floor(22.0) && fit.item <= floor(item_base);
            if need <= body {
                if has_map && flipped {
                    fit.map_h = 140.0 + (body - need);
                }
                return fit;
            }
            if at_min {
                if !comfy {
                    fit.map_h = 140.0;
                    fit.scroll = true;
                    last = Some(fit);
                }
                break;
            }
            s -= 0.04;
        }
    }
    last.unwrap_or_else(|| {
        let (win_w, card_h) = card_dims(4, screen);
        CardFit { size: 4, win_w, card_h, body: card_h - 80.0, q: MIN_FONT, a: MIN_FONT, item: MIN_FONT, pic_h: 0.0, map_h: 140.0, scroll: true }
    })
}

/// Smallest and largest card: normal, twice and four times its area.
fn card_dims(size: u8, screen: Rect) -> (f32, f32) {
    let (w, h): (f32, f32) = match size {
        4 => (1120.0, 600.0),
        2 => (790.0, 424.0),
        _ => (560.0, 300.0),
    };
    (w.min(screen.width() - 40.0).max(560.0), h.min(screen.height() - 290.0).max(300.0))
}

/// The biggest font size from `base` down to 12 at which `text` fits in `max_h`.
fn fit_font(ui: &egui::Ui, text: &str, width: f32, max_h: f32, base: f32) -> f32 {
    let mut size = base;
    while size > 12.0 {
        let h = ui.painter().layout(text.to_string(), FontId::proportional(size), INK, width).size().y;
        if h <= max_h {
            return size;
        }
        size -= 1.0;
    }
    12.0
}

/// "Card size: 1× 2× 4×".
fn size_picker(ui: &mut egui::Ui, size: &mut u8) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for z in [4u8, 2, 1].iter().rev() {
            if ui
                .selectable_label(*size == *z, format!("{z}×"))
                .on_hover_text(if *z == 1 { "Normal card size" } else if *z == 2 { "Twice as big" } else { "Four times as big" })
                .clicked()
            {
                *size = *z;
            }
        }
        ui.label(RichText::new("Size").size(12.5).color(MUTED));
    });
}

fn library_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(model::library_file()).and_then(|m| m.modified()).ok()
}

/// The program and argument an AI assistant starts to talk to this app.
fn mcp_command() -> (String, String) {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "learning-circles".into());
    (exe, "--mcp".into())
}

/// A small gear for the settings button.
fn draw_gear(p: &Painter, c: Pos2, col: Color32) {
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * 6.0, c + d * 10.5], Stroke::new(3.6, col));
    }
    p.circle_filled(c, 7.5, col);
    p.circle_filled(c, 3.2, Color32::WHITE);
}

/// "library-2026-12-04_15-40-12.json" -> "2026-12-04 15:40".
fn backup_label(name: &str) -> String {
    let core = name.trim_start_matches("library-").trim_end_matches(".json");
    let mut parts = core.splitn(2, '_');
    let date = parts.next().unwrap_or("");
    let time: String = parts.next().unwrap_or("").replace('-', ":").chars().take(5).collect();
    format!("{date} {time}")
}

// ---------------------------------------------------------------------- card faces

/// A lined index card: paper, a coloured header line under the headline and
/// fine writing lines below it. The contents are laid out on top.
fn index_card<R>(
    ui: &mut egui::Ui,
    accent: Color32,
    title: &str,
    side: &str,
    min_h: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let width = ui.available_width();
    let (tfs, _) = title_fit(ui.ctx(), title, width - 40.0 - TITLE_SIDE);
    let tg = ui.painter().layout(title.to_string(), FontId::proportional(tfs), INK, width - 40.0 - TITLE_SIDE);
    let head_h = tg.size().y.max(30.0);
    let inner = egui::Frame::new()
        .inner_margin(egui::Margin { left: 22, right: 18, top: 8, bottom: 14 })
        .show(ui, |ui| {
            ui.set_width(width - 40.0);
            ui.set_min_height(min_h - 22.0);
            let (r, _) = ui.allocate_exact_size(vec2(width - 40.0, head_h), Sense::hover());
            ui.painter().galley(pos2(r.min.x, r.center().y - tg.size().y / 2.0), tg, INK);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, side, FontId::proportional(11.5), accent);
            ui.add_space(12.0);
            add(ui)
        });
    let rect = inner.response.rect;
    let mut shapes = vec![
        Shape::rect_filled(rect.translate(vec2(2.0, 3.0)), 6.0, Color32::from_black_alpha(28)),
        Shape::rect_filled(rect, 6.0, PAPER),
    ];
    let header_y = rect.min.y + 14.0 + head_h;
    shapes.push(Shape::line_segment([pos2(rect.min.x + 8.0, header_y), pos2(rect.max.x - 8.0, header_y)], Stroke::new(1.6, accent)));
    let mut y = header_y + 30.0;
    while y < rect.max.y - 10.0 {
        shapes.push(Shape::line_segment([pos2(rect.min.x + 8.0, y), pos2(rect.max.x - 8.0, y)], Stroke::new(0.8, RULE)));
        y += 30.0;
    }
    shapes.push(Shape::rect_stroke(rect, 6.0, Stroke::new(1.5, mix(accent, Color32::WHITE, 0.3)), StrokeKind::Inside));
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

/// Multiple-choice rows. Returns (choices handled right, all choices).
fn choice_ui(ui: &mut egui::Ui, card: &Card, v: &mut Viewer, fs: f32) -> (usize, usize) {
    let w = ui.available_width();
    let mut handled = 0;
    let order: Vec<usize> = if v.choice_order.len() == card.choices.len() { v.choice_order.clone() } else { (0..card.choices.len()).collect() };
    // Answers that start with A), B), C)... or 1., 2., 3. keep their labels in
    // order from the top; only the answers behind them are mixed.
    let texts: Vec<&str> = card.choices.iter().map(|c| c.text.as_str()).collect();
    let shown = model::shown_choices(&texts, &order);
    for (pos, i) in order.into_iter().enumerate() {
        let c = &card.choices[i];
        let picked = v.picked.get(i).copied().unwrap_or(false);
        let text = shown.get(pos).cloned().unwrap_or_else(|| c.text.clone());
        let galley = ui.painter().layout(text, FontId::proportional(fs), INK, choice_wrap(w, v.flipped));
        let row_h = choice_row_h(galley.size().y);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), if v.flipped { Sense::hover() } else { Sense::click() });
        if resp.clicked() {
            if let Some(p) = v.picked.get_mut(i) {
                *p = !*p;
            }
        }
        if c.correct == picked {
            handled += 1;
        }
        let p = ui.painter();
        let (fill, stroke, mark, mark_col) = if !v.flipped {
            let fill = if picked {
                tint(Stage::Learning, 0.16)
            } else if resp.hovered() {
                Color32::from_rgb(240, 243, 250)
            } else {
                Color32::from_white_alpha(200)
            };
            (fill, if picked { BLUE } else { Color32::from_rgb(200, 206, 218) }, if picked { "✔" } else { "" }, BLUE)
        } else {
            match (c.correct, picked) {
                (true, true) => (mix(Color32::WHITE, GREEN, 0.2), GREEN, "✔", GREEN),
                (false, true) => (mix(Color32::WHITE, RED, 0.2), RED, "✖", RED),
                (true, false) => (Color32::WHITE, GREEN, "!", GREEN),
                (false, false) => (Color32::from_white_alpha(200), Color32::from_rgb(210, 214, 222), "", MUTED),
            }
        };
        let row = rect.shrink2(vec2(0.0, 2.0));
        p.rect_filled(row, 6.0, fill);
        p.rect_stroke(row, 6.0, Stroke::new(1.5, stroke), StrokeKind::Inside);
        let bx = Rect::from_center_size(pos2(row.min.x + 18.0, row.center().y), vec2(18.0, 18.0));
        p.rect_stroke(bx, 4.0, Stroke::new(1.5, stroke), StrokeKind::Inside);
        p.text(bx.center(), Align2::CENTER_CENTER, mark, FontId::proportional(14.0), mark_col);
        p.galley(pos2(row.min.x + 36.0, row.center().y - galley.size().y / 2.0), galley, INK);
        if v.flipped && c.correct && !picked {
            p.text(pos2(row.max.x - 10.0, row.center().y), Align2::RIGHT_CENTER, "missed: this one is right", FontId::proportional(12.0), GREEN);
        } else if v.flipped && !c.correct && picked {
            p.text(pos2(row.max.x - 10.0, row.center().y), Align2::RIGHT_CENTER, "wrong", FontId::proportional(12.0), RED);
        }
    }
    if !v.flipped {
        let hint = if v.exam { "Click every choice you think is right, then submit." } else { CHOICE_HINT };
        ui.add(egui::Label::new(RichText::new(hint).size(12.5).color(MUTED)).wrap());
    }
    (handled, card.choices.len())
}

/// Matching: drag (or click) an item on the left onto an item on the right.
/// Returns (pairs matched right, all pairs).
fn match_ui(ui: &mut egui::Ui, card: &Card, v: &mut Viewer, fs: f32) -> (usize, usize) {
    let w = ui.available_width();
    let n = card.pairs.len();
    let box_w = w * 0.38;
    let mut lefts = Vec::with_capacity(n);
    let mut rights = Vec::with_capacity(n);
    let mut left_resp = Vec::with_capacity(n);
    let mut right_resp = Vec::with_capacity(n);
    let font = FontId::proportional(fs);
    let lg: Vec<_> = card.pairs.iter().map(|p| ui.painter().layout(p.left.clone(), font.clone(), INK, box_w - 24.0)).collect();
    let rg: Vec<_> = (0..n)
        .map(|k| ui.painter().layout(card.pairs[v.order[k]].right.clone(), font.clone(), INK, box_w - 28.0))
        .collect();
    for row in 0..n {
        let row_h = match_row_h(lg[row].size().y, rg[row].size().y);
        let (rect, _) = ui.allocate_exact_size(vec2(w, row_h), Sense::hover());
        let l = Rect::from_min_size(rect.min + vec2(0.0, 3.0), vec2(box_w, row_h - 6.0));
        let r = Rect::from_min_size(pos2(rect.max.x - box_w, rect.min.y + 3.0), vec2(box_w, row_h - 6.0));
        let sense_l = if v.flipped { Sense::hover() } else { Sense::click_and_drag() };
        let sense_r = if v.flipped { Sense::hover() } else { Sense::click() };
        left_resp.push(ui.interact(l, Id::new(("match_l", card.id, row)), sense_l));
        right_resp.push(ui.interact(r, Id::new(("match_r", card.id, row)), sense_r));
        lefts.push(l);
        rights.push(r);
    }

    // Interaction.
    if !v.flipped {
        for i in 0..n {
            let resp = &left_resp[i];
            if resp.drag_started() {
                v.armed = Some(i);
            }
            if resp.drag_stopped() {
                if let Some(p) = ui.ctx().pointer_interact_pos() {
                    if let Some(k) = rights.iter().position(|r| r.contains(p)) {
                        let pair = v.order[k];
                        v.link(i, pair);
                    } else if !lefts[i].contains(p) {
                        v.links[i] = None;
                    }
                }
                v.armed = None;
            } else if resp.clicked() {
                v.armed = if v.armed == Some(i) { None } else { Some(i) };
            }
        }
        for (k, resp) in right_resp.iter().enumerate() {
            if resp.clicked() {
                if let Some(i) = v.armed.take() {
                    let pair = v.order[k];
                    v.link(i, pair);
                }
            }
        }
    }

    // Drawing.
    let p = ui.painter();
    let mut good = 0;
    for i in 0..n {
        let linked = v.links[i];
        let ok = linked == Some(i);
        if ok {
            good += 1;
        }
        let stroke = if v.flipped {
            if ok {
                GREEN
            } else {
                RED
            }
        } else if v.armed == Some(i) || left_resp[i].hovered() {
            BLUE
        } else if linked.is_some() {
            mix(BLUE, Color32::WHITE, 0.3)
        } else {
            Color32::from_rgb(200, 206, 218)
        };
        let fill = if v.flipped {
            mix(Color32::WHITE, stroke, 0.16)
        } else if v.armed == Some(i) {
            tint(Stage::Learning, 0.16)
        } else {
            Color32::WHITE
        };
        p.rect_filled(lefts[i], 6.0, fill);
        p.rect_stroke(lefts[i], 6.0, Stroke::new(1.6, stroke), StrokeKind::Inside);
        let g = lg[i].clone();
        p.galley(lefts[i].left_center() + vec2(10.0, -g.size().y / 2.0), g, INK);
        p.circle_filled(lefts[i].right_center(), 4.5, stroke);
    }
    for (k, r) in rights.iter().enumerate() {
        let pair = v.order[k];
        let who = v.links.iter().position(|l| *l == Some(pair));
        let stroke = match (v.flipped, who) {
            (true, Some(i)) if i == pair => GREEN,
            (true, Some(_)) => RED,
            (true, None) => Color32::from_rgb(200, 206, 218),
            (false, Some(_)) => mix(BLUE, Color32::WHITE, 0.3),
            (false, None) => {
                if right_resp[k].hovered() && v.armed.is_some() {
                    BLUE
                } else {
                    Color32::from_rgb(200, 206, 218)
                }
            }
        };
        let fill = if v.flipped && who.is_some() { mix(Color32::WHITE, stroke, 0.16) } else { Color32::WHITE };
        p.rect_filled(*r, 6.0, fill);
        p.rect_stroke(*r, 6.0, Stroke::new(1.6, stroke), StrokeKind::Inside);
        let g = rg[k].clone();
        p.galley(r.left_center() + vec2(14.0, -g.size().y / 2.0), g, INK);
        p.circle_filled(r.left_center(), 4.5, stroke);
    }
    for i in 0..n {
        if let Some(pair) = v.links[i] {
            if let Some(k) = v.order.iter().position(|x| *x == pair) {
                let col = if v.flipped {
                    if pair == i {
                        GREEN
                    } else {
                        RED
                    }
                } else {
                    BLUE
                };
                p.line_segment([lefts[i].right_center(), rights[k].left_center()], Stroke::new(2.5, col));
            }
        }
    }
    // The line being dragged.
    if let Some(i) = v.armed {
        if left_resp[i].dragged() {
            if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                p.line_segment([lefts[i].right_center(), ptr], Stroke::new(2.5, BLUE));
            }
        }
    }

    if v.flipped {
        let wrong: Vec<&Pair> = (0..n).filter(|i| v.links[*i] != Some(*i)).map(|i| &card.pairs[i]).collect();
        if !wrong.is_empty() {
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(right_pairs_text(card, v)).size(small_font(fs)).color(dark(Stage::Learned))).wrap());
        }
    } else {
        ui.add(egui::Label::new(RichText::new(MATCH_HINT).size(12.5).color(MUTED)).wrap());
    }
    (good, n)
}

fn history_ui(ui: &mut egui::Ui, card: &Card) {
    if card.history.is_empty() {
        ui.label(RichText::new("Nothing yet.").color(MUTED));
        return;
    }
    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
        egui::Grid::new(("history_grid", card.id)).num_columns(3).spacing(vec2(14.0, 4.0)).striped(true).show(ui, |ui| {
            for e in card.history.iter().rev() {
                ui.label(RichText::new(when(e.at)).size(12.5).color(MUTED));
                let (txt, col) = match e.kind {
                    EventKind::Created => ("Created", MUTED),
                    EventKind::Right => ("✔ I had it", GREEN),
                    EventKind::Wrong => ("✖ I did not", RED),
                    EventKind::Moved => ("Moved", INK),
                };
                ui.label(RichText::new(txt).size(12.5).color(col));
                let mut what = match e.kind {
                    EventKind::Created => String::new(),
                    _ if e.from == e.to => e.to.label().to_string(),
                    _ => format!("{} to {}", e.from.label(), e.to.label()),
                };
                if !e.detail.is_empty() {
                    what = if what.is_empty() { e.detail.clone() } else { format!("{what} · {}", e.detail) };
                }
                ui.label(RichText::new(what).size(12.5).color(INK));
                ui.end_row();
            }
        });
    });
}

// ---------------------------------------------------------------------- drawing helpers

fn next_after(c: &Card) -> Stage {
    if c.stage == Stage::Learning {
        c.back_to.unwrap_or(Stage::Learning).next()
    } else {
        c.stage.next()
    }
}

fn status_text(c: &Card, t: f64) -> (String, Color32) {
    if let Some(p) = &c.pending {
        return if p.right { ("answered ✔".into(), GREEN) } else { ("answered ✖".into(), RED) };
    }
    match c.stage {
        Stage::New => ("new".into(), MUTED),
        Stage::Learning => ("learn now".into(), dark(Stage::Learning)),
        Stage::Learned => ("learned ✔".into(), dark(Stage::Learned)),
        s => {
            if c.is_due(t) {
                ("repeat now!".into(), RED)
            } else {
                (format!("{} · {}", s.label(), model::until(c.due - t)), dark(s))
            }
        }
    }
}

fn chip_tip(c: &Card, t: f64) -> String {
    let (s, _) = status_text(c, t);
    format!("#{}  {}\n{} · {}\nClick to study · drag to move", c.number, c.title, c.kind.label(), s)
}

/// The small card symbol: a landscape index card with a coloured header line,
/// two fine writing lines and its number.
fn draw_chip(p: &Painter, rect: Rect, c: &Card, t: f64, selected: bool, hovered: bool, time: f64) {
    let col = stage_color(c.stage);
    let rect = if hovered { rect.expand(2.0) } else { rect };
    p.rect_filled(rect.translate(vec2(1.0, 2.0)), 3.0, Color32::from_black_alpha(45));
    p.rect_filled(rect, 3.0, col);
    let face = rect.shrink(2.0);
    p.rect_filled(face, 2.0, PAPER);
    let h = face.height();
    let x0 = face.min.x + 3.0;
    let x1 = face.max.x - 3.0;
    // Header line, then fine writing lines.
    p.line_segment([pos2(x0, face.min.y + h * 0.30), pos2(x1, face.min.y + h * 0.30)], Stroke::new(1.2, col));
    for f in [0.56, 0.80] {
        p.line_segment([pos2(x0, face.min.y + h * f), pos2(x1, face.min.y + h * f)], Stroke::new(0.7, RULE));
    }
    let n = c.number.to_string();
    let size = match n.len() {
        1 | 2 => h * 0.62,
        3 => h * 0.54,
        _ => h * 0.44,
    };
    p.text(pos2(face.center().x, face.min.y + h * 0.64), Align2::CENTER_CENTER, n, FontId::proportional(size), dark(c.stage));
    if c.image.is_some() || c.kind != Kind::Basic {
        // A tiny mark in the header for picture / choice / match cards.
        let m = pos2(face.min.x + 6.0, face.min.y + h * 0.15);
        p.circle_filled(m, 1.8, dark(c.stage));
    }
    if selected {
        p.rect_stroke(rect.expand(2.0), 4.0, Stroke::new(2.0, BLUE), StrokeKind::Outside);
    }
    if let (Stage::Learning, Some(from)) = (c.stage, c.back_to) {
        p.circle_filled(rect.left_top() + vec2(1.0, 1.0), 4.0, stage_color(from));
    }
    if let Some(pd) = &c.pending {
        let at = rect.right_bottom() + vec2(-2.0, -2.0);
        p.circle_filled(at, 6.5, if pd.right { GREEN } else { RED });
        p.circle_stroke(at, 6.5, Stroke::new(1.0, Color32::WHITE));
        let s = Stroke::new(1.6, Color32::WHITE);
        if pd.right {
            p.line_segment([at + vec2(-3.0, 0.0), at + vec2(-0.8, 2.4)], s);
            p.line_segment([at + vec2(-0.8, 2.4), at + vec2(3.2, -2.6)], s);
        } else {
            p.line_segment([at + vec2(-2.4, -2.4), at + vec2(2.4, 2.4)], s);
            p.line_segment([at + vec2(-2.4, 2.4), at + vec2(2.4, -2.4)], s);
        }
    }
    if c.mindmap.is_some() {
        mindmap::map_mark(p, rect.left_bottom() + vec2(5.0, -5.0), 3.5, dark(c.stage));
    }
    if c.is_due(t) {
        let pulse = 0.6 + 0.4 * ((time * 4.0).sin() as f32).abs();
        p.circle_filled(rect.right_top() + vec2(-1.0, 1.0), 5.0, mix(Color32::WHITE, RED, pulse));
        p.circle_stroke(rect.right_top() + vec2(-1.0, 1.0), 5.0, Stroke::new(1.0, Color32::WHITE));
    }
}

/// Fill a pie slice given as [centre, rim points...] (works past half a circle).
fn fill_fan(p: &Painter, pts: &[Pos2], color: Color32) {
    let mut mesh = egui::Mesh::default();
    for q in pts {
        mesh.colored_vertex(*q, color);
    }
    for i in 1..pts.len().saturating_sub(1) {
        mesh.add_triangle(0, i as u32, i as u32 + 1);
    }
    p.add(Shape::mesh(mesh));
}

/// The big break clock: a shrinking orange slice and the clock hand.
fn draw_break_clock(p: &Painter, c: Pos2, r: f32, frac: f32) {
    let col = stage_color(Stage::Min10);
    p.circle_filled(c, r, tint(Stage::Min10, 0.12));
    p.circle_stroke(c, r, Stroke::new(3.0, col));
    if frac > 0.0 {
        let steps = 96;
        let mut pts = vec![c];
        for i in 0..=steps {
            let a = -PI / 2.0 + TAU * frac * i as f32 / steps as f32;
            pts.push(c + vec2(a.cos(), a.sin()) * (r - 8.0));
        }
        fill_fan(p, &pts, tint(Stage::Min10, 0.55));
    }
    for i in 0..10 {
        let a = -PI / 2.0 + TAU * i as f32 / 10.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * (r - 6.0), c + d * (r - 1.0)], Stroke::new(2.0, col));
    }
    let a = -PI / 2.0 + TAU * frac;
    p.line_segment([c, c + vec2(a.cos(), a.sin()) * (r - 14.0)], Stroke::new(4.0, dark(Stage::Min10)));
    p.circle_filled(c, 6.0, dark(Stage::Min10));
}

fn draw_clock(p: &Painter, c: Pos2, r: f32, frac: f32, running: bool) {
    let col = if running { BLUE } else { MUTED };
    p.circle_filled(c, r, Color32::from_rgb(240, 242, 248));
    p.circle_stroke(c, r, Stroke::new(1.5, mix(col, Color32::WHITE, 0.4)));
    if frac > 0.0 && running {
        let steps = 48;
        let mut pts = vec![c];
        for i in 0..=steps {
            let a = -PI / 2.0 + TAU * frac * i as f32 / steps as f32;
            pts.push(c + vec2(a.cos(), a.sin()) * (r - 3.0));
        }
        fill_fan(p, &pts, tint(Stage::Learning, 0.45));
    }
    p.line_segment([c, c + vec2(0.0, -(r - 5.0))], Stroke::new(2.0, col));
    let a = -PI / 2.0 + TAU * frac;
    p.line_segment([c, c + vec2(a.cos(), a.sin()) * (r - 7.0)], Stroke::new(2.0, col));
    p.circle_filled(c, 2.5, col);
}

/// Places where card chips fit in a ring, leaving room for its label at the top.
fn ring_slots(c: Pos2, ri: f32, ro: f32, label_w: f32) -> Vec<Pos2> {
    let step_r = CHIP.y + 6.0;
    let rows = (((ro - ri) - 6.0) / step_r).floor().max(1.0) as usize;
    let used = rows as f32 * step_r;
    let first = (ri + ro) / 2.0 - used / 2.0 + step_r / 2.0;
    let mut out = Vec::new();
    for k in (0..rows).rev() {
        let r = first + k as f32 * step_r;
        let gap = (label_w / 2.0 + CHIP.x / 2.0) / r;
        let span = TAU - 2.0 * gap;
        let n = (span * r / (CHIP.x + 8.0)).floor().max(1.0) as usize;
        for i in 0..n {
            let a = -PI / 2.0 + gap + span * (i as f32 + 0.5) / n as f32;
            out.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    out.sort_by(|a, b| {
        let ang = |p: &Pos2| {
            let v = *p - c;
            let mut x = v.y.atan2(v.x) + PI / 2.0;
            if x < 0.0 {
                x += TAU;
            }
            x
        };
        ang(a).total_cmp(&ang(b))
    });
    out
}

/// Places inside the centre disc, row by row below its label.
fn disc_slots(c: Pos2, r: f32, top: f32, bottom: f32) -> Vec<Pos2> {
    let mut out = Vec::new();
    let sx = CHIP.x + 6.0;
    let sy = CHIP.y + 6.0;
    let mut y = top + sy / 2.0;
    while y + CHIP.y / 2.0 < bottom.min(c.y + r) {
        let dy = (y - c.y).abs() + CHIP.y / 2.0;
        if dy < r {
            let half = (r * r - dy * dy).sqrt() - CHIP.x / 2.0 - 4.0;
            if half > 0.0 {
                let n = ((2.0 * half) / sx).floor() as i32 + 1;
                let w = (n - 1) as f32 * sx;
                for i in 0..n {
                    out.push(pos2(c.x - w / 2.0 + i as f32 * sx, y));
                }
            }
        }
        y += sy;
    }
    out
}

fn place(out: &mut Vec<(Rect, Option<Card>, usize)>, slots: &[Pos2], list: &[Card]) {
    if slots.is_empty() {
        return;
    }
    if list.len() <= slots.len() {
        for (i, c) in list.iter().enumerate() {
            out.push((Rect::from_center_size(slots[i], CHIP), Some(c.clone()), 0));
        }
    } else {
        let shown = slots.len() - 1;
        for (i, c) in list.iter().take(shown).enumerate() {
            out.push((Rect::from_center_size(slots[i], CHIP), Some(c.clone()), 0));
        }
        out.push((Rect::from_center_size(slots[shown], CHIP), None, list.len() - shown));
    }
}

/// Like `place`, but spreads a few cards evenly around a ring.
fn place_spread(out: &mut Vec<(Rect, Option<Card>, usize)>, slots: &[Pos2], list: &[Card]) {
    if list.is_empty() || list.len() > slots.len() / 2 {
        place(out, slots, list);
        return;
    }
    let step = slots.len() as f32 / list.len() as f32;
    for (i, c) in list.iter().enumerate() {
        let k = ((i as f32 * step) as usize).min(slots.len() - 1);
        out.push((Rect::from_center_size(slots[k], CHIP), Some(c.clone()), 0));
    }
}
