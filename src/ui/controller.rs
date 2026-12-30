//! Drum test, input statistics, bindings and calibration. Reports what the hardware sent;
//! interpretation is kept separate and worded as a possibility.

use super::art;
use super::theme::*;
use super::App;
use crate::audio::{Engine, Sound};
use crate::judge::Zone;
use crate::settings::{Bind, Settings};
use egui::*;

#[derive(Clone, Copy)]
struct Hit {
    ts: u64,
    zone: Zone,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CapTarget {
    Zone(usize),
    Pause,
    Retry,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cal {
    Audio,
    Visual,
}

struct Calibration {
    kind: Cal,
    period: f64,
    taps: Vec<f64>,
    from: u64,
}

#[derive(Default)]
pub struct State {
    hits: Vec<Hit>,
    counts: [usize; 4],
    capture: Option<CapTarget>,
    cal: Option<Calibration>,
    result: Option<(Cal, f64, f64, usize)>,
    last: [u64; 4],
}

impl State {
    pub fn capture(&mut self, b: Bind, st: &mut Settings) -> bool {
        let Some(t) = self.capture.take() else { return false };
        // One input, one job.
        st.zones.iter_mut().for_each(|z| z.retain(|x| *x != b));
        st.pause.retain(|x| *x != b);
        st.retry.retain(|x| *x != b);
        match t {
            CapTarget::Zone(i) => st.zones[i] = vec![b],
            CapTarget::Pause => st.pause = vec![b],
            CapTarget::Retry => st.retry = vec![b],
        }
        true
    }

    pub fn debounced(&mut self, z: Zone, ts: u64, ms: f64) -> bool {
        let skip = ts.saturating_sub(self.last[z.index()]) as f64 / 1e6 < ms;
        if !skip {
            self.last[z.index()] = ts;
        }
        skip
    }

    pub fn calibrating(&self) -> bool {
        self.cal.is_some()
    }

    pub fn strike(&mut self, z: Zone, ts: u64, e: &mut Engine, st: &Settings) {
        if let Some(c) = &mut self.cal {
            let t = match c.kind {
                Cal::Audio => e.position_at(ts),
                Cal::Visual => ts.saturating_sub(c.from) as f64 / 1e6,
            };
            // Ignore the four count-in beats.
            if t > c.period * 3.5 {
                let d = (t + c.period / 2.0).rem_euclid(c.period) - c.period / 2.0;
                c.taps.push(d);
            }
            return;
        }
        self.hits.push(Hit { ts, zone: z });
        if self.hits.len() > 400 {
            self.hits.remove(0);
        }
        self.counts[z.index()] += 1;
        e.hit(super::play::sound(z.kind(), false), st.hit_volume);
    }
}

/// Pairs closer than any deliberate stroke: (same-zone repeats, different-zone pairs), index of the second hit.
pub fn suspicious(times: &[(u64, Zone)]) -> (Vec<usize>, Vec<usize>) {
    let (mut dbl, mut cross) = (vec![], vec![]);
    for i in 1..times.len() {
        let gap = times[i].0.saturating_sub(times[i - 1].0) as f64 / 1e6;
        if times[i].1 == times[i - 1].1 {
            // 45 ms on one zone would be 22 strokes a second with one stick.
            if gap < 45.0 {
                dbl.push(i);
            }
        } else if gap < 18.0 && times[i].1.side() == times[i - 1].1.side() {
            // Same side, other zone, almost together: usually one stick waking two sensors.
            cross.push(i);
        }
    }
    (dbl, cross)
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.controller.cal.is_some() {
        return calibration(app, ui);
    }
    let w = ui.available_width();
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w * 0.5);
                test_panel(app, ui);
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                advice_panel(app, ui);
                ui.add_space(8.0);
                cal_panel(app, ui);
                ui.add_space(8.0);
                bind_panel(app, ui);
            });
        });
    });
}

fn test_panel(app: &mut App, ui: &mut Ui) {
    panel(ui, "Hit all four zones", |ui| {
        match &app.drum {
            Some(d) => {
                ui.label(strong(d.model));
                let usb = if d.vendor.is_empty() { String::new() } else { format!(", USB {}:{}", d.vendor, d.product) };
                ui.label(small(format!("\"{}\"{usb}, acting as a keyboard", d.name)));
            }
            None => {
                ui.label(strong("No known drum is connected"));
                ui.label(small("Keyboards and game pads still work with the bindings on the right."));
            }
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 262.0), Sense::hover());
        let c = r.center();
        let s = &app.controller;
        let lit: [f32; 4] = std::array::from_fn(|i| s.hits.iter().rev().find(|h| h.zone.index() == i).map(|h| 1.0 - (app.now.saturating_sub(h.ts) as f32 / 2.2e8).min(1.0)).unwrap_or(0.0));
        art::drum(ui.painter(), c, 112.0, lit, true);
        for z in Zone::ALL {
            let side = if z.side() == crate::pattern::Hand::L { -1.0 } else { 1.0 };
            let x = c.x + side * if z.kind() == crate::chart::Kind::Ka { 190.0 } else { 162.0 };
            let y = c.y + if z.kind() == crate::chart::Kind::Ka { -56.0 } else { 56.0 };
            let ok = s.counts[z.index()] > 0;
            let p = ui.painter();
            p.text(pos2(x, y - 12.0), Align2::CENTER_CENTER, z.name(), body(13.5), kind_color(z.kind()));
            p.text(pos2(x, y + 10.0), Align2::CENTER_CENTER, s.counts[z.index()], px(24.0), if ok { INK } else { MUTED });
        }
        let all = s.counts.iter().all(|c| *c > 0);
        ui.vertical_centered(|ui| {
            ui.label(if all { RichText::new("All four zones work.").font(bold(16.0)).color(GREEN) } else { RichText::new("Waiting for the zones that still show 0.").color(MUTED) });
        });
        timeline(ui, app);
        ui.horizontal(|ui| {
            if button(ui, "Reset", Btn::Plain).clicked() {
                app.controller.hits.clear();
                app.controller.counts = [0; 4];
            }
            ui.label(small("On other pages the drum moves the menus: rims step, centre selects."));
        });
        CollapsingHeader::new("Event history").show(ui, |ui| {
            let h = &app.controller.hits;
            ScrollArea::vertical().id_salt("hist").max_height(180.0).show(ui, |ui| {
                Grid::new("ev").striped(true).num_columns(3).min_col_width(110.0).show(ui, |ui| {
                    for i in (0..h.len()).rev().take(80) {
                        ui.label(h[i].zone.name());
                        ui.label(if i > 0 { format!("+{:.1} ms", (h[i].ts.saturating_sub(h[i - 1].ts)) as f64 / 1e6) } else { "first".into() });
                        ui.label(small(format!("{:.3} s", h[i].ts as f64 / 1e9)));
                        ui.end_row();
                    }
                });
            });
        });
    });
}

fn timeline(ui: &mut Ui, app: &App) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 98.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let h = &app.controller.hits;
    let v: Vec<(u64, Zone)> = h.iter().map(|h| (h.ts, h.zone)).collect();
    let (dbl, cross) = suspicious(&v);
    let recent = h.last().is_some_and(|l| app.now.saturating_sub(l.ts) < 3_300_000_000);
    let t1 = if recent { app.now } else { h.last().map(|l| l.ts + 600_000_000).unwrap_or(app.now) };
    if recent {
        ui.ctx().request_repaint_after_secs(1.0 / 60.0);
    }
    for (i, z) in [Zone::LeftKa, Zone::LeftDon, Zone::RightDon, Zone::RightKa].iter().enumerate() {
        let y = r.top() + 11.0 + i as f32 * 20.0;
        p.hline((r.left() + 62.0)..=r.right(), y, Stroke::new(1.0, SHADE));
        p.text(pos2(r.left() + 4.0, y), Align2::LEFT_CENTER, z.name(), body(11.5), MUTED);
    }
    let mut free = f32::MAX;
    for (i, e) in h.iter().enumerate().rev().take(120) {
        let x = r.right() - 6.0 - (t1.saturating_sub(e.ts) as f64 / 3e9) as f32 * (r.width() - 70.0);
        if x < r.left() + 62.0 {
            break;
        }
        let y = r.top() + 11.0 + e.zone.index() as f32 * 20.0;
        p.circle_filled(pos2(x, y), 6.0, kind_color(e.zone.kind()));
        if dbl.contains(&i) || cross.contains(&i) {
            p.circle_stroke(pos2(x, y), 9.5, Stroke::new(2.0, INK));
        }
        if i > 0 {
            let g = e.ts.saturating_sub(h[i - 1].ts) as f64 / 1e6;
            if g < 700.0 && x < free {
                p.text(pos2(x, r.bottom()), Align2::RIGHT_BOTTOM, format!("{g:.0}"), body(11.0), MUTED);
                free = x - 24.0;
            }
        }
    }
}

fn advice_panel(app: &mut App, ui: &mut Ui) {
    panel(ui, "What the signals show", |ui| {
        let h = &app.controller.hits;
        let v: Vec<(u64, Zone)> = h.iter().map(|h| (h.ts, h.zone)).collect();
        let (dbl, cross) = suspicious(&v);
        let mut gaps: Vec<f64> = v.windows(2).map(|w| (w[1].0 - w[0].0) as f64 / 1e6).filter(|g| *g >= 45.0 && *g < 600.0).collect();
        gaps.sort_by(f64::total_cmp);
        if v.len() < 12 {
            ui.label("Play around for a few seconds: single hits first, then a quick roll, then hard centre hits.");
            ui.label(small("Pairs that come too close together to be two strokes get a ring around them."));
            return;
        }
        ui.label(format!("{} hits. Fastest clean gap {:.0} ms, about {:.1} strokes per second.", v.len(), gaps.first().unwrap_or(&0.0), 1000.0 / gaps.first().unwrap_or(&1000.0)));
        if dbl.is_empty() && cross.is_empty() {
            ui.label(RichText::new("No doubled or crossed inputs so far.").color(GREEN));
        }
        if !dbl.is_empty() {
            ui.label(strong(format!("{} possible double triggers", dbl.len())));
            ui.label("The same zone fired twice within 45 ms. Usual causes, most likely first: the stick chattered on the surface, or sensitivity is high. Loosen your grip and test again. If it stays, lower that zone a little in the TDC Mate app.");
        }
        if !cross.is_empty() {
            let from_don = cross.iter().filter(|i| v[**i].1.kind() == crate::chart::Kind::Ka).count();
            ui.label(strong(format!("{} possible crossed zones", cross.len())));
            ui.label(if from_don * 2 >= cross.len() {
                "The rim fired within 18 ms of a centre hit on the same side. On this drum the rim sensor reaches inward, so aim nearer the middle of each half, hit lighter, or lower rim sensitivity."
            } else {
                "The centre fired right after a rim hit on the same side. Strike the raised edge with the side of the stick, and check that the drum sits firmly."
            });
        }
    });
}

fn cal_panel(app: &mut App, ui: &mut Ui) {
    panel(ui, "Calibration", |ui| {
        ui.label(small("Do the sound first. Your output currently adds its own delay, and TVs over HDMI can add a lot."));
        ui.horizontal(|ui| {
            for (k, n) in [(Cal::Audio, "Sound"), (Cal::Visual, "Picture")] {
                if button(ui, n, if app.st.calibrated || k == Cal::Visual { Btn::Plain } else { Btn::Primary }).clicked() {
                    start_cal(app, k);
                }
            }
        });
        if let Some((k, m, sd, n)) = app.controller.result {
            let what = if k == Cal::Audio { "sound" } else { "picture" };
            if n < 12 {
                ui.label("Too few taps to be sure. Try again and tap for the whole time.");
            } else if sd > 38.0 {
                ui.label(format!("Your taps were spread out ({sd:.0} ms), so nothing was changed. Try once more, a little calmer."));
            } else {
                ui.label(format!("The {what} arrives {m:+.0} ms from nominal. {n} taps, spread {sd:.0} ms."));
            }
        }
        ui.horizontal(|ui| {
            ui.label("Sound");
            ui.add(DragValue::new(&mut app.st.audio_offset).suffix(" ms").speed(0.5).range(-150.0..=400.0).max_decimals(0));
            ui.label("Picture");
            ui.add(DragValue::new(&mut app.st.visual_offset).suffix(" ms").speed(0.5).range(-150.0..=400.0).max_decimals(0));
        });
        let clean: Vec<&crate::coach::Session> = app.sessions.iter().filter(|s| s.activity != "osu! play" && s.summary.great + s.summary.ok > 40 && s.summary.sd < 40.0).take(6).collect();
        if clean.len() >= 3 && app.st.calibrated {
            let m = clean.iter().map(|s| s.summary.mean).sum::<f64>() / clean.len() as f64;
            let same = clean.iter().all(|s| s.summary.mean.signum() == m.signum());
            if m.abs() > 8.0 && same {
                ui.label(format!("Your last {} runs all average {m:+.0} ms. If that does not feel like you, try the calibration again.", clean.len()));
            }
        }
    });
}

fn bind_panel(app: &mut App, ui: &mut Ui) {
    panel(ui, "Bindings", |ui| {
        Grid::new("b").num_columns(3).spacing(vec2(12.0, 5.0)).show(ui, |ui| {
            let mut row = |ui: &mut Ui, name: &str, cur: String, t: CapTarget| {
                ui.label(name);
                ui.label(strong(if cur.is_empty() { "not set".into() } else { cur }));
                let wait = app.controller.capture == Some(t);
                if ui.button(if wait { "now hit it…" } else { "change" }).clicked() {
                    app.controller.capture = Some(t);
                }
                ui.end_row();
            };
            let txt = |v: &Vec<Bind>| v.iter().map(|b| b.label()).collect::<Vec<_>>().join(", ");
            for z in Zone::ALL {
                row(ui, z.name(), txt(&app.st.zones[z.index()]), CapTarget::Zone(z.index()));
            }
            row(ui, "Pause, back", txt(&app.st.pause), CapTarget::Pause);
            row(ui, "Restart", txt(&app.st.retry), CapTarget::Retry);
        });
        let mut on = app.st.debounce_ms > 0.0;
        if ui.checkbox(&mut on, "Filter repeated hits on the same zone").on_hover_text("Off by default. It can also swallow fast strokes you meant.").changed() {
            app.st.debounce_ms = if on { 20.0 } else { 0.0 };
        }
        if on {
            ui.add(Slider::new(&mut app.st.debounce_ms, 5.0..=50.0).suffix(" ms").fixed_decimals(0));
        }
    });
}

fn start_cal(app: &mut App, kind: Cal) {
    let period = 600.0;
    if kind == Cal::Audio {
        let cues: Vec<(f64, Sound, f32)> = (0..28).map(|i| (i as f64 * period, if i % 4 == 0 { Sound::Tick } else { Sound::Tock }, app.st.tick_volume.max(0.4))).collect();
        app.engine.play(None, 1.0, -600.0, &cues, 1.0);
    }
    app.controller.result = None;
    app.controller.cal = Some(Calibration { kind, period, taps: vec![], from: app.now + 600_000_000 });
}

fn calibration(app: &mut App, ui: &mut Ui) {
    let c = app.controller.cal.as_ref().unwrap();
    let (kind, period, n) = (c.kind, c.period, c.taps.len());
    let t = match kind {
        Cal::Audio => app.engine.position(),
        Cal::Visual => (app.now as i64 - c.from as i64) as f64 / 1e6,
    };
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.10);
        ui.label(heading(if kind == Cal::Audio { "Tap with the clicks" } else { "Tap when the ring closes" }));
        ui.label(RichText::new(if kind == Cal::Audio { "Listen, close your eyes if it helps, and hit any zone on every click." } else { "Sound is off. Hit any zone at the moment the ring meets the circle." }).font(body(16.0)));
        ui.add_space(20.0);
        let (r, _) = ui.allocate_exact_size(vec2(420.0, 260.0), Sense::hover());
        let p = ui.painter();
        p.circle_stroke(r.center(), 46.0, Stroke::new(4.0, INDIGO));
        if kind == Cal::Visual {
            let ph = (t.rem_euclid(period) / period) as f32;
            p.circle_stroke(r.center(), 46.0 + (1.0 - ph) * 78.0, Stroke::new(4.0, RED));
            if ph < 0.12 {
                p.circle_filled(r.center(), 42.0, GOLD);
            }
        } else {
            p.text(r.center(), Align2::CENTER_CENTER, "♪", px(40.0), INDIGO);
        }
        ui.label(format!("{n} taps"));
        ui.add_space(8.0);
        if button(ui, "Cancel", Btn::Plain).clicked() {
            app.engine.stop();
            app.controller.cal = None;
        }
    });
    if t > period * 27.6 {
        let c = app.controller.cal.take().unwrap();
        app.engine.stop();
        let (m, sd, n) = robust(&c.taps);
        app.controller.result = Some((c.kind, m, sd, n));
        if n >= 12 && sd <= 38.0 {
            match c.kind {
                Cal::Audio => app.st.audio_offset = m.round(),
                Cal::Visual => app.st.visual_offset = m.round(),
            }
            app.st.calibrated = true;
        }
    }
}

/// Mean and spread with the wildest taps left out.
pub fn robust(v: &[f64]) -> (f64, f64, usize) {
    if v.is_empty() {
        return (0.0, 0.0, 0);
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let med = s[s.len() / 2];
    let mut dev: Vec<f64> = s.iter().map(|x| (x - med).abs()).collect();
    dev.sort_by(f64::total_cmp);
    let lim = (dev[dev.len() / 2] * 3.0).max(20.0);
    let k: Vec<f64> = s.into_iter().filter(|x| (x - med).abs() <= lim).collect();
    let m = k.iter().sum::<f64>() / k.len() as f64;
    let sd = (k.iter().map(|x| (x - m).powi(2)).sum::<f64>() / k.len() as f64).sqrt();
    (m, sd, k.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_doubles_and_crosstalk_but_not_fast_playing() {
        let ms = |t: f64| (t * 1e6) as u64;
        let v = vec![
            (ms(0.0), Zone::RightDon),
            (ms(80.0), Zone::LeftDon),   // fast alternation is fine
            (ms(160.0), Zone::RightDon),
            (ms(185.0), Zone::RightDon), // chatter
            (ms(400.0), Zone::LeftDon),
            (ms(406.0), Zone::LeftKa),   // one stick, two sensors
            (ms(700.0), Zone::LeftDon),
            (ms(704.0), Zone::RightDon), // both hands together: a large note, not a fault
        ];
        assert_eq!(suspicious(&v), (vec![3], vec![5]));
    }

    #[test]
    fn calibration_ignores_outliers() {
        let mut v = vec![30.0; 20];
        v.extend([31.0, 29.0, 28.0, 32.0, 290.0, -280.0]);
        let (m, sd, n) = robust(&v);
        assert!((m - 30.0).abs() < 0.5 && sd < 2.0 && n == 24);
    }
}
