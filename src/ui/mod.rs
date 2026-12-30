//! Application state, navigation and the glue between screens.

pub mod art;
pub mod charts;
pub mod controller;
pub mod home;
pub mod mascot;
pub mod patterns;
pub mod play;
pub mod practice;
pub mod progress;
pub mod settings;
pub mod technique;
pub mod theme;
pub mod who;
pub mod why;

use crate::analyze::Level;
use crate::audio::Engine;
use crate::coach::{self, Advice, Insight, Session};
use crate::db::Db;
use crate::input::DrumDevice;
use crate::library::{self, Entry, IndexReport, Progress, Source, SourceKind};
use crate::plan::{self, Plan};
use crate::profiles::Profiles;
use crate::runs;
use crate::settings::{Bind, Settings};
use crate::training::{self, Exercise};
use egui::*;
use play::{Ask, Play, PlaySpec};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;
use theme::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Practice,
    Charts,
    Patterns,
    Technique,
    Progress,
    Controller,
    Settings,
}

pub const TABS: [(Tab, &str, &str); 8] = [
    (Tab::Home, "家", "Home"),
    (Tab::Practice, "稽古", "Practice"),
    (Tab::Charts, "譜面", "My Charts"),
    (Tab::Patterns, "型", "Pattern Library"),
    (Tab::Technique, "技", "Technique"),
    (Tab::Progress, "記録", "Progress"),
    (Tab::Controller, "太鼓", "Controller"),
    (Tab::Settings, "設定", "Settings"),
];

pub struct Job<T> {
    pub progress: Arc<Progress>,
    pub rx: Receiver<T>,
}

impl<T: Send + 'static> Job<T> {
    pub fn spawn(f: impl FnOnce(&Progress) -> T + Send + 'static) -> Job<T> {
        let progress = Arc::new(Progress::default());
        let (tx, rx) = channel();
        let p = progress.clone();
        std::thread::spawn(move || {
            let r = f(&p);
            p.finished.store(true, Ordering::Relaxed);
            let _ = tx.send(r);
        });
        Job { progress, rx }
    }
    pub fn fraction(&self) -> Option<f32> {
        let t = self.progress.total.load(Ordering::Relaxed);
        (t > 0).then(|| self.progress.done.load(Ordering::Relaxed) as f32 / t as f32)
    }
    pub fn message(&self) -> String {
        self.progress.message.lock().unwrap().clone()
    }
}

/// Which screen a finished exercise returns to and what it was for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Purpose {
    #[default]
    Free,
    Assessment,
    Plan,
}

pub struct App {
    pub db: Db,
    pub profiles: Profiles,
    /// Who is playing: the id of the open database, and the name to show.
    pub player: String,
    pub player_name: String,
    pub who: Option<who::Who>,
    pub engine: Engine,
    pub st: Settings,
    saved: Settings,
    pub tab: Tab,
    pub play: Option<Play>,
    pub purpose: Purpose,
    pub plan: Option<Plan>,
    pub interlude: bool,
    pub lib: Vec<Entry>,
    pub batch: Vec<Exercise>,
    pub sessions: Vec<Session>,
    /// The latest whole songs and exercises, which is what the level is made of.
    pub rated: Vec<Session>,
    pub level: Level,
    pub advice: Advice,
    pub insights: Vec<Insight>,
    pub drum: Option<DrumDevice>,
    drum_seen: u64,
    pub index: Option<Job<anyhow::Result<IndexReport>>>,
    pub report: Option<IndexReport>,
    /// Something was added while a scan was running, which did not know about it.
    index_again: bool,
    /// Answers from the system's file dialog, which come from another thread.
    picked: (std::sync::mpsc::Sender<Picked>, std::sync::mpsc::Receiver<Picked>),
    picking: bool,
    pub gen_job: Option<Job<anyhow::Result<String>>>,
    pub toast: Option<(String, u64)>,
    pub now: u64,
    pub cache: play::Cache,
    tex: HashMap<String, TextureHandle>,
    pub charts: charts::State,
    pub patterns: patterns::State,
    pub technique: technique::State,
    pub controller: controller::State,
    pub practice: practice::State,
    pub progress: progress::State,
    pub why: Option<why::Why>,
    /// Set while a text field has focus, so drum keys can be typed.
    pub typing: bool,
    /// Menu movements made on the drum, handed to egui with the next frame.
    pub nav_events: Vec<Event>,
    pub simulated: bool,
    /// Drum hits do not press buttons until then: people drum past the last note.
    quiet_until: u64,
    /// What is remembered about colour runs, for Home and for the next ladder.
    pub runs: runs::Memory,
    /// The break being taken: which step it precedes and when it began.
    pub rest: Option<(usize, f64)>,
    /// Best counting score per exercise of the set.
    pub best: HashMap<String, f64>,
    /// The recall last begun, by its date, and whether this one is a first, cold attempt.
    recall_begun: Option<i64>,
    cold: bool,
    /// Last sign of life, and when Wanko was last caught napping.
    touched: u64,
    woke: u64,
    nap_after: u64,
}

/// Saved settings plus any osu! installation that has appeared since.
fn settings_of(db: &Db) -> Settings {
    let mut st: Settings = db.get("settings").unwrap_or_default();
    for s in library::discover() {
        if !st.sources.iter().any(|x| x.path == s.path) {
            st.sources.push(s);
        }
    }
    st
}

type Picked = Result<Vec<std::path::PathBuf>, String>;

impl App {
    pub fn new(ctx: &Context, player: &str, engine: Engine) -> anyhow::Result<App> {
        theme::install(ctx);
        let profiles = Profiles::default();
        let db = profiles.open(player)?;
        let st = settings_of(&db);
        let mut app = App {
            player: player.into(),
            player_name: profiles.name(player, &db),
            profiles,
            who: None,
            engine,
            saved: st.clone(),
            st,
            tab: Tab::Home,
            play: None,
            purpose: Purpose::Free,
            plan: None,
            interlude: false,
            lib: vec![],
            batch: vec![],
            sessions: vec![],
            rated: vec![],
            level: Level::default(),
            advice: Advice { title: String::new(), why: String::new(), action: coach::Action::Assessment },
            insights: vec![],
            drum: crate::input::find_drum(),
            drum_seen: 0,
            index: None,
            report: None,
            index_again: false,
            picked: std::sync::mpsc::channel(),
            picking: false,
            gen_job: None,
            toast: None,
            now: 0,
            cache: Default::default(),
            tex: Default::default(),
            charts: Default::default(),
            patterns: Default::default(),
            technique: Default::default(),
            controller: Default::default(),
            practice: Default::default(),
            progress: Default::default(),
            why: None,
            typing: false,
            nav_events: vec![],
            simulated: false,
            quiet_until: 0,
            runs: Default::default(),
            rest: None,
            best: HashMap::new(),
            recall_begun: None,
            cold: false,
            touched: 0,
            woke: 0,
            nap_after: 120_000_000_000,
            db,
        };
        app.load_sprites(ctx);
        app.load_tiles(ctx);
        app.refresh();
        app.start_index();
        Ok(app)
    }

    pub fn ask_player(&mut self, at_start: bool) {
        self.engine.stop();
        (self.why, self.plan, self.interlude) = (None, None, false);
        self.who = Some(who::Who::new(self.profiles.list(), at_start));
    }

    pub fn add_player(&mut self, name: &str) -> anyhow::Result<()> {
        let id = self.profiles.create(name, &self.db, &self.st)?;
        self.switch_player(&id)
    }

    /// Hand the drum to somebody else. If their data cannot be opened, nothing changes.
    pub fn switch_player(&mut self, id: &str) -> anyhow::Result<()> {
        if id != self.player {
            self.save_settings();
            let db = self.profiles.open(id)?;
            self.profiles.set_active(id)?;
            self.st = settings_of(&db);
            self.saved = self.st.clone();
            self.player_name = self.profiles.name(id, &db);
            self.player = id.into();
            self.db = db;
            if let Some(j) = self.index.take() {
                j.progress.cancel.store(true, Ordering::Relaxed);
            }
            (self.report, self.index_again) = (None, false);
            (self.play, self.why, self.plan, self.interlude, self.purpose) = (None, None, None, false, Purpose::Free);
            (self.charts, self.patterns, self.technique) = Default::default();
            (self.controller, self.practice, self.progress) = Default::default();
            self.refresh();
            self.start_index();
        }
        self.tab = Tab::Home;
        self.who = None;
        // The stroke that chose a name must not also press Start.
        self.quiet_until = self.now + 500_000_000;
        Ok(())
    }

    fn load_sprites(&mut self, ctx: &Context) {
        macro_rules! sprites {
            ($($n:literal),*) => { $( self.sprite_bytes(ctx, $n, include_bytes!(concat!("../../assets/wanko/", $n, ".png"))); )* };
        }
        sprites!(
            "neutral", "neutral_wag", "excited", "excited_wag", "proud", "proud_wag", "concentrating", "concentrating_wag", "confused",
            "confused_wag", "encouraging", "encouraging_wag", "sleepy", "sleepy_wag", "celebrating", "celebrating_wag", "drum_ready",
            "drum_r", "drum_l", "neutral_blink", "excited_blink", "encouraging_blink", "content", "content_wag", "fan_1", "fan_2", "fan_3",
            "towel_1", "towel_2", "card", "nod_1", "nod_2", "season_scarf", "season_mikan", "season_sakura", "season_asagao",
            "season_momiji", "stamp"
        );
    }

    fn load_tiles(&mut self, ctx: &Context) {
        let o = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::LINEAR };
        self.tex.insert("hemp".into(), ctx.load_texture("hemp", theme::hemp_tile(), o));
    }

    fn sprite_bytes(&mut self, ctx: &Context, name: &str, b: &[u8]) {
        if let Ok(i) = image::load_from_memory(b) {
            let i = i.to_rgba8();
            let c = ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
            self.tex.insert(name.into(), ctx.load_texture(name, c, TextureOptions::NEAREST));
        }
    }

    pub fn sprite(&self, n: &str) -> Option<TextureHandle> {
        self.tex.get(n).cloned()
    }

    /// Reload everything derived from the database.
    pub fn refresh(&mut self) {
        self.lib = library::entries(&self.db, "WHERE kind IN ('native','converted','generated') ORDER BY stars").unwrap_or_default();
        self.batch = training::list(&self.db).unwrap_or_default();
        self.sessions = coach::sessions(&self.db, 200).unwrap_or_default();
        self.rated = coach::rated(&self.db, 200).unwrap_or_default();
        self.level = coach::estimate_level(&self.db);
        self.runs = runs::memory(&self.db);
        self.best = self.batch.iter().map(|t| (t.key.clone(), training::best(&self.db, t))).collect();
        self.advice = coach::advise(&self.db);
        self.insights = coach::insights(&coach::recent_hits(&self.db, 12).unwrap_or_default());
        self.charts.dirty = true;
        self.progress.dirty = true;
    }

    pub fn start_index(&mut self) {
        if self.index.is_some() {
            self.index_again = true;
            return;
        }
        let sources = self.st.sources.clone();
        let path = self.db.path.clone();
        self.index = Some(Job::spawn(move |p| {
            let mut db = Db::open(&path)?;
            let r = library::index(&mut db, &sources, p)?;
            for s in sources.iter().filter(|s| s.enabled && s.kind == SourceKind::Lazer) {
                *p.message.lock().unwrap() = "Reading your osu! plays".into();
                if let Err(e) = coach::import_replays(&mut db, &s.path) {
                    eprintln!("replays: {e:#}");
                }
            }
            Ok(r)
        }));
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), self.now));
    }

    pub fn save_settings(&mut self) {
        if self.st != self.saved && !self.simulated {
            if let Err(e) = self.db.set("settings", &self.st) {
                self.say(format!("Settings could not be saved: {e:#}"));
            }
            self.saved = self.st.clone();
        }
    }

    // ---- playing -------------------------------------------------------------------------

    pub fn start(&mut self, spec: PlaySpec, purpose: Purpose) {
        self.engine.wake();
        if spec.activity == runs::RECALL {
            let q = runs::offered(&self.runs, &self.sessions, training::now()).map(|q| q.at);
            self.cold = q.is_some() && q != self.recall_begun;
            self.recall_begun = q.or(self.recall_begun);
        }
        let mut p = Play::new(spec, &self.st, self.cache.clone());
        p.simulated = self.simulated;
        self.play = Some(p);
        self.purpose = purpose;
        self.interlude = false;
    }

    pub fn start_entry(&mut self, key: &str, tweak: impl FnOnce(PlaySpec) -> PlaySpec) {
        let r = library::entry(&self.db, key).ok_or_else(|| anyhow::anyhow!("That chart is no longer in the library.")).and_then(|e| {
            if e.audio.as_ref().is_some_and(|a| !a.exists()) {
                anyhow::bail!("The song file is not available right now. Is its drive connected?");
            }
            plan::entry_spec(&e)
        });
        match r {
            Ok(s) => self.start(tweak(s), Purpose::Free),
            Err(e) => self.say(format!("{e:#}")),
        }
    }

    pub fn start_assessment(&mut self) {
        let (chart, parts) = crate::drill::assessment(92.0, self.st.dominant);
        let mut s = PlaySpec::drill("First assessment", chart);
        (s.parts, s.activity) = (parts, "Assessment".into());
        self.start(s, Purpose::Assessment);
    }

    pub fn start_plan(&mut self, len: plan::Length) {
        match plan::build(&self.db, len, training::now() as u64) {
            Ok(p) => {
                self.rest = None;
                self.plan = Some(p);
                self.interlude = true;
            }
            Err(e) => self.say(format!("{e:#}")),
        }
    }

    pub fn make_batch(&mut self) {
        // Offer different songs each time by avoiding the ones already in the set.
        let avoid = self.batch.iter().filter_map(|b| self.db.get::<String>(&format!("source:{}", b.key))).collect();
        match training::build_batch(&self.db, &self.level, &avoid) {
            Ok(v) => {
                self.say(format!("{} exercises ready.", v.len()));
                self.practice.selected = 0;
            }
            Err(e) => self.say(format!("{e:#}")),
        }
        self.refresh();
    }

    pub fn act(&mut self, a: coach::Action) {
        match a {
            coach::Action::Assessment => self.start_assessment(),
            coach::Action::MakeBatch => {
                self.make_batch();
                self.tab = Tab::Practice;
            }
            coach::Action::Training(k) => self.start_entry(&k, |s| s),
            coach::Action::Pattern { colors, subdiv, bpm } => self.start(plan::pattern_spec(&colors, subdiv, bpm, 16), Purpose::Free),
        }
    }

    /// Store a finished run once.
    fn record(&mut self) {
        let Some(p) = &mut self.play else { return };
        if p.saved || p.finished().is_none() {
            return;
        }
        p.saved = true;
        self.quiet_until = self.now + 1_500_000_000;
        let r = p.finished().unwrap();
        if r.hits.is_empty() {
            return;
        }
        let looped = p.spec.repeats != 1 || p.spec.section.is_some() || p.spec.ladder.is_some() || !r.complete;
        let cfg = coach::Config {
            aids: p.overlays(&self.st).active(),
            colors: if p.spec.colors == crate::simplify::Colors::Original { String::new() } else { p.spec.colors.label().into() },
            scroll: self.st.approach_ms,
            looped,
            passes: r.passes.clone(),
        };
        // Only a whole assessment, as written and at full speed, may place the practice set.
        let standard = r.complete && p.speed > 0.95 && p.spec.colors == crate::simplify::Colors::Original;
        let partial = self.purpose == Purpose::Assessment && !standard;
        let s = coach::NewSession {
            chart_key: &p.spec.key,
            title: &p.spec.title,
            activity: if partial { "Partial assessment" } else { &p.spec.activity },
            speed: p.speed,
            config: cfg,
            summary: r.summary.clone(),
            // Recoloured or partial plays do not say much about the chart's rating.
            stars: if looped || p.spec.colors != crate::simplify::Colors::Original { 0.0 } else { p.spec.stars },
            started: p.started_at(),
            hits: &r.hits,
            simulated: p.simulated,
        };
        let done = self.purpose == Purpose::Assessment && standard && !p.simulated;
        // The same conditions as `Session::counts`, but also for a scripted run, which is only shown.
        let goal = self.batch.iter().find(|t| t.key == p.spec.key).filter(|_| !looped && standard).map(|t| {
            let best = self.best.get(&t.key).copied().unwrap_or(0.0);
            let (score, mark) = (training::score(t.slot, &r.summary), training::pass_mark(t.slot));
            play::Goal { slot: t.slot, score, first: score >= mark && best < mark }
        });
        let now = training::now();
        // Tempo and colours are fixed in these drills, but what is remembered should not depend on that.
        let probe = runs::due(&self.runs, now).filter(|_| p.spec.activity == runs::RECALL && standard);
        let cold = self.cold && p.restarts == 0;
        let right = r.summary.great + r.summary.ok;
        let remark = probe.map(|q| if cold { runs::recall_text(&q, right, now) } else { format!("{right} of {} this time. The first go is the one that says what stayed, so this one is just practice.", runs::NOTES) });
        if let Err(e) = coach::save(&mut self.db, &s) {
            self.toast = Some((format!("This run could not be saved: {e:#}"), self.now));
        }
        if done {
            let _ = self.db.set("assessment_done", &true);
        }
        if !s.simulated {
            let kept = if let Some(q) = probe {
                if cold { runs::after_recall(&self.db, &q, right, now) } else { runs::postpone(&self.db, &q, now) }
            } else if let Some(l) = r.ladder.as_ref().filter(|l| p.speed > 0.95 && (l.done || l.held().is_some())) {
                runs::after_ladder(&self.db, l, now)
            } else if s.activity == plan::SIDES && standard {
                plan::after_sides(&self.db, p.spec.chart.main_bpm(), r.summary.hit_rate(), r.sides.0 as f64 / r.sides.1.max(1) as f64)
            } else {
                Ok(())
            };
            if let Err(e) = kept {
                self.toast = Some((format!("This run could not be remembered: {e:#}"), self.now));
            }
        }
        (p.goal, p.remark) = (goal, remark);
        self.refresh();
    }

    fn after(&mut self, a: Ask) {
        match a {
            Ask::Leave => {
                self.engine.stop();
                self.play = None;
                self.plan = None;
                self.interlude = false;
            }
            Ask::Again => {
                if let Some(p) = &mut self.play {
                    p.speed = p.spec.speed;
                    p.restart(&mut self.engine, &self.st);
                }
            }
            Ask::LoopTrouble(a, b) => {
                if let Some(p) = &self.play {
                    let s = play::loop_spec(p.spec.clone(), a, b, 0.75);
                    let purpose = self.purpose;
                    self.start(s, purpose);
                }
            }
            Ask::Continue => {
                self.play = None;
                if self.purpose == Purpose::Assessment {
                    self.make_batch();
                    self.tab = Tab::Practice;
                }
                if let Some(p) = &mut self.plan {
                    p.at += 1;
                    self.interlude = true;
                }
            }
        }
    }

    // ---- input ---------------------------------------------------------------------------

    /// Raw key or pad button, handled before the next frame is drawn. Returns true if consumed.
    pub fn press(&mut self, b: Bind, ts: u64) -> bool {
        self.now = self.now.max(ts);
        self.stir();
        if self.controller.capture(b, &mut self.st) {
            return true;
        }
        let zone = self.st.zone_of(b);
        if let Some(p) = &mut self.play {
            if p.running() {
                if let Some(z) = zone {
                    if self.st.debounce_ms > 0.0 && self.controller.debounced(z, ts, self.st.debounce_ms) {
                        return true;
                    }
                    p.press(z, ts, &mut self.engine, &self.st);
                    return true;
                }
            }
            if self.st.pause.contains(&b) {
                p.pause_toggle(&mut self.engine);
                return true;
            }
            if self.st.retry.contains(&b) && p.finished().is_none() {
                p.restart(&mut self.engine, &self.st);
                return true;
            }
        }
        if self.typing {
            return false;
        }
        if self.play.is_none() && self.tab == Tab::Controller && !self.interlude && self.who.is_none() {
            if let Some(z) = zone {
                self.controller.strike(z, ts, &mut self.engine, &self.st);
                return true;
            }
        }
        if self.play.is_none() && self.who.is_none() && self.technique.listen(zone, ts, &mut self.engine, &self.st) {
            return true;
        }
        // Everywhere else the drum works the menus: rims move, centre chooses.
        if let Some(z) = zone {
            if ts < self.quiet_until {
                return true;
            }
            use crate::judge::Zone::*;
            let ev = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            self.nav_events.push(match z {
                LeftKa => ev(Key::Tab, Modifiers::SHIFT),
                RightKa => ev(Key::Tab, Modifiers::NONE),
                LeftDon | RightDon => ev(Key::Enter, Modifiers::NONE),
            });
            return true;
        }
        if self.st.pause.contains(&b) && self.play.is_none() {
            if let Some(w) = &self.who {
                // At the start somebody has to say who they are.
                if !w.at_start {
                    self.who = None;
                }
            } else if self.why.is_some() {
                self.why = None;
                self.engine.stop();
            } else if self.interlude {
                (self.interlude, self.plan) = (false, None);
            }
            return true;
        }
        false
    }

    /// True while frames must be paced for play rather than drawn on demand.
    pub fn realtime(&self) -> bool {
        self.play.as_ref().is_some_and(|p| p.running() || p.loading()) || self.controller.calibrating() || self.why.as_ref().is_some_and(|w| w.playing)
    }

    // ---- frame ---------------------------------------------------------------------------

    pub fn frame(&mut self, ui: &mut Ui, now: u64) {
        self.now = now;
        let ctx = ui.ctx().clone();
        if self.touched == 0 || self.play.is_some() || ctx.input(|i| !i.raw.events.is_empty()) {
            self.stir();
        }
        if self.picking {
            match self.picked.1.try_recv() {
                Ok(r) => {
                    self.picking = false;
                    match r {
                        Ok(v) => v.into_iter().for_each(|p| self.add_source(p)),
                        Err(e) => self.say(format!("{e} You can also drop files on this window or type the path.")),
                    }
                }
                Err(_) => ctx.request_repaint_after_secs(0.2),
            }
        }
        if let Some(j) = &self.index {
            if let Ok(r) = j.rx.try_recv() {
                self.index = None;
                match r {
                    Ok(r) => self.report = Some(r),
                    Err(e) => self.say(format!("The library scan failed: {e:#}")),
                }
                self.refresh();
                if std::mem::take(&mut self.index_again) {
                    self.start_index();
                }
            } else {
                ctx.request_repaint_after_secs(0.1);
            }
        }
        if let Some(j) = &self.gen_job {
            if let Ok(r) = j.rx.try_recv() {
                self.gen_job = None;
                match r {
                    Ok(k) if library::entry(&self.db, &k).is_none() => self.say("The generated chart is ready, with the player who asked for it."),
                    Ok(k) => {
                        self.say("Your generated chart is ready.");
                        self.refresh();
                        self.charts.open(&k);
                    }
                    Err(e) => self.say(format!("No chart was made: {e:#}")),
                }
            } else {
                ctx.request_repaint_after_secs(0.15);
            }
        }
        if now.saturating_sub(self.drum_seen) > 3_000_000_000 {
            self.drum_seen = now;
            self.drum = crate::input::find_drum();
        }
        self.typing = ctx.memory(|m| m.focused().is_some()) && ctx.text_edit_focused();

        if let Some(mut p) = self.play.take() {
            p.update(&mut self.engine, &self.st, now);
            let next = match self.purpose {
                Purpose::Plan if self.plan.as_ref().is_some_and(|p| p.at + 1 < p.steps.len()) => Some("Continue"),
                Purpose::Assessment => Some("Build my practice set"),
                _ => None,
            };
            let tex = &self.tex;
            CentralPanel::default().frame(Frame::new().fill(PAPER)).show(ui, |ui| {
                p.ui(ui, &mut self.st, &mut self.engine, now, &|n| tex.get(n).cloned(), next);
            });
            let ask = p.ask();
            self.play = Some(p);
            self.record();
            if let Some(a) = ask {
                self.after(a);
                ctx.request_repaint();
            }
            self.toast_ui(&ctx);
            if self.play.as_ref().is_some_and(|p| p.finished().is_some()) {
                self.save_settings();
            }
            return;
        }
        self.engine.idle();
        if self.who.is_none() {
            self.nav(ui);
        }
        CentralPanel::default().frame(Frame::new().fill(PAPER)).show(ui, |ui| {
            let r = ui.max_rect();
            if let Some(t) = self.tex.get("hemp") {
                hemp(ui.painter(), r, t);
            }
            let w = r.width().min(1220.0) - 40.0;
            let inner = Rect::from_min_max(pos2(r.center().x - w / 2.0, r.top() + 14.0), pos2(r.center().x + w / 2.0, r.bottom() - 10.0));
            let mut ui = ui.new_child(UiBuilder::new().max_rect(inner));
            if self.who.is_some() {
                who::show(self, &mut ui);
            } else if self.why.is_some() {
                why::show(self, &mut ui);
            } else if self.interlude {
                practice::interlude(self, &mut ui);
            } else {
                match self.tab {
                    Tab::Home => home::show(self, &mut ui),
                    Tab::Practice => practice::show(self, &mut ui),
                    Tab::Charts => charts::show(self, &mut ui),
                    Tab::Patterns => patterns::show(self, &mut ui),
                    Tab::Technique => technique::show(self, &mut ui),
                    Tab::Progress => progress::show(self, &mut ui),
                    Tab::Controller => controller::show(self, &mut ui),
                    Tab::Settings => settings::show(self, &mut ui),
                }
            }
        });
        self.toast_ui(&ctx);
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save_settings();
        }
    }

    /// Navigation as a noren: split cloth panels hanging from a rod.
    fn nav(&mut self, ui: &mut Ui) {
        Panel::top("noren").exact_size(66.0).frame(Frame::new().fill(PAPER)).show_separator_line(false).show(ui, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let rod = Rect::from_min_size(r.min, vec2(r.width(), 9.0));
            p.rect_filled(rod, 0.0, Color32::from_rgb(0x8A, 0x5A, 0x34));
            p.rect_filled(Rect::from_min_size(rod.min, vec2(r.width(), 3.0)), 0.0, Color32::from_rgb(0xB8, 0x82, 0x50));
            let w = (r.width().min(1220.0) - 40.0) / TABS.len() as f32;
            let x0 = r.center().x - w * TABS.len() as f32 / 2.0;
            for (i, (tab, kanji, name)) in TABS.iter().enumerate() {
                let on = self.tab == *tab;
                let q = Rect::from_min_size(pos2(x0 + i as f32 * w + 1.5, r.top() + 7.0), vec2(w - 3.0, 53.0));
                let resp = ui.interact(q, Id::unique(("tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let drop = if on { 5.0 } else if resp.hovered() { 3.0 } else { 0.0 };
                let cloth = Rect::from_min_max(q.min, q.max + vec2(0.0, drop - 3.0));
                let fill = if on { RED } else { INDIGO };
                p.rect_filled(cloth.translate(vec2(2.0, 2.0)), 0.0, INK.gamma_multiply(0.18));
                p.rect_filled(cloth, 0.0, fill);
                p.hline(cloth.x_range(), cloth.bottom() - 4.0, Stroke::new(1.5, if on { GOLD } else { PAPER.gamma_multiply(0.35) }));
                for k in 0..3 {
                    let x = cloth.left() + cloth.width() * (0.2 + 0.3 * k as f32);
                    p.rect_filled(Rect::from_center_size(pos2(x, r.top() + 5.0), vec2(7.0, 11.0)), 0.0, fill);
                }
                p.text(cloth.center() + vec2(0.0, -9.0), Align2::CENTER_CENTER, kanji, px(20.0), PAPER);
                p.text(cloth.center() + vec2(0.0, 11.0), Align2::CENTER_CENTER, name, body(12.5), PAPER);
                if resp.has_focus() {
                    p.rect_stroke(cloth.shrink(2.0), 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
                }
                if resp.clicked() {
                    self.tab = *tab;
                    self.why = None;
                    self.interlude = false;
                    self.plan = None;
                    self.engine.stop();
                }
            }
        });
    }

    fn toast_ui(&mut self, ctx: &Context) {
        let Some((s, t)) = self.toast.clone() else { return };
        let age = self.now.saturating_sub(t) as f32 / 1e9;
        if age > 6.0 {
            self.toast = None;
            return;
        }
        Area::new(Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -22.0)).order(Order::Tooltip).show(ctx, |ui| {
            Frame::new().fill(NIGHT).stroke(Stroke::new(2.0, GOLD)).inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
                ui.set_max_width(700.0);
                ui.label(RichText::new(s).color(PAPER).font(body(15.0)));
            });
        });
        ctx.request_repaint_after_secs(0.5);
    }

    /// Ask for songs with the system's own dialog. The answer arrives in `frame`.
    pub fn pick(&mut self, folder: bool) {
        use sdl3::dialog::{DialogError, DialogFileFilter, show_open_file_dialog, show_open_folder_dialog};
        if self.picking {
            return;
        }
        let tx = self.picked.0.clone();
        let done: sdl3::dialog::DialogCallback = Box::new(move |r, _| {
            let _ = tx.send(match r {
                Ok(v) => Ok(v),
                Err(DialogError::Canceled) => Ok(vec![]),
                Err(e) => Err(format!("The file dialog did not open: {e}.")),
            });
        });
        self.picking = true;
        let from = None::<std::path::PathBuf>;
        if folder {
            show_open_folder_dialog(from, false, None, done);
        } else if let Err(e) = show_open_file_dialog(&[DialogFileFilter { name: "osu! beatmaps", pattern: "osz" }], from, true, None, done) {
            self.picking = false;
            self.say(format!("The file dialog did not open: {e}"));
        }
    }

    pub fn add_source(&mut self, path: std::path::PathBuf) {
        if !path.exists() {
            return self.say(format!("{} does not exist.", path.display()));
        }
        let path = library::real(path);
        let kind = if path.join("client.realm").is_file() { SourceKind::Lazer } else { SourceKind::Folder };
        if !self.st.sources.iter().any(|s| s.path == path) {
            self.st.sources.push(Source { kind, path, enabled: true });
        }
        self.start_index();
    }

    /// Somebody is here. Notes whether that ended a nap.
    fn stir(&mut self) {
        if self.napping() {
            self.woke = self.now;
        }
        self.touched = self.now;
    }

    /// After two quiet minutes on Home he nods off. Any stroke wakes him.
    pub fn napping(&self) -> bool {
        self.touched > 0 && self.now.saturating_sub(self.touched) > self.nap_after
    }

    /// Pretend nobody has been here for a while. For looking at the screen, see `shot`.
    pub fn leave_alone(&mut self) {
        self.nap_after = 0;
    }

    pub fn just_woke(&self) -> bool {
        self.woke > 0 && self.now.saturating_sub(self.woke) < 4_000_000_000
    }

    /// Wanko in an ordinary mood. A click pats him. Returns where he was drawn.
    pub fn wanko(&self, ui: &mut Ui, mood: &str, k: f32) -> Rect {
        if !self.st.mascot {
            return Rect::NOTHING;
        }
        // Not focusable: the drum steps through buttons, and he is not one.
        let (r, resp) = ui.allocate_exact_size(mascot::SIZE * k, Sense::CLICK);
        let (id, t) = (Id::unique("patted"), ui.input(|i| i.time));
        if resp.clicked() {
            ui.data_mut(|d| d.insert_temp(id, t));
        }
        let patted = ui.data(|d| d.get_temp::<f64>(id)).map(|p| t - p).filter(|x| *x < 1.6);
        let (name, next) = match patted {
            Some(x) => mascot::idle("content", x, self.st.reduced_motion),
            None if mood.starts_with("card") => (mood.into(), f64::INFINITY),
            None => mascot::idle(mood, t, self.st.reduced_motion),
        };
        mascot::paint(ui.painter(), r, &name, &|n| self.sprite(n));
        let next = if patted.is_some() { next.min(0.2) } else { next };
        if next.is_finite() {
            ui.ctx().request_repaint_after_secs(next.max(0.02) as f32);
        }
        r
    }

    pub fn bubble(&self, ui: &mut Ui, text: &str) {
        mascot::bubble(ui, &self.st, text);
    }
}
