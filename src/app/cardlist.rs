//! The card list: every card of the set as a list, with a search over the
//! headlines and everything written on the cards.

use super::*;
use egui::text::{LayoutJob, TextFormat};

#[derive(Default)]
pub(super) struct CardList {
    pub query: String,
    pub focus: bool,
}

/// Everything written on a card, one part per line.
fn card_parts(c: &Card) -> Vec<String> {
    let mut v = vec![c.front.clone(), c.back.clone()];
    v.extend(c.choices.iter().map(|x| x.text.clone()));
    v.extend(c.pairs.iter().map(|p| format!("{} → {}", p.left, p.right)));
    v.retain(|s| !s.trim().is_empty());
    v
}

fn words_of(q: &str) -> Vec<String> {
    q.split_whitespace().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).collect()
}

/// Every word is in the headline or somewhere on the card.
fn card_matches(c: &Card, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let all = format!("{}\n{}", c.title, card_parts(c).join("\n")).to_lowercase();
    words.iter().all(|w| all.contains(w.as_str()))
}

/// The part of the card to show under the headline: where a searched word is, or the question.
fn snippet(c: &Card, words: &[String]) -> String {
    let parts = card_parts(c);
    let hit = parts.iter().find(|p| {
        let l = p.to_lowercase();
        words.iter().any(|w| l.contains(w.as_str()))
    });
    let text = hit.or(parts.first()).cloned().unwrap_or_default().replace('\n', " ");
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 110 {
        return text;
    }
    // Start a little before the first hit.
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let mut start = 0;
    if let Some(w) = words.first() {
        let wc: Vec<char> = w.chars().collect();
        if let Some(i) = (0..lower.len()).find(|i| lower[*i..].starts_with(&wc)) {
            start = i.saturating_sub(30);
        }
    }
    let end = (start + 110).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    if start > 0 {
        s = format!("…{s}");
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

/// Text with the searched words marked.
fn highlighted(text: &str, words: &[String], size: f32, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    let lower: Vec<char> = text.chars().flat_map(|c| c.to_lowercase().next()).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut marks = vec![false; chars.len()];
    if lower.len() == chars.len() {
        for w in words {
            let wc: Vec<char> = w.chars().collect();
            if wc.is_empty() {
                continue;
            }
            let mut i = 0;
            while i + wc.len() <= lower.len() {
                if lower[i..i + wc.len()] == wc[..] {
                    for m in marks.iter_mut().skip(i).take(wc.len()) {
                        *m = true;
                    }
                    i += wc.len();
                } else {
                    i += 1;
                }
            }
        }
    }
    let mut i = 0;
    while i < chars.len() {
        let on = marks[i];
        let mut j = i;
        while j < chars.len() && marks[j] == on {
            j += 1;
        }
        let piece: String = chars[i..j].iter().collect();
        let mut f = TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
        if on {
            f.background = Color32::from_rgb(255, 232, 140);
            f.color = INK;
        }
        job.append(&piece, 0.0, f);
        i = j;
    }
    job
}

impl LearnApp {
    pub(super) fn list_screen(&mut self, ui: &mut egui::Ui) {
        let Some(mut lv) = self.list_view.take() else { return };
        let t = now();
        let time = ui.input(|i| i.time);
        let words = words_of(&lv.query);
        let mut cards: Vec<Card> = self.store.cards.iter().filter(|c| card_matches(c, &words)).cloned().collect();
        cards.sort_by_key(|c| c.number);
        let total = self.store.cards.len();
        let mut act: Option<CardAct> = None;

        let full = ui.max_rect().shrink2(vec2(18.0, 10.0));
        ui.scope_builder(UiBuilder::new().max_rect(full).layout(Layout::top_down(Align::Min)), |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut lv.query)
                        .hint_text("Search the headlines and the text on the cards")
                        .desired_width((full.width() - 260.0).clamp(240.0, 560.0))
                        .font(FontId::proportional(16.0))
                        .margin(vec2(10.0, 7.0)),
                );
                if lv.focus {
                    r.request_focus();
                    lv.focus = false;
                }
                if !lv.query.is_empty() && ui.button("× Clear").clicked() {
                    lv.query.clear();
                }
                let msg = if words.is_empty() {
                    format!("{total} cards")
                } else if cards.len() == 1 {
                    format!("1 of {total} cards")
                } else {
                    format!("{} of {total} cards", cards.len())
                };
                ui.label(RichText::new(msg).color(MUTED));
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if cards.is_empty() {
                    ui.add_space(20.0);
                    let msg = if total == 0 { "This set has no cards yet." } else { "No card has these words." };
                    ui.label(RichText::new(msg).size(15.0).color(MUTED));
                }
                let w = ui.available_width();
                for c in &cards {
                    let (row, resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
                    let p = ui.painter();
                    let hovered = resp.hovered();
                    p.rect_filled(row.shrink2(vec2(0.0, 2.0)), 8.0, if hovered { tint(c.stage, 0.12) } else { Color32::WHITE });
                    p.rect_filled(
                        Rect::from_min_size(row.min + vec2(0.0, 2.0), vec2(4.0, row.height() - 4.0)),
                        2.0,
                        stage_color(c.stage),
                    );
                    let chip = Rect::from_min_size(pos2(row.min.x + 14.0, row.center().y - CHIP.y / 2.0), CHIP);
                    draw_chip(p, chip, c, t, false, hovered, time);
                    let x = chip.max.x + 14.0;
                    let right_w = 190.0;
                    let text_w = (row.max.x - x - right_w - 10.0).max(80.0);
                    let title = if c.title.trim().is_empty() { "(no headline)".to_string() } else { c.title.clone() };
                    let g = p.layout_job(highlighted(&title, &words, 15.0, INK, text_w));
                    p.galley(pos2(x, row.min.y + 8.0), g, INK);
                    let sn = snippet(c, &words);
                    let g = p.layout_job(highlighted(&sn, &words, 12.5, MUTED, text_w));
                    p.galley(pos2(x, row.min.y + 30.0), g, MUTED);
                    let (st, col) = status_text(c, t);
                    p.text(pos2(row.max.x - 12.0, row.min.y + 17.0), Align2::RIGHT_CENTER, st, FontId::proportional(12.5), col);
                    p.text(
                        pos2(row.max.x - 12.0, row.min.y + 37.0),
                        Align2::RIGHT_CENTER,
                        format!("{} · {}", c.kind.label(), c.stage.label()),
                        FontId::proportional(11.5),
                        MUTED,
                    );
                    let resp = resp.on_hover_text("Click to study it · right-click for more");
                    if resp.clicked() {
                        act = Some(CardAct::Study(c.id));
                    }
                    resp.context_menu(|ui| card_menu(ui, c, &mut act));
                }
            });
        });
        self.list_view = Some(lv);
        if let Some(a) = act {
            self.card_act(a);
        }
    }
}
