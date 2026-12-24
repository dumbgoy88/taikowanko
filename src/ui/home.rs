use super::theme::*;
use super::{App, Tab};
use crate::plan::Length;
use egui::*;

pub fn show(app: &mut App, ui: &mut Ui) {
    let full = ui.available_width();
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            // Left: Wanko and the drum
            ui.vertical(|ui| {
                ui.set_width(full * 0.27);
                let probe = crate::runs::offered(&app.runs, &app.sessions, crate::training::now());
                let (mood, line) = if app.napping() {
                    ("sleepy", String::new())
                } else if app.just_woke() {
                    ("excited", "I was awake.".into())
                } else if probe.is_some() {
                    ("card", "I kept this one.".into())
                } else {
                    greeting(app)
                };
                if !line.is_empty() {
                    app.bubble(ui, &line);
                }
                ui.vertical_centered(|ui| {
                    let r = app.wanko(ui, mood, 2.4);
                    if mood == "card" && app.st.mascot {
                        super::mascot::on_card(ui.painter(), r, crate::runs::ROUTES[0]);
                    }
                    if let Some(p) = probe {
                        if button(ui, "Play it from memory", Btn::Plain).on_hover_text("The runs from last time, once, before any warm-up. About twenty seconds.").clicked() {
                            app.start(crate::runs::recall_spec(&p), super::Purpose::Free);
                        }
                    }
                });
                ui.add_space(6.0);
                panel(ui, "Playing now", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Label::new(strong(app.player_name.as_str())).truncate());
                    });
                    if button(ui, "Switch player", Btn::Plain).clicked() {
                        app.ask_player(false);
                    }
                });
                ui.add_space(8.0);
                panel(ui, "Your drum", |ui| {
                    match &app.drum {
                        Some(d) => {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 5.5, GREEN);
                                ui.label(strong(d.model));
                            });
                            ui.label(small("Connected over USB"));
                        }
                        None => {
                            ui.label(strong("No drum found"));
                            ui.label(small("The keyboard works too: D F J K."));
                        }
                    }
                    if button(ui, "Test the drum", Btn::Plain).clicked() {
                        app.tab = Tab::Controller;
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 4.0);
                let adv = app.advice.clone();
                panel(ui, "Today", |ui| {
                    if let Some(j) = app.index.as_ref().filter(|_| app.lib.is_empty()) {
                        ui.label(heading("Getting to know your library"));
                        ui.label(j.message());
                        if let Some(f) = j.fraction() {
                            ui.add(ProgressBar::new(f));
                        }
                        return;
                    }
                    ui.label(heading(&adv.title));
                    ui.label(RichText::new(&adv.why).font(body(16.0)));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let b = button(ui, "Start", Btn::Primary);
                        if ui.memory(|m| m.focused().is_none()) {
                            b.request_focus();
                        }
                        if b.clicked() {
                            app.act(adv.action.clone());
                        }
                        if adv.action == crate::coach::Action::Assessment && button(ui, "Skip for now", Btn::Quiet).clicked() {
                            let _ = app.db.set("assessment_skipped", &true);
                            app.refresh();
                        }
                    });
                });
                ui.add_space(10.0);
                panel(ui, "Practice sessions", |ui| {
                    ui.columns(3, |cols| {
                        for (ui, (l, name, what)) in cols.iter_mut().zip([
                            (Length::Quick, "5 minutes", "Warm up, one pattern, one tricky passage."),
                            (Length::Standard, "15 minutes", "Adds technique, burst reading, a full song and something new."),
                            (Length::Extended, "30 minutes", "Adds recovery practice and a song just for fun."),
                        ]) {
                            // Columns justify by default, which stretches the words apart.
                            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                if sized_button(ui, name, Btn::Plain, 17.0, 150.0).clicked() {
                                    app.start_plan(l);
                                }
                                ui.label(small(what));
                            });
                        }
                    });
                });
                ui.add_space(10.0);
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w * 0.55);
                        panel(ui, "Current focus", |ui| match app.insights.iter().find(|i| i.tone == crate::coach::Tone::Work).cloned() {
                            Some(i) => {
                                ui.label(RichText::new(&i.text).font(body(16.0)));
                                ui.label(small(&i.evidence));
                                if i.text.contains("half of the drum") && button(ui, "Use both sides", Btn::Plain).clicked() {
                                    app.start(crate::plan::sides_spec(crate::plan::sides_bpm(&app.db)), super::Purpose::Free);
                                }
                                if (i.text.contains("runs that change") || i.text.contains("Switching")) && button(ui, "Practise colour runs", Btn::Plain).clicked() {
                                    let s = crate::runs::ladder_spec(&app.db, app.now, 6);
                                    app.start(s, super::Purpose::Free);
                                }
                                if i.text.contains("Switching") && button(ui, "Lesson: moving between zones", Btn::Plain).clicked() {
                                    app.technique.open("Moving between zones");
                                    app.tab = Tab::Technique;
                                }
                            }
                            None => {
                                ui.label("Play a little and a focus will appear here. It takes a few dozen notes before anything can be said honestly.");
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        panel(ui, "Lately", |ui| {
                            super::progress::level_line(app, ui, 74.0);
                            let last = app.sessions.iter().find(|s| s.activity != "osu! play" && !s.chart_key.starts_with("drill:")).or(app.sessions.first()).cloned();
                            if let Some(s) = last {
                                ui.add(Label::new(small(format!("Last: {}, {:.0}%", s.title, s.summary.accuracy * 100.0))).truncate());
                                if crate::library::entry(&app.db, &s.chart_key).is_some() && button(ui, "Continue that song", Btn::Plain).clicked() {
                                    app.start_entry(&s.chart_key, |s| s);
                                }
                            }
                        });
                    });
                });
            });
        });
    });
}

fn greeting(app: &App) -> (&'static str, String) {
    if app.sessions.iter().all(|s| s.activity == "osu! play") {
        let n = app.sessions.len();
        return if n > 0 {
            let steady = app.sessions.iter().map(|s| s.summary.sd).sum::<f64>() / (n as f64) < 36.0;
            let line = if steady { "Your timing is steady. Let's find out where the notes go missing." } else { "Let's see what is easy already and what isn't." };
            ("excited", format!("I looked at your {n} osu! plays! {line}"))
        } else {
            ("excited", "Hi, I'm Wanko! Let's see what your hands already know.".into())
        };
    }
    let today = crate::training::now() - 6 * 3600;
    let recent: Vec<_> = app.sessions.iter().filter(|s| s.started > today && s.activity != "osu! play").collect();
    let mins: f64 = recent.len() as f64 * 1.5;
    if mins > 45.0 {
        return ("sleepy", "That was a lot of drumming. Your hands learn while you rest, you know.".into());
    }
    if let Some(s) = recent.first() {
        if s.summary.accuracy > 0.93 {
            return ("proud", format!("{:.0}% on that last one. I counted.", (s.summary.accuracy * 100.0).floor()));
        }
        return ("encouraging", "Good, you're warm. Loose hands, small strokes.".into());
    }
    let lines = [
        ("neutral", "Shoulders down, breathe out. Ready when you are."),
        ("excited", "Say it with me: don-don-ka!"),
        ("neutral", "Five minutes counts. So does two."),
        ("encouraging", "If a pattern looks scary, slow it down until it looks silly."),
    ];
    let l = lines[(crate::training::now() / 86_400) as usize % lines.len()];
    (l.0, l.1.into())
}
