use super::art;
use super::theme::*;
use super::{App, Purpose, Tab};
use crate::encyclopedia::{Category, PATTERNS, Pattern, hand_breakdown};
use crate::pattern::{Hand, Subdiv, count_label, groups};
use crate::plan;
use egui::*;

pub struct State {
    search: String,
    category: Option<Category>,
    selected: usize,
    bpm: f64,
    reset: bool,
    other_lead: bool,
    demo_speed: f64,
    /// Occurrences in installed charts: (key, title, time).
    examples: Option<(usize, Vec<(String, String, f64)>)>,
}

impl Default for State {
    fn default() -> Self {
        State { search: String::new(), category: Some(Category::Three), selected: 1, bpm: PATTERNS[1].bpm, reset: true, other_lead: false, demo_speed: 0.5, examples: None }
    }
}

impl State {
    pub fn open(&mut self, colors: &str, s: Subdiv) {
        if let Some(i) = PATTERNS.iter().position(|p| p.core() == colors && (p.subdiv == Subdiv::Triplet) == (s == Subdiv::Triplet)) {
            (self.selected, self.bpm, self.category) = (i, PATTERNS[i].bpm, Some(PATTERNS[i].category));
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let (w, h) = (ui.available_width(), ui.available_height());
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w * 0.31);
            panel(ui, "Patterns", |ui| {
                ui.add(TextEdit::singleline(&mut app.patterns.search).hint_text("DDK, triplet, pickup…").desired_width(f32::INFINITY));
                let mut opts: Vec<(Option<Category>, &str)> = vec![(None, "All")];
                opts.extend(Category::ALL.iter().map(|c| (Some(c.0), c.1)));
                let cur = app.patterns.category.map(|c| c.name()).unwrap_or("All");
                ComboBox::from_id_salt("cat").selected_text(cur).width(ui.available_width() - 10.0).show_ui(ui, |ui| {
                    for (c, n) in opts {
                        ui.selectable_value(&mut app.patterns.category, c, n);
                    }
                });
                let q = app.patterns.search.trim().to_lowercase();
                ScrollArea::vertical().id_salt("plist").max_height(h - 130.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, p) in PATTERNS.iter().enumerate() {
                        let hay = format!("{} {} {} {} {}", p.colors(), p.name, p.category.name(), p.subdiv.name(), p.tip).to_lowercase();
                        if (q.is_empty() && app.patterns.category.is_some_and(|c| c != p.category)) || !hay.contains(&q) {
                            continue;
                        }
                        let on = app.patterns.selected == i;
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                        let pt = ui.painter_at(r);
                        pt.rect_filled(r, 0.0, if on { PINK } else if resp.hovered() { PAPER } else { CARD });
                        let c = p.colors();
                        let d = (150.0 / c.len() as f32).clamp(9.0, 22.0);
                        for (k, ch) in c.chars().enumerate().collect::<Vec<_>>().into_iter().rev() {
                            note(&pt, pos2(r.left() + 16.0 + k as f32 * d * 0.86, r.top() + 14.0), d / 2.0, crate::chart::Kind::from_letter(ch).unwrap(), 1.0);
                        }
                        pt.text(r.left_bottom() + vec2(6.0, -4.0), Align2::LEFT_BOTTOM, p.name, body(13.0), MUTED);
                        if c.len() <= 7 {
                            pt.text(r.right_top() + vec2(-8.0, 4.0), Align2::RIGHT_TOP, &c, px(15.0), INK);
                        }
                        if resp.has_focus() {
                            pt.rect_stroke(r, 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
                        }
                        if resp.clicked() {
                            app.patterns.selected = i;
                            app.patterns.bpm = p.bpm;
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ScrollArea::vertical().id_salt("pdet").show(ui, |ui| detail(app, ui));
        });
    });
}

fn detail(app: &mut App, ui: &mut Ui) {
    let p: &Pattern = &PATTERNS[app.patterns.selected];
    let dom = app.st.dominant;
    let lead = if app.patterns.other_lead { dom.flip() } else { dom };
    let hands = p.hands(lead, app.patterns.reset);
    let colors = p.colors();
    panel(ui, &format!("{}   {}", if colors.len() <= 8 { colors.as_str() } else { "" }, p.name), |ui| {
        ui.horizontal(|ui| {
            tag(ui, p.category.name());
            tag(ui, p.subdiv.name());
        });
        staff(ui, p, &hands, app.now, app.patterns.bpm, app.patterns.demo_speed);
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(w * 0.44, 236.0), Sense::hover());
            let step = 60.0 / app.patterns.bpm / p.cells_per_beat() as f64;
            let mut k = 0;
            let mut s = Vec::new();
            for (i, c) in p.bar.chars().enumerate() {
                if let Some(kind) = crate::chart::Kind::from_letter(c) {
                    s.push((i as f64 * step, kind, hands[k]));
                    k += 1;
                }
            }
            let len = demo_len(p, step);
            let t = if app.st.reduced_motion { 0.0 } else { app.now as f64 / 1e9 * app.patterns.demo_speed };
            art::demo(&ui.painter_at(r), r, &s, len, t);
            if !app.st.reduced_motion {
                ui.ctx().request_repaint_after_secs(1.0 / 60.0);
            }
            ui.vertical(|ui| {
                ui.label(strong("Hands"));
                ui.label(hand_breakdown(&colors, &hands, lead));
                let (a, b) = if dom == Hand::R { ("Right hand first", "Left hand first") } else { ("Left hand first", "Right hand first") };
                choice(ui, &mut app.patterns.other_lead, &[(false, a), (true, b)]);
                if p.bar.trim_matches('-').contains('-') {
                    choice(ui, &mut app.patterns.reset, &[(true, "Restart after rests"), (false, "Alternate through")]);
                }
                ui.add_space(3.0);
                ui.label(strong("How it feels"));
                ui.label(p.tip);
                ui.add_space(3.0);
                ui.label(strong("Watch out for"));
                ui.label(p.mistake);
            });
        });
        ui.horizontal(|ui| {
            ui.label(small("Animation"));
            choice(ui, &mut app.patterns.demo_speed, &[(0.25, "very slow"), (0.5, "slow"), (1.0, "real speed")]);
        });
    });
    ui.add_space(8.0);
    panel(ui, "Practise it", |ui| {
        ui.horizontal(|ui| {
            ui.add(Slider::new(&mut app.patterns.bpm, 40.0..=180.0).suffix(" BPM").fixed_decimals(0));
            ui.label(small(format!("{:.0} ms between notes", 60000.0 / app.patterns.bpm / p.cells_per_beat() as f64)));
        });
        ui.horizontal_wrapped(|ui| {
            let spec = |rep: usize, bpm: f64| {
                let v: Vec<&str> = vec![p.bar; rep];
                let n = bars(&v, bpm, p.cells_per_beat());
                let mut s = super::play::PlaySpec::drill(&format!("{} drill", if colors.len() <= 8 { &colors } else { p.name }), crate::drill::drill_chart(p.name, bpm, n));
                (s.activity, s.subtitle) = ("Pattern drill".into(), format!("{} at {bpm:.0} BPM", p.subdiv.name()));
                s
            };
            let reps = (32 / p.bar.len().div_ceil(4)).max(4) * if p.subdiv == Subdiv::Triplet { 1 } else { 1 };
            if button(ui, "Practise", Btn::Primary).clicked() {
                app.start(spec(reps, app.patterns.bpm), Purpose::Free);
            }
            if button(ui, "Climb in speed", Btn::Plain).on_hover_text("Starts at 70% and goes up 5% after each clean round.").clicked() {
                let mut s = spec(reps / 2, app.patterns.bpm);
                (s.speed, s.ramp, s.repeats) = (0.7, Some((1.2, 0.05)), 0);
                app.start(s, Purpose::Free);
            }
            if button(ui, "Watch", Btn::Plain).clicked() {
                let mut s = spec(4, app.patterns.bpm);
                (s.demo, s.repeats) = (true, 2);
                app.start(s, Purpose::Free);
            }
            if p.category == Category::Three && button(ui, "Mix with others", Btn::Plain).on_hover_text("Random three-note bursts.").clicked() {
                let s = plan::reading_spec(app.now, app.patterns.bpm, 10);
                app.start(s, Purpose::Free);
            }
        });
        let (m, n) = plan::mastery(&crate::coach::recent_hits(&app.db, 20).unwrap_or_default(), &p.core(), p.subdiv);
        ui.label(small(if n == 0 { "You have not played this one recently.".into() } else { format!("Recently: {:.0}% of notes over {n} groups.", m * 100.0) }));
    });
    if p.category == Category::Three || p.category == Category::Triplets {
        ui.add_space(8.0);
        compare(ui, app);
    }
    ui.add_space(8.0);
    panel(ui, "In your charts", |ui| {
        let sel = app.patterns.selected;
        if app.patterns.examples.as_ref().is_none_or(|e| e.0 != sel) {
            app.patterns.examples = Some((sel, find_examples(app, p)));
        }
        let ex = app.patterns.examples.as_ref().unwrap().1.clone();
        if ex.is_empty() {
            ui.label("None of your easier charts use this one.");
        }
        for (key, title, t) in ex {
            ui.horizontal(|ui| {
                if button(ui, &format!("Loop {}", crate::analyze::clock(t)), Btn::Plain).clicked() {
                    app.start_entry(&key, |s| {
                        let (a, _) = s.chart.measure_at(t);
                        let (_, b) = s.chart.measure_at(s.chart.measure_at(t).1 + 1.0);
                        super::play::loop_spec(s, a, b, 0.75)
                    });
                }
                if ui.add(Button::new(&title).frame(false).truncate()).clicked() {
                    app.charts.open(&key);
                    app.tab = Tab::Charts;
                }
            });
        }
    });
}

fn demo_len(p: &Pattern, step: f64) -> f64 {
    let cells = p.bar.chars().count();
    let beat = p.cells_per_beat();
    // Always leave a breath before the loop, except for triplets, which should roll on.
    let n = if p.category == Category::Triplets { cells * 4 } else { cells.div_ceil(beat) * beat + if p.bar.ends_with('-') { 0 } else { beat } };
    n as f64 * step
}

fn bars(v: &[&str], bpm: f64, per_beat: usize) -> Vec<crate::chart::Note> {
    let step = 60000.0 / bpm / per_beat as f64;
    let mut out = Vec::new();
    let mut at = 0;
    for b in v {
        for (i, c) in b.chars().enumerate() {
            if let Some(kind) = crate::chart::Kind::from_letter(c) {
                out.push(crate::chart::Note { time: (at + i) as f64 * step, kind, big: false });
            }
        }
        at += b.chars().count().max(per_beat);
    }
    out
}

/// Count, notes and hands on one aligned grid, with a moving playhead.
fn staff(ui: &mut Ui, p: &Pattern, hands: &[Hand], now: u64, bpm: f64, speed: f64) {
    let per = p.cells_per_beat();
    let cells = (p.bar.chars().count().div_ceil(per) * per).max(per * 2);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 118.0), Sense::hover());
    let pt = ui.painter_at(r);
    pt.rect_filled(r, 0.0, PAPER);
    let x0 = r.left() + 74.0;
    let w = ((r.right() - x0 - 8.0) / cells as f32).min(64.0);
    for (y, l) in [(16.0, "Count"), (56.0, "Notes"), (100.0, "Hands")] {
        pt.text(pos2(r.left() + 8.0, r.top() + y), Align2::LEFT_CENTER, l, body(13.0), MUTED);
    }
    let lane = Rect::from_min_size(pos2(x0, r.top() + 32.0), vec2(w * cells as f32, 50.0));
    pt.rect_filled(lane, 0.0, NIGHT);
    let step = 60.0 / bpm / per as f64;
    let ph = ((now as f64 / 1e9 * speed).rem_euclid(demo_len(p, step)) / step) as f32;
    let mut k = 0;
    for i in 0..cells {
        let x = x0 + (i as f32 + 0.5) * w;
        let c = p.bar.chars().nth(i).unwrap_or('-');
        let beat = i % per == 0;
        if beat {
            pt.vline(x0 + i as f32 * w, lane.y_range(), Stroke::new(1.5, PAPER.gamma_multiply(0.45)));
        }
        let lab = match p.subdiv {
            Subdiv::Eighth => if beat { (i / per % 4 + 1).to_string() } else { "&".into() },
            s => count_label(if s == Subdiv::Triplet { s } else { Subdiv::Sixteenth }, i),
        };
        let on = c != '-';
        pt.text(pos2(x, r.top() + 16.0), Align2::CENTER_CENTER, lab, if beat { bold(15.0) } else { body(13.0) }, if on { INK } else { MUTED.gamma_multiply(0.7) });
        if let Some(kind) = crate::chart::Kind::from_letter(c) {
            let rr = (w * 0.47).min(20.0);
            note(&pt, pos2(x, lane.center().y), rr, kind, 1.0);
            let h = hands[k];
            pt.text(pos2(x, r.top() + 100.0), Align2::CENTER_CENTER, h.letter(), bold(15.0), if h == Hand::R { INDIGO } else { RED_D });
            k += 1;
        } else {
            pt.text(pos2(x, lane.center().y), Align2::CENTER_CENTER, "–", body(13.0), PAPER.gamma_multiply(0.4));
        }
    }
    if ph < cells as f32 {
        pt.vline(x0 + (ph + 0.5) * w, lane.expand(4.0).y_range(), Stroke::new(2.0, GOLD));
    }
}

/// The distinction that trips everyone up, shown to scale.
fn compare(ui: &mut Ui, app: &App) {
    panel(ui, "Burst or triplet?", |ui| {
        ui.label("Both are three notes. A burst is three 16ths and then silence: it uses three quarters of the beat. A triplet divides the whole beat into three equal parts and rolls straight into the next one.");
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
        let p = ui.painter_at(r);
        let x0 = r.left() + 92.0;
        let w = (r.right() - x0 - 14.0) / 4.0;
        for b in 0..=4 {
            p.vline(x0 + b as f32 * w, (r.top() + 6.0)..=r.bottom(), Stroke::new(1.5, INDIGO.gamma_multiply(0.4)));
        }
        let t = if app.st.reduced_motion { 0.0 } else { (app.now as f64 / 1e9 * 1.0).rem_euclid(4.0) as f32 };
        for (row, name, count, fr) in [(0, "Burst", "1 e & –", [0.0, 0.25, 0.5]), (1, "Triplet", "1 trip let", [0.0, 1.0 / 3.0, 2.0 / 3.0])] {
            let y = r.top() + 26.0 + row as f32 * 50.0;
            p.text(pos2(r.left(), y - 8.0), Align2::LEFT_CENTER, name, bold(15.0), INK);
            p.text(pos2(r.left(), y + 11.0), Align2::LEFT_CENTER, count, body(12.5), MUTED);
            for b in 0..4 {
                for f in fr {
                    let x = b as f32 + f;
                    let hot = (t - x).rem_euclid(4.0) < 0.12;
                    note(&p, pos2(x0 + x * w, y), if hot { 14.0 } else { 11.0 }, crate::chart::Kind::Don, 1.0);
                }
            }
        }
        if !app.st.reduced_motion {
            p.vline(x0 + t * w, r.y_range(), Stroke::new(2.0, GOLD));
        }
    });
}

fn find_examples(app: &App, p: &Pattern) -> Vec<(String, String, f64)> {
    let core = p.core();
    let mut out = Vec::new();
    let has = |e: &crate::library::Entry| match p.subdiv {
        Subdiv::Triplet => e.stats.triplet_groups > 0,
        Subdiv::Eighth => true,
        _ => core.len() > 7 || e.stats.top_bursts.iter().any(|b| b.0 == core) || (e.stats.longest_burst >= core.len() && e.stats.top_bursts.len() >= 6),
    };
    let mut tried = 0;
    for e in app.lib.iter().filter(|e| e.kind == "native" && !e.excluded && e.audio.is_some() && e.stars < 5.5 && has(e)) {
        tried += 1;
        if out.len() >= 5 || tried > 60 {
            break;
        }
        let Ok(c) = e.load() else { continue };
        let hit = groups(&c).into_iter().find(|g| {
            let kind_ok = match p.subdiv {
                Subdiv::Triplet => g.subdiv == Subdiv::Triplet,
                Subdiv::Eighth => g.subdiv == Subdiv::Eighth,
                _ => g.subdiv == Subdiv::Sixteenth,
            };
            kind_ok && g.colors(&c.notes) == core && (p.category != Category::Offbeat || g.phase > 0.2)
        });
        if let Some(g) = hit {
            out.push((e.key.clone(), format!("{} [{}] ★{:.2}", e.meta.display_title(), e.meta.version, e.stars), c.notes[g.start].time));
        }
    }
    out
}
