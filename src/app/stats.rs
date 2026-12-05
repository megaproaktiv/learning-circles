//! Statistics: every card of the set with its answers, whether they were
//! right, and how long they took. Sortable by time, filterable by result.

use super::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum SortBy {
    #[default]
    Slowest,
    Fastest,
    MostWrong,
    Number,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Right,
    Wrong,
    Never,
}

#[derive(Default)]
pub(super) struct StatsView {
    pub open: bool,
    pub sort: SortBy,
    pub filter: Filter,
    /// Which page of the card table is shown (0 = the first).
    pub page: usize,
    /// Showing the practice exam runs instead of the cards.
    pub exams: bool,
}

const ROW_H: f32 = 27.0;

/// A small bar chart for the statistics button.
pub(super) fn draw_chart_icon(p: &Painter, c: Pos2, col: Color32) {
    let base = c.y + 9.0;
    for (i, h) in [8.0f32, 14.0, 11.0, 18.0].iter().enumerate() {
        let x = c.x - 9.0 + i as f32 * 6.0;
        p.rect_filled(Rect::from_min_max(pos2(x - 2.0, base - h), pos2(x + 2.0, base)), 1.0, col);
    }
    p.line_segment([pos2(c.x - 13.0, base + 1.0), pos2(c.x + 13.0, base + 1.0)], Stroke::new(1.5, col));
}

pub(super) fn secs_text(s: f64) -> String {
    if s < 60.0 {
        format!("{s:.0} s")
    } else {
        format!("{} min {:02.0} s", (s / 60.0).floor(), s % 60.0)
    }
}

struct Row {
    id: u32,
    number: u32,
    title: String,
    stage: Stage,
    right: usize,
    wrong: usize,
    last: Option<(bool, Option<f64>, f64)>,
    avg: Option<f64>,
    this_session: bool,
}

impl LearnApp {
    pub(super) fn stats_window(&mut self, ctx: &egui::Context) {
        if !self.stats.open {
            return;
        }
        let rows_all: Vec<Row> = self
            .store
            .cards
            .iter()
            .map(|c| {
                let a = c.answers();
                let times: Vec<f64> = a.iter().filter_map(|x| x.1).collect();
                Row {
                    id: c.id,
                    number: c.number,
                    title: c.title.clone(),
                    stage: c.stage,
                    right: a.iter().filter(|x| x.0).count(),
                    wrong: a.iter().filter(|x| !x.0).count(),
                    last: a.last().copied(),
                    avg: if times.is_empty() { None } else { Some(times.iter().sum::<f64>() / times.len() as f64) },
                    this_session: c.pending.is_some(),
                }
            })
            .collect();
        let total_right: usize = rows_all.iter().map(|r| r.right).sum();
        let total_wrong: usize = rows_all.iter().map(|r| r.wrong).sum();
        let all_times: Vec<f64> = self.store.cards.iter().flat_map(|c| c.answers()).filter_map(|a| a.1).collect();

        let mut rows: Vec<&Row> = rows_all
            .iter()
            .filter(|r| match self.stats.filter {
                Filter::All => true,
                Filter::Right => r.last.is_some_and(|l| l.0),
                Filter::Wrong => r.last.is_some_and(|l| !l.0),
                Filter::Never => r.last.is_none(),
            })
            .collect();
        let time_of = |r: &Row| r.last.and_then(|l| l.1);
        match self.stats.sort {
            SortBy::Slowest => rows.sort_by(|a, b| {
                time_of(b).unwrap_or(-1.0).total_cmp(&time_of(a).unwrap_or(-1.0)).then(a.number.cmp(&b.number))
            }),
            SortBy::Fastest => rows.sort_by(|a, b| {
                time_of(a).unwrap_or(f64::MAX).total_cmp(&time_of(b).unwrap_or(f64::MAX)).then(a.number.cmp(&b.number))
            }),
            SortBy::MostWrong => rows.sort_by(|a, b| b.wrong.cmp(&a.wrong).then(a.number.cmp(&b.number))),
            SortBy::Number => rows.sort_by_key(|r| r.number),
        }

        let mut open = true;
        let mut study = None;
        let t = now();
        egui::Window::new(RichText::new("Statistics").strong())
            .id(Id::new("stats"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-10.0, 58.0])
            .min_width(660.0)
            .max_width(660.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(!self.stats.exams, RichText::new("Cards").strong()).clicked() {
                        self.stats.exams = false;
                    }
                    let label = format!("Practice exams ({})", self.store.exams.len());
                    if ui.selectable_label(self.stats.exams, RichText::new(label).strong()).clicked() {
                        self.stats.exams = true;
                    }
                });
                ui.separator();
                if self.stats.exams {
                    self.exam_history_ui(ui);
                    return;
                }
                let n = total_right + total_wrong;
                let summary = if n == 0 {
                    "No answers yet. Times are measured from opening a card until you answer it.".to_string()
                } else {
                    let avg = if all_times.is_empty() { String::new() } else { format!(" · average time {}", secs_text(all_times.iter().sum::<f64>() / all_times.len() as f64)) };
                    format!("{n} answers · {total_right} right ({:.0}%) · {total_wrong} wrong{avg}", 100.0 * total_right as f64 / n as f64)
                };
                ui.label(RichText::new(summary).color(INK));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sort:").color(MUTED));
                    for (k, label) in [(SortBy::Slowest, "Slowest first"), (SortBy::Fastest, "Fastest first"), (SortBy::MostWrong, "Most wrong"), (SortBy::Number, "Card number")] {
                        if ui.selectable_label(self.stats.sort == k, label).clicked() {
                            self.stats.sort = k;
                            self.stats.page = 0;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Show:").color(MUTED));
                    for (k, label) in [(Filter::All, "All cards"), (Filter::Right, "✔ Last answer right"), (Filter::Wrong, "✖ Last answer wrong"), (Filter::Never, "Not answered yet")] {
                        if ui.selectable_label(self.stats.filter == k, label).clicked() {
                            self.stats.filter = k;
                            self.stats.page = 0;
                        }
                    }
                });
                ui.separator();
                // As many cards as fit the window; more go on further pages.
                let per_page = (((ctx.screen_rect().height() - 330.0) / ROW_H).floor() as usize).max(5);
                let pages = rows.len().div_ceil(per_page).max(1);
                self.stats.page = self.stats.page.min(pages - 1);
                let first = self.stats.page * per_page;
                let shown: Vec<&Row> = rows.iter().skip(first).take(per_page).copied().collect();
                {
                    egui::Grid::new("stats_grid").striped(true).num_columns(6).min_row_height(ROW_H - 6.0).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
                        for h in ["Card", "Last answer", "Time", "Average", "✔ / ✖", "Circle"] {
                            ui.label(RichText::new(h).size(12.5).strong().color(MUTED));
                        }
                        ui.end_row();
                        for r in &shown {
                            let resp = ui.add(egui::Label::new(RichText::new(format!("#{}  {}", r.number, short(&r.title, 30))).color(INK)).sense(Sense::click()));
                            if resp.on_hover_text("Click to study this card").clicked() {
                                study = Some(r.id);
                            }
                            match r.last {
                                Some((right, _, at)) => {
                                    let (txt, col) = if right { ("✔ right", GREEN) } else { ("✖ wrong", RED) };
                                    let when = if r.this_session { "this session".to_string() } else { model::until(at - t).replace("repeat now!", "earlier") };
                                    let when = if when.starts_with("in ") { "just now".to_string() } else { when };
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(txt).color(col).strong());
                                        ui.label(RichText::new(when).size(12.0).color(MUTED));
                                    });
                                }
                                None => {
                                    ui.label(RichText::new("—").color(MUTED));
                                }
                            }
                            ui.label(RichText::new(r.last.and_then(|l| l.1).map(secs_text).unwrap_or_else(|| "—".into())).color(INK));
                            ui.label(RichText::new(r.avg.map(secs_text).unwrap_or_else(|| "—".into())).color(MUTED));
                            ui.label(RichText::new(format!("{} / {}", r.right, r.wrong)).color(MUTED));
                            ui.horizontal(|ui| {
                                let (d, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                ui.painter().circle_filled(d.center(), 5.0, stage_color(r.stage));
                                ui.label(RichText::new(r.stage.label()).size(12.5).color(dark(r.stage)));
                            });
                            ui.end_row();
                        }
                    });
                    if rows.is_empty() {
                        ui.label(RichText::new("No cards match.").color(MUTED));
                    }
                }
                ui.add_space(4.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.stats.page > 0, egui::Button::new("‹ Previous")).clicked() {
                        self.stats.page -= 1;
                    }
                    let last = (first + shown.len()).min(rows.len());
                    let what = if rows.is_empty() {
                        "no cards".to_string()
                    } else {
                        format!("cards {}–{last} of {}", first + 1, rows.len())
                    };
                    ui.label(RichText::new(format!("Page {} of {pages} · {what}", self.stats.page + 1)).color(MUTED));
                    if ui.add_enabled(self.stats.page + 1 < pages, egui::Button::new("Next ›")).clicked() {
                        self.stats.page += 1;
                    }
                });
            });
        if !open {
            self.stats.open = false;
        }
        if let Some(id) = study {
            self.open_card(id);
        }
    }
}
