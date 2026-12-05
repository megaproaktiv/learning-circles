//! Practice exams: the result of a run ("14 right out of 15"), every
//! headline marked yes or no, each card to look at with your answer and the
//! right one, and the list of earlier runs.

use super::*;
use crate::model::{ExamItem, ExamRun};

pub(super) struct ExamView {
    /// Index into the set's finished runs.
    pub run: usize,
    /// The card looked at, or None for the list.
    pub item: Option<usize>,
    /// Just finished (shown with a "well done" line).
    pub fresh: bool,
}

fn pill(ui: &mut egui::Ui, right: bool) {
    let (txt, fill, col) = if right {
        ("✔ Yes", Color32::from_rgb(220, 243, 228), GREEN)
    } else {
        ("✖ No", Color32::from_rgb(250, 224, 224), RED)
    };
    let (r, _) = ui.allocate_exact_size(vec2(58.0, 22.0), Sense::hover());
    ui.painter().rect_filled(r, 11.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, txt, FontId::proportional(13.0), col);
}

fn score_line(run: &ExamRun) -> (String, f32) {
    let n = run.items.len().max(1);
    let r = run.right();
    (format!("{r} right out of {}", run.items.len()), r as f32 / n as f32)
}

fn duration(run: &ExamRun) -> String {
    let secs: f64 = run.items.iter().filter_map(|i| i.secs).sum();
    if secs <= 0.0 {
        return String::new();
    }
    format!(" · answering took {}", stats::secs_text(secs))
}

/// One question with what was picked and what is right.
fn review_item(ui: &mut egui::Ui, item: &ExamItem) {
    ui.horizontal(|ui| {
        pill(ui, item.right);
        ui.label(RichText::new(format!("#{}  {}", item.number, item.title)).size(17.0).strong().color(INK));
    });
    ui.add_space(4.0);
    if !item.question.trim().is_empty() {
        ui.add(egui::Label::new(RichText::new(&item.question).size(16.0).color(INK)).wrap());
    }
    ui.add_space(6.0);
    let w = ui.available_width();
    for (i, c) in item.choices.iter().enumerate() {
        let picked = item.picked.get(i).copied().unwrap_or(false);
        let galley = ui.painter().layout(c.text.clone(), FontId::proportional(15.0), INK, w - 220.0);
        let h = galley.size().y.max(18.0) + 14.0;
        let (row, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let p = ui.painter();
        let (fill, stroke, note, note_col) = match (c.correct, picked) {
            (true, true) => (Color32::from_rgb(220, 243, 228), GREEN, "you picked it · right", GREEN),
            (true, false) => (Color32::WHITE, GREEN, "missed: this one is right", GREEN),
            (false, true) => (Color32::from_rgb(250, 224, 224), RED, "you picked it · wrong", RED),
            (false, false) => (Color32::WHITE, Color32::from_rgb(214, 220, 232), "", MUTED),
        };
        let row = row.shrink2(vec2(0.0, 2.0));
        p.rect_filled(row, 7.0, fill);
        p.rect_stroke(row, 7.0, Stroke::new(1.2, stroke), StrokeKind::Inside);
        let bx = Rect::from_center_size(pos2(row.min.x + 18.0, row.center().y), vec2(16.0, 16.0));
        p.rect_stroke(bx, 3.0, Stroke::new(1.4, if picked { INK } else { MUTED }), StrokeKind::Inside);
        if picked {
            p.line_segment([bx.left_center() + vec2(3.0, 0.0), bx.center_bottom() + vec2(-1.0, -4.0)], Stroke::new(2.0, INK));
            p.line_segment([bx.center_bottom() + vec2(-1.0, -4.0), bx.right_top() + vec2(-3.0, 3.0)], Stroke::new(2.0, INK));
        }
        p.galley(pos2(row.min.x + 36.0, row.center().y - galley.size().y / 2.0), galley, INK);
        if !note.is_empty() {
            p.text(pos2(row.max.x - 10.0, row.center().y), Align2::RIGHT_CENTER, note, FontId::proportional(12.0), note_col);
        }
    }
}

impl LearnApp {
    /// The result of a practice exam run, and its cards one by one.
    pub(super) fn exam_window(&mut self, ctx: &egui::Context) {
        let Some(mut ev) = self.exam_view.take() else { return };
        let Some(run) = self.store.exams.get(ev.run).cloned() else { return };
        let t = now();
        let mut open = true;
        let mut close = false;
        egui::Window::new(RichText::new("Practice exam: result").strong())
            .id(Id::new("exam_result"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(580.0)
            .max_width(580.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("{}{}", when_text(run.at, t), duration(&run))).size(12.5).color(MUTED));
                let n = run.items.len();
                match ev.item.filter(|i| *i < n) {
                    None => {
                        let (line, frac) = score_line(&run);
                        let all = run.right() == n;
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(line).size(28.0).strong().color(if all { GREEN } else { INK }));
                            ui.label(RichText::new(format!("{:.0}%", frac * 100.0)).size(18.0).color(MUTED));
                        });
                        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                        ui.painter().rect_filled(bar, 4.0, Color32::from_rgb(250, 224, 224));
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height())), 4.0, GREEN);
                        if ev.fresh {
                            ui.label(
                                RichText::new(if all { "Everything right. Well done!" } else { "The cards marked No are worth another look." })
                                    .color(if all { GREEN } else { MUTED }),
                            );
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        let max_h = (ctx.screen_rect().height() - 340.0).max(160.0);
                        egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                            for (i, item) in run.items.iter().enumerate() {
                                let resp = ui
                                    .horizontal(|ui| {
                                        pill(ui, item.right);
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(format!("#{}  {}", item.number, short(&item.title, 46))).size(15.0).color(INK));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new("see ›").size(12.5).color(BLUE));
                                            if let Some(s) = item.secs {
                                                ui.label(RichText::new(stats::secs_text(s)).size(12.5).color(MUTED));
                                            }
                                        });
                                    })
                                    .response;
                                let resp = ui.interact(resp.rect, Id::new(("exam_item", ev.run, i)), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(resp.rect.expand(2.0), 6.0, Color32::from_rgba_unmultiplied(58, 120, 230, 18));
                                }
                                if resp.on_hover_text("See the card with your answer and the right one").clicked() {
                                    ev.item = Some(i);
                                }
                            }
                        });
                        ui.label(RichText::new("Click a card to see it. Every run is kept under Statistics › Practice exams.").size(12.0).color(MUTED));
                    }
                    Some(i) => {
                        ui.horizontal(|ui| {
                            if ui.button("◀ Back to the list").clicked() {
                                ev.item = None;
                            }
                            ui.label(RichText::new(format!("Card {} of {n}", i + 1)).color(MUTED));
                        });
                        ui.separator();
                        egui::ScrollArea::vertical().max_height((ctx.screen_rect().height() - 300.0).max(200.0)).show(ui, |ui| {
                            review_item(ui, &run.items[i]);
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(i > 0, egui::Button::new("‹ Previous")).clicked() {
                                ev.item = Some(i - 1);
                            }
                            if ui.add_enabled(i + 1 < n, egui::Button::new("Next ›")).clicked() {
                                ev.item = Some(i + 1);
                            }
                        });
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
            });
        if open && !close && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.exam_view = Some(ev);
        }
    }

    /// The list of earlier practice exam runs (in the statistics window).
    pub(super) fn exam_history_ui(&mut self, ui: &mut egui::Ui) {
        let t = now();
        if self.store.exams.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("No practice exams yet. Switch on practice exam mode in the settings (the gear), then start learning.")
                    .color(MUTED),
            );
            return;
        }
        let mut open = None;
        egui::ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 300.0).max(200.0)).show(ui, |ui| {
            egui::Grid::new("exam_runs").striped(true).num_columns(4).min_row_height(24.0).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
                for h in ["When", "Result", "", ""] {
                    ui.label(RichText::new(h).size(12.5).strong().color(MUTED));
                }
                ui.end_row();
                for (i, run) in self.store.exams.iter().enumerate().rev() {
                    let (line, frac) = score_line(run);
                    ui.label(RichText::new(when_text(run.at, t)).color(INK));
                    ui.label(RichText::new(line).strong().color(if frac >= 1.0 { GREEN } else { INK }));
                    let (bar, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(bar, 4.0, Color32::from_rgb(250, 224, 224));
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height())), 4.0, GREEN);
                    if ui.button("Review").on_hover_text("See the list of cards again").clicked() {
                        open = Some(i);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(i) = open {
            self.exam_view = Some(ExamView { run: i, item: None, fresh: false });
        }
    }
}
