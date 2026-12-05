//! Cards, learning stages and saving.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[cfg(test)]
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTE: f64 = 60.0;
pub const HOUR: f64 = 3600.0;
pub const DAY: f64 = 24.0 * HOUR;
pub const WEEK: f64 = 7.0 * DAY;
pub const MONTH: f64 = 30.0 * DAY;
pub const HALF_YEAR: f64 = 182.0 * DAY;

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Where a card is in the 5-step repeat schedule.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Stage {
    New,
    Learning,
    #[serde(alias = "Hour")]
    Min10,
    Day,
    Week,
    Month,
    HalfYear,
    Learned,
}

/// The waiting circles, from the inside out.
pub const WAITING: [Stage; 5] = [Stage::Min10, Stage::Day, Stage::Week, Stage::Month, Stage::HalfYear];

impl Stage {
    /// Where a card goes when the answer was right.
    pub fn next(self) -> Stage {
        match self {
            Stage::New | Stage::Learning => Stage::Min10,
            Stage::Min10 => Stage::Day,
            Stage::Day => Stage::Week,
            Stage::Week => Stage::Month,
            Stage::Month => Stage::HalfYear,
            Stage::HalfYear | Stage::Learned => Stage::Learned,
        }
    }

    pub fn wait(self) -> f64 {
        match self {
            Stage::Min10 => 10.0 * MINUTE,
            Stage::Day => DAY,
            Stage::Week => WEEK,
            Stage::Month => MONTH,
            Stage::HalfYear => HALF_YEAR,
            _ => 0.0,
        }
    }

    /// Fully learned: in the 6-month circle or done for good.
    pub fn fully_learned(self) -> bool {
        matches!(self, Stage::HalfYear | Stage::Learned)
    }

    pub fn is_waiting(self) -> bool {
        WAITING.contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            Stage::New => "New",
            Stage::Learning => "Learn now",
            Stage::Min10 => "10 min",
            Stage::Day => "1 day",
            Stage::Week => "1 week",
            Stage::Month => "1 month",
            Stage::HalfYear => "6 months",
            Stage::Learned => "Learned",
        }
    }

    /// How long the repeat should take.
    pub fn duration(self) -> &'static str {
        match self {
            Stage::Min10 => "~10 min",
            Stage::Day => "2–4 min",
            Stage::Week | Stage::Month | Stage::HalfYear => "~2 min",
            _ => "",
        }
    }

    /// What to do at this repeat.
    pub fn tip(self) -> &'static str {
        match self {
            Stage::New => "Not studied yet.",
            Stage::Learning => "Study it now, then flip and check yourself.",
            Stage::Min10 => "Repeat 10 minutes after studying to lock in peak recall.",
            Stage::Day => "After a day: recall the answer from memory, look only to fill gaps.",
            Stage::Week => "After a week: recall again, then compare to catch forgotten details.",
            Stage::Month => "After a month: recall once more and patch remaining gaps.",
            Stage::HalfYear => "After 6 months: a final check. Now it's in long-term memory.",
            Stage::Learned => "In long-term memory. Only needs an occasional nudge.",
        }
    }

    /// Share of "learned" this stage stands for, for the progress bar.
    pub fn weight(self) -> f32 {
        match self {
            Stage::New => 0.0,
            Stage::Learning => 0.10,
            Stage::Min10 => 0.20,
            Stage::Day => 0.40,
            Stage::Week => 0.60,
            Stage::Month => 0.80,
            // A card in the 6-month circle counts as fully learned: that
            // circle is only for repetition.
            Stage::HalfYear | Stage::Learned => 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    /// A question with an answer on the back.
    #[default]
    Basic,
    /// Several choices; any number of them can be right.
    Choice,
    /// Items on the left to be matched with items on the right.
    Match,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Basic => "Question & answer",
            Kind::Choice => "Multiple choice",
            Kind::Match => "Match pairs",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub text: String,
    pub correct: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Pair {
    pub left: String,
    pub right: String,
}

/// One line in a card's learning history.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventKind {
    Created,
    Right,
    Wrong,
    Moved,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Event {
    pub at: f64,
    pub kind: EventKind,
    pub from: Stage,
    pub to: Stage,
    /// e.g. "3 of 4 right"
    #[serde(default)]
    pub detail: String,
    /// For answers: how many seconds it took to answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secs: Option<f64>,
}

const HISTORY_MAX: usize = 300;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Card {
    pub id: u32,
    pub number: u32,
    pub title: String,
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub choices: Vec<Choice>,
    #[serde(default)]
    pub pairs: Vec<Pair>,
    /// File name of the one picture on the front (in the pictures folder).
    #[serde(default)]
    pub image: Option<String>,
    pub stage: Stage,
    /// When a waiting card should be repeated (seconds since 1970).
    #[serde(default)]
    pub due: f64,
    /// The circle a card came from when it was pulled into "Learn now"
    /// for a repeat: a right answer moves it one circle further from there.
    #[serde(default)]
    pub back_to: Option<Stage>,
    /// Last time it was answered (to rotate cards while learning).
    #[serde(default)]
    pub seen: f64,
    #[serde(default)]
    pub right: u32,
    #[serde(default)]
    pub wrong: u32,
    /// Everything that happened to this card, oldest first.
    #[serde(default)]
    pub history: Vec<Event>,
    /// How big the card is shown: 1, 2 or 4 times the normal card.
    #[serde(default = "one")]
    pub size: u8,
    /// Answered during the running learning session; applied when learning ends.
    #[serde(default)]
    pub pending: Option<Pending>,
    /// The card's own small mind map.
    #[serde(default)]
    pub mindmap: Option<MindMap>,
}

fn one() -> u8 {
    1
}

/// An answer given during a learning session, kept until the session ends.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Pending {
    pub right: bool,
    pub at: f64,
    #[serde(default)]
    pub detail: String,
    /// Seconds it took to answer.
    #[serde(default)]
    pub secs: Option<f64>,
}

impl Card {
    pub fn new(title: &str, front: &str, back: &str) -> Card {
        Card {
            id: 0,
            number: 0,
            title: title.into(),
            front: front.into(),
            back: back.into(),
            kind: Kind::Basic,
            choices: Vec::new(),
            pairs: Vec::new(),
            image: None,
            stage: Stage::New,
            due: 0.0,
            back_to: None,
            seen: 0.0,
            right: 0,
            wrong: 0,
            history: Vec::new(),
            pending: None,
            mindmap: None,
            size: 1,
        }
    }

    /// Apply an answer kept during the session. Returns true if there was one.
    /// Like `answer`, and keeps how many seconds the answer took.
    pub fn answer_timed(&mut self, right: bool, now: f64, detail: String, secs: Option<f64>) {
        self.answer(right, now, detail);
        if let Some(e) = self.history.last_mut() {
            e.secs = secs;
        }
    }

    /// Every answer given (oldest first): (right, seconds, when). An answer
    /// still waiting for the end of the session comes last.
    pub fn answers(&self) -> Vec<(bool, Option<f64>, f64)> {
        let mut v: Vec<(bool, Option<f64>, f64)> = self
            .history
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Right => Some((true, e.secs, e.at)),
                EventKind::Wrong => Some((false, e.secs, e.at)),
                _ => None,
            })
            .collect();
        if let Some(p) = &self.pending {
            v.push((p.right, p.secs, p.at));
        }
        v
    }

    pub fn finish_pending(&mut self, now: f64) -> bool {
        match self.pending.take() {
            Some(p) => {
                self.answer_timed(p.right, now, p.detail, p.secs);
                true
            }
            None => false,
        }
    }

    /// For the mind map's to-do ticks: is this card learned (or answered right now)?
    pub fn ticked(&self) -> bool {
        match &self.pending {
            Some(p) => p.right,
            None => !matches!(self.stage, Stage::New | Stage::Learning),
        }
    }

    fn log(&mut self, at: f64, kind: EventKind, from: Stage, detail: String) {
        self.history.push(Event { at, kind, from, to: self.stage, detail, secs: None });
        if self.history.len() > HISTORY_MAX {
            let extra = self.history.len() - HISTORY_MAX;
            self.history.drain(0..extra);
        }
    }

    pub fn is_due(&self, now: f64) -> bool {
        self.stage.is_waiting() && self.due <= now
    }

    /// "Done" cards were answered and wait for their next repeat, or are learned.
    pub fn is_done(&self, now: f64) -> bool {
        self.stage == Stage::Learned || (self.stage.is_waiting() && !self.is_due(now))
    }

    /// Put the card into a stage, starting its waiting time.
    pub fn move_to(&mut self, stage: Stage, now: f64) {
        let from = self.stage;
        if stage == Stage::Learning && self.stage.is_waiting() {
            self.back_to = Some(self.stage);
        } else if stage != Stage::Learning {
            self.back_to = None;
        }
        self.stage = stage;
        self.due = now + stage.wait();
        if from != stage {
            self.log(now, EventKind::Moved, from, String::new());
        }
    }

    /// Grade the card after flipping it.
    pub fn answer(&mut self, right: bool, now: f64, detail: String) {
        self.seen = now;
        let before = self.stage;
        if right {
            self.right += 1;
            let from = if self.stage == Stage::Learning {
                self.back_to.unwrap_or(Stage::Learning)
            } else {
                self.stage
            };
            let to = from.next();
            self.back_to = None;
            self.stage = to;
            self.due = now + to.wait();
        } else {
            self.wrong += 1;
            self.back_to = None;
            self.stage = Stage::Learning;
            self.due = now;
        }
        let kind = if right { EventKind::Right } else { EventKind::Wrong };
        self.log(now, kind, before, detail);
    }
}

/// How a multiple-choice answer went: (right picks, wrong picks, missed right ones).
pub fn score_choices(choices: &[Choice], picked: &[bool]) -> (usize, usize, usize) {
    let mut good = 0;
    let mut bad = 0;
    let mut missed = 0;
    for (i, c) in choices.iter().enumerate() {
        let p = picked.get(i).copied().unwrap_or(false);
        match (c.correct, p) {
            (true, true) => good += 1,
            (false, true) => bad += 1,
            (true, false) => missed += 1,
            (false, false) => {}
        }
    }
    (good, bad, missed)
}

/// A choice label at the start of an answer: "A)", "b.", "(C)", "1)", "2." ...
/// Returns (opening bracket, label, closing mark, the rest of the text).
fn split_label(t: &str) -> Option<(&str, String, char, &str)> {
    let s = t.trim_start();
    let (open, s) = match s.chars().next()? {
        '(' => ("(", &s[1..]),
        '[' => ("[", &s[1..]),
        _ => ("", s),
    };
    let first = s.chars().next()?;
    let label: String = if first.is_ascii_alphabetic() {
        first.to_string()
    } else if first.is_ascii_digit() {
        s.chars().take_while(|c| c.is_ascii_digit()).take(3).collect()
    } else {
        return None;
    };
    let after = &s[label.len()..];
    let delim = after.chars().next()?;
    let ok = match open {
        "(" => delim == ')',
        "[" => delim == ']',
        _ => matches!(delim, ')' | '.' | ':' | ']'),
    };
    if !ok {
        return None;
    }
    let rest = &after[delim.len_utf8()..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((open, label, delim, rest.trim_start()))
}

/// Do the answers start with A), B), C)... or 1., 2., 3. (in that order)?
pub fn labelled_choices(texts: &[&str]) -> bool {
    if texts.len() < 2 {
        return false;
    }
    let parts: Option<Vec<_>> = texts.iter().map(|t| split_label(t)).collect();
    let Some(parts) = parts else { return false };
    let letters = parts[0].1.chars().all(|c| c.is_ascii_alphabetic());
    parts.iter().enumerate().all(|(i, p)| {
        if letters {
            let c = p.1.chars().next().unwrap_or(' ');
            p.1.len() == 1 && c.is_ascii_alphabetic() && (c.to_ascii_uppercase() as u8).wrapping_sub(b'A') as usize == i
        } else {
            p.1.parse::<usize>().ok() == Some(i + 1)
        }
    })
}

/// The answers of a multiple-choice card in the order they are shown. When
/// every answer starts with A, B, C... or 1, 2, 3... (in that order), the
/// labels stay in order from the top while the answers are mixed: the top one
/// is always A, but it is a different answer each time.
pub fn shown_choices(texts: &[&str], order: &[usize]) -> Vec<String> {
    let plain = || order.iter().map(|i| texts.get(*i).copied().unwrap_or("").to_string()).collect();
    if texts.len() < 2 {
        return plain();
    }
    if !labelled_choices(texts) {
        return plain();
    }
    let parts: Vec<_> = texts.iter().filter_map(|t| split_label(t)).collect();
    let letters = parts[0].1.chars().all(|c| c.is_ascii_alphabetic());
    let upper = parts[0].1.chars().all(|c| c.is_ascii_uppercase());
    let (open, delim) = (parts[0].0, parts[0].2);
    order
        .iter()
        .enumerate()
        .map(|(pos, i)| {
            let label = if letters {
                let c = (b'A' + (pos as u8 % 26)) as char;
                if upper { c } else { c.to_ascii_lowercase() }.to_string()
            } else {
                (pos + 1).to_string()
            };
            let rest = parts.get(*i).map(|p| p.3).unwrap_or("");
            format!("{open}{label}{delim} {rest}")
        })
        .collect()
}

/// How many matches are right. `links[i]` is the pair whose right side was joined to left item i.
pub fn score_matches(links: &[Option<usize>]) -> usize {
    links.iter().enumerate().filter(|(i, l)| **l == Some(*i)).count()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Store {
    pub cards: Vec<Card>,
    pub next_id: u32,
    pub next_number: u32,
    #[serde(default = "default_session")]
    pub session_minutes: u32,
    /// Set once the learning time was moved to the new standard of one hour.
    #[serde(default)]
    pub session_v2: bool,
    /// The set's main mind map (its core node is the set's name).
    #[serde(default)]
    pub mindmap: MindMap,
    /// When the last learning session started (seconds since 1970).
    #[serde(default)]
    pub last_session: Option<f64>,
    /// While a learning session runs: when it ends. Kept so the session goes
    /// on if the program is closed and opened again.
    #[serde(default)]
    pub session_end: Option<f64>,
    /// Practice exam mode: only multiple-choice cards, no answers shown until
    /// the run is over, then a result.
    #[serde(default)]
    pub exam_mode: bool,
    /// Finished practice exam runs, oldest first.
    #[serde(default)]
    pub exams: Vec<ExamRun>,
    /// The practice exam run going on now.
    #[serde(default)]
    pub exam_open: Option<ExamRun>,
}

/// One question of a practice exam, as it was asked.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExamItem {
    pub card: u32,
    pub number: u32,
    pub title: String,
    pub question: String,
    pub choices: Vec<Choice>,
    /// What was picked, in the order of `choices`.
    pub picked: Vec<bool>,
    pub right: bool,
    #[serde(default)]
    pub secs: Option<f64>,
}

/// One practice exam run.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ExamRun {
    pub at: f64,
    #[serde(default)]
    pub finished: f64,
    pub items: Vec<ExamItem>,
}

impl ExamRun {
    pub fn right(&self) -> usize {
        self.items.iter().filter(|i| i.right).count()
    }

    /// Keep an answer (a second answer to the same card replaces the first).
    pub fn add(&mut self, card: &Card, picked: &[bool], secs: Option<f64>) -> bool {
        let (_, bad, missed) = score_choices(&card.choices, picked);
        let right = bad == 0 && missed == 0;
        let item = ExamItem {
            card: card.id,
            number: card.number,
            title: card.title.clone(),
            question: card.front.clone(),
            choices: card.choices.clone(),
            picked: picked.to_vec(),
            right,
            secs,
        };
        match self.items.iter_mut().find(|i| i.card == card.id) {
            Some(i) => *i = item,
            None => self.items.push(item),
        }
        right
    }
}

/// How many finished runs are kept.
pub const EXAMS_KEPT: usize = 200;

impl Store {
    /// Close the running practice exam and keep it. Returns its index.
    pub fn finish_exam(&mut self, now: f64) -> Option<usize> {
        let mut run = self.exam_open.take()?;
        if run.items.is_empty() {
            return None;
        }
        run.finished = now;
        self.exams.push(run);
        if self.exams.len() > EXAMS_KEPT {
            let extra = self.exams.len() - EXAMS_KEPT;
            self.exams.drain(0..extra);
        }
        Some(self.exams.len() - 1)
    }
}

pub const DEFAULT_SESSION: u32 = 60;

fn default_session() -> u32 {
    DEFAULT_SESSION
}

impl Store {
    /// End of a learning session: apply every answer kept in the centre.
    pub fn finish_session(&mut self, now: f64) -> usize {
        self.cards.iter_mut().filter(|c| c.pending.is_some()).map(|c| c.finish_pending(now)).filter(|x| *x).count()
    }

    /// "Next day": the answers of this session move into their circles, then
    /// everything moves one day on, as if a day had passed (cards waiting a day
    /// are due, cards waiting a week have one day less to go). Returns how many
    /// answers moved on and how many cards are due now.
    pub fn next_day(&mut self, now: f64) -> (usize, usize) {
        let moved = self.finish_session(now);
        self.session_end = None;
        for c in self.cards.iter_mut() {
            if c.stage.is_waiting() || c.due != 0.0 {
                c.due -= DAY;
            }
            if c.seen > 0.0 {
                c.seen -= DAY;
            }
            for e in c.history.iter_mut() {
                e.at -= DAY;
            }
        }
        if let Some(l) = self.last_session.as_mut() {
            *l -= DAY;
        }
        let due = self.cards.iter().filter(|c| c.is_due(now)).count();
        (moved, due)
    }

    pub fn by_number(&self, n: u32) -> Option<&Card> {
        self.cards.iter().find(|c| c.number == n)
    }

    /// Remove a card and every mind-map attachment to it.
    pub fn delete(&mut self, id: u32) -> Option<Card> {
        let i = self.cards.iter().position(|c| c.id == id)?;
        let c = self.cards.remove(i);
        self.mindmap.detach_card(id);
        for other in self.cards.iter_mut() {
            if let Some(m) = other.mindmap.as_mut() {
                m.detach_card(id);
            }
        }
        Some(c)
    }

    pub fn progress(&self) -> f32 {
        if self.cards.is_empty() {
            return 0.0;
        }
        self.cards.iter().map(|c| c.stage.weight()).sum::<f32>() / self.cards.len() as f32
    }

    pub fn add(&mut self, mut card: Card) -> u32 {
        self.next_id += 1;
        self.next_number += 1;
        card.id = self.next_id;
        card.number = self.next_number;
        let t = now();
        card.due = t + card.stage.wait();
        card.log(t, EventKind::Created, Stage::New, String::new());
        let id = card.id;
        self.cards.push(card);
        id
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    pub fn get(&self, id: u32) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn samples() -> Store {
        let mut s = Store {
            session_minutes: DEFAULT_SESSION,
            session_v2: true,
            ..Default::default()
        };
        let t = now();
        let list: [(&str, &str, &str, Stage, f64); 12] = [
            ("Capital of France", "What is the capital of France?", "Paris", Stage::Learned, 0.0),
            ("Photosynthesis", "What do plants make from light, water and CO2?", "Sugar (glucose) and oxygen", Stage::Month, 12.0 * DAY),
            ("Pythagoras", "What does the Pythagorean theorem say?", "a² + b² = c² in a right triangle", Stage::Week, 3.0 * DAY),
            ("Water formula", "What is the chemical formula of water?", "H2O", Stage::Day, -2.0 * HOUR),
            ("Speed of light", "About how fast is light in a vacuum?", "About 300,000 km per second", Stage::Day, 5.0 * HOUR),
            ("Hello in Spanish", "How do you say \"hello\" in Spanish?", "Hola", Stage::Min10, -2.0 * MINUTE),
            ("Moon landing", "In which year did people first walk on the Moon?", "1969", Stage::Min10, 6.0 * MINUTE),
            ("Mitochondria", "What is the job of mitochondria in a cell?", "They make energy (ATP) for the cell", Stage::HalfYear, 90.0 * DAY),
            ("Boiling point", "At what temperature does water boil at sea level?", "100 °C (212 °F)", Stage::New, 0.0),
            ("Longest river", "Which river is usually named the longest on Earth?", "The Nile", Stage::New, 0.0),
            ("Binary 1010", "What is the binary number 1010 in decimal?", "10", Stage::New, 0.0),
            ("Prime number", "What is a prime number?", "A whole number above 1 that only divides by 1 and itself", Stage::New, 0.0),
        ];
        let push = |s: &mut Store, card: Card, stage: Stage, due_in: f64| {
            let id = s.add(card);
            if let Some(c) = s.get_mut(id) {
                c.stage = stage;
                c.due = t + due_in;
            }
        };
        for (title, front, back, stage, due_in) in list {
            push(&mut s, Card::new(title, front, back), stage, due_in);
        }

        let mut planets = Card::new("Planets", "Which of these are planets?", "");
        planets.kind = Kind::Choice;
        planets.choices = [("Mars", true), ("The Moon", false), ("Venus", true), ("The Sun", false)]
            .iter()
            .map(|(t, c)| Choice { text: t.to_string(), correct: *c })
            .collect();
        push(&mut s, planets, Stage::Learning, 0.0);

        let mut capitals = Card::new("Capitals", "Match each country with its capital.", "");
        capitals.kind = Kind::Match;
        capitals.pairs = [("Germany", "Berlin"), ("Spain", "Madrid"), ("Japan", "Tokyo"), ("Canada", "Ottawa")]
            .iter()
            .map(|(l, r)| Pair { left: l.to_string(), right: r.to_string() })
            .collect();
        push(&mut s, capitals, Stage::Learning, 0.0);

        let mut rainbow = Card::new("Rainbow colours", "Which colours are in a rainbow?", "");
        rainbow.kind = Kind::Choice;
        rainbow.choices = [("Red", true), ("Brown", false), ("Green", true), ("Violet", true), ("Black", false)]
            .iter()
            .map(|(t, c)| Choice { text: t.to_string(), correct: *c })
            .collect();
        push(&mut s, rainbow, Stage::New, 0.0);

        // A small example mind map for the set, and one for the "Capitals" card.
        let id_of = |s: &Store, title: &str| s.cards.iter().find(|c| c.title == title).map(|c| c.id).unwrap_or(0);
        let mut m = MindMap::with_core("Sample cards");
        let core = m.core().map(|n| n.id).unwrap_or(0);
        let tree: [(&str, &str, &[(&str, &[&str])]); 4] = [
            ("Science", "covers", &[("Biology", &["Photosynthesis", "Mitochondria"]), ("Physics", &["Speed of light", "Boiling point"]), ("Chemistry", &["Water formula"])]),
            ("Geography", "covers", &[("Cities", &["Capital of France", "Capitals"]), ("Rivers", &["Longest river"])]),
            ("Maths", "covers", &[("Geometry", &["Pythagoras"]), ("Numbers", &["Binary 1010", "Prime number"])]),
            ("Space", "covers", &[("Planets", &["Planets"]), ("History", &["Moon landing"])]),
        ];
        let mut physics = 0;
        let mut space = 0;
        for (top, branch, kids) in tree {
            let t_id = m.add_child(core, top, branch).unwrap_or(0);
            if top == "Space" {
                space = t_id;
            }
            for (kid, cards) in kids.iter() {
                let k_id = m.add_child(t_id, kid, "has").unwrap_or(0);
                if *kid == "Physics" {
                    physics = k_id;
                }
                for c in cards.iter() {
                    m.attach_card(k_id, id_of(&s, c));
                }
            }
        }
        m.connect(physics, space, "explains");
        s.mindmap = m;

        let cap = id_of(&s, "Capitals");
        if let Some(c) = s.get_mut(cap) {
            let mut cm = MindMap::with_core("Capitals");
            let core = cm.core().map(|n| n.id).unwrap_or(0);
            for (region, pairs) in [("Europe", &["Berlin", "Madrid"][..]), ("Asia", &["Tokyo"][..]), ("America", &["Ottawa"][..])] {
                let r = cm.add_child(core, region, "in").unwrap_or(0);
                for p in pairs {
                    cm.add_child(r, p, "capital");
                }
            }
            c.mindmap = Some(cm);
        }
        s
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LEARNING_CIRCLES_DATA") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let base = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(home)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"))
    };
    base.join("LearningCircles")
}

pub fn data_file() -> PathBuf {
    data_dir().join("cards.json")
}

pub fn pictures_dir() -> PathBuf {
    data_dir().join("pictures")
}

pub fn load(path: &PathBuf) -> Option<Store> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut s: Store = serde_json::from_str(&text).ok()?;
    if s.session_minutes == 0 {
        s.session_minutes = DEFAULT_SESSION;
    }
    Some(s)
}

/// Take the picture on the clipboard and save it as a PNG; returns its file name.
pub fn paste_picture() -> Result<String, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("No clipboard: {e}"))?;
    let img = cb
        .get_image()
        .map_err(|_| "There is no picture on the clipboard. Copy a picture first.".to_string())?;
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
        .ok_or("The picture on the clipboard could not be read.")?;
    let max = 1200u32;
    let rgba = if rgba.width() > max || rgba.height() > max {
        let k = max as f32 / rgba.width().max(rgba.height()) as f32;
        image::imageops::resize(
            &rgba,
            ((rgba.width() as f32 * k) as u32).max(1),
            ((rgba.height() as f32 * k) as u32).max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        rgba
    };
    let dir = pictures_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("picture-{}.png", (now() * 1000.0) as u64);
    rgba.save(dir.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn remove_picture(name: &str) {
    if !name.contains(['/', '\\']) {
        let _ = std::fs::remove_file(pictures_dir().join(name));
    }
}

/// One named set of cards.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CardSet {
    pub name: String,
    #[serde(default)]
    pub created: f64,
    pub store: Store,
}

/// The database: every card set and which one is open.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Library {
    pub current: usize,
    pub sets: Vec<CardSet>,
    /// While a break runs: when it ends (seconds since 1970). Kept so the
    /// break goes on even if the program is closed and opened again.
    #[serde(default)]
    pub break_end: Option<f64>,
    /// AI assistants may connect to the open window (the MCP server in the app).
    #[serde(default)]
    pub mcp_on: bool,
}

/// How long the break after learning lasts.
pub const BREAK_SECS: f64 = 10.0 * MINUTE;

pub const BACKUPS_KEPT: usize = 5;

impl Library {
    pub fn fresh() -> Library {
        Library {
            current: 0,
            sets: vec![CardSet { name: "Sample cards".into(), created: now(), store: Store::samples() }],
            break_end: None,
            mcp_on: false,
        }
    }

    pub fn fix(&mut self) {
        if self.sets.is_empty() {
            self.sets.push(CardSet { name: "My cards".into(), created: now(), store: Store::default() });
        }
        if self.current >= self.sets.len() {
            self.current = 0;
        }
        for set in &mut self.sets {
            if set.store.session_minutes == 0 || !set.store.session_v2 {
                set.store.session_minutes = DEFAULT_SESSION;
                set.store.session_v2 = true;
            }
        }
    }
}

pub fn library_file() -> PathBuf {
    data_dir().join("library.json")
}

pub fn backups_dir() -> PathBuf {
    data_dir().join("backups")
}

/// Read the database; a single older cards file becomes the set "My cards".
pub fn load_library() -> Option<Library> {
    if let Ok(text) = std::fs::read_to_string(library_file()) {
        if let Ok(mut lib) = serde_json::from_str::<Library>(&text) {
            lib.fix();
            return Some(lib);
        }
    }
    let old = load(&data_file())?;
    let mut lib = Library {
        current: 0,
        sets: vec![CardSet { name: "My cards".into(), created: now(), store: old }],
        break_end: None,
        mcp_on: false,
    };
    lib.fix();
    Some(lib)
}

pub fn save_library(lib: &Library) -> std::io::Result<()> {
    let path = library_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Every save writes its own temporary file, so two saves at once never collide.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = path.with_file_name(format!("library.json.{}-{nanos}-{n}.tmp", std::process::id()));
    let text = serde_json::to_string_pretty(lib).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Held while the database is read-changed-written, so the window and the
/// MCP server never write it at the same moment. Removed when dropped.
pub struct LibraryLock(PathBuf);

impl Drop for LibraryLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Wait (at most 3 seconds) for the database lock. A lock older than
/// 10 seconds was left behind by a crash and is taken over.
pub fn lock_library() -> Option<LibraryLock> {
    use std::io::Write;
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("library.lock");
    let start = std::time::Instant::now();
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                return Some(LibraryLock(path));
            }
            Err(_) => {
                let stale = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|e| e.as_secs() >= 10);
                if stale {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                if start.elapsed().as_millis() > 3000 {
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
    }
}

fn js<T: Serialize>(x: &T) -> String {
    serde_json::to_string(x).unwrap_or_default()
}

/// Three-way merge when the database changed on disk while this window also
/// changed it: `base` is what the window last read or wrote, `ours` its state
/// now, `disk` the file now. What only one side changed is kept from that side;
/// where both changed the same thing, the window wins. Cards both sides created
/// are all kept.
pub fn merge_libraries(base: &Library, ours: &Library, disk: Library) -> Library {
    let key = |s: &CardSet| s.created.to_bits();
    let mut sets = Vec::new();
    for o in &ours.sets {
        let b = base.sets.iter().find(|s| key(s) == key(o));
        let d = disk.sets.iter().find(|s| key(s) == key(o));
        match (b, d) {
            (Some(b), None) => {
                if js(o) != js(b) {
                    sets.push(o.clone());
                }
            }
            (Some(b), Some(d)) => sets.push(CardSet {
                name: if o.name == b.name { d.name.clone() } else { o.name.clone() },
                created: o.created,
                store: merge_store(&b.store, &o.store, &d.store),
            }),
            (None, _) => sets.push(o.clone()),
        }
    }
    for d in &disk.sets {
        if !ours.sets.iter().any(|s| key(s) == key(d)) && !base.sets.iter().any(|s| key(s) == key(d)) {
            sets.push(d.clone());
        }
    }
    let ours_cur = ours.sets.get(ours.current).map(key);
    let base_cur = base.sets.get(base.current).map(key);
    let disk_cur = disk.sets.get(disk.current).map(key);
    let want = if ours_cur == base_cur { disk_cur.or(ours_cur) } else { ours_cur };
    let mut lib = Library {
        current: sets.iter().position(|s| Some(key(s)) == want).unwrap_or(0),
        sets,
        break_end: ours.break_end,
        mcp_on: ours.mcp_on,
    };
    lib.fix();
    lib
}

fn merge_store(b: &Store, o: &Store, d: &Store) -> Store {
    let mut s = o.clone();
    if js(&o.mindmap) == js(&b.mindmap) {
        s.mindmap = d.mindmap.clone();
    }
    if o.session_minutes == b.session_minutes {
        s.session_minutes = d.session_minutes;
    }
    if o.last_session == b.last_session {
        s.last_session = d.last_session;
    }
    if o.session_end == b.session_end {
        s.session_end = d.session_end;
    }
    if o.exam_mode == b.exam_mode {
        s.exam_mode = d.exam_mode;
    }
    // Practice exams: every run either side kept.
    for run in &d.exams {
        if !s.exams.iter().any(|r| r.at.to_bits() == run.at.to_bits()) {
            s.exams.push(run.clone());
        }
    }
    s.exams.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut ids: Vec<u32> = o.cards.iter().map(|c| c.id).collect();
    for c in &d.cards {
        if !ids.contains(&c.id) {
            ids.push(c.id);
        }
    }
    let mut cards = Vec::new();
    let mut extra = Vec::new();
    for id in ids {
        let (bc, oc, dc) = (b.get(id), o.get(id), d.get(id));
        if js(&oc) == js(&bc) {
            if let Some(dc) = dc {
                cards.push(dc.clone());
            }
        } else if let Some(oc) = oc {
            cards.push(oc.clone());
            if let (None, Some(dc)) = (bc, dc) {
                if js(dc) != js(oc) {
                    extra.push(dc.clone());
                }
            }
        }
    }
    s.next_id = o.next_id.max(d.next_id).max(cards.iter().map(|c| c.id).max().unwrap_or(0));
    s.next_number = o.next_number.max(d.next_number).max(cards.iter().map(|c| c.number).max().unwrap_or(0));
    for mut c in extra {
        s.next_id += 1;
        s.next_number += 1;
        c.id = s.next_id;
        c.number = s.next_number;
        cards.push(c);
    }
    s.cards = cards;
    s
}

/// Copy the database into the backups folder and keep only the newest copies.
pub fn backup_library() -> std::io::Result<()> {
    let src = library_file();
    if !src.exists() {
        return Ok(());
    }
    let dir = backups_dir();
    std::fs::create_dir_all(&dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    std::fs::copy(&src, dir.join(format!("library-{stamp}.json")))?;
    let mut copies = backup_names();
    while copies.len() > BACKUPS_KEPT {
        let oldest = copies.remove(0);
        let _ = std::fs::remove_file(dir.join(oldest));
    }
    Ok(())
}

/// Backup file names, oldest first.
pub fn backup_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(backups_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with("library-") && n.ends_with(".json"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// "in 42 min", "in 5 h", "in 3 days".
pub fn until(secs: f64) -> String {
    if secs <= 0.0 {
        return "repeat now!".into();
    }
    let m = (secs / 60.0).ceil() as i64;
    if m < 60 {
        format!("in {m} min")
    } else if m < 60 * 24 {
        let h = (secs / HOUR).round() as i64;
        format!("in {h} h")
    } else {
        let d = (secs / DAY).round() as i64;
        if d == 1 {
            "in 1 day".into()
        } else {
            format!("in {d} days")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(stage: Stage) -> Card {
        let mut c = Card::new("t", "f", "b");
        c.stage = stage;
        c
    }

    #[test]
    fn labels_stay_in_order_when_answers_are_mixed() {
        let t = ["A) Mars", "B) The Moon", "C) Venus", "D) The Sun"];
        assert_eq!(shown_choices(&t, &[2, 0, 3, 1]), vec!["A) Venus", "B) Mars", "C) The Sun", "D) The Moon"]);
        let n = ["1. red", "2. green", "3. blue"];
        assert_eq!(shown_choices(&n, &[1, 2, 0]), vec!["1. green", "2. blue", "3. red"]);
        let b = ["(a) x", "(b) y"];
        assert_eq!(shown_choices(&b, &[1, 0]), vec!["(a) y", "(b) x"]);
        // No labels, labels out of order, or numbers that are values: unchanged.
        let plain = ["Mars", "Venus"];
        assert_eq!(shown_choices(&plain, &[1, 0]), vec!["Venus", "Mars"]);
        let odd = ["B) x", "A) y"];
        assert_eq!(shown_choices(&odd, &[1, 0]), vec!["A) y", "B) x"]);
        let vals = ["1.5 litres", "2.5 litres"];
        assert_eq!(shown_choices(&vals, &[1, 0]), vec!["2.5 litres", "1.5 litres"]);
    }

    #[test]
    fn practice_exam_runs_are_kept() {
        let mut s = Store::default();
        let mut c = card(Stage::Learning);
        c.kind = Kind::Choice;
        c.choices = vec![Choice { text: "A".into(), correct: true }, Choice { text: "B".into(), correct: false }];
        let id = s.add(c);
        let c = s.get(id).unwrap().clone();
        let mut run = ExamRun { at: 5.0, ..Default::default() };
        assert!(!run.add(&c, &[true, true], Some(3.0)));
        assert!(run.add(&c, &[true, false], Some(4.0))); // answered again: replaces
        assert_eq!((run.items.len(), run.right()), (1, 1));
        s.exam_open = Some(run);
        assert_eq!(s.finish_exam(9.0), Some(0));
        assert!(s.exam_open.is_none() && s.exams[0].finished == 9.0);
        s.exam_open = Some(ExamRun::default());
        assert_eq!(s.finish_exam(10.0), None, "an empty run is not kept");
    }

    #[test]
    fn next_day_moves_everything_one_day_on() {
        let t = 1_000_000.0;
        let mut s = Store::default();
        let d = s.add(card(Stage::New));
        let w = s.add(card(Stage::New));
        let p = s.add(card(Stage::New));
        s.get_mut(d).unwrap().move_to(Stage::Day, t);
        s.get_mut(w).unwrap().move_to(Stage::Week, t);
        s.get_mut(p).unwrap().move_to(Stage::Learning, t);
        s.get_mut(p).unwrap().pending = Some(Pending { right: true, at: t, detail: String::new(), secs: None });
        s.last_session = Some(t);
        let (moved, due) = s.next_day(t);
        assert_eq!(moved, 1);
        assert_eq!(due, 2); // the day card and the 10-minute card; the week card waits 6 more days
        assert!(s.get(d).unwrap().is_due(t));
        let wk = s.get(w).unwrap();
        assert_eq!(wk.stage, Stage::Week);
        assert!((wk.due - (t + 6.0 * DAY)).abs() < 1.0);
        assert_eq!(s.get(p).unwrap().stage, Stage::Min10);
        assert_eq!(s.last_session, Some(t - DAY));
        assert!(Stage::HalfYear.fully_learned() && Stage::HalfYear.weight() == 1.0);
    }

    #[test]
    fn right_answers_climb_the_five_circles() {
        let t = 1000.0;
        let mut c = card(Stage::New);
        c.move_to(Stage::Learning, t);
        c.answer(true, t, String::new());
        assert_eq!(c.stage, Stage::Min10);
        assert_eq!(c.due, t + 600.0);
        for want in [Stage::Day, Stage::Week, Stage::Month, Stage::HalfYear, Stage::Learned] {
            c.answer(true, t, String::new());
            assert_eq!(c.stage, want);
        }
    }

    #[test]
    fn pulled_into_centre_keeps_its_circle() {
        let t = 1000.0;
        let mut c = card(Stage::Week);
        c.move_to(Stage::Learning, t);
        assert_eq!(c.back_to, Some(Stage::Week));
        c.answer(true, t, String::new());
        assert_eq!(c.stage, Stage::Month);
    }

    #[test]
    fn wrong_answer_means_learn_again() {
        let t = 1000.0;
        let mut c = card(Stage::Month);
        c.move_to(Stage::Learning, t);
        c.answer(false, t, String::new());
        assert_eq!(c.stage, Stage::Learning);
        assert_eq!(c.back_to, None);
        c.answer(true, t, String::new());
        assert_eq!(c.stage, Stage::Min10);
        let kinds: Vec<EventKind> = c.history.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec![EventKind::Moved, EventKind::Wrong, EventKind::Right]);
    }

    #[test]
    fn old_saved_hour_stage_still_loads() {
        let s: Stage = serde_json::from_str("\"Hour\"").unwrap();
        assert_eq!(s, Stage::Min10);
    }

    #[test]
    fn scoring() {
        let ch = vec![
            Choice { text: "a".into(), correct: true },
            Choice { text: "b".into(), correct: false },
            Choice { text: "c".into(), correct: true },
        ];
        assert_eq!(score_choices(&ch, &[true, true, false]), (1, 1, 1));
        assert_eq!(score_matches(&[Some(0), Some(2), Some(1)]), 1);
    }
}

// ---------------------------------------------------------------------- mind maps

/// A mind map: a tree of headlines (each with the name of the branch leading
/// to it), free connections with titles, and cards attached to headlines.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct MindMap {
    pub nodes: Vec<MapNode>,
    #[serde(default)]
    pub links: Vec<MapLink>,
    #[serde(default)]
    pub next_id: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MapNode {
    pub id: u32,
    pub title: String,
    /// None for the core node.
    #[serde(default)]
    pub parent: Option<u32>,
    /// The name of the branch from the parent to this node.
    #[serde(default)]
    pub branch: String,
    pub x: f32,
    pub y: f32,
    /// Ids of attached cards.
    #[serde(default)]
    pub cards: Vec<u32>,
    /// A practice exam headline: only multiple-choice cards can be attached,
    /// and learning its cards is always a practice exam.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exam: bool,
    /// A timer for learning this headline's cards, in minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MapLink {
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub label: String,
}

impl MindMap {
    pub fn with_core(title: &str) -> MindMap {
        let mut m = MindMap::default();
        m.ensure_core(title);
        m
    }

    pub fn ensure_core(&mut self, title: &str) {
        if self.nodes.iter().all(|n| n.parent.is_some()) {
            let id = self.next_id.max(self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(0));
            self.nodes.insert(0, MapNode { id, title: title.into(), parent: None, branch: String::new(), x: 0.0, y: 0.0, cards: vec![], exam: false, minutes: None });
            self.next_id = id + 1;
        }
    }

    pub fn core(&self) -> Option<&MapNode> {
        self.nodes.iter().find(|n| n.parent.is_none())
    }

    pub fn node(&self, id: u32) -> Option<&MapNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: u32) -> Option<&mut MapNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn depth(&self, id: u32) -> usize {
        let mut d = 0;
        let mut cur = self.node(id).and_then(|n| n.parent);
        while let Some(p) = cur {
            d += 1;
            if d > 64 {
                break;
            }
            cur = self.node(p).and_then(|n| n.parent);
        }
        d
    }

    /// The first-level node this node hangs under (for its colour).
    pub fn top_branch(&self, id: u32) -> Option<u32> {
        let mut cur = id;
        for _ in 0..64 {
            let n = self.node(cur)?;
            match n.parent {
                None => return None,
                Some(p) if self.node(p).is_some_and(|pn| pn.parent.is_none()) => return Some(cur),
                Some(p) => cur = p,
            }
        }
        None
    }

    pub fn children(&self, id: u32) -> Vec<u32> {
        self.nodes.iter().filter(|n| n.parent == Some(id)).map(|n| n.id).collect()
    }

    pub fn subtree(&self, id: u32) -> Vec<u32> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            let kids = self.children(out[i]);
            for k in kids {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
            i += 1;
        }
        out
    }

    /// Add a headline under `parent`; it is placed away from the core.
    pub fn add_child(&mut self, parent: u32, title: &str, branch: &str) -> Option<u32> {
        let p = self.node(parent)?.clone();
        let siblings = self.children(parent).len() as f32;
        let (x, y) = match p.parent {
            None => {
                // Classic mind map: right side first, then the left, then above and below.
                const ANGLES: [f32; 8] = [-35.0, 35.0, 145.0, 215.0, 0.0, 180.0, -90.0, 90.0];
                let k = siblings as usize;
                let a = (ANGLES[k % 8] + 12.0 * (k / 8) as f32).to_radians();
                let ring = 1.0 + 0.35 * (k / 8) as f32;
                (p.x + a.cos() * 250.0 * ring, p.y + a.sin() * 165.0 * ring)
            }
            Some(gp) => {
                // Further out on the same side, fanned up and down.
                let g = self.node(gp).cloned().unwrap_or(p.clone());
                let side = if p.x < g.x - 1.0 { -1.0 } else { 1.0 };
                let k = siblings as i32;
                let step = ((k + 1) / 2) as f32 * 68.0;
                let off = if k % 2 == 1 { -step } else { step };
                (p.x + side * 175.0, p.y + off)
            }
        };
        let id = self.next_id.max(self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(0));
        self.next_id = id + 1;
        self.nodes.push(MapNode { id, title: title.into(), parent: Some(parent), branch: branch.into(), x, y, cards: vec![], exam: false, minutes: None });
        Some(id)
    }

    /// Remove a headline and everything under it (never the core).
    pub fn remove(&mut self, id: u32) -> bool {
        if self.node(id).is_none_or(|n| n.parent.is_none()) {
            return false;
        }
        let gone = self.subtree(id);
        self.nodes.retain(|n| !gone.contains(&n.id));
        self.links.retain(|l| !gone.contains(&l.from) && !gone.contains(&l.to));
        true
    }

    pub fn connect(&mut self, from: u32, to: u32, label: &str) -> bool {
        if from == to || self.node(from).is_none() || self.node(to).is_none() {
            return false;
        }
        if self.links.iter().any(|l| (l.from == from && l.to == to) || (l.from == to && l.to == from)) {
            return false;
        }
        self.links.push(MapLink { from, to, label: label.into() });
        true
    }

    pub fn attach_card(&mut self, node: u32, card: u32) -> bool {
        match self.node_mut(node) {
            Some(n) if !n.cards.contains(&card) => {
                n.cards.push(card);
                true
            }
            _ => false,
        }
    }

    pub fn detach_card(&mut self, card: u32) {
        for n in self.nodes.iter_mut() {
            n.cards.retain(|c| *c != card);
        }
    }

    /// More than just the core node.
    pub fn has_content(&self) -> bool {
        self.nodes.len() > 1
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    #[test]
    fn merge_keeps_cards_made_at_the_same_time() {
        let mut base = Library::fresh();
        base.sets[0].store = Store::default();
        let mut ours = base.clone();
        let mut disk = base.clone();
        ours.sets[0].store.add(Card::new("window", "q", "a"));
        disk.sets[0].store.add(Card::new("assistant 1", "q", "a"));
        disk.sets[0].store.add(Card::new("assistant 2", "q", "a"));
        let m = merge_libraries(&base, &ours, disk);
        let st = &m.sets[0].store;
        let mut titles: Vec<&str> = st.cards.iter().map(|c| c.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["assistant 1", "assistant 2", "window"]);
        let ids: BTreeSet<u32> = st.cards.iter().map(|c| c.id).collect();
        let nums: BTreeSet<u32> = st.cards.iter().map(|c| c.number).collect();
        assert_eq!((ids.len(), nums.len()), (3, 3));
    }

    #[test]
    fn tree_and_links() {
        let mut m = MindMap::with_core("Car");
        let core = m.core().unwrap().id;
        let motor = m.add_child(core, "Motor", "contains").unwrap();
        let piston = m.add_child(motor, "Piston", "has").unwrap();
        let wheel = m.add_child(core, "Wheels", "rolls on").unwrap();
        assert_eq!(m.depth(piston), 2);
        assert_eq!(m.top_branch(piston), Some(motor));
        assert!(m.connect(piston, wheel, "drives"));
        assert!(!m.connect(wheel, piston, "again"));
        assert!(m.attach_card(motor, 7));
        assert!(m.remove(motor));
        assert!(m.node(piston).is_none());
        assert!(m.links.is_empty());
        assert!(!m.remove(core));
    }

    #[test]
    fn session_answers_wait_until_the_end() {
        let mut s = Store::default();
        let id = s.add(Card::new("t", "f", "b"));
        let c = s.get_mut(id).unwrap();
        c.stage = Stage::Learning;
        c.pending = Some(Pending { right: true, at: 1.0, detail: String::new(), secs: Some(7.5) });
        assert!(c.ticked());
        assert_eq!(s.finish_session(100.0), 1);
        assert_eq!(s.get(id).unwrap().stage, Stage::Min10);
        assert_eq!(s.get(id).unwrap().answers().last().map(|a| (a.0, a.1)), Some((true, Some(7.5))));
        assert!(s.get(id).unwrap().pending.is_none());
    }
}
