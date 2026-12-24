use super::play::PlaySpec;
use super::theme::*;
use super::{App, Purpose, Tab};
use crate::analyze::hard_spots;
use crate::coach::Action;
use crate::plan;
use crate::simplify::Colors;
use crate::{drill, library};
use egui::*;

pub struct State {
    pub selected: usize,
    colors: Colors,
    speed: f64,
}

impl Default for State {
    fn default() -> Self {
        State { selected: 0, colors: Colors::Original, speed: 1.0 }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ScrollArea::vertical().show(ui, |ui| {
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w * 0.41);
                panel(ui, "Your set", |ui| {
                    if app.batch.is_empty() {
                        ui.label("Up to six charts, made from songs you already have, in steps small enough to notice.");
                        ui.label(small("Below 2.4★ almost no chart uses real bursts, and above it they all arrive at once. This set fills that gap."));
                        ui.add_space(4.0);
                        if button(ui, "Build my set", Btn::Primary).clicked() {
                            app.make_batch();
                        }
                        return;
                    }
                    for (i, t) in app.batch.clone().iter().enumerate() {
                        let best = app.best.get(&t.key).copied().unwrap_or(0.0);
                        if row(ui, app, i, t, best) {
                            app.practice.selected = i;
                        }
                    }
                    ui.add_space(2.0);
                    if button(ui, "Make a different set", Btn::Quiet).on_hover_text("Chooses again at your current level. Results you already have are kept.").clicked() {
                        app.make_batch();
                    }
                });
                ui.add_space(10.0);
                panel(ui, "Drills", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, "Assessment", Btn::Plain).on_hover_text("Two and a half minutes over all the basics.").clicked() {
                            app.start_assessment();
                        }
                        if button(ui, "Burst reading", Btn::Plain).on_hover_text("Random three-note bursts, so you have to read.").clicked() {
                            let s = plan::reading_spec(app.now, 80.0, 12);
                            app.start(s, Purpose::Free);
                        }
                        if button(ui, "Colour runs", Btn::Plain).on_hover_text("Seven notes that keep changing colour. The tempo follows how you do, and it stops by itself.").clicked() {
                            let s = crate::runs::ladder_spec(&app.db, app.now, 6);
                            app.start(s, Purpose::Free);
                        }
                        if button(ui, "Both sides", Btn::Plain).on_hover_text("Taking turns between the left and right half of the drum.").clicked() {
                            let s = plan::sides_spec(plan::sides_bpm(&app.db));
                            app.start(s, Purpose::Free);
                        }
                        if button(ui, "Getting back in", Btn::Plain).on_hover_text("Practise letting go of a mess and re-entering.").clicked() {
                            app.st.overlays.recovery = true;
                            let s = plan::recovery_spec(app.now, 96.0);
                            app.start(s, Purpose::Free);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(strong("Single-note streams"));
                    ui.label(small("Rhythm and nothing else: one colour, even strokes."));
                    ui.horizontal_wrapped(|ui| {
                        for (name, text) in [
                            ("Don stream", ["DDDDDDDDDDDDDDDD", "D---D---D---D---"]),
                            ("Ka stream", ["KKKKKKKKKKKKKKKK", "K---K---K---K---"]),
                            ("Don bar, Ka bar", ["DDDDDDDDDDDDDDDD", "KKKKKKKKKKKKKKKK"]),
                            ("Don bursts", ["DDD-DDD-D---D---", "DDDDD---D---D---"]),
                            ("Ka bursts", ["KKK-KKK-K---K---", "KKKKK---K---K---"]),
                        ] {
                            if button(ui, name, Btn::Plain).clicked() {
                                let bars: Vec<&str> = text.iter().copied().cycle().take(12).collect();
                                let mut s = PlaySpec::drill(name, drill::drill_chart(name, app.st_stream_bpm(), drill::bars_to_notes(&bars, app.st_stream_bpm(), 0.0)));
                                s.activity = "Single-note drill".into();
                                app.start(s, Purpose::Free);
                            }
                        }
                    });
                    let mut b = app.st_stream_bpm();
                    if ui.add(Slider::new(&mut b, 50.0..=140.0).suffix(" BPM").fixed_decimals(0)).changed() {
                        let _ = app.db.set("stream_bpm", &b);
                    }
                });
            });
            ui.add_space(6.0);
            ui.vertical(|ui| detail(app, ui));
        });
    });
}

impl App {
    pub fn st_stream_bpm(&self) -> f64 {
        self.db.get("stream_bpm").unwrap_or(76.0)
    }
}

fn row(ui: &mut Ui, app: &App, i: usize, t: &crate::training::Exercise, best: f64) -> bool {
    let on = app.practice.selected == i;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, if on { PINK } else if resp.hovered() { PAPER } else { CARD });
    p.rect_filled(Rect::from_min_size(r.min, vec2(40.0, r.height())), 0.0, if on { RED } else { INDIGO });
    p.text(r.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, t.slot, px(24.0), PAPER);
    p.text(r.left_top() + vec2(50.0, 6.0), Align2::LEFT_TOP, &t.info.focus, bold(15.0), INK);
    let song = t.info.original.split(" [").next().unwrap_or("");
    p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(if best >= crate::training::pass_mark(t.slot) && app.st.mascot { 136.0 } else { 96.0 }, 0.0))).text(r.left_top() + vec2(50.0, 27.0), Align2::LEFT_TOP, song, body(13.0), MUTED);
    p.text(r.right_top() + vec2(-10.0, 6.0), Align2::RIGHT_TOP, format!("★{:.2}", t.info.measured), bold(14.5), INK);
    if best >= crate::training::pass_mark(t.slot) && app.st.mascot {
        super::mascot::stamp(&p, r.right_center() + vec2(-112.0, 0.0), 44.0, 0.0, true, &|n| app.sprite(n));
    }
    let (s, c) = if best >= crate::training::pass_mark(t.slot) { (format!("{:.0}% passed", best * 100.0), GREEN) } else if best > 0.0 { (format!("best {:.0}%", best * 100.0), MUTED) } else { ("new".into(), RED) };
    p.text(r.right_top() + vec2(-10.0, 27.0), Align2::RIGHT_TOP, s, body(13.0), c);
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn detail(app: &mut App, ui: &mut Ui) {
    let Some(t) = app.batch.get(app.practice.selected.min(app.batch.len().saturating_sub(1))).cloned() else {
        panel(ui, "How this works", |ui| {
            ui.label("1.  Take the assessment, so the set fits you.");
            ui.label("2.  Build your set of charts.");
            ui.label("3.  Play one, look at what the feedback says, loop the bar that broke.");
            ui.label("4.  When a set is easy, make the next one a step up.");
            ui.add_space(6.0);
            if app.db.get::<bool>("assessment_done").is_none() && button(ui, "Start with the assessment", Btn::Plain).clicked() {
                app.act(Action::Assessment);
            }
        });
        return;
    };
    let i = &t.info;
    let success = crate::training::success_text(t.slot);
    panel(ui, &format!("Exercise {:02}: {}", t.slot, i.focus), |ui| {
        ui.horizontal_wrapped(|ui| {
            stars(ui, i.measured).on_hover_text(crate::difficulty::CALCULATOR);
            ui.label(small(format!("target {:.2}–{:.2}", i.target.0, i.target.1)));
        });
        ui.label(strong(&i.original));
        ui.add_space(2.0);
        ui.label("Notes");
        let opts: Vec<(Colors, &str)> = Colors::ALL.iter().map(|c| (*c, c.label())).collect();
        choice(ui, &mut app.practice.colors, &opts);
        ui.label(small(app.practice.colors.help()));
        ui.label("Speed");
        choice(ui, &mut app.practice.speed, &[(0.6, "60%"), (0.75, "75%"), (0.85, "85%"), (1.0, "100%")]);
        ui.add_space(4.0);
        let (c, sp) = (app.practice.colors, app.practice.speed);
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Play", Btn::Primary).clicked() {
                app.start_entry(&t.key, |mut s| {
                    (s.colors, s.speed) = (c, sp);
                    s
                });
            }
            if button(ui, "Watch it played", Btn::Plain).on_hover_text("Shows the suggested hands on the drum.").clicked() {
                app.start_entry(&t.key, |mut s| {
                    (s.colors, s.speed, s.demo) = (c, sp, true);
                    s
                });
            }
            if button(ui, "Loop the hard part", Btn::Plain).clicked() {
                let level = app.level;
                app.start_entry(&t.key, |mut s| {
                    s.colors = c;
                    match hard_spots(&s.chart, &level, 3).into_iter().max_by(|a, b| a.score.total_cmp(&b.score)) {
                        Some(h) => super::play::loop_spec(s, h.start, h.end, 0.75),
                        None => s,
                    }
                });
            }
            if button(ui, "Export for osu!", Btn::Quiet).on_hover_text("Writes an .osz you can import yourself.").clicked() {
                let dir = crate::db::data_dir().join("exports");
                let r = library::entry(&app.db, &t.key).ok_or(anyhow::anyhow!("chart is missing")).and_then(|e| crate::export::osz(&e, &dir));
                app.say(match r {
                    Ok(p) => format!("Saved {}. Open it with osu! when you want it there.", p.display()),
                    Err(e) => format!("Export failed: {e:#}"),
                });
            }
        });
        ui.add_space(8.0);
        for (h, s) in [
            ("Why this song", &i.why_song),
            ("What it trains", &i.skill),
            ("How to play it", &i.approach),
            ("What good looks like", &success),
            ("What is in it", &i.patterns),
            ("Changed from the original", &i.changes),
        ] {
            ui.label(strong(h));
            ui.label(s);
            ui.add_space(3.0);
        }
        if !i.note.is_empty() {
            ui.label(small(&i.note));
        }
    });
    if button(ui, "Open in My Charts", Btn::Quiet).on_hover_text("Difficulty curve, hard spots and \"Why these notes?\"").clicked() {
        app.charts.open(&t.key);
        app.tab = Tab::Charts;
    }
}

/// Between the steps of a session.
pub fn interlude(app: &mut App, ui: &mut Ui) {
    let Some(p) = app.plan.clone() else {
        app.interlude = false;
        return;
    };
    let Some(step) = p.steps.get(p.at).cloned() else {
        (app.interlude, app.plan) = (false, None);
        return;
    };
    let rest = p.at > 0 && p.steps[p.at - 1].rest_after && !p.skipped.contains(&(p.at - 1));
    ui.add_space(16.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(270.0);
            if !rest {
                ui.add_space(12.0);
                app.wanko(ui, if p.at == 0 { "excited" } else { "neutral" }, 2.4);
                return;
            }
            app.bubble(ui, "I brought a towel. Mostly for me.");
            if app.st.mascot {
                let t = ui.input(|i| i.time);
                let from = app.rest.filter(|r| r.0 == p.at).map(|r| r.1).unwrap_or(t);
                app.rest = Some((p.at, from));
                let (n, next) = super::mascot::scene(&super::mascot::TOWEL, t - from, app.st.reduced_motion);
                let (r, _) = ui.allocate_exact_size(super::mascot::SIZE * 2.4, Sense::hover());
                super::mascot::paint(ui.painter(), r, n, &|n| app.sprite(n));
                if next.is_finite() {
                    ui.ctx().request_repaint_after_secs(next.clamp(0.02, 0.5) as f32);
                }
            }
        });
        ui.vertical(|ui| {
            panel(ui, p.name, |ui| {
                ui.label(small(format!("Step {} of {}", p.at + 1, p.steps.len())));
                ui.label(heading(&step.title));
                ui.label(RichText::new(&step.why).font(body(16.0)));
                if rest {
                    ui.label("Shake out your hands first. No rush.");
                }
                ui.label(small(format!("{}   {}", step.spec.title, step.spec.subtitle)));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let b = button(ui, "Start", Btn::Primary);
                    if ui.memory(|m| m.focused().is_none()) {
                        b.request_focus();
                    }
                    if b.clicked() {
                        // The tempo may have changed since the session was put together.
                        let spec = match &step.spec.ladder {
                            Some(l) => crate::runs::ladder_spec(&app.db, app.now, l.blocks),
                            None => step.spec.clone(),
                        };
                        app.start(spec, Purpose::Plan);
                    }
                    if button(ui, "Skip", Btn::Plain).clicked() {
                        if let Some(p) = &mut app.plan {
                            p.skipped.push(p.at);
                            p.at += 1;
                            if p.at >= p.steps.len() {
                                app.interlude = false;
                                app.plan = None;
                            }
                        }
                    }
                    if button(ui, "End session", Btn::Quiet).clicked() {
                        app.interlude = false;
                        app.plan = None;
                    }
                });
                ui.add_space(10.0);
                for (i, s) in p.steps.iter().enumerate() {
                    let t = if p.skipped.contains(&i) { "–" } else if i < p.at { "済" } else if i == p.at { "▶" } else { "・" };
                    ui.label(RichText::new(format!("{t}  {}", s.title)).font(body(14.0)).color(if i == p.at { RED } else if i < p.at { MUTED } else { INK }));
                }
            });
        });
    });
}
