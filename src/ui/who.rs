//! "Who's playing?": choose, add, rename or remove a player.

use super::App;
use super::theme::*;
use crate::profiles::{MAIN, NAME_MAX, Player};
use egui::*;

#[derive(Default)]
enum Edit {
    #[default]
    None,
    Add(String),
    Rename(String, String),
    Remove(String),
}

pub struct Who {
    players: Vec<Player>,
    /// Shown because the app just started, so somebody has to be chosen.
    pub at_start: bool,
    pub manage: bool,
    edit: Edit,
    /// Give the keyboard to the chosen player's button, or to a name field that just opened.
    fresh: bool,
    focus_field: bool,
}

impl Who {
    pub fn new(players: Vec<Player>, at_start: bool) -> Who {
        Who { players, at_start, manage: false, edit: Edit::None, fresh: true, focus_field: false }
    }
}

enum Do {
    Play(String),
    Create(String),
    Rename(String, String),
    Remove(String),
    Close,
}

fn about(p: &Player) -> String {
    let Some(last) = p.last.filter(|_| p.sessions > 0) else { return "Nothing played here yet".into() };
    let ago = match (crate::training::now() - last).max(0) {
        s if s < 3600 => "just now".to_string(),
        s if s < 86_400 => format!("{} h ago", s / 3600),
        s if s < 2 * 86_400 => "a day ago".into(),
        s => format!("{} days ago", s / 86_400),
    };
    let level = p.stars.map(|s| format!(", level about {s:.1}★")).unwrap_or_default();
    format!("{} session{}{level}, last played {ago}", p.sessions, if p.sessions == 1 { "" } else { "s" })
}

/// One-line name entry. Returns the text once it is confirmed.
fn name_field(ui: &mut Ui, text: &mut String, hint: &str, ok: &str, focus: bool) -> Option<Option<String>> {
    let mut out = None;
    ui.horizontal(|ui| {
        let r = ui.add(TextEdit::singleline(text).hint_text(hint).char_limit(NAME_MAX).desired_width(260.0).font(body(17.0)));
        if focus {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if button(ui, ok, Btn::Primary).clicked() || enter {
            out = Some(Some(text.clone()));
        }
        if button(ui, "Cancel", Btn::Quiet).clicked() {
            out = Some(None);
        }
    });
    out
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(mut w) = app.who.take() else { return };
    let fresh = std::mem::take(&mut w.fresh);
    let focus = std::mem::take(&mut w.focus_field);
    let mut act = None;
    let full = ui.available_width();
    ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(24.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(full * 0.27);
                app.bubble(ui, if w.at_start { "Welcome back! Who has the sticks?" } else { "Taking turns? I'll keep everyone's results apart." });
                ui.add_space(8.0);
                ui.vertical_centered(|ui| app.wanko(ui, "excited", 2.4));
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 4.0);
                panel(ui, "Who's playing?", |ui| {
                    let mut edit = std::mem::take(&mut w.edit);
                    let mut open = None;
                    for p in &w.players {
                        ui.horizontal(|ui| {
                            let here = p.id == app.player;
                            let r = sized_button(ui, &p.name, if here { Btn::Primary } else { Btn::Plain }, 18.0, 200.0);
                            if fresh && here {
                                r.request_focus();
                            }
                            if r.clicked() {
                                act = Some(Do::Play(p.id.clone()));
                            }
                            ui.vertical(|ui| {
                                ui.label(small(about(p)));
                                if w.manage {
                                    ui.horizontal(|ui| {
                                        if button(ui, "Rename", Btn::Quiet).clicked() {
                                            open = Some(Edit::Rename(p.id.clone(), p.name.clone()));
                                        }
                                        if p.id != MAIN && !here && button(ui, "Remove", Btn::Quiet).clicked() {
                                            open = Some(Edit::Remove(p.id.clone()));
                                        }
                                    });
                                }
                            });
                        });
                        match &mut edit {
                            Edit::Rename(id, text) if *id == p.id => {
                                if let Some(r) = name_field(ui, text, "Name", "Save", focus) {
                                    act = r.map(|n| Do::Rename(p.id.clone(), n));
                                    open = Some(Edit::None);
                                }
                            }
                            Edit::Remove(id) if *id == p.id => {
                                ui.label(format!("Remove {} and everything recorded for them? This cannot be undone.", p.name));
                                ui.horizontal(|ui| {
                                    if button(ui, "Keep", Btn::Plain).clicked() {
                                        open = Some(Edit::None);
                                    }
                                    if button(ui, "Remove for good", Btn::Quiet).clicked() {
                                        act = Some(Do::Remove(p.id.clone()));
                                        open = Some(Edit::None);
                                    }
                                });
                            }
                            _ => {}
                        }
                        ui.add_space(4.0);
                    }
                    ui.separator();
                    if let Edit::Add(text) = &mut edit {
                        ui.label(strong("New player"));
                        if let Some(r) = name_field(ui, text, "Name, or leave empty for Guest", "Start", focus) {
                            act = r.map(Do::Create);
                            open = Some(Edit::None);
                        }
                        ui.label(small("They start from nothing, with their own level, exercises and settings. The songs and the drum setup are already there."));
                    } else {
                        ui.horizontal(|ui| {
                            if button(ui, "Add a player", Btn::Plain).clicked() {
                                open = Some(Edit::Add(String::new()));
                            }
                            if button(ui, if w.manage { "Done" } else { "Rename or remove" }, Btn::Quiet).clicked() {
                                w.manage = !w.manage;
                                open = Some(Edit::None);
                            }
                            if !w.at_start && button(ui, "Back", Btn::Quiet).clicked() {
                                act = Some(Do::Close);
                            }
                        });
                    }
                    w.focus_field = matches!(open, Some(Edit::Add(_) | Edit::Rename(..)));
                    w.edit = open.unwrap_or(edit);
                });
            });
        });
    });
    let r = match act {
        None => Ok(()),
        Some(Do::Close) => return,
        Some(Do::Play(id)) => app.switch_player(&id).map(|_| w.players.clear()),
        Some(Do::Create(name)) => app.add_player(&name).map(|_| w.players.clear()),
        Some(Do::Rename(id, name)) => app.profiles.rename(&id, &name).map(|_| {
            w.players = app.profiles.list();
            app.player_name = app.profiles.name(&app.player, &app.db);
        }),
        Some(Do::Remove(id)) => app.profiles.remove(&id).map(|_| w.players = app.profiles.list()),
    };
    if let Err(e) = r {
        app.say(format!("{e:#}"));
    }
    // An empty list means somebody was chosen and this screen is done.
    if !w.players.is_empty() {
        app.who = Some(w);
    }
}
