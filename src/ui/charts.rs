//! My Charts: the installed library, chart analysis, practice versions and local songs.

use super::play::loop_spec;
use super::theme::*;
use super::{App, Job, why};
use crate::analyze::{HardSpot, clock, hard_spots};
use crate::chart::Chart;
use crate::library::{self, Entry, Ref};
use crate::mapgen;
use crate::simplify::{Colors, Recipe, Rhythm, simplify};
use crate::{difficulty, plan, training};
use egui::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Library,
    Song,
    Sources,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum KindFilter {
    #[default]
    Native,
    Converted,
    Generated,
}

struct Loaded {
    key: String,
    entry: Entry,
    chart: Chart,
    spots: Vec<HardSpot>,
    curve: Option<(f64, Vec<f64>)>,
    recipe: Recipe,
    preview: Option<(Recipe, Chart, f64)>,
}

#[derive(Default)]
pub struct State {
    view: View,
    search: String,
    kind: KindFilter,
    range: Option<(f64, f64)>,
    only_bursts: bool,
    show_excluded: bool,
    shown: Vec<usize>,
    pub dirty: bool,
    pending: Option<String>,
    loaded: Option<Loaded>,
    path: String,
    song: Option<Song>,
    song_job: Option<Job<anyhow::Result<Song>>>,
    install: Option<Option<mapgen::Install>>,
    target: f64,
    seed: u32,
    short: bool,
    new_source: String,
    browse: Option<Vec<std::path::PathBuf>>,
}

pub struct Song {
    pub path: std::path::PathBuf,
    pub title: String,
    pub artist: String,
    pub duration_ms: f64,
    pub grid: crate::music::BeatGrid,
}

impl State {
    pub fn show_sources(&mut self) {
        self.view = View::Sources;
    }
    pub fn open(&mut self, key: &str) {
        self.pending = Some(key.into());
        self.view = View::Library;
    }
}

fn load(app: &App, key: &str) -> Option<Loaded> {
    let entry = library::entry(&app.db, key)?;
    let bytes = entry.osu.read().ok()?;
    let chart = Chart::parse(&bytes).ok()?;
    Some(Loaded { key: key.into(), spots: hard_spots(&chart, &app.level, 4), curve: difficulty::strain_curve(&bytes), chart, entry, recipe: Recipe::default(), preview: None })
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if let Some(k) = app.charts.pending.take() {
        app.charts.loaded = load(app, &k);
    }
    ui.horizontal(|ui| {
        choice(ui, &mut app.charts.view, &[(View::Library, "Library"), (View::Song, "Use a local song"), (View::Sources, "Where charts come from")]);
        if let Some(j) = &app.index {
            ui.add(Spinner::new().size(16.0));
            ui.label(small(j.message()));
        }
    });
    ui.add_space(4.0);
    match app.charts.view {
        View::Library => library_view(app, ui),
        View::Song => song_view(app, ui),
        View::Sources => sources_view(app, ui),
    }
}

fn library_view(app: &mut App, ui: &mut Ui) {
    let (w, h) = (ui.available_width(), ui.available_height());
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w * 0.42);
            panel(ui, &format!("{} charts", app.charts.shown.len()), |ui| {
                let s = &mut app.charts;
                let mut ch = ui.add(TextEdit::singleline(&mut s.search).hint_text("Title, artist, mapper…").desired_width(f32::INFINITY)).changed();
                ch |= choice(ui, &mut s.kind, &[(KindFilter::Native, "Taiko charts"), (KindFilter::Converted, "Converted"), (KindFilter::Generated, "Generated")][..if mapgen::AVAILABLE { 3 } else { 2 }]);
                ch |= choice(ui, &mut s.range, &[(None, "All"), (Some((0.0, 1.5)), "–1.5★"), (Some((1.5, 2.0)), "1.5–2"), (Some((2.0, 2.5)), "2–2.5"), (Some((2.5, 3.2)), "2.5–3.2"), (Some((3.2, 99.0)), "3.2+")]);
                ui.horizontal(|ui| {
                    ch |= ui.checkbox(&mut s.only_bursts, "Has bursts").changed();
                    ch |= ui.checkbox(&mut s.show_excluded, "Show excluded").changed();
                });
                if ch || s.dirty {
                    s.dirty = false;
                    let q = s.search.to_lowercase();
                    let kind = match s.kind {
                        KindFilter::Native => "native",
                        KindFilter::Converted => "converted",
                        KindFilter::Generated => "generated",
                    };
                    s.shown = (0..app.lib.len())
                        .filter(|i| {
                            let e = &app.lib[*i];
                            let m = &e.meta;
                            e.kind == kind
                                && (s.show_excluded || !e.excluded)
                                && s.range.is_none_or(|r| e.stars >= r.0 && e.stars < r.1)
                                && (!s.only_bursts || e.stats.bursts.iter().sum::<usize>() > 0)
                                && (q.is_empty() || [&m.title, &m.title_unicode, &m.artist, &m.artist_unicode, &m.creator, &m.version].iter().any(|t| t.to_lowercase().contains(&q)))
                        })
                        .collect();
                }
                let rh = 42.0;
                let shown = app.charts.shown.clone();
                let mut pick = None;
                ScrollArea::vertical().id_salt("lib").max_height(h - 190.0).auto_shrink([false, false]).show_rows(ui, rh, shown.len(), |ui, rows| {
                    for i in rows {
                        let e = &app.lib[shown[i]];
                        let on = app.charts.loaded.as_ref().is_some_and(|l| l.key == e.key);
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), rh), Sense::click());
                        let p = ui.painter_at(r);
                        p.rect_filled(r, 0.0, if on { PINK } else if resp.hovered() { PAPER } else if i % 2 == 0 { CARD } else { Color32::from_rgb(0xFB, 0xF4, 0xE4) });
                        let c = Rect::from_min_size(r.min + vec2(4.0, 9.0), vec2(54.0, 24.0));
                        p.rect_filled(c, 0.0, star_color(e.stars));
                        p.text(c.center(), Align2::CENTER_CENTER, format!("★{:.2}", e.stars), bold(12.5), NIGHT);
                        let a = if e.excluded { 0.5 } else { 1.0 };
                        p.text(r.left_top() + vec2(66.0, 3.0), Align2::LEFT_TOP, e.meta.display_title(), body(14.5), INK.gamma_multiply(a));
                        let b: usize = e.stats.bursts.iter().sum();
                        let extra = if b > 0 { format!("   {b} bursts") } else { String::new() };
                        p.text(r.left_top() + vec2(66.0, 22.0), Align2::LEFT_TOP, format!("{}   {:.0} BPM   {}{extra}", e.meta.version, e.stats.bpm, clock(e.stats.length_ms)), body(12.5), MUTED);
                        if resp.has_focus() {
                            p.rect_stroke(r, 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
                        }
                        if resp.clicked() {
                            pick = Some(e.key.clone());
                        }
                    }
                });
                if shown.is_empty() {
                    ui.label(if app.lib.is_empty() { "Nothing found yet. Check \"Where charts come from\"." } else { "No chart matches these filters." });
                }
                if let Some(k) = pick {
                    app.charts.loaded = load(app, &k);
                }
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ScrollArea::vertical().id_salt("detail").show(ui, |ui| match app.charts.loaded.take() {
                Some(mut l) => {
                    detail(app, ui, &mut l);
                    if app.charts.loaded.is_none() {
                        app.charts.loaded = Some(l);
                    }
                }
                None => {
                    panel(ui, "Pick a chart", |ui| {
                        ui.label("You will see what is in it, where it is likely to get hard for you and why, and you can make an easier version to practise.");
                        let bursts = app.lib.iter().filter(|e| e.kind == "native" && e.stats.bursts.iter().sum::<usize>() > 0).map(|e| e.stars).fold(f64::MAX, f64::min);
                        if bursts < 90.0 {
                            ui.add_space(6.0);
                            ui.label(format!("Worth knowing: in your library the easiest taiko chart with a real three-note burst is ★{bursts:.2}. Everything below that is beats and 8th notes, which is why the step up feels so sudden."));
                        }
                    });
                }
            });
        });
    });
}

fn detail(app: &mut App, ui: &mut Ui, l: &mut Loaded) {
    let e = &l.entry;
    let s = &e.stats;
    panel(ui, e.meta.display_title(), |ui| {
        ui.horizontal_wrapped(|ui| {
            stars(ui, e.stars).on_hover_text(format!("Rating from {}", e.stars_by));
            ui.label(strong(&e.meta.version));
            ui.label(small(format!("{}, mapped by {}", e.meta.display_artist(), e.meta.creator)));
        });
        ui.horizontal_wrapped(|ui| {
            if e.kind == "converted" {
                tag(ui, "converted from standard");
            }
            s.tags.iter().for_each(|t| tag(ui, t));
        });
        Grid::new("st").num_columns(4).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
            let bpm = if s.bpm_max - s.bpm_min > 1.0 { format!("{:.0} ({:.0}–{:.0})", s.bpm, s.bpm_min, s.bpm_max) } else { format!("{:.0}", s.bpm) };
            let b: usize = s.bursts.iter().sum();
            let eg: usize = s.eighth_groups.iter().sum();
            for (i, (k, v)) in [
                ("BPM", bpm),
                ("Notes", format!("{} ({} Don, {} Ka)", s.notes, s.don, s.ka)),
                ("Density", format!("{:.1} per second", s.nps)),
                ("Busiest", format!("{:.1} per second", s.nps_peak)),
                ("Bursts", if b == 0 { "none".into() } else { format!("{b}, longest {}", s.longest_burst) }),
                ("8th groups", format!("{eg}")),
                ("Colour changes", format!("{:.0}%", s.color_change * 100.0)),
                ("Rests", format!("{:.0} per minute", s.rests_per_min)),
                ("Large notes", s.big.to_string()),
                ("Rolls, spinners", format!("{}, {}", s.rolls, s.swells)),
            ]
            .into_iter()
            .enumerate()
            {
                ui.label(small(k));
                ui.label(v);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if !s.top_bursts.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(small("Most common bursts"));
                for (c, n) in s.top_bursts.iter().take(4) {
                    pattern_icon(ui, c, 17.0);
                    ui.label(small(format!("×{n}  ")));
                }
            });
        }
        if let Some((step, v)) = &l.curve {
            curve(ui, *step, v, &l.chart, &l.spots);
        }
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Play", Btn::Primary).clicked() {
                app.start_entry(&l.key, |s| s);
            }
            if button(ui, "Watch", Btn::Plain).clicked() {
                app.start_entry(&l.key, |mut s| {
                    s.demo = true;
                    s
                });
            }
            if button(ui, "Why these notes?", Btn::Plain).clicked() {
                app.why = why::open(app, e, &l.chart, l.spots.first().map(|h| h.start));
            }
            let label = if e.excluded { "Include again" } else { "Exclude" };
            if e.kind != "training" && button(ui, label, Btn::Quiet).on_hover_text("Excluded sets are never chosen for exercises.").clicked() {
                let _ = library::set_excluded(&app.db, &e.set_key, !e.excluded);
                app.refresh();
                app.charts.pending = Some(l.key.clone());
            }
        });
    });
    ui.add_space(8.0);
    panel(ui, "Likely hard for you", |ui| {
        ui.label(small(format!("Based on the chart and a working level of about {:.1}★. It describes the notes, not you.", app.level.stars)));
        if l.spots.is_empty() {
            ui.label("Nothing stands out. This one is within reach all the way through.");
        }
        for h in &l.spots {
            ui.horizontal_top(|ui| {
                if button(ui, &format!("Loop {}–{}", clock(h.start), clock(h.end)), Btn::Plain).clicked() {
                    if let Ok(s) = plan::entry_spec(&l.entry) {
                        app.start(loop_spec(s, h.start, h.end, 0.75), super::Purpose::Free);
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    h.reasons.iter().for_each(|r| {
                        ui.label(r);
                    });
                });
            });
            ui.add_space(3.0);
        }
    });
    if matches!(e.kind.as_str(), "native" | "converted") {
        ui.add_space(8.0);
        simplify_panel(app, ui, l);
    }
    ui.add_space(8.0);
    panel(ui, "Song offset", |ui| {
        let mut o = l.entry.offset_ms;
        ui.label(small("If only this song feels early or late, nudge it here. Your general calibration stays as it is."));
        if ui.add(Slider::new(&mut o, -80.0..=80.0).suffix(" ms").fixed_decimals(0)).changed() {
            l.entry.offset_ms = o;
            let _ = library::set_offset(&app.db, &l.entry.set_key, o);
        }
    });
}

fn simplify_panel(app: &mut App, ui: &mut Ui, l: &mut Loaded) {
    panel(ui, "Make an easier version", |ui| {
        ui.label(small("Rhythm and colour are separate: learn the real rhythm in one colour first, then add the colours back."));
        ui.label(strong("Rhythm"));
        let o: Vec<(Rhythm, &str)> = Rhythm::ALL.iter().map(|r| (*r, r.label())).collect();
        choice(ui, &mut l.recipe.rhythm, &o);
        ui.label(strong("Colours"));
        let o: Vec<(Colors, &str)> = Colors::ALL.iter().map(|r| (*r, r.label())).collect();
        choice(ui, &mut l.recipe.colors, &o);
        ui.horizontal(|ui| {
            ui.checkbox(&mut l.recipe.gradual, "Bring bursts in gradually");
            ui.checkbox(&mut l.recipe.keep_rolls, "Keep short rolls");
        });
        let mut thin = l.recipe.thin as i32;
        if ui.add_enabled(l.recipe.rhythm != Rhythm::Original, Slider::new(&mut thin, 0..=8).text("lighter")).changed() {
            l.recipe.thin = thin as u8;
        }
        if l.preview.as_ref().is_none_or(|p| p.0 != l.recipe) {
            let c = simplify(&l.chart, &l.recipe);
            let s = difficulty::chart_stars(&c);
            l.preview = Some((l.recipe, c, s));
        }
        let (_, c, s) = l.preview.as_ref().unwrap();
        ui.horizontal(|ui| {
            stars(ui, l.entry.stars);
            ui.label("→");
            stars(ui, *s).on_hover_text(difficulty::CALCULATOR);
            ui.label(small(format!("{} of {} notes", c.notes.len(), l.chart.notes.len())));
        });
        ui.horizontal(|ui| {
            if button(ui, "Play this version", Btn::Plain).clicked() {
                if let Ok(mut sp) = plan::entry_spec(&l.entry) {
                    sp.chart = c.clone();
                    sp.stars = *s;
                    sp.key = format!("simple:{}:{:?}", l.key, l.recipe);
                    sp.subtitle = format!("{}, simplified to ★{s:.2}", l.entry.meta.version);
                    app.start(sp, super::Purpose::Free);
                }
            }
            if button(ui, "Export for osu!", Btn::Quiet).clicked() {
                let mut c = c.clone();
                training::brand(&mut c, &l.entry, 0, "Custom", *s);
                let f = std::env::temp_dir().join(format!("taikowanko-{}.osu", training::now()));
                let r = std::fs::write(&f, c.to_osu()).map_err(anyhow::Error::from).and_then(|_| {
                    let e = Entry { osu: Ref::File(f.clone()), ..l.entry.clone() };
                    crate::export::osz(&e, &crate::db::data_dir().join("exports"))
                });
                let _ = std::fs::remove_file(&f);
                app.say(match r {
                    Ok(p) => format!("Saved {}", p.display()),
                    Err(e) => format!("Export failed: {e:#}"),
                });
            }
        });
    });
}

fn curve(ui: &mut Ui, step: f64, v: &[f64], c: &Chart, spots: &[HardSpot]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let (a, b) = (c.first_time(), c.last_time().max(c.first_time() + 1.0));
    let x = |t: f64| r.left() + ((t - a) / (b - a)).clamp(0.0, 1.0) as f32 * r.width();
    for s in spots {
        p.rect_filled(Rect::from_min_max(pos2(x(s.start), r.top()), pos2(x(s.end).max(x(s.start) + 3.0), r.bottom())), 0.0, PINK);
    }
    let max = v.iter().cloned().fold(1e-6, f64::max);
    let n = v.len().max(1);
    let w = (r.width() / n as f32).max(1.0);
    let per = (n as f32 / r.width()).ceil().max(1.0) as usize;
    for (i, ch) in v.chunks(per).enumerate() {
        let m = ch.iter().cloned().fold(0.0, f64::max) / max;
        let xx = r.left() + (i * per) as f32 / n as f32 * r.width();
        p.rect_filled(Rect::from_min_max(pos2(xx, r.bottom() - 14.0 - m as f32 * (r.height() - 16.0)), pos2(xx + w.max(1.0) + 0.4, r.bottom() - 14.0)), 0.0, INDIGO.gamma_multiply(0.75));
    }
    p.text(r.left_bottom() + vec2(2.0, 0.0), Align2::LEFT_BOTTOM, format!("{}  strain over the song", clock(a)), body(11.5), MUTED);
    p.text(r.right_bottom() + vec2(-2.0, 0.0), Align2::RIGHT_BOTTOM, clock(b), body(11.5), MUTED);
    let _ = step;
}

fn probe(path: &std::path::Path) -> (String, String) {
    let out = crate::audio::tool("ffprobe")
        .args(["-v", "error", "-show_entries", "format_tags=title,artist:stream_tags=title,artist", "-of", "json"])
        .arg(path)
        .output();
    let v: serde_json::Value = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    let tags = [&v["format"]["tags"], &v["streams"][0]["tags"]];
    let get = |k: &str| tags.iter().find_map(|t| t.as_object()?.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, v)| v.as_str())).map(String::from);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (get("title").unwrap_or(stem), get("artist").unwrap_or_default())
}

pub fn analyse_song(db: &std::path::Path, path: std::path::PathBuf) -> anyhow::Result<Song> {
    let db = crate::db::Db::open(db)?;
    let m = std::fs::metadata(&path)?;
    let stamp = format!("{}-{:?}", m.len(), m.modified().ok());
    let key = path.display().to_string();
    let hit = db.conn.query_row("SELECT title,artist,duration_ms,grid FROM songs WHERE path=?1 AND stamp=?2", [&key, &stamp], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, String>(3)?))
    });
    if let Ok((title, artist, duration_ms, g)) = hit {
        if let Ok(grid) = serde_json::from_str(&g) {
            return Ok(Song { path, title, artist, duration_ms, grid });
        }
    }
    let pcm = crate::audio::decode(&path)?;
    let grid = crate::music::beat_grid(&crate::music::analyze(&pcm));
    let (title, artist) = probe(&path);
    let s = Song { path, title, artist, duration_ms: pcm.duration_ms(), grid };
    save_song(&db, &s, &stamp)?;
    Ok(s)
}

fn save_song(db: &crate::db::Db, s: &Song, stamp: &str) -> anyhow::Result<()> {
    db.conn.execute(
        "INSERT INTO songs VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(path) DO UPDATE SET stamp=excluded.stamp, title=excluded.title, artist=excluded.artist, duration_ms=excluded.duration_ms, grid=excluded.grid",
        rusqlite::params![s.path.display().to_string(), stamp, s.title, s.artist, s.duration_ms, serde_json::to_string(&s.grid)?],
    )?;
    Ok(())
}

/// Windows puts quotes around a copied path.
fn typed(s: &str) -> &str {
    s.trim().trim_matches('"')
}

const AUDIO: [&str; 7] = ["mp3", "flac", "ogg", "wav", "m4a", "opus", "aac"];

fn song_view(app: &mut App, ui: &mut Ui) {
    if app.charts.target == 0.0 {
        (app.charts.target, app.charts.seed, app.charts.short) = (1.8, 1, true);
    }
    if let Some(j) = &app.charts.song_job {
        if let Ok(r) = j.rx.try_recv() {
            app.charts.song_job = None;
            match r {
                Ok(s) => app.charts.song = Some(s),
                Err(e) => app.say(format!("{e:#}")),
            }
        }
        ui.ctx().request_repaint_after_secs(0.1);
    }
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w * 0.46);
            panel(ui, "Choose a song", |ui| {
                ui.label(small("One song or one album folder at a time. Nothing is scanned in the background and your files are only read."));
                let mut go = false;
                ui.horizontal(|ui| {
                    let r = ui.add(TextEdit::singleline(&mut app.charts.path).hint_text(if cfg!(windows) { r"C:\Users\you\Music" } else { "/mnt/P/Music/…" }).desired_width(ui.available_width() - 90.0));
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    go |= button(ui, "Open", Btn::Plain).clicked();
                });
                ui.horizontal(|ui| {
                    for d in [crate::db::home().join("Music"), "/mnt/P/Music".into(), "/mnt/D/Music".into()] {
                        if d.is_dir() && button(ui, &d.display().to_string(), Btn::Quiet).clicked() {
                            app.charts.path = d.display().to_string();
                            go = true;
                        }
                    }
                });
                if go {
                    let p = std::path::PathBuf::from(typed(&app.charts.path));
                    if p.is_dir() {
                        let mut v: Vec<_> = std::fs::read_dir(&p)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| p.is_dir() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO.contains(&e.to_lowercase().as_str())))
                            .collect();
                        v.sort_by_key(|p| (p.is_file(), p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
                        app.charts.browse = Some(v);
                    } else if p.is_file() {
                        let db = app.db.path.clone();
                        app.charts.song_job = Some(Job::spawn(move |_| analyse_song(&db, p)));
                    } else {
                        app.say("That path does not exist. If it is on another drive, check that it is mounted.");
                    }
                }
                let mut open = None;
                if let Some(v) = &app.charts.browse {
                    ScrollArea::vertical().id_salt("files").max_height((ui.available_height() - 60.0).max(160.0)).auto_shrink([false, false]).show_rows(ui, 24.0, v.len(), |ui, rows| {
                        for i in rows {
                            let n = v[i].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let dir = v[i].is_dir();
                            if ui.add(Button::new(if dir { format!("▸ {n}") } else { format!("♪ {n}") }).frame(false).truncate()).clicked() {
                                open = Some(v[i].clone());
                            }
                        }
                    });
                }
                if let Some(p) = open {
                    app.charts.path = p.display().to_string();
                    if p.is_dir() {
                        let mut v: Vec<_> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO.contains(&e.to_lowercase().as_str()))).collect();
                        v.sort_by_key(|p| (p.is_file(), p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
                        app.charts.browse = Some(v);
                    } else {
                        let db = app.db.path.clone();
                        app.charts.song_job = Some(Job::spawn(move |_| analyse_song(&db, p)));
                    }
                }
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            if app.charts.song_job.is_some() {
                panel(ui, "Listening", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new());
                        ui.label("Finding the beat…");
                    });
                });
            }
            let Some(mut s) = app.charts.song.take() else {
                panel(ui, "What you can do with it", |ui| {
                    ui.label(if mapgen::AVAILABLE { "Drill any pattern over a song you like, or have a chart generated for it by the Mapperatorinator you already have installed." } else { "Drill any pattern over a song you like. The beat is found for you." });
                });
                return;
            };
            let title = s.title.clone();
            panel(ui, &title, |ui| {
                ui.label(small(format!("{}   {}", s.artist, clock(s.duration_ms))));
                let g = &mut s.grid;
                let conf = if g.manual { "corrected by you".to_string() } else if g.unsteady { "the tempo seems to wander, so check it".into() } else if g.confidence > 0.6 { "looks solid".into() } else { "unsure, please check".into() };
                ui.label(format!("{:.2} BPM, first downbeat at {:.2} s ({conf})", g.bpm, g.offset / 1000.0));
                let mut ch = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(small("Correct it"));
                    ch |= ui.add(DragValue::new(&mut g.bpm).speed(0.05).range(40.0..=300.0).suffix(" BPM").max_decimals(2)).changed();
                    ch |= ui.add(DragValue::new(&mut g.offset).speed(1.0).suffix(" ms").max_decimals(0)).changed();
                    for (l, f) in [("×2", 2.0), ("÷2", 0.5)] {
                        if ui.button(l).clicked() {
                            g.bpm *= f;
                            ch = true;
                        }
                    }
                    if ui.button("shift half a beat").clicked() {
                        g.offset += 30000.0 / g.bpm;
                        ch = true;
                    }
                    if ui.button("shift one beat").clicked() {
                        g.offset += 60000.0 / g.bpm;
                        ch = true;
                    }
                });
                if ch {
                    g.manual = true;
                    let m = std::fs::metadata(&s.path).ok();
                    if let Some(m) = m {
                        let _ = save_song(&app.db, &s, &format!("{}-{:?}", m.len(), m.modified().ok()));
                    }
                }
                ui.add_space(4.0);
                ui.label(strong("Drill over this song"));
                ui.horizontal_wrapped(|ui| {
                    for c in ["DDD", "DDK", "DKD", "DKK", "KDD", "KDK", "KKD", "KKK"] {
                        if ui.add(Button::new(RichText::new(c).font(px(16.0)))).clicked() {
                            app.start(song_drill(&s, c), super::Purpose::Free);
                        }
                    }
                    if ui.button("just the beat").clicked() {
                        app.start(song_drill(&s, "D"), super::Purpose::Free);
                    }
                });
            });
            ui.add_space(8.0);
            generator(app, ui, &s);
            app.charts.song = Some(s);
        });
    });
}

/// A pattern repeated over real music, on its beat grid.
pub fn song_drill(s: &Song, colors: &str) -> super::play::PlaySpec {
    let fold = crate::pattern::tempo_fold(s.grid.bpm);
    let bpm = s.grid.bpm * fold;
    let bar = 240_000.0 / bpm;
    // Starting a few bars in skips most silent intros.
    let mut t0 = s.grid.offset;
    while t0 < 6000.0 {
        t0 += bar;
    }
    let bars = (((s.duration_ms - t0 - 2000.0) / bar) as usize).min(32);
    let text = if colors.len() == 1 { format!("{colors}---{colors}---{colors}---{colors}---") } else { format!("{colors}-----{colors}-----") };
    let v: Vec<&str> = (0..bars).map(|_| text.as_str()).collect();
    let mut c = crate::drill::drill_chart(&s.title, bpm, crate::drill::bars_to_notes(&v, bpm, t0));
    c.timing[0].time = s.grid.offset;
    let mut sp = super::play::PlaySpec::drill(&format!("{colors} over {}", s.title), c);
    sp.audio = Some(Ref::File(s.path.clone()));
    // The grid comes from detected onsets, so the usual chart lead does not apply.
    sp.offset_ms = -super::play::CHART_LEAD_MS;
    sp.subtitle = format!("{bpm:.0} BPM");
    (sp.clicks, sp.activity) = (false, "Pattern drill".into());
    sp
}

fn generator(app: &mut App, ui: &mut Ui, s: &Song) {
    if !mapgen::AVAILABLE {
        return;
    }
    let inst = app.charts.install.get_or_insert_with(mapgen::find).clone();
    panel(ui, "Generate a chart", |ui| {
        let Some(i) = inst else {
            ui.label("Mapperatorinator was not found next to this app or in your home folder. Set MAPPERATORINATOR_DIR to point at it.");
            return;
        };
        ui.label(small(format!("Using your Mapperatorinator {} at {}", i.config, i.dir.display())));
        if !i.weights {
            ui.label("Its model files are not on this computer yet. Run Mapperatorinator once by itself first; this app never downloads them.");
            return;
        }
        if let Some(j) = &app.gen_job {
            ui.label(j.message());
            ui.add(ProgressBar::new(j.fraction().unwrap_or(0.0)).animate(true));
            if button(ui, "Cancel", Btn::Plain).clicked() {
                j.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        }
        ui.add(Slider::new(&mut app.charts.target, 1.0..=3.5).fixed_decimals(1).text("target ★"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.charts.short, "Only the first 90 seconds");
            ui.add(DragValue::new(&mut app.charts.seed).range(1..=9999).prefix("variation "));
        });
        ui.label(small("Usually under a minute on your GPU. The result is checked and trimmed to the target. For learning, simplified human charts are usually better."));
        if button(ui, "Generate", Btn::Primary).clicked() {
            let r = mapgen::Request {
                audio: s.path.clone(),
                title: s.title.clone(),
                artist: s.artist.clone(),
                target: app.charts.target,
                seed: app.charts.seed,
                limit_s: app.charts.short.then_some(90),
            };
            let db = app.db.path.clone();
            app.gen_job = Some(Job::spawn(move |p| {
                let db = crate::db::Db::open(&db)?;
                let (raw, _) = mapgen::generate(&i, &r, p)?;
                mapgen::adopt(&db, &raw, &r)
            }));
        }
    });
}

fn sources_view(app: &mut App, ui: &mut Ui) {
    ScrollArea::vertical().show(ui, |ui| {
        panel(ui, "Found on this computer", |ui| {
            if app.st.sources.is_empty() {
                ui.label("No osu! installation was found in the usual places. Add your songs below: an osu! folder, or .osz files.");
            }
            let mut rescan = false;
            let mut drop = None;
            for (i, s) in app.st.sources.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    rescan |= ui.checkbox(&mut s.enabled, "").changed();
                    tag(ui, s.label());
                    ui.label(s.path.display().to_string());
                    if !s.path.exists() {
                        ui.label(RichText::new("not available").color(RED));
                    }
                    if s.kind == library::SourceKind::Folder && ui.button("remove").clicked() {
                        drop = Some(i);
                    }
                });
            }
            if let Some(i) = drop {
                app.st.sources.remove(i);
                rescan = true;
            }
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut app.charts.new_source).hint_text("Songs folder, .osz file or any folder with charts").desired_width(420.0));
                if button(ui, "Add", Btn::Plain).clicked() && !typed(&app.charts.new_source).is_empty() {
                    let p = std::path::PathBuf::from(typed(&app.charts.new_source));
                    app.add_source(p);
                }
                if button(ui, "Scan again", Btn::Plain).clicked() {
                    rescan = true;
                }
            });
            ui.horizontal(|ui| {
                if button(ui, "Choose .osz files", Btn::Plain).clicked() {
                    app.pick(false);
                }
                if button(ui, "Choose a folder", Btn::Plain).clicked() {
                    app.pick(true);
                }
                ui.label(small("Or drop them anywhere on this window. They stay where they are."));
            });
            if rescan {
                app.start_index();
            }
            ui.label(small("osu! is never modified. For osu!lazer the database is copied into memory and read there."));
        });
        ui.add_space(8.0);
        panel(ui, "In your library", |ui| {
            let sets: std::collections::HashSet<_> = app.lib.iter().map(|e| &e.set_key).collect();
            let n = |k: &str| app.lib.iter().filter(|e| e.kind == k).count();
            let audio = app.lib.iter().filter(|e| e.audio.is_some()).count();
            Grid::new("lib").num_columns(2).spacing(vec2(24.0, 4.0)).show(ui, |ui| {
                let rows = [
                    ("Beatmap sets", sets.len().to_string()),
                    ("Taiko charts", n("native").to_string()),
                    ("Converted from standard", n("converted").to_string()),
                    ("Generated here", n("generated").to_string()),
                    ("Song file available", format!("{audio} of {}", app.lib.len())),
                    ("Not usable (mania, catch, broken)", app.report.as_ref().map(|r| r.unsupported.to_string()).unwrap_or("–".into())),
                ];
                for (k, v) in rows.into_iter().filter(|r| mapgen::AVAILABLE || r.0 != "Generated here") {
                    ui.label(small(k));
                    ui.label(v);
                    ui.end_row();
                }
            });
            if let Some(r) = &app.report {
                for e in &r.errors {
                    ui.label(RichText::new(e).color(RED));
                }
            }
            ui.add_space(6.0);
            ui.label(strong("Taiko charts by difficulty"));
            let mut bins = [0usize; 14];
            app.lib.iter().filter(|e| e.kind == "native").for_each(|e| bins[((e.stars * 2.0) as usize).min(13)] += 1);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(640.0), 120.0), Sense::hover());
            let p = ui.painter();
            let (m, w) = (*bins.iter().max().unwrap_or(&1).max(&1) as f32, r.width() / 14.0);
            for (i, b) in bins.iter().enumerate() {
                let q = Rect::from_min_max(pos2(r.left() + i as f32 * w + 2.0, r.bottom() - 18.0 - *b as f32 / m * (r.height() - 36.0)), pos2(r.left() + (i + 1) as f32 * w - 2.0, r.bottom() - 18.0));
                p.rect_filled(q, 0.0, star_color(i as f64 / 2.0 + 0.25));
                if *b > 0 {
                    p.text(q.center_top(), Align2::CENTER_BOTTOM, b, body(12.0), INK);
                }
                p.text(pos2(q.left(), r.bottom()), Align2::LEFT_BOTTOM, if i == 13 { "6.5+".into() } else { format!("{:.1}", i as f32 / 2.0) }, body(11.5), MUTED);
            }
        });
    });
}
