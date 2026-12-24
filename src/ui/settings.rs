use super::App;
use super::play::{lane_settings, overlay_settings};
use super::theme::*;
use crate::pattern::{Hand, Sticking};
use crate::settings::WindowRule;
use egui::*;

pub fn show(app: &mut App, ui: &mut Ui) {
    let w = ui.available_width();
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w * 0.5);
                panel(ui, "Reading", |ui| {
                    preview(app, ui);
                    lane_settings(ui, &mut app.st);
                    overlay_settings(ui, &mut app.st);
                });
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                let (mut ask, mut rescan) = (false, false);
                let s = &mut app.st;
                panel(ui, "You", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong(app.player_name.as_str()));
                        ask = button(ui, "Switch player", Btn::Plain).clicked();
                    });
                    let mut mine = app.db.get(crate::coach::OSU_PLAYS).unwrap_or(true);
                    if ui.checkbox(&mut mine, "The osu! plays on this computer are mine").changed() {
                        rescan = app.db.set(crate::coach::OSU_PLAYS, &mine).is_ok();
                    }
                    ui.label(small("When on, they count towards your level."));
                    ui.label(strong("Stronger hand"));
                    choice(ui, &mut s.dominant, &[(Hand::R, "Right"), (Hand::L, "Left")]);
                    ui.label(strong("Suggested sticking"));
                    choice(ui, &mut s.sticking, &[(Sticking::LeadReset, "Restart with the strong hand"), (Sticking::Alternate, "Always alternate")]);
                    ui.label(small("Technique explains both. Switch whenever you like."));
                });
                ui.add_space(8.0);
                panel(ui, "Judging", |ui| {
                    choice(ui, &mut s.windows, &[(WindowRule::Relaxed, "Relaxed"), (WindowRule::Chart, "Same as osu!"), (WindowRule::Strict, "Strict")]);
                    let mut stop = s.fail_after > 0;
                    if ui.checkbox(&mut stop, "Stop after several misses in a row").changed() {
                        s.fail_after = if stop { 12 } else { 0 };
                    }
                    if stop {
                        ui.add(Slider::new(&mut s.fail_after, 4..=40).suffix(" misses"));
                    }
                    ui.label(small("Otherwise practice never fails."));
                });
                ui.add_space(8.0);
                panel(ui, "Sound", |ui| {
                    ui.add(Slider::new(&mut s.music_volume, 0.0..=1.0).text("song").custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                    ui.add(Slider::new(&mut s.hit_volume, 0.0..=1.0).text("drum").custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                    ui.add(Slider::new(&mut s.tick_volume, 0.0..=1.0).text("metronome").custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                    ui.checkbox(&mut s.keep_pitch, "Keep the pitch when slowed down");
                    ui.horizontal(|ui| {
                        ui.label("Buffer");
                        choice(ui, &mut s.buffer, &[(128, "128"), (256, "256"), (512, "512"), (1024, "1024")]);
                    });
                    ui.label(small("Smaller is snappier; raise it if you hear crackling. Takes effect next time you start the app. Calibrate again afterwards."));
                    if let Some(e) = &app.engine.error {
                        ui.label(RichText::new(format!("No sound device: {e}")).color(RED));
                    }
                });
                ui.add_space(8.0);
                panel(ui, "Appearance", |ui| {
                    ui.checkbox(&mut s.mascot, "Show Wanko");
                    ui.add_enabled(s.mascot, Checkbox::new(&mut s.mascot_talk, "Let Wanko comment"));
                    ui.checkbox(&mut s.reduced_motion, "Reduce motion");
                    ui.horizontal(|ui| {
                        ui.label("Size");
                        choice(ui, &mut s.ui_scale, &[(0.9, "small"), (1.0, "normal"), (1.15, "large"), (1.3, "larger")]);
                    });
                });
                if ask {
                    app.ask_player(false);
                }
                if rescan {
                    app.refresh();
                    app.start_index();
                }
                ui.add_space(8.0);
                panel(ui, "About", |ui| {
                    ui.label(format!("Taikowanko {}", env!("CARGO_PKG_VERSION")));
                    ui.label(small(format!("Your data: {}", crate::db::data_dir().display())));
                    ui.label(small(format!("Ratings: {}", crate::difficulty::CALCULATOR)));
                });
            });
        });
    });
}

/// A small live lane so that changes can be judged while making them.
fn preview(app: &App, ui: &mut Ui) {
    use crate::pattern::{groups, sticking};
    let bars = ["D-D-DDK-K-K-KKD-", "D-KKD---DDK-D---"];
    let c = crate::drill::drill_chart("", 100.0, crate::drill::bars_to_notes(&[bars[0], bars[1], bars[0], bars[1], bars[0], bars[1]], 100.0, 0.0));
    let gs = groups(&c);
    let h = sticking(&c, &gs, app.st.sticking, app.st.dominant);
    let rec = super::play::recovery_points(&c, &gs);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), app.st.lane_height + 52.0), Sense::hover());
    let t = if app.st.reduced_motion { 600.0 } else { (app.now as f64 / 1e6).rem_euclid(9600.0) };
    let v = super::play::LaneView { chart: &c, groups: &gs, hands: &h, recovery: &rec, results: None, now: t, speed: 1.0, overlays: app.st.overlays_now(), effects: &[], tick: app.now, slipped: false };
    let lane = Rect::from_min_size(r.min + vec2(0.0, 4.0), vec2(r.width(), app.st.lane_height));
    // Same pixels per second as the full-width lane, so spacing here is what you will get.
    let mut st = app.st.clone();
    st.approach_ms *= ((r.width() - super::play::target_x(lane, &st) + lane.left()) / (ui.ctx().content_rect().width() * 0.83)) as f64;
    super::play::draw_lane(&ui.painter_at(r), lane, &st, &v);
    if !app.st.reduced_motion {
        ui.ctx().request_repaint_after_secs(1.0 / 60.0);
    }
}
