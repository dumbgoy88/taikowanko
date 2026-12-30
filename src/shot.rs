//! Off-screen rendering for visual checks, with an optional scripted player.
//! `taikowanko shot <scene> <out.png> [WIDTHxHEIGHT] [seconds]`

use crate::Gfx;
use anyhow::{Result, bail};
use egui::Modifiers;
use std::time::Duration;
use taikowanko::audio::{Engine, sdl3_ticks_ns};
use taikowanko::chart::Kind;
use taikowanko::judge::Zone;
use taikowanko::pattern::{Hand, Subdiv};
use taikowanko::plan::{self, Length, Rng};
use taikowanko::simplify::Colors;
use taikowanko::ui::{App, Purpose, Tab, play::loop_spec};

pub fn run(a: &[String], player: &str) -> Result<()> {
    let [scene, out, rest @ ..] = a else { bail!("shot <scene> <out.png> [WxH] [seconds]") };
    let size = rest.first().and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1280, 820));
    let secs: f64 = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(1.2);
    // Windows cannot draw OpenGL without a window.
    let video = if cfg!(windows) { "windows" } else { "offscreen" };
    for (k, v) in [("SDL_VIDEO_DRIVER", video), ("SDL_AUDIO_DRIVER", "dummy")] {
        if std::env::var_os(k).is_none() {
            sdl3::hint::set(k, v);
        }
    }
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let audio = sdl.audio().ok();
    let mut g = Gfx::new(&video, size)?;
    let engine = Engine::new(audio.as_ref(), 256);
    let mut app = App::new(&g.ctx, player, engine)?;
    // Recording scripted runs is only possible into a separate data folder.
    app.simulated = !(std::env::var_os("SHOT_RECORD").is_some() && std::env::var_os("TAIKOWANKO_DATA").is_some());
    app.st.ui_scale = std::env::var("SHOT_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    // Overlay defaults, whatever the data folder last saved.
    let scale = app.st.ui_scale;
    app.st = taikowanko::settings::Settings { sources: app.st.sources.clone(), ui_scale: scale, ..Default::default() };
    let mut pump = sdl.event_pump()?;
    let mut step = |g: &mut Gfx, app: &mut App, cap: Option<&std::path::Path>| {
        while pump.poll_event().is_some() {}
        g.frame(app, vec![], Modifiers::NONE, cap);
    };
    // Let indexing finish so screens have content.
    while app.index.is_some() {
        step(&mut g, &mut app, None);
        std::thread::sleep(Duration::from_millis(5));
    }
    if app.batch.is_empty() && !scene.starts_with("empty") {
        app.make_batch();
        app.toast = None;
    }
    let first = app.batch.get(app.batch.len().saturating_sub(2)).map(|b| b.key.clone()).unwrap_or_default();
    let (mut skill, mut miss) = (1.0f64, 0.0f64);
    let mut lane = false;
    match scene.as_str() {
        "home" | "empty" => {}
        "practice" => app.tab = Tab::Practice,
        "charts" | "simplify" => {
            app.tab = Tab::Charts;
            let k = app.lib.iter().filter(|e| e.kind == "native" && e.stars > 2.6 && e.stats.bursts[0] > 10).map(|e| e.key.clone()).next().unwrap_or(first.clone());
            app.charts.open(&k);
        }
        "why" => {
            let e = app.lib.iter().find(|e| e.kind == "native" && e.stars > 2.6 && e.stats.bursts[0] > 20).cloned().ok_or(anyhow::anyhow!("no chart"))?;
            let c = e.load()?;
            let t = taikowanko::analyze::hard_spots(&c, &app.level, 1).first().map(|h| h.start);
            app.why = taikowanko::ui::why::open(&app, &e, &c, t);
        }
        // With SHOT_ADD a file or folder is added first, with SHOT_PICK the system's dialog is opened.
        "sources" => {
            app.tab = Tab::Charts;
            app.charts.show_sources();
            if let Some(v) = std::env::var_os("SHOT_ADD") {
                std::env::split_paths(&v).for_each(|p| app.add_source(p));
            }
            if std::env::var_os("SHOT_PICK").is_some() {
                app.pick(false);
            }
        }
        "patterns" => app.tab = Tab::Patterns,
        s if s.starts_with("pattern:") => {
            app.tab = Tab::Patterns;
            let (c, t) = s[8..].split_once(':').unwrap_or((&s[8..], ""));
            app.patterns.open(c, if t == "t" { Subdiv::Triplet } else { Subdiv::Sixteenth });
        }
        s if s.starts_with("lesson:") => {
            app.tab = Tab::Technique;
            app.technique.open(&s[7..]);
        }
        "players" => app.ask_player(true),
        "manage" => {
            app.ask_player(false);
            app.who.as_mut().unwrap().manage = true;
        }
        "technique" => app.tab = Tab::Technique,
        "progress" => app.tab = Tab::Progress,
        "progress-all" => {
            app.tab = Tab::Progress;
            app.progress.everything = true;
        }
        "controller" => {
            app.tab = Tab::Controller;
            lane = true;
        }
        "settings" => app.tab = Tab::Settings,
        "nav" => {
            // Drive the menus with the drum alone: rim to step, centre to choose.
            let hit = |app: &mut App, z: Zone| app.press(app.st.zones[z.index()][0], sdl3_ticks_ns());
            for _ in 0..4 {
                step(&mut g, &mut app, None);
            }
            // Focus starts on "Start"; walk back to the Practice tab and open it.
            for _ in 0..40 {
                if app.tab == Tab::Practice {
                    break;
                }
                hit(&mut app, Zone::LeftKa);
                step(&mut g, &mut app, None);
                step(&mut g, &mut app, None);
                if g.ctx.memory(|m| m.focused()) == Some(egui::Id::unique(("tab", 1usize))) {
                    hit(&mut app, Zone::RightDon);
                    step(&mut g, &mut app, None);
                    step(&mut g, &mut app, None);
                }
            }
            println!("tab reached with the drum: {:?}", app.tab);
        }
        "handover" => {
            // Hand the drum to a friend and back, through real input. Use a scratch data folder.
            let show = |app: &App| format!("{}: {} sessions, level {:.3}, next \"{}\"", app.player_name, app.sessions.len(), app.level.stars, app.advice.title);
            let before = show(&app);
            println!("{before}");
            let feed = |g: &mut Gfx, app: &mut App, e: Vec<egui::Event>| {
                g.frame(app, e, Modifiers::NONE, None);
                g.frame(app, vec![], Modifiers::NONE, None);
            };
            let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
            app.ask_player(false);
            for _ in 0..3 {
                feed(&mut g, &mut app, vec![]);
            }
            // The player's own button has focus; "Add a player" is the next stop.
            for _ in 0..app.profiles.ids().len() {
                feed(&mut g, &mut app, key(egui::Key::Tab));
            }
            feed(&mut g, &mut app, key(egui::Key::Enter));
            feed(&mut g, &mut app, vec![]);
            println!("typing a name: {}", app.typing);
            // Letters the drum also sends must reach the field.
            let used = app.press(app.st.zones[0][0], sdl3_ticks_ns());
            feed(&mut g, &mut app, vec![egui::Event::Text("Sam".into())]);
            feed(&mut g, &mut app, key(egui::Key::Enter));
            println!("drum key swallowed: {used}; now {}", show(&app));
            anyhow::ensure!(app.player_name == "Sam" && app.sessions.is_empty());
            while app.index.is_some() {
                step(&mut g, &mut app, None);
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("after the scan: {}, {} charts", show(&app), app.lib.len());
            anyhow::ensure!(app.sessions.is_empty(), "somebody else's osu! plays were imported");
            // A short run as Sam, struck through the normal input path.
            app.start(plan::reading_spec(7, 120.0, 2), Purpose::Free);
            let mut bot = Bot { next: 0, rng: Rng(7), sd: 20.0, miss: 0.1, pass: 0 };
            while app.play.as_ref().is_some_and(|p| p.finished().is_none()) {
                bot.play(&mut app);
                step(&mut g, &mut app, None);
                std::thread::sleep(Duration::from_millis(3));
            }
            step(&mut g, &mut app, None);
            app.play = None;
            println!("after playing: {}", show(&app));
            // Back again with the drum alone, the way the app opens next time.
            app.ask_player(true);
            app.press(app.st.pause[0], sdl3_ticks_ns());
            println!("escape skips the question at the start: {}", app.who.is_none());
            for z in [None, Some(Zone::LeftKa), Some(Zone::RightDon)] {
                // Longer than drum hits are ignored after a run.
                std::thread::sleep(Duration::from_millis(1600));
                step(&mut g, &mut app, None);
                if let Some(z) = z {
                    app.press(app.st.zones[z.index()][0], sdl3_ticks_ns());
                }
                step(&mut g, &mut app, None);
                step(&mut g, &mut app, None);
            }
            while app.index.is_some() {
                step(&mut g, &mut app, None);
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("{}", show(&app));
            anyhow::ensure!(show(&app) == before, "results changed hands");
        }
        "plans" => {
            for l in [Length::Quick, Length::Standard, Length::Extended] {
                let p = plan::build(&app.db, l, 12345)?;
                let secs = |s: &plan::Step| plan::seconds(&s.spec);
                println!("{}: {:.1} min of playing", p.name, p.steps.iter().map(secs).sum::<f64>() / 60.0);
                p.steps.iter().for_each(|s| println!("   {:>4.0}s  {}  |  {}  {}", secs(s), s.title, s.spec.title, s.spec.subtitle));
            }
        }
        "ladder" | "ladder-results" => {
            let s = taikowanko::runs::ladder_spec(&app.db, 7, if scene == "ladder" { 6 } else { 4 });
            app.start(s, Purpose::Free);
        }
        "sides" => app.start(plan::sides_spec(72.0), Purpose::Free),
        // Something to recall, as if it had been drilled yesterday. The question on Home, or the answer.
        "recall" | "recall-results" => {
            let probe = taikowanko::runs::Probe { bpm: 80.0, right: Some(27), at: taikowanko::training::now() - 20 * 3600, wait: 18 };
            app.runs.probe = Some(probe);
            if scene != "recall" {
                app.start(taikowanko::runs::recall_spec(&probe), Purpose::Free);
            }
        }
        // The break after a step that asked for one, with an earlier step skipped.
        "rest" => {
            app.start_plan(Length::Standard);
            let p = app.plan.as_mut().unwrap();
            p.at = p.steps.iter().position(|s| s.rest_after).unwrap() + 1;
            p.skipped.push(1);
        }
        "nap" => {
            step(&mut g, &mut app, None);
            app.leave_alone();
        }
        "interlude" => app.start_plan(Length::Standard),
        "assessment" | "assessment-results" => app.start_assessment(),
        "pause" | "play" | "clean" | "results" | "pass-results" | "notation" | "don" | "runs" => {
            match scene.as_str() {
                "clean" => app.st.clean = true,
                "notation" => (app.st.overlays.notation, app.st.overlays.syllables, app.st.overlays.recovery, app.st.overlays.sixteenths) = (true, true, true, true),
                _ => {}
            }
            let c = match scene.as_str() {
                "don" => Colors::AllDon,
                "runs" => Colors::Runs,
                _ => Colors::Original,
            };
            let short = scene.contains("results");
            app.start_entry(&first, |mut s| {
                s.colors = c;
                if short {
                    // Enough notes for feedback without waiting for the whole song.
                    let a = s.chart.measure_at(s.chart.first_time() + 60_000.0).0;
                    let b = s.chart.measure_at(a + 26_000.0).0;
                    s.section = Some((a, b));
                }
                s
            });
        }
        "loop" | "loop-pause" => app.start_entry(&first, |s| {
            let h = taikowanko::analyze::hard_spots(&s.chart, &Default::default(), 1);
            let (a, b) = h.first().map(|h| (h.start, h.end)).unwrap_or((0.0, 8000.0));
            loop_spec(s, a, b, 0.75)
        }),
        "reading" => app.start(plan::reading_spec(7, 80.0, 3), Purpose::Free),
        _ => bail!("unknown scene {scene}"),
    }
    if scene.contains("results") {
        (skill, miss) = (26.0, 0.06);
    }
    let start = sdl3_ticks_ns();
    let mut bot = Bot { next: 0, rng: Rng(0x5eed), sd: skill, miss, pass: 0 };
    let mut fake = 0u64;
    loop {
        let now = sdl3_ticks_ns();
        bot.play(&mut app);
        if lane && now - start > fake * 140_000_000 {
            let z = Zone::ALL[[1, 2, 1, 3, 2, 0][fake as usize % 6]];
            app.press(app.st.zones[z.index()][0], now);
            if fake % 7 == 3 {
                app.press(app.st.zones[z.index()][0], now + 21_000_000);
            }
            if fake % 9 == 5 {
                app.press(app.st.zones[1][0], now + 60_000_000);
                app.press(app.st.zones[0][0], now + 66_000_000);
            }
            fake += 1;
        }
        let done = if scene.contains("results") { app.play.as_ref().is_some_and(|p| p.finished().is_some()) } else { (now - start) as f64 / 1e9 > secs };
        if done {
            break;
        }
        step(&mut g, &mut app, None);
        std::thread::sleep(Duration::from_millis(3));
    }
    if scene == "pause" || scene == "loop-pause" {
        let k = app.st.pause[0];
        app.press(k, sdl3_ticks_ns());
    }
    if scene == "pass-results" {
        // Only the look of it: a real pass needs the whole song.
        app.play.as_mut().unwrap().goal = Some(taikowanko::ui::play::Goal { slot: 2, score: 0.951, first: true });
    }
    for _ in 0..3 {
        step(&mut g, &mut app, None);
    }
    if scene.contains("results") {
        // Let whatever happens once on this page happen.
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(20));
            step(&mut g, &mut app, None);
        }
    }
    step(&mut g, &mut app, Some(std::path::Path::new(out)));
    Ok(())
}

/// Plays through the real input path with human-like spread. Runs are marked as simulated.
struct Bot {
    next: usize,
    rng: Rng,
    sd: f64,
    miss: f64,
    pass: usize,
}

impl Bot {
    fn play(&mut self, app: &mut App) {
        let Some(p) = &app.play else { return };
        if !p.running() {
            return;
        }
        let now = sdl3_ticks_ns();
        let t = p.now(&app.engine, &app.st, now);
        let notes = &p.lane_chart().notes;
        if self.next > 0 && t < notes[0].time - 50.0 {
            (self.next, self.pass) = (0, self.pass + 1);
        }
        let mut hits = Vec::new();
        while let Some(n) = notes.get(self.next) {
            let gauss = (0..6).map(|_| self.rng.below(1000) as f64 / 1000.0).sum::<f64>() - 3.0;
            if n.time + gauss * self.sd * 0.2 > t {
                break;
            }
            if self.rng.below(1000) as f64 / 1000.0 >= self.miss {
                let h = if self.next % 2 == 0 { Hand::R } else { Hand::L };
                hits.push(match (n.kind, h) {
                    (Kind::Don, Hand::L) => Zone::LeftDon,
                    (Kind::Don, Hand::R) => Zone::RightDon,
                    (Kind::Ka, Hand::L) => Zone::LeftKa,
                    (Kind::Ka, Hand::R) => Zone::RightKa,
                });
            }
            self.next += 1;
        }
        for z in hits {
            app.press(app.st.zones[z.index()][0], now);
        }
    }
}
