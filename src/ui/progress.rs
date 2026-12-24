use super::play::{histogram, insight_row};
use super::theme::*;
use super::{App, Tab, mascot};
use crate::coach::{self, Hit, Session};
use crate::history::{self, Against, Digest, Trend, View, thousands};
use crate::pattern::Subdiv;
use egui::*;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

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
    /// Show everything since the start instead of the last few sessions.
    pub everything: bool,
    all: Vec<Session>,
    days: HashMap<i64, String>,
    digests: HashMap<i64, Digest>,
    against: Against,
    view: Option<View>,
}

impl Default for State {
    fn default() -> Self {
        State {
            dirty: true,
            hits: vec![],
            rows: vec![],
            aids: vec![],
            everything: false,
            all: vec![],
            days: HashMap::new(),
            digests: HashMap::new(),
            against: Against::Start,
            view: None,
        }
    }
}

pub fn level_line(app: &App, ui: &mut Ui, h: f32) {
    let v = coach::level_history(&app.rated);
    if v.len() < 3 {
        ui.label("Your progress line appears after three full songs.");
        return;
    }
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let line: Vec<f64> = v.iter().map(|x| x.1).collect();
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x.0).min(x.1), a.1.max(x.0).max(x.1)));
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
            resp.on_hover_text_at_pointer(format!("{}\n★{:.2} at {:.0}%", x.2.title, x.2.stars, x.2.summary.accuracy * 100.0));
        }
    }
    let d = line.last().unwrap() - line[0];
    ui.label(small(format!("Working level about {:.1}★{}", app.level.stars, if d > 0.08 { format!(", up {d:.1} over {} songs", v.len()) } else { String::new() })))
        .on_hover_text("In taiko stars. Converted osu!standard maps are rated as taiko here, which is often much lower than the number osu! shows for them.");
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
        app.progress.all = coach::sessions(&app.db, usize::MAX).unwrap_or_default();
        app.progress.days = history::days(&app.db).unwrap_or_default();
        app.progress.view = None;
    }
    if !app.sessions.is_empty() {
        choice(ui, &mut app.progress.everything, &[(false, "Lately"), (true, "Since the start")]);
        ui.add_space(4.0);
        if app.progress.everything {
            return everything(app, ui);
        }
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

/// Read the notes of sessions not seen yet, a little per frame so that years of them cannot freeze
/// the window. Returns the share that is done.
fn digest(app: &mut App) -> f32 {
    let t = Instant::now();
    let p = &mut app.progress;
    for s in &p.all {
        if t.elapsed() > Duration::from_millis(8) {
            return p.digests.len() as f32 / p.all.len() as f32;
        }
        p.digests.entry(s.id).or_insert_with(|| Digest::of(s, &coach::session_hits(&app.db, s.id).unwrap_or_default()));
    }
    1.0
}

fn playing(minutes: f64) -> String {
    if minutes < 90.0 { format!("{minutes:.0} min") } else { format!("{:.1} h", minutes / 60.0) }
}

fn plural(n: usize, one: &str) -> String {
    format!("{} {one}{}", thousands(n), if n == 1 { "" } else { "s" })
}

fn everything(app: &mut App, ui: &mut Ui) {
    if app.progress.view.is_none() {
        let k = digest(app);
        if k < 1.0 {
            panel(ui, "Since the start", |ui| {
                ui.label("Going through your old sessions.");
                ui.add(ProgressBar::new(k));
            });
            ui.ctx().request_repaint();
            return;
        }
        let p = &mut app.progress;
        p.view = Some(View::new(&p.all, &p.days, &p.digests, p.against));
    }
    let Some(v) = app.progress.view.take() else { return };
    let mut against = app.progress.against;
    let mut open = None;
    let w = ui.available_width();
    ScrollArea::vertical().id_salt("everything").show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w * 0.5);
                panel(ui, &format!("Your level since {}", v.since), |ui| long_line(ui, &v, 170.0));
                ui.add_space(8.0);
                panel(ui, "Month by month", |ui| months(ui, &v));
                ui.add_space(8.0);
                panel(ui, "The same song, first and latest", |ui| {
                    if v.again.is_empty() {
                        ui.label("A song played through on two different days will show up here.");
                    }
                    for s in v.again.iter().take(12) {
                        if song_row(ui, s) {
                            open = Some(s.key.clone());
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                let (mood, line) = v.remark();
                if app.st.mascot {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(mascot::SIZE, Sense::hover());
                        let (name, next) = mascot::idle(mood, app.now as f64 / 1e9, app.st.reduced_motion);
                        mascot::paint(ui.painter(), r, &name, &|n| app.sprite(n));
                        if next.is_finite() {
                            ui.ctx().request_repaint_after_secs(next.max(0.02) as f32);
                        }
                        if app.st.mascot_talk {
                            ui.add(Label::new(RichText::new(line).font(body(15.0))).wrap());
                        }
                    });
                    ui.add_space(4.0);
                }
                panel(ui, "Then and now", |ui| {
                    if v.two_views {
                        choice(ui, &mut against, &[(Against::Start, "Against the start"), (Against::MonthBefore, "Against the month before")]);
                        ui.add_space(2.0);
                    }
                    changes(ui, &v);
                });
            });
        });
    });
    if against == app.progress.against {
        app.progress.view = Some(v);
    } else {
        app.progress.against = against;
        ui.ctx().request_repaint();
    }
    if let Some(k) = open.filter(|k| crate::library::entry(&app.db, k).is_some()) {
        app.charts.open(&k);
        app.tab = Tab::Charts;
    }
}

/// Level against the calendar, so that a break looks like a break.
fn long_line(ui: &mut Ui, v: &View, h: f32) {
    if v.line.len() < 3 {
        ui.label("Your progress line appears after three full songs.");
        return;
    }
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let area = Rect::from_min_max(r.min + vec2(38.0, 8.0), r.max - vec2(10.0, 22.0));
    let (lo, hi) = v.line.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x.play).min(x.level), a.1.max(x.play).max(x.level)));
    let (lo, hi) = (lo - 0.1, hi.max(lo + 0.4) + 0.1);
    let (t0, t1) = (v.line[0].at, v.line[v.line.len() - 1].at);
    let x = |t: i64| area.left() + ((t - t0) as f64 / (t1 - t0).max(1) as f64) as f32 * area.width();
    let y = |s: f64| area.bottom() - ((s - lo) / (hi - lo)) as f32 * area.height();
    for k in 0..=2 {
        let s = lo + (hi - lo) * k as f64 / 2.0;
        p.hline(area.x_range(), y(s), Stroke::new(1.0, SHADE));
        p.text(pos2(area.left() - 5.0, y(s)), Align2::RIGHT_CENTER, format!("{s:.1}"), body(11.0), MUTED);
    }
    // Leave names out rather than printing them over each other.
    let mut free = area.left();
    for (t, name) in &v.ticks {
        p.vline(x(*t), area.y_range(), Stroke::new(1.0, SHADE));
        if x(*t) >= free && x(*t) < area.right() - 20.0 {
            p.text(pos2(x(*t) + 2.0, area.bottom() + 4.0), Align2::LEFT_TOP, name, body(11.5), MUTED);
            free = x(*t) + 34.0;
        }
    }
    for q in &v.line {
        p.circle_filled(pos2(x(q.at), y(q.play)), 2.5, INDIGO.gamma_multiply(0.35));
    }
    p.add(Shape::line(v.line.iter().map(|q| pos2(x(q.at), y(q.level))).collect(), Stroke::new(2.5, RED)));
    if let Some(m) = resp.hover_pos() {
        let far = |q: &history::Point| pos2(x(q.at), y(q.play)).distance_sq(m);
        if let Some(q) = v.line.iter().min_by(|a, b| far(a).total_cmp(&far(b))) {
            p.circle_stroke(pos2(x(q.at), y(q.play)), 6.0, Stroke::new(2.0, INK));
            resp.on_hover_text_at_pointer(&q.text);
        }
    }
    ui.label(small("Each dot is one whole song and the level it points to. The line is your working level."));
}

fn months(ui: &mut Ui, v: &View) {
    ui.label(format!("{} on {}, {} notes.", playing(v.minutes), plural(v.days, "day"), thousands(v.notes)));
    let bar = (ui.available_width() - 440.0).clamp(24.0, 90.0);
    let most = v.months.iter().map(|m| m.minutes).fold(1.0, f64::max);
    Grid::new("months").num_columns(5).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
        for t in ["Month", "Played", "", "Notes", "Level after"] {
            ui.label(small(t));
        }
        ui.end_row();
        for m in &v.months {
            ui.label(&m.name);
            let (r, _) = ui.allocate_exact_size(vec2(bar, 16.0), Sense::hover());
            let long = r.width() * (m.minutes / most) as f32;
            ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0.0, 3.0), vec2(long.max(2.0), 10.0)), 0.0, GOLD);
            ui.label(format!("{}, {}", playing(m.minutes), plural(m.days, "day")));
            ui.label(thousands(m.notes));
            ui.label(m.level.map(|l| format!("{l:.1}★")).unwrap_or("–".into()));
            ui.end_row();
        }
    });
}

fn changes(ui: &mut Ui, v: &View) {
    if v.now.is_empty() {
        ui.label("This needs a week between your first and your latest session. Everything you play until then already counts.");
        return;
    }
    if v.changes.is_empty() {
        ui.label("You did not play in the month before this one.");
        return;
    }
    ui.label(small(format!("{}, against {}", v.then, v.now)));
    ui.add_space(2.0);
    for c in &v.changes {
        let (word, col) = match c.trend {
            Trend::Better => ("better", GREEN),
            Trend::Worse => ("not as good", RED_D),
            Trend::Same => ("about the same", MUTED),
            Trend::Open => ("can't say yet", MUTED),
        };
        ui.horizontal(|ui| {
            ui.label(strong(c.what));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(word).font(body(14.0)).color(col));
            });
        });
        ui.horizontal(|ui| {
            if c.then != "–" || c.now != "–" {
                ui.label(RichText::new(&c.then).font(px(19.0)).color(MUTED));
                // Drawn, because the pixel font has no arrow that sits well.
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 16.0), Sense::hover());
                ui.painter().arrow(r.left_center(), vec2(20.0, 0.0), Stroke::new(1.5, MUTED));
                ui.label(RichText::new(&c.now).font(px(19.0)).color(if c.trend == Trend::Better { GREEN } else { INK }));
            }
            ui.add(Label::new(small(&c.note)).wrap());
        });
        ui.add_space(4.0);
    }
    ui.label(small("Notes and timing come from whole songs, and only from notes with similar spacing and colour changes, so harder songs do not count against you. Speeds include drills."));
}

/// Returns whether it was clicked.
fn song_row(ui: &mut Ui, s: &history::Again) -> bool {
    ui.horizontal(|ui| {
        let up = s.last.1 - s.first.1;
        let col = if up >= 0.02 { GREEN } else { INK };
        let (r, _) = ui.allocate_exact_size(vec2(104.0, 20.0), Sense::hover());
        let p = ui.painter();
        p.text(pos2(r.left() + 40.0, r.center().y), Align2::RIGHT_CENTER, format!("{:.0}%", s.first.1 * 100.0), px(16.0), MUTED);
        p.arrow(pos2(r.left() + 46.0, r.center().y), vec2(14.0, 0.0), Stroke::new(1.5, MUTED));
        p.text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, format!("{:.0}%", s.last.1 * 100.0), px(16.0), col);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(small(plural(s.plays, "play")));
            let t = Label::new(RichText::new(&s.title).font(body(14.5))).truncate().sense(Sense::click());
            let resp = ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(t)).inner;
            resp.on_hover_text(format!("{}\n{}: {:.1}%\n{}: {:.1}%", s.title, s.first.0, s.first.1 * 100.0, s.last.0, s.last.1 * 100.0)).clicked()
        })
        .inner
    })
    .inner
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
