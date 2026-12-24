use super::art;
use super::theme::*;
use super::{App, Purpose};
use crate::audio::Engine;
use crate::chart::Kind;
use crate::drill;
use crate::encyclopedia::{Figure, LESSONS, Lesson};
use crate::judge::Zone;
use crate::pattern::Hand;
use crate::settings::Settings;
use egui::*;

#[derive(Default)]
pub struct State {
    selected: usize,
    /// "Try it": live strikes shown on the lesson's drum.
    trying: bool,
    lit: [Option<u64>; 4],
}

impl State {
    pub fn open(&mut self, title: &str) {
        if let Some(i) = LESSONS.iter().position(|l| l.title == title) {
            self.selected = i;
        }
    }
    pub fn listen(&mut self, z: Option<Zone>, ts: u64, e: &mut Engine, st: &Settings) -> bool {
        let Some(z) = z.filter(|_| self.trying) else { return false };
        self.lit[z.index()] = Some(ts);
        e.hit(super::play::sound(z.kind(), false), st.hit_volume);
        true
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w * 0.27);
            panel(ui, "Lessons", |ui| {
                let mut ch = "";
                for (i, l) in LESSONS.iter().enumerate() {
                    if l.chapter != ch {
                        ch = l.chapter;
                        ui.add_space(4.0);
                        ui.label(RichText::new(ch).font(px(15.0)).color(RED_D));
                    }
                    let read = app.db.get::<bool>(&format!("lesson:{}", l.title)).unwrap_or(false);
                    let on = app.technique.selected == i;
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
                    ui.painter().rect_filled(r, 0.0, if on { INDIGO } else if resp.hovered() { PINK } else { CARD });
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, l.title, body(14.0), if on { PAPER } else { INK });
                    if read && !on {
                        ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, "済", px(14.0), GREEN);
                    }
                    if resp.has_focus() {
                        ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        app.technique.selected = i;
                        app.technique.trying = false;
                    }
                }
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ScrollArea::vertical().show(ui, |ui| lesson(app, ui, &LESSONS[app.technique.selected]));
        });
    });
}

fn lesson(app: &mut App, ui: &mut Ui, l: &'static Lesson) {
    panel(ui, l.title, |ui| {
        ui.label(RichText::new(l.intro).font(body(16.0)));
        ui.add_space(4.0);
        figure(app, ui, l.figure);
        ui.add_space(4.0);
        for (h, t) in l.points {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(158.0, 20.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_min_width(158.0);
                    ui.label(strong(*h));
                });
                ui.vertical(|ui| {
                    ui.label(*t);
                });
            });
            ui.add_space(3.0);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(p) = l.practice {
                if button(ui, &format!("Practise: {}", p.label), Btn::Primary).clicked() {
                    let all: Vec<&str> = std::iter::repeat_n(p.bars.iter().copied(), p.repeat).flatten().collect();
                    let mut s = super::play::PlaySpec::drill(p.label, drill::drill_chart(p.label, p.bpm, drill::bars_to_notes(&all, p.bpm, 0.0)));
                    s.activity = "Technique".into();
                    if l.figure == Figure::Big {
                        s.chart.notes.iter_mut().for_each(|n| n.big = true);
                    }
                    app.start(s, Purpose::Free);
                }
            }
            if button(ui, "Next lesson", Btn::Plain).clicked() {
                let _ = app.db.set(&format!("lesson:{}", l.title), &true);
                app.technique.selected = (app.technique.selected + 1) % LESSONS.len();
            }
        });
    });
}

fn caption(p: &Painter, r: Rect, s: &str, col: Color32) {
    p.text(pos2(r.center().x, r.bottom() - 9.0), Align2::CENTER_CENTER, s, bold(14.0), col);
}

fn thirds(r: Rect, n: usize) -> Vec<Rect> {
    let w = r.width() / n as f32;
    (0..n).map(|i| Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top()), vec2(w, r.height())).shrink2(vec2(6.0, 0.0))).collect()
}

fn figure(app: &mut App, ui: &mut Ui, f: Figure) {
    let h = match f {
        Figure::Posture => 262.0,
        Figure::Heights => 228.0,
        Figure::Grip | Figure::Rebound => 216.0,
        _ => 238.0,
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let still = app.st.reduced_motion;
    let t = if still { 0.22 * 1.25 } else { app.now as f64 / 1e9 };
    if !still {
        ui.ctx().request_repaint_after_secs(1.0 / 60.0);
    }
    let up = |q: Rect| Rect::from_min_max(q.min, q.max - vec2(0.0, 22.0));
    let (rh, lh) = (Hand::R, Hand::L);
    let (d, k) = (Kind::Don, Kind::Ka);
    match f {
        Figure::Posture => {
            for (q, (sit, name)) in thirds(r, 2).into_iter().zip([(false, "Standing"), (true, "Sitting")]) {
                art::posture(&p, up(q), sit, 0.0, 0.0, 0.0);
                caption(&p, q, name, INK);
            }
        }
        Figure::Heights => {
            for (q, (hh, reach, tense, name, col)) in thirds(r, 3).into_iter().zip([(0.0, 0.0, 0.0, "Comfortable", GREEN), (1.0, 0.0, 1.0, "Too high", RED), (-0.1, 1.0, 0.3, "Too far away", RED)]) {
                art::posture(&p, up(q), false, hh, reach, tense);
                caption(&p, q, name, col);
            }
        }
        Figure::Grip => {
            let q = thirds(r, 2);
            let sw = if still { 0.0 } else { ((t * 3.2).sin() * 0.16) as f32 };
            art::grip(&p, up(q[0]), 0.0, sw, true);
            caption(&p, q[0], "Loose: the stick can swing", GREEN);
            art::grip(&p, up(q[1]), 1.0, sw * 0.15, false);
            caption(&p, q[1], "Clenched: the stick is stuck", RED);
        }
        Figure::Rebound => {
            let q = thirds(r, 2);
            art::rebound(&p, up(q[0]), t, false);
            caption(&p, q[0], "Dropped: it comes back by itself", GREEN);
            art::rebound(&p, up(q[1]), t, true);
            caption(&p, q[1], "Pressed: the arm has to lift it", RED);
        }
        Figure::Zones => {
            let q = thirds(r, 2);
            let lit: [f32; 4] = std::array::from_fn(|i| app.technique.lit[i].map(|f| 1.0 - (app.now.saturating_sub(f) as f32 / 2.5e8).min(1.0)).unwrap_or(0.0));
            let c = up(q[0]).center();
            art::drum(&p, c, 92.0, lit, true);
            let b = Rect::from_center_size(pos2(q[1].center().x, r.center().y - 26.0), vec2(230.0, 34.0));
            let on = app.technique.trying;
            let mut ch = ui.new_child(UiBuilder::new().max_rect(b));
            if button(&mut ch, if on { "Stop listening" } else { "Try it on your drum" }, Btn::Plain).clicked() {
                app.technique.trying = !on;
            }
            p.text(b.center_bottom() + vec2(0.0, 22.0), Align2::CENTER_CENTER, if on { "Hit any zone: it lights up." } else { "Lights up the zone the drum reports." }, body(14.0), MUTED);
        }
        Figure::Travel => {
            let q = thirds(r, 2);
            art::demo(&p, up(q[0]), &[(0.4, d, rh), (1.2, k, rh), (2.0, d, rh), (2.8, k, rh)], 3.2, t);
            caption(&p, q[0], "The wrist turns, the elbow stays", GREEN);
            let c = pos2(q[1].center().x, q[1].top() + 84.0);
            art::drum(&p, c, 68.0, [0.0; 4], false);
            art::arm(&p, c, 68.0, lh, art::REST, None);
            art::arm(&p, c, 68.0, rh, art::REST, None);
            caption(&p, q[1], "Waiting: tips above the border", INK);
        }
        Figure::LeadReset | Figure::Alternate => {
            let reset = f == Figure::LeadReset;
            let step = 0.22;
            let mut s = Vec::new();
            let mut hand = rh;
            for g in 0..2 {
                if reset {
                    hand = rh;
                }
                for (i, kind) in [d, d, k].into_iter().enumerate() {
                    s.push((0.3 + (g * 4 + i) as f64 * step, kind, hand));
                    hand = hand.flip();
                }
            }
            let q = thirds(r, 2);
            let len = 0.3 + 10.0 * step;
            art::demo(&p, up(q[0]), &s, len, t * 0.6);
            caption(&p, q[0], if reset { "Both groups: right, left, right" } else { "Second group starts on the left" }, INK);
            let (x0, y) = (q[1].left() + 20.0, q[1].center().y - 20.0);
            let w = (q[1].width() - 40.0) / 7.0;
            let now = (t * 0.6).rem_euclid(len);
            for (i, (at, kind, h)) in s.iter().enumerate() {
                let x = x0 + (i + i / 3) as f32 * w + 10.0;
                let hot = (0.0..0.2).contains(&(now - at));
                note(&p, pos2(x, y), if hot { 19.0 } else { 15.0 }, *kind, 1.0);
                p.text(pos2(x, y + 34.0), Align2::CENTER_CENTER, h.letter(), bold(18.0), if *h == rh { INDIGO } else { RED_D });
            }
        }
        Figure::Doubles => {
            let q = thirds(r, 2);
            art::demo(&p, up(q[0]), &[(0.3, d, rh), (0.9, d, rh), (1.5, d, rh), (2.1, d, rh)], 2.4, t);
            caption(&p, q[0], "Slow notes, one hand: fine", GREEN);
            art::demo(&p, up(q[1]), &[(0.3, d, rh), (0.5, k, lh), (0.7, k, rh)], 1.7, t * 0.7);
            caption(&p, q[1], "Bursts: share the work", INK);
        }
        Figure::Big => {
            let q = thirds(r, 2);
            art::demo(&p, up(q[0]), &[(0.5, d, rh), (0.5, d, lh), (1.5, k, rh), (1.5, k, lh)], 2.0, t);
            caption(&p, q[0], "Same height, same moment", GREEN);
            let y = q[1].center().y - 14.0;
            note(&p, pos2(q[1].center().x - 60.0, y), 20.0, d, 1.0);
            note(&p, pos2(q[1].center().x + 30.0, y), 32.0, d, 1.0);
            caption(&p, q[1], "Ordinary note, large note", INK);
        }
        Figure::Stream => {
            let s: Vec<_> = (0..8).map(|i| (i as f64 * 0.16, d, if i % 2 == 0 { rh } else { lh })).collect();
            let q = thirds(r, 2);
            art::demo(&p, up(q[0]), &s, 1.28, t * 0.7);
            caption(&p, q[0], "Small, even, alternating", GREEN);
            let b = up(q[1]).shrink(16.0);
            for i in 0..8 {
                let x = b.left() + (i as f32 + 0.5) * b.width() / 8.0;
                let hh = if i % 4 == 0 { 0.75 } else { 0.45 };
                p.rect_filled(Rect::from_min_max(pos2(x - 9.0, b.bottom() - b.height() * hh), pos2(x + 9.0, b.bottom())), 0.0, if i % 2 == 0 { INDIGO } else { RED });
            }
            caption(&p, q[1], "Lean on one note in four", INK);
        }
        Figure::CrossZone => {
            let q = thirds(r, 3);
            for (i, (name, z)) in [("Clean", [0.0, 0.0, 1.0, 0.0]), ("Double bounce", [0.0, 0.0, 1.0, 0.0]), ("Rim fires too", [0.0, 0.0, 1.0, 0.9])].into_iter().enumerate() {
                let c = pos2(q[i].center().x, q[i].top() + 78.0);
                art::drum(&p, c, 58.0, z, false);
                let y = c.y + 92.0;
                p.hline((c.x - 60.0)..=(c.x + 60.0), y, Stroke::new(1.5, INK));
                let ticks: &[(f32, Color32)] = [&[(0.0, DON)][..], &[(0.0, DON), (13.0, DON)], &[(0.0, DON), (5.0, KA)]][i];
                for (x, col) in ticks {
                    p.vline(c.x - 20.0 + x, (y - 18.0)..=y, Stroke::new(3.5, *col));
                }
                caption(&p, q[i], name, if i == 0 { GREEN } else { RED });
            }
        }
    }
}
