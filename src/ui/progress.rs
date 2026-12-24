use super::play::{histogram, insight_row};
use super::theme::*;
use super::{App, Tab};
use crate::coach::{self, Hit, Session};
use crate::pattern::Subdiv;
use egui::*;
use std::collections::BTreeMap;

struct Row {
    colors: String,
    subdiv: Subdiv,
    gap: f64,
    groups: usize,
    rate: f64,
}

pub struct State {
    pub dirty: bool,
    hits: Vec<Hit>,
    rows: Vec<Row>,
    aids: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        State { dirty: true, hits: vec![], rows: vec![], aids: vec![] }
    }
}

/// Level implied by each rated full play, oldest first.
fn levels(ss: &[Session]) -> Vec<(f64, &Session)> {
    ss.iter().rev().filter(|s| s.stars > 0.3 && s.speed > 0.95 && s.summary.notes >= 40).map(|s| (s.stars + ((s.summary.accuracy - 0.9) * 3.0).clamp(-0.9, 0.35), s)).collect()
}

pub fn level_line(app: &App, ui: &mut Ui, h: f32) {
    let v = levels(&app.sessions);
    if v.len() < 3 {
        ui.label("Your progress line appears after three full songs.");
        return;
    }
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    // Smoothed, because single plays jump around.
    let mut s = v[0].0;
    let line: Vec<f64> = v.iter().map(|x| { s += (x.0 - s) * 0.35; s }).collect();
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x.0), a.1.max(x.0)));
    let (lo, hi) = (lo - 0.12, hi.max(lo + 0.5) + 0.12);
    let q = |i: usize, y: f64| pos2(r.left() + 36.0 + i as f32 / (v.len() - 1) as f32 * (r.width() - 48.0), r.bottom() - 8.0 - ((y - lo) / (hi - lo)) as f32 * (r.height() - 16.0));
    for k in 0..=2 {
        let y = lo + (hi - lo) * k as f64 / 2.0;
        p.hline((r.left() + 34.0)..=r.right(), q(0, y).y, Stroke::new(1.0, SHADE));
        p.text(pos2(r.left() + 30.0, q(0, y).y), Align2::RIGHT_CENTER, format!("{y:.1}"), body(11.0), MUTED);
    }
    for (i, x) in v.iter().enumerate() {
        p.circle_filled(q(i, x.0), 3.0, INDIGO.gamma_multiply(0.4));
    }
    p.add(Shape::line(line.iter().enumerate().map(|(i, y)| q(i, *y)).collect(), Stroke::new(2.5, RED)));
    if let Some(m) = resp.hover_pos() {
        if let Some((i, x)) = v.iter().enumerate().min_by(|a, b| (q(a.0, 0.0).x - m.x).abs().total_cmp(&(q(b.0, 0.0).x - m.x).abs())) {
            p.circle_stroke(q(i, x.0), 6.0, Stroke::new(2.0, INK));
            resp.on_hover_text_at_pointer(format!("{}\n★{:.2} at {:.0}%", x.1.title, x.1.stars, x.1.summary.accuracy * 100.0));
        }
    }
    let d = line.last().unwrap() - line[0];
    ui.label(small(format!("Working level about {:.1}★{}", app.level.stars, if d > 0.08 { format!(", up {d:.1} over {} songs", v.len()) } else { String::new() })));
}

fn when(t: i64) -> String {
    let d = (crate::training::now() - t).max(0);
    match d {
        d if d < 3600 => format!("{} min ago", d / 60),
        d if d < 86400 => format!("{} h ago", d / 3600),
        d if d < 2 * 86400 => "yesterday".into(),
        d => format!("{} days ago", d / 86400),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.progress.dirty {
        app.progress.dirty = false;
        let h = coach::recent_hits(&app.db, 30).unwrap_or_default();
        let mut m: BTreeMap<(String, String), (Subdiv, f64, usize, usize)> = BTreeMap::new();
        for x in h.iter().filter(|x| (3..=5).contains(&x.group.len()) && x.group_gap > 0.0) {
            let e = m.entry((x.group.clone(), x.subdiv.name().into())).or_insert((x.subdiv, 0.0, 0, 0));
            e.1 += x.group_gap;
            e.2 += 1;
            e.3 += x.verdict.good() as usize;
        }
        app.progress.rows = m
            .into_iter()
            .map(|((c, _), (s, g, n, k))| Row { groups: n / c.len(), gap: g / n as f64, rate: k as f64 / n as f64, colors: c, subdiv: s })
            .filter(|r| r.groups >= 4)
            .collect();
        app.progress.rows.sort_by(|a, b| a.rate.total_cmp(&b.rate));
        app.progress.hits = h;
        app.progress.aids = aid_effect(&app.sessions);
    }
    let w = ui.available_width();
    ScrollArea::vertical().show(ui, |ui| {
        if app.sessions.is_empty() {
            panel(ui, "Nothing here yet", |ui| {
                ui.label("Play something and it will show up here.");
            });
            return;
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w * 0.56);
                panel(ui, "Level over time", |ui| level_line(app, ui, 150.0));
                ui.add_space(8.0);
                panel(ui, "What your recent playing says", |ui| {
                    if app.insights.is_empty() {
                        ui.label("No reliable pattern yet.");
                    }
                    for i in &app.insights {
                        insight_row(ui, i);
                    }
                    for a in &app.progress.aids {
                        ui.label(a);
                    }
                    ui.label(small("Only shown when there are enough notes to back it up, and compared at similar speeds."));
                });
                ui.add_space(8.0);
                panel(ui, "Recent sessions", |ui| {
                    let ss: Vec<Session> = app.sessions.iter().take(14).cloned().collect();
                    for s in ss {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(48.0, 20.0), Sense::hover());
                            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{:.0}%", s.summary.accuracy * 100.0), px(16.0), if s.summary.accuracy > 0.9 { GREEN } else { INK });
                            let sp = if s.speed < 0.99 { format!("  ×{:.2}", s.speed) } else { String::new() };
                            let w = ui.available_width() - 190.0;
                            let (q, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
                            let g = ui.painter().layout_no_wrap(format!("{}{sp}", s.title), body(14.5), INK);
                            ui.painter().with_clip_rect(q).galley(pos2(q.left(), q.center().y - g.size().y / 2.0), g, INK);
                            if resp.hovered() {
                                ui.painter().hline(q.x_range(), q.bottom(), Stroke::new(1.0, SHADE));
                            }
                            if resp.clicked() && crate::library::entry(&app.db, &s.chart_key).is_some() {
                                app.charts.open(&s.chart_key);
                                app.tab = Tab::Charts;
                            }
                            ui.label(small(format!("{}, {}", s.activity, when(s.started))));
                        });
                    }
                });
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                panel(ui, "Timing", |ui| {
                    histogram(ui, &app.progress.hits, 130.0);
                });
                ui.add_space(8.0);
                panel(ui, "Groups, weakest first", |ui| {
                    if app.progress.rows.is_empty() {
                        ui.label("Groups you have played at least four times will be listed here.");
                    }
                    Grid::new("g").num_columns(5).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                        let mut go = None;
                        for r in app.progress.rows.iter().take(14) {
                            pattern_icon(ui, &r.colors, 17.0);
                            ui.label(RichText::new(&r.colors).font(px(15.0)));
                            ui.label(format!("{:.0}%", r.rate * 100.0));
                            ui.label(small(format!("{} at {:.0} ms", r.groups, r.gap)));
                            if ui.button("drill").clicked() {
                                go = Some((r.colors.clone(), r.subdiv, (60000.0 * r.subdiv.beats() / r.gap * 0.85).clamp(45.0, 170.0)));
                            }
                            ui.end_row();
                        }
                        if let Some((c, s, b)) = go {
                            app.start(crate::plan::pattern_spec(&c, s, b, 16), super::Purpose::Free);
                        }
                    });
                });
            });
        });
    });
}

/// Does an aid go together with better results on comparable material? Needs plays both ways.
fn aid_effect(ss: &[Session]) -> Vec<String> {
    let own: Vec<&Session> = ss.iter().filter(|s| s.activity != "osu! play" && s.summary.notes >= 40).collect();
    let mut out = Vec::new();
    for aid in ["Group brackets", "R / L sticking", "Next pattern preview"] {
        // Compare within the same chart only, so difficulty cannot explain the difference.
        let mut diffs = Vec::new();
        let mut keys: Vec<&str> = own.iter().map(|s| s.chart_key.as_str()).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            let avg = |on: bool| {
                let v: Vec<f64> = own.iter().filter(|s| s.chart_key == k && s.config.aids.iter().any(|a| a == aid) == on).map(|s| s.summary.accuracy).collect();
                (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
            };
            if let (Some(a), Some(b)) = (avg(true), avg(false)) {
                diffs.push(a - b);
            }
        }
        if diffs.len() >= 3 {
            let m = diffs.iter().sum::<f64>() / diffs.len() as f64;
            if m.abs() > 0.02 {
                out.push(format!("\"{aid}\" goes with {:.0} points {} accuracy, over {} charts you played both ways.", m.abs() * 100.0, if m > 0.0 { "higher" } else { "lower" }, diffs.len()));
            }
        }
    }
    out
}
