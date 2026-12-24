//! The practice lane: loading, timing, judging, loops with speed changes, and drawing.

use super::{art, mascot};
use super::theme::*;
use crate::audio::{Engine, Pcm, RATE, Sound, decode, stretch};
use crate::chart::{Chart, Kind, SpanKind};
use crate::coach::{self, Hit, Insight, Summary};
use crate::drill;
use crate::judge::{Judge, Matching, NoteResult, Outcome, Press, Verdict, Zone};
use crate::library::Ref;
use crate::pattern::{self, Group, Hand, Subdiv, groups, sticking, tempo_fold};
use crate::runs::{Ladder, Round};
use crate::settings::{Overlays, Settings, Spacing};
use crate::simplify::{Colors, recolor};
use egui::*;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

/// osu! charts are timed slightly ahead of the audible attack. Measured across 64 songs of this
/// library, note times lead the detected onset by 26-27 ms for both MP3 and OGG, of which about
/// 5 ms is the detector. Music is shifted by this so that a calibrated player hits dead centre.
pub const CHART_LEAD_MS: f64 = 22.0;

#[derive(Clone, Debug)]
pub struct PlaySpec {
    pub title: String,
    pub subtitle: String,
    pub key: String,
    pub activity: String,
    pub stars: f64,
    pub chart: Chart,
    pub audio: Option<Ref>,
    pub offset_ms: f64,
    pub colors: Colors,
    pub any_zone: bool,
    pub speed: f64,
    pub section: Option<(f64, f64)>,
    /// 1 = once, 0 = until stopped.
    pub repeats: u32,
    pub lead_bars: u32,
    /// Raise the speed by `.1` after a clean pass until `.0` is reached; ease off after bad ones.
    pub ramp: Option<(f64, f64)>,
    pub demo: bool,
    pub parts: Vec<drill::Section>,
    /// Metronome during play, not only for the count-in.
    pub clicks: bool,
    /// Blocks whose content and tempo follow how the last one went.
    pub ladder: Option<Ladder>,
    pub aids: Aids,
}

/// Whose choice the visual aids are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Aids {
    #[default]
    Chosen,
    /// As chosen, plus a hand under every note: the exercise is about them.
    Hands,
    /// Nothing to lean on, for finding out what is remembered.
    Hidden,
}

impl PlaySpec {
    pub fn drill(title: &str, chart: Chart) -> PlaySpec {
        PlaySpec {
            title: title.into(),
            subtitle: format!("{:.0} BPM", chart.main_bpm()),
            key: format!("drill:{title}"),
            activity: "Drill".into(),
            stars: 0.0,
            chart,
            audio: None,
            offset_ms: 0.0,
            colors: Colors::Original,
            any_zone: false,
            speed: 1.0,
            section: None,
            repeats: 1,
            lead_bars: 1,
            ramp: None,
            demo: false,
            parts: vec![],
            clicks: true,
            ladder: None,
            aids: Aids::Chosen,
        }
    }
}

/// The last decoded song, by the file it came from.
pub type Cache = Arc<Mutex<Option<(std::path::PathBuf, Pcm)>>>;

struct Loaded {
    pcm: Option<Pcm>,
    /// Chart time at the first sample.
    origin: f64,
}

pub struct Report {
    pub summary: Summary,
    pub insights: Vec<Insight>,
    pub hits: Vec<Hit>,
    pub passes: Vec<(f64, f64)>,
    pub trouble: Option<(f64, f64)>,
    pub complete: bool,
    pub ladder: Option<Ladder>,
    /// Strokes on the half of the drum that was asked for, out of those struck.
    pub sides: (usize, usize),
    /// The loop was ended because it had stopped getting better.
    pub stuck: bool,
}

/// How a run compares with what the exercise asks for. Filled in by the app, which knows the history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub slot: usize,
    pub score: f64,
    pub first: bool,
}

/// Rounds of an open-ended loop without a clean one before it is called a day.
const STUCK_AFTER: u32 = 8;

/// Whether an "until clean" loop ends here, and if so whether for lack of progress. With a ramp, a
/// clean round only raises the speed; the ramp decides when the top is reached.
pub fn loop_over(ramp: bool, clean: bool, dry: u32) -> Option<bool> {
    if clean { (!ramp).then_some(false) } else { (dry >= STUCK_AFTER).then_some(true) }
}

enum Phase {
    Loading(Receiver<Result<Loaded, String>>),
    Running,
    Paused,
    Done(Box<Report>),
    Failed(String),
}

/// What the player asked for on this screen; the app acts on it.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Leave,
    Again,
    LoopTrouble(f64, f64),
    Continue,
}

pub struct Play {
    pub spec: PlaySpec,
    pub speed: f64,
    chart: Chart,
    groups: Vec<Group>,
    hands: Vec<Hand>,
    recovery: Vec<usize>,
    judge: Judge,
    phase: Phase,
    cache: Cache,
    origin: f64,
    end: f64,
    pass: u32,
    slow_streak: u32,
    all_hits: Vec<Hit>,
    passes: Vec<(f64, f64)>,
    strays: usize,
    doubles: usize,
    best_combo: usize,
    flash: [Option<u64>; 4],
    last: Option<(u64, usize, NoteResult)>,
    recent: Vec<(u64, f64)>,
    bursts: Vec<(u64, usize)>,
    streak_miss: u32,
    pub roll_hits: u32,
    demo_next: usize,
    started_at: i64,
    /// Which zones began each group, for exercises that ask for a lead hand.
    pub saved: bool,
    pcm: Option<Pcm>,
    pending_ask: Option<Ask>,
    pub simulated: bool,
    ladder: Option<Ladder>,
    sides: (usize, usize),
    dry: u32,
    stuck: bool,
    pub restarts: u32,
    /// When the result page first appeared, for things that happen once on it.
    shown: Option<f64>,
    pub goal: Option<Goal>,
    /// A sentence only the app can write, such as how this compares with last time.
    pub remark: Option<String>,
}

/// The hand under each note: the usual suggestion, or whatever the exercise prescribes.
pub fn hands_for(chart: &Chart, gs: &[Group], parts: &[drill::Section], st: &Settings) -> Vec<Hand> {
    let mut hands = sticking(chart, gs, st.sticking, st.dominant);
    for part in parts {
        let Some(lead) = part.lead else { continue };
        let mut from = 0;
        let r = chart.note_range(part.start, part.end);
        for i in r.clone() {
            // Begin again with the asked-for hand after a real pause, otherwise keep taking turns.
            if i == r.start || chart.notes[i].time - chart.notes[i - 1].time > chart.timing_at(chart.notes[i].time).beat_len * 1.25 {
                from = i;
            }
            hands[i] = if (i - from) % 2 == 0 { lead } else { lead.flip() };
        }
    }
    hands
}

fn load(spec: &PlaySpec, speed: f64, keep_pitch: bool, range: (f64, f64), cache: Cache) -> Result<Loaded, String> {
    let Some(r) = &spec.audio else { return Ok(Loaded { pcm: None, origin: 0.0 }) };
    let shift = CHART_LEAD_MS + spec.offset_ms;
    let path = r.local_path().map_err(|e| format!("{e:#}"))?;
    let have = cache.lock().unwrap().as_ref().filter(|c| c.0 == path).map(|c| c.1.clone());
    let full = match have {
        Some(p) => p,
        None => {
            let p = decode(&path).map_err(|e| format!("{e:#}"))?;
            *cache.lock().unwrap() = Some((path, p.clone()));
            p
        }
    };
    // Cut to what is needed first, so slowing a short loop takes well under a second.
    let to = |ms: f64| ((ms.max(0.0) * RATE as f64 / 1000.0) as usize).min(full.frames());
    let (a, b) = (to(range.0 + shift), to(range.1 + shift));
    let whole = a == 0 && b >= full.frames();
    let cut = if whole { full } else { Pcm { data: Arc::new(full.data[a * 2..b.max(a) * 2].to_vec()) } };
    let origin = a as f64 * 1000.0 / RATE as f64 - shift;
    Ok(Loaded { pcm: Some(stretch(&cut, speed, keep_pitch)), origin })
}

impl Play {
    pub fn new(spec: PlaySpec, st: &Settings, cache: Cache) -> Play {
        let mut chart = match spec.section {
            Some((a, b)) => spec.chart.section(a, b),
            None => spec.chart.clone(),
        };
        // Colours are simplified on the whole chart first so phrases do not depend on the cut.
        if spec.colors != Colors::Original {
            let mut whole = spec.chart.clone();
            recolor(&mut whole, spec.colors);
            chart = match spec.section {
                Some((a, b)) => whole.section(a, b),
                None => whole,
            };
        }
        let gs = groups(&chart);
        let hands = hands_for(&chart, &gs, &spec.parts, st);
        let recovery = recovery_points(&chart, &gs);
        let end = match spec.section {
            Some((_, b)) => b.max(chart.last_time() + 200.0),
            None => chart.last_time() + 900.0 * spec.speed,
        };
        let mut judge = Judge::new(chart.notes.clone(), st.hit_windows(chart.od), Matching::Nearest);
        judge.any_zone = spec.any_zone;
        let speed = spec.speed;
        let mut p = Play {
            speed,
            chart,
            groups: gs,
            hands,
            recovery,
            judge,
            phase: Phase::Paused,
            cache,
            origin: 0.0,
            end,
            pass: 0,
            slow_streak: 0,
            all_hits: vec![],
            passes: vec![],
            strays: 0,
            doubles: 0,
            best_combo: 0,
            flash: [None; 4],
            last: None,
            recent: vec![],
            bursts: vec![],
            streak_miss: 0,
            roll_hits: 0,
            demo_next: 0,
            started_at: crate::training::now(),
            saved: false,
            pcm: None,
            pending_ask: None,
            simulated: false,
            ladder: spec.ladder.clone(),
            sides: (0, 0),
            dry: 0,
            stuck: false,
            restarts: 0,
            shown: None,
            goal: None,
            remark: None,
            spec,
        };
        p.request_audio(st);
        p
    }

    fn start_time(&self) -> f64 {
        let first = self.chart.first_time();
        match self.spec.section {
            Some((a, _)) => {
                let tp = self.chart.timing_at(a);
                a - self.spec.lead_bars.max(1) as f64 * tp.beat_len * tp.meter as f64
            }
            None if self.spec.audio.is_none() => {
                let tp = self.chart.timing_at(first);
                first.min(0.0) - tp.beat_len * tp.meter as f64
            }
            // Keep a little of the intro, but do not sit through a long one.
            None => first - 3500.0 * self.speed.max(0.7),
        }
    }

    fn request_audio(&mut self, st: &Settings) {
        let (tx, rx) = channel();
        let (spec, speed, keep, cache) = (self.spec.clone(), self.speed, st.keep_pitch, self.cache.clone());
        let range = (self.start_time() - 200.0, self.end + 1500.0);
        std::thread::spawn(move || {
            let _ = tx.send(load(&spec, speed, keep, range, cache));
        });
        self.phase = Phase::Loading(rx);
    }

    fn begin(&mut self, engine: &mut Engine, st: &Settings) {
        let any = self.judge.any_zone;
        self.judge = Judge::new(self.chart.notes.clone(), st.hit_windows(self.chart.od), Matching::Nearest);
        // Windows are defined in real time; the chart clock runs slower during slow practice.
        self.judge.windows.great *= self.speed;
        self.judge.windows.ok *= self.speed;
        self.judge.windows.miss *= self.speed;
        self.judge.speed = self.speed;
        self.judge.spans = self.chart.spans.iter().map(|s| (s.start, s.end)).collect();
        self.judge.any_zone = any;
        (self.demo_next, self.streak_miss, self.last) = (0, 0, None);
        self.recent.clear();
        self.bursts.clear();
        let from = self.start_time();
        let mut cues: Vec<(f64, Sound, f32)> = Vec::new();
        let tick = st.tick_volume;
        let start_beat = self.spec.section.map(|s| s.0).unwrap_or_else(|| self.chart.first_time().min(0.0));
        if self.spec.section.is_some() || self.spec.audio.is_none() {
            let tp = self.chart.timing_at(start_beat);
            for k in 1..=tp.meter {
                cues.push((start_beat - k as f64 * tp.beat_len, if k == tp.meter { Sound::Tick } else { Sound::Tock }, tick));
            }
        }
        if self.spec.clicks {
            for m in self.chart.measures(self.end) {
                let tp = self.chart.timing_at(m);
                for b in 0..tp.meter {
                    let t = m + b as f64 * tp.beat_len;
                    if t >= start_beat - 1.0 && t < self.end - 1.0 {
                        cues.push((t, if b == 0 { Sound::Tick } else { Sound::Tock }, tick));
                    }
                }
            }
        }
        if self.spec.demo {
            cues.extend(self.chart.notes.iter().map(|n| (n.time, sound(n.kind, n.big), st.hit_volume)));
        }
        let cues: Vec<_> = cues.into_iter().map(|c| (c.0 - self.origin, c.1, c.2)).collect();
        engine.set_volume(st.music_volume);
        engine.wake();
        if !engine.is_awake() {
            // Song position comes from the sound card, so without one nothing would ever move.
            self.phase = Phase::Failed(format!("No sound device is available{}. Check your audio output and try again.", engine.error.as_ref().map(|e| format!(" ({e})")).unwrap_or_default()));
            return;
        }
        engine.play(self.pcm.clone(), self.speed, from - self.origin, &cues, 1.0);
        self.phase = Phase::Running;
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running)
    }
    pub fn loading(&self) -> bool {
        matches!(self.phase, Phase::Loading(_))
    }
    pub fn finished(&self) -> Option<&Report> {
        if let Phase::Done(r) = &self.phase { Some(r) } else { None }
    }
    pub fn lane_chart(&self) -> &Chart {
        &self.chart
    }

    /// Chart time that the player is hearing at a given moment.
    pub fn now(&self, engine: &Engine, st: &Settings, ts: u64) -> f64 {
        self.heard(engine, st, ts)
    }

    fn heard(&self, engine: &Engine, st: &Settings, ts: u64) -> f64 {
        engine.position_at(ts) + self.origin - st.audio_offset * self.speed
    }

    pub fn pause_toggle(&mut self, engine: &mut Engine) {
        match self.phase {
            Phase::Running => {
                engine.pause(true);
                self.phase = Phase::Paused;
            }
            Phase::Paused => {
                engine.pause(false);
                self.phase = Phase::Running;
            }
            Phase::Done(_) | Phase::Failed(_) => self.pending_ask = Some(Ask::Leave),
            Phase::Loading(_) => self.pending_ask = Some(Ask::Leave),
        }
    }

    pub fn restart(&mut self, engine: &mut Engine, st: &Settings) {
        engine.stop();
        (self.pass, self.slow_streak) = (0, 0);
        self.all_hits.clear();
        self.passes.clear();
        (self.strays, self.doubles, self.best_combo, self.roll_hits) = (0, 0, 0, 0);
        self.saved = false;
        self.restarts += 1;
        (self.sides, self.dry, self.stuck, self.shown, self.goal, self.remark) = ((0, 0), 0, false, None, None, None);
        if self.spec.ladder.is_some() {
            self.ladder = self.spec.ladder.clone();
            self.next_block(st);
        }
        self.started_at = crate::training::now();
        self.request_audio(st);
    }

    /// A drum hit, delivered the moment the event arrives rather than on the next frame.
    pub fn press(&mut self, zone: Zone, ts: u64, engine: &mut Engine, st: &Settings) {
        if !self.running() || self.spec.demo {
            return;
        }
        self.flash[zone.index()] = Some(ts);
        let t = self.heard(engine, st, ts);
        let out = self.judge.press(Press { time: t, zone });
        self.note_misses(ts);
        let mut big = false;
        match out {
            Outcome::Note(i, r) => {
                big = self.chart.notes[i].big && r.verdict.good();
                self.last = Some((ts, i, r));
                if let Some(d) = r.delta {
                    self.recent.push((ts, d / self.speed));
                    if self.recent.len() > 24 {
                        self.recent.remove(0);
                    }
                }
                if r.verdict.good() {
                    self.streak_miss = 0;
                    self.bursts.push((ts, i));
                } else if !(r.verdict == Verdict::BadTiming && r.delta.is_some_and(|d| d > 0.0)) {
                    // Very late strikes were already counted when their note expired.
                    self.streak_miss += 1;
                }
            }
            Outcome::Roll => self.roll_hits += 1,
            Outcome::StrongBonus(_) | Outcome::Stray => {}
        }
        engine.hit(sound(zone.kind(), big), st.hit_volume);
    }

    /// Misses count towards the streak whether a frame or a strike revealed them.
    fn note_misses(&mut self, now: u64) {
        for i in self.judge.take_missed() {
            if let Some(r) = self.judge.results[i] {
                self.last = Some((now, i, r));
            }
            self.streak_miss += 1;
        }
    }

    pub fn update(&mut self, engine: &mut Engine, st: &Settings, now: u64) {
        if let Phase::Loading(rx) = &self.phase {
            match rx.try_recv() {
                Ok(Ok(l)) => {
                    (self.pcm, self.origin) = (l.pcm, l.origin);
                    self.begin(engine, st);
                }
                Ok(Err(e)) => self.phase = Phase::Failed(e),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.phase = Phase::Failed("Audio could not be prepared.".into()),
                Err(_) => {}
            }
        }
        if !self.running() {
            return;
        }
        let t = self.heard(engine, st, now);
        if self.spec.demo {
            while self.demo_next < self.chart.notes.len() && self.chart.notes[self.demo_next].time <= t {
                let i = self.demo_next;
                let (n, h) = (self.chart.notes[i], self.hands[i]);
                let zone = match (n.kind, h) {
                    (Kind::Don, Hand::L) => Zone::LeftDon,
                    (Kind::Don, Hand::R) => Zone::RightDon,
                    (Kind::Ka, Hand::L) => Zone::LeftKa,
                    (Kind::Ka, Hand::R) => Zone::RightKa,
                };
                self.flash[zone.index()] = Some(now);
                self.judge.results[i] = Some(NoteResult { verdict: Verdict::Great, delta: Some(0.0), zone: Some(zone), strong: false });
                self.bursts.push((now, i));
                self.demo_next += 1;
            }
        } else {
            self.judge.advance(t);
            self.note_misses(now);
            if st.fail_after > 0 && self.streak_miss >= st.fail_after {
                engine.stop();
                self.finish(st, false);
                return;
            }
        }
        if t > self.end {
            self.finish_pass(engine, st);
        }
    }

    /// Lay out the block the ladder wants next.
    fn next_block(&mut self, st: &Settings) {
        let Some(l) = &self.ladder else { return };
        self.chart = l.chart();
        self.groups = groups(&self.chart);
        self.hands = hands_for(&self.chart, &self.groups, &[], st);
        self.recovery = recovery_points(&self.chart, &self.groups);
        self.end = self.chart.last_time() + 900.0;
    }

    fn finish_pass(&mut self, engine: &mut Engine, st: &Settings) {
        let from = self.all_hits.len();
        self.collect(true);
        self.pass += 1;
        if let Some(l) = self.ladder.as_mut().filter(|_| !self.spec.demo) {
            l.record(Round::of(l.bpm, &self.all_hits[from..], l.unseen));
            if l.done {
                return self.finish(st, true);
            }
            self.next_block(st);
            return self.begin(engine, st);
        }
        let acc = self.passes.last().map(|p| p.1).unwrap_or(1.0);
        let mut again = self.spec.repeats == 0 || self.pass < self.spec.repeats;
        if self.spec.demo {
            if again { self.begin(engine, st) } else { self.pending_ask = Some(Ask::Leave) }
            return;
        }
        if self.spec.repeats == 0 {
            self.dry = if acc >= 0.9 { 0 } else { self.dry + 1 };
            if let Some(stuck) = loop_over(self.spec.ramp.is_some(), acc >= 0.9, self.dry) {
                self.stuck = stuck;
                return self.finish(st, true);
            }
        }
        // A fixed number of passes is a promise about time; the ramp works inside it.
        if let Some((target, step)) = self.spec.ramp.filter(|_| again) {
            let at_target = self.speed >= target - 0.001;
            if acc >= 0.9 {
                self.slow_streak = 0;
                if at_target {
                    // Clean at full speed is what an open-ended loop is for. A fixed number of
                    // rounds is played to the end.
                    again = self.spec.repeats != 0;
                } else if !at_target {
                    self.speed = ((self.speed + step) * 100.0).round() / 100.0;
                    self.speed = self.speed.min(target);
                    return self.next_pass(engine, st);
                }
            } else if acc < 0.65 {
                self.slow_streak += 1;
                if self.slow_streak >= 2 && self.speed > 0.5 {
                    self.slow_streak = 0;
                    self.speed = (((self.speed - step) * 100.0).round() / 100.0).max(0.5);
                    return self.next_pass(engine, st);
                }
            }
            if self.pass >= 40 && self.spec.repeats == 0 {
                again = false;
            }
        }
        if again { self.begin(engine, st) } else { self.finish(st, true) }
    }

    fn next_pass(&mut self, engine: &mut Engine, st: &Settings) {
        engine.stop();
        self.request_audio(st);
    }

    /// Move the current pass's results into the session totals. A pass that was cut short still
    /// contributes its hits, but is not shown as a round.
    fn collect(&mut self, whole: bool) {
        if self.spec.demo {
            return;
        }
        let h = coach::hits(&self.chart, &self.judge, self.speed);
        if h.is_empty() {
            return;
        }
        let s = coach::summarize(&h, &self.judge);
        for (r, hand) in self.judge.results.iter().zip(&self.hands) {
            if let Some(z) = r.and_then(|r| r.zone) {
                self.sides = (self.sides.0 + (z.side() == *hand) as usize, self.sides.1 + 1);
            }
        }
        if whole {
            self.passes.push((self.speed, s.accuracy));
        }
        self.strays += s.strays;
        self.doubles += s.suspect_double;
        self.best_combo = self.best_combo.max(s.max_combo);
        self.all_hits.extend(h);
        self.judge.results.fill(None);
    }

    pub fn finish(&mut self, _st: &Settings, complete: bool) {
        self.collect(false);
        let mut sum = coach::summarize(&self.all_hits, &self.judge);
        (sum.strays, sum.suspect_double, sum.max_combo) = (self.strays, self.doubles, self.best_combo);
        let r = Report {
            insights: coach::insights(&self.all_hits),
            trouble: trouble_spot(&self.chart, &self.all_hits),
            summary: sum,
            hits: std::mem::take(&mut self.all_hits),
            passes: std::mem::take(&mut self.passes),
            complete,
            ladder: self.ladder.clone(),
            sides: self.sides,
            stuck: self.stuck,
        };
        self.phase = Phase::Done(Box::new(r));
    }

    /// Stop early; keeps what was played if there is enough of it to mean something.
    pub fn stop(&mut self, engine: &mut Engine, st: &Settings) -> bool {
        engine.stop();
        let judged = self.all_hits.len() + self.judge.results.iter().flatten().count();
        if self.spec.demo || judged < 20 || matches!(self.phase, Phase::Done(_)) {
            return false;
        }
        self.finish(st, false);
        true
    }

    pub fn started_at(&self) -> i64 {
        self.started_at
    }

    pub fn ask(&mut self) -> Option<Ask> {
        self.pending_ask.take()
    }

    // ---- drawing -------------------------------------------------------------------------

    pub fn ui(&mut self, ui: &mut Ui, st: &mut Settings, engine: &mut Engine, now: u64, sprite: &dyn Fn(&str) -> Option<TextureHandle>, next: Option<&str>) {
        let full = ui.max_rect();
        let live = !matches!(self.phase, Phase::Done(_) | Phase::Failed(_));
        let dark = if live { st.background } else { 0.0 };
        ui.painter().rect_filled(full, 0.0, PAPER.lerp_to_gamma(Color32::from_rgb(0x14, 0x15, 0x2A), dark));
        // Text on the surround follows its brightness.
        let (ink, faint) = if dark > 0.4 { (PAPER, SHADE) } else { (INK, MUTED) };
        match &self.phase {
            Phase::Done(_) => return self.results_ui(ui, st, sprite, next),
            Phase::Failed(e) => {
                let e = e.clone();
                ui.vertical_centered(|ui| {
                    ui.add_space(full.height() * 0.3);
                    ui.label(heading("This song could not be prepared"));
                    ui.label(e);
                    ui.add_space(12.0);
                    if button(ui, "Back", Btn::Primary).clicked() {
                        self.pending_ask = Some(Ask::Leave);
                    }
                });
                return;
            }
            _ => {}
        }
        let paused = matches!(self.phase, Phase::Paused);
        let t = if self.loading() { self.start_time() } else { self.heard(engine, st, now) + st.visual_offset * self.speed };
        let ov = self.overlays(st);

        // Header
        let head = Rect::from_min_size(full.min, vec2(full.width(), 58.0));
        let p = ui.painter().clone();
        p.rect_filled(head, 0.0, INDIGO);
        let title_w = head.width() - 330.0;
        let clip = p.with_clip_rect(Rect::from_min_size(head.min, vec2(title_w, head.height())));
        clip.text(head.left_top() + vec2(20.0, 9.0), Align2::LEFT_TOP, &self.spec.title, bold(18.0), PAPER);
        clip.text(head.left_top() + vec2(20.0, 34.0), Align2::LEFT_TOP, &self.spec.subtitle, body(13.0), SHADE);
        let mut info = format!("{:.0}%", self.speed * 100.0);
        if let Some(l) = &self.ladder {
            info = format!("{:.0} BPM", l.bpm);
        } else if self.spec.repeats != 1 || self.spec.ramp.is_some() {
            info = format!("pass {}   speed {info}", self.pass + 1);
        } else {
            info = format!("speed {info}");
        }
        if self.spec.demo {
            info = format!("watching   {info}");
        }
        p.text(head.right_top() + vec2(-20.0, 10.0), Align2::RIGHT_TOP, info, px(16.0), PAPER);
        let key = st.pause.first().map(|b| b.label()).unwrap_or_default();
        p.text(head.right_top() + vec2(-20.0, 34.0), Align2::RIGHT_TOP, format!("{key}: pause"), body(13.0), SHADE);
        let (a, b) = (self.start_time(), self.end);
        let prog = ((t - a) / (b - a)).clamp(0.0, 1.0) as f32;
        p.rect_filled(Rect::from_min_size(pos2(head.left(), head.bottom() - 4.0), vec2(head.width(), 4.0)), 0.0, NIGHT);
        p.rect_filled(Rect::from_min_size(pos2(head.left(), head.bottom() - 4.0), vec2(head.width() * prog, 4.0)), 0.0, GOLD);

        // Lane
        let lane_h = st.lane_height.min(full.height() * 0.34);
        let top = full.top() + 58.0 + (full.height() - 58.0) * 0.20;
        let lane = Rect::from_min_size(pos2(full.left(), top), vec2(full.width(), lane_h));
        let results = self.judge.results.clone();
        let view = LaneView {
            chart: &self.chart,
            groups: &self.groups,
            hands: &self.hands,
            recovery: &self.recovery,
            results: Some(&results),
            now: t,
            speed: self.speed,
            overlays: ov,
            effects: if st.hit_effects && !st.reduced_motion { &self.bursts } else { &[] },
            tick: now,
            slipped: self.streak_miss >= 2,
        };
        draw_lane(&p, lane, st, &view);
        self.bursts.retain(|b| now.saturating_sub(b.0) < 260_000_000);

        // Exercise part title
        let between = self.ladder.as_ref().filter(|_| t < self.chart.first_time()).map(|l| l.status());
        let part = self.spec.parts.iter().find(|s| t < s.end).map(|s| (s.label.clone(), s.tip.clone()));
        if let Some((title, tip)) = between.or(part) {
            let y = full.top() + 58.0 + (top - full.top() - 58.0) * 0.36;
            p.text(pos2(full.center().x, y - 14.0), Align2::CENTER_CENTER, title, px(26.0), ink);
            p.text(pos2(full.center().x, y + 16.0), Align2::CENTER_CENTER, tip, body(16.0), faint);
        } else if ov.preview {
            self.preview(&p, Rect::from_min_max(pos2(full.left(), head.bottom()), pos2(full.right(), lane.top() - 24.0)), t);
        }

        // Judgment and timing meter under the target
        let tx = target_x(lane, st);
        let mut y = lane.bottom() + 18.0;
        if ov.sticking || ov.syllables {
            y += 26.0;
        }
        if st.show_judgment && !self.spec.demo {
            if let Some((ts, _, r)) = &self.last {
                let age = now.saturating_sub(*ts) as f32 / 1e6;
                if age < 700.0 {
                    let (s, col) = verdict_text(r, self.speed);
                    p.text(pos2(tx, y), Align2::CENTER_TOP, s, bold(17.0), col.gamma_multiply(1.0 - (age / 700.0).powi(3)));
                }
            }
        }
        if st.show_timing && !self.spec.demo && !st.clean {
            let r = Rect::from_center_size(pos2(tx.max(full.left() + 130.0), y + 44.0), vec2(200.0, 14.0));
            timing_meter(&p, r, &self.recent, now, self.judge.windows.great / self.speed, self.judge.windows.ok / self.speed);
        }
        let below = lane.bottom() + 112.0;
        if ov.notation {
            let r = Rect::from_min_size(pos2(full.left() + full.width() * 0.30, lane.bottom() + 46.0), vec2(full.width() * 0.44, 80.0));
            notation(&p, r, &self.chart, t);
        }

        // The physical drum, mirrored on screen
        let dr = ((full.bottom() - below) * 0.36).clamp(46.0, 120.0);
        let dc = pos2(full.center().x, full.bottom() - dr * 1.25 - 8.0);
        let lit: [f32; 4] = std::array::from_fn(|i| self.flash[i].map(|f| 1.0 - (now.saturating_sub(f) as f32 / 1.6e8).min(1.0)).unwrap_or(0.0));
        if !st.clean {
            art::drum(&p, dc, dr, lit, true);
        }

        // Wanko keeps the beat in the corner, small and out of the reading path.
        if st.mascot && !st.clean {
            let tp = self.chart.timing_at(t);
            let beat = (t - tp.time) / tp.beat_len;
            let hit = beat.rem_euclid(1.0) < 0.3 && !st.reduced_motion && self.running();
            // He keeps time and nothing else: a face that changes with mistakes pulls the eyes off the lane.
            let name = if !self.running() { "neutral" } else if !hit { "drum_ready" } else if (beat.floor() as i64).rem_euclid(2) == 0 { "drum_r" } else { "drum_l" };
            let k = ((full.bottom() - below) / 92.0).clamp(0.6, 1.5);
            mascot::paint(&p, Rect::from_min_size(pos2(full.right() - 100.0 * k - 16.0, full.bottom() - 92.0 * k - 6.0), mascot::SIZE * k), name, sprite);
        }
        if !st.clean && !self.spec.demo && full.bottom() - below > 62.0 {
            let good = self.judge.accuracy();
            p.text(pos2(full.left() + 22.0, full.bottom() - 52.0), Align2::LEFT_BOTTOM, format!("{:.1}%", good * 100.0), bold(24.0), ink);
            p.text(pos2(full.left() + 22.0, full.bottom() - 30.0), Align2::LEFT_BOTTOM, format!("{} in a row", self.judge.combo()), body(14.0), faint);
        }
        if self.loading() {
            let r = Rect::from_center_size(lane.center(), vec2(360.0, 44.0));
            p.rect(r, 0.0, CARD, Stroke::new(2.0, INDIGO), StrokeKind::Outside);
            let m = if (self.speed - 1.0).abs() > 0.001 { "Preparing the slower version…" } else { "Loading the song…" };
            p.text(r.center(), Align2::CENTER_CENTER, m, body(16.0), INK);
        }
        if paused {
            self.pause_ui(ui, st, engine);
        }
    }

    /// The visual aids in force here.
    pub fn overlays(&self, st: &Settings) -> Overlays {
        let ov = st.overlays_now();
        match self.spec.aids {
            Aids::Chosen => ov,
            Aids::Hands => Overlays { sticking: true, ..ov },
            Aids::Hidden => Overlays { beats: ov.beats, measures: ov.measures, ..Overlays::NONE },
        }
    }

    fn preview(&self, p: &Painter, area: Rect, t: f64) {
        let next = self.groups.iter().find(|g| g.len >= 2 && self.chart.notes[g.start].time > t + 30.0);
        let Some(g) = next else { return };
        let wait = (self.chart.notes[g.start].time - t) / self.speed;
        if wait > 6000.0 {
            return;
        }
        let n = g.len.min(9);
        let d = 34.0;
        let w = 34.0 * 0.95 * n as f32 + 130.0;
        let r = Rect::from_center_size(pos2(area.center().x, area.center().y), vec2(w.max(230.0), 62.0));
        p.rect(r, 0.0, CARD, Stroke::new(1.5, INDIGO.gamma_multiply(0.6)), StrokeKind::Inside);
        p.text(r.left_center() + vec2(12.0, -10.0), Align2::LEFT_CENTER, "Next", px(16.0), INDIGO);
        let label = if g.is_burst() { format!("burst of {}", g.len) } else { format!("group of {}", g.len) };
        p.text(r.left_center() + vec2(12.0, 11.0), Align2::LEFT_CENTER, label, body(12.5), MUTED);
        for k in (0..n).rev() {
            let c = pos2(r.left() + 118.0 + k as f32 * d * 0.95, r.center().y - 5.0);
            note(p, c, d / 2.0, self.chart.notes[g.start + k].kind, 1.0);
            p.text(c + vec2(0.0, 26.0), Align2::CENTER_CENTER, self.hands[g.start + k].letter(), bold(12.0), INK);
        }
        let f = 1.0 - (wait / 6000.0).clamp(0.0, 1.0) as f32;
        p.rect_filled(Rect::from_min_size(r.left_bottom() - vec2(0.0, 3.0), vec2(r.width() * f, 3.0)), 0.0, GOLD);
    }

    fn pause_ui(&mut self, ui: &mut Ui, st: &mut Settings, engine: &mut Engine) {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, NIGHT.gamma_multiply(0.55));
        let r = Rect::from_center_size(full.center(), vec2(620.0f32.min(full.width() - 40.0), 500.0f32.min(full.height() - 40.0)));
        let mut ch = ui.new_child(UiBuilder::new().max_rect(r));
        panel(&mut ch, "Paused", |ui| {
            ScrollArea::vertical().max_height(r.height() - 60.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, "Resume", Btn::Primary).clicked() {
                        self.pause_toggle(engine);
                    }
                    if button(ui, "Restart", Btn::Plain).clicked() {
                        self.restart(engine, st);
                    }
                    if button(ui, "Stop and review", Btn::Plain).clicked() && !self.stop(engine, st) {
                        self.pending_ask = Some(Ask::Leave);
                    }
                    if button(ui, "Leave", Btn::Quiet).clicked() {
                        engine.stop();
                        self.pending_ask = Some(Ask::Leave);
                    }
                });
                ui.add_space(6.0);
                if self.spec.ladder.is_some() || self.spec.aids != Aids::Chosen {
                    ui.label(small("Tempo and notes are part of this drill, so they stay as they are."));
                    lane_settings(ui, st);
                    return;
                }
                ui.label(strong("Playback speed"));
                let mut sp = self.speed;
                if choice(ui, &mut sp, &[(0.5, "50%"), (0.6, "60%"), (0.7, "70%"), (0.75, "75%"), (0.8, "80%"), (0.9, "90%"), (1.0, "100%")]) {
                    self.speed = sp;
                    self.restart(engine, st);
                }
                if let Some((a, b)) = self.spec.section {
                    self.loop_ui(ui, st, engine, a, b);
                }
                ui.label(strong("Notes"));
                let mut c = self.spec.colors;
                let opts: Vec<(Colors, &str)> = Colors::ALL.iter().map(|c| (*c, c.label())).collect();
                if choice(ui, &mut c, &opts) {
                    let mut spec = self.spec.clone();
                    (spec.colors, spec.speed) = (c, self.speed);
                    engine.stop();
                    let sim = self.simulated;
                    *self = Play::new(spec, st, self.cache.clone());
                    self.simulated = sim;
                }
                ui.label(small(self.spec.colors.help()));
                lane_settings(ui, st);
                overlay_settings(ui, st);
            });
        });
    }

    /// Loop edges move by whole bars; everything restarts with the new shape.
    fn loop_ui(&mut self, ui: &mut Ui, st: &Settings, engine: &mut Engine, a: f64, b: f64) {
        let mut spec = self.spec.clone();
        ui.label(strong(format!("Loop  {}–{}", crate::analyze::clock(a), crate::analyze::clock(b))));
        let c = &self.spec.chart;
        let (first, last) = (c.measure_at(c.first_time()).0, c.last_time());
        let (before, after) = (c.measure_at(a - 5.0).0, c.measure_at(b + 5.0).1);
        let (inner_a, inner_b) = (c.measure_at(a + 5.0).1, c.measure_at(b - 5.0).0);
        ui.horizontal_wrapped(|ui| {
            for (label, on, x, y) in [
                ("start earlier", before >= first - 1.0, before, b),
                ("start later", inner_a < b - 1.0, inner_a, b),
                ("end earlier", inner_b > a + 1.0, a, inner_b),
                ("end later", b < last, a, after),
            ] {
                if ui.add_enabled(on, Button::new(label)).clicked() {
                    spec.section = Some((x, y));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Rounds");
            choice(ui, &mut spec.repeats, &[(4, "4"), (8, "8"), (16, "16"), (0, "until clean")]);
            ui.label("Lead-in");
            choice(ui, &mut spec.lead_bars, &[(1, "1 bar"), (2, "2 bars"), (4, "4 bars")]);
        });
        let mut ramp = spec.ramp.is_some();
        if ui.checkbox(&mut ramp, "Speed up after clean rounds").changed() {
            spec.ramp = ramp.then_some((1.0, 0.05));
        }
        if spec.section != self.spec.section || spec.repeats != self.spec.repeats || spec.lead_bars != self.spec.lead_bars || spec.ramp != self.spec.ramp {
            spec.speed = self.speed;
            engine.stop();
            let sim = self.simulated;
            *self = Play::new(spec, st, self.cache.clone());
            self.simulated = sim;
        }
    }

    fn results_ui(&mut self, ui: &mut Ui, st: &Settings, sprite: &dyn Fn(&str) -> Option<TextureHandle>, next: Option<&str>) {
        let Phase::Done(rep) = &self.phase else { return };
        let mut ask = None;
        let time = ui.input(|i| i.time);
        let since = time - *self.shown.get_or_insert(time);
        let react = mascot::reaction(self.goal.is_some_and(|g| g.first), &rep.hits, rep.summary.accuracy);
        let s = &rep.summary;
        let full = ui.max_rect();
        let mut ui = ui.new_child(UiBuilder::new().max_rect(full.shrink2(vec2(((full.width() - 1120.0) / 2.0).max(22.0), 18.0))));
        ScrollArea::vertical().show(&mut ui, |ui| {
            ui.label(heading(&self.spec.title));
            ui.label(small(format!("{}{}", self.spec.subtitle, if rep.complete { "" } else { "  (stopped early)" })));
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                let w = ui.available_width();
                ui.vertical(|ui| {
                    ui.set_width(w * 0.60);
                    if let Some(l) = &rep.ladder {
                        panel(ui, "Your runs", |ui| {
                            ui.label(RichText::new(l.verdict()).font(body(16.0)));
                            blocks(ui, l);
                        });
                        ui.add_space(8.0);
                    }
                    panel(ui, "What happened", |ui| {
                        if let Some(t) = &self.remark {
                            ui.label(RichText::new(t).font(body(16.0)));
                        }
                        if rep.stuck {
                            ui.label(format!("{STUCK_AFTER} rounds without a clean one, so this stopped by itself. It is usually easier after a break, or tomorrow."));
                        }
                        if self.spec.aids == Aids::Hands && rep.sides.1 > 0 {
                            ui.label(format!("{} of {} strokes landed on the side shown.", rep.sides.0, rep.sides.1));
                        }
                        if rep.insights.is_empty() && self.remark.is_none() && !rep.stuck {
                            ui.label(match s.notes {
                                n if n < 20 => "Too short to say anything reliable about your playing.".to_string(),
                                _ if s.accuracy > 0.95 => "Clean run. Nothing stood out as a weakness, so make it a little harder.".to_string(),
                                _ => "Mistakes were spread out with no clear pattern. More runs will tell more than this one.".to_string(),
                            });
                        }
                        // Next to the runs themselves, one observation is enough.
                        for i in rep.insights.iter().take(if rep.ladder.is_some() { 1 } else { 4 }) {
                            insight_row(ui, i);
                        }
                        if s.suspect_double >= 4 {
                            ui.label(small(format!("{} extra inputs arrived within 35 ms of a real hit. That looks like the drum rather than you. See the Controller page.", s.suspect_double)));
                        }
                        for part in self.spec.parts.iter().filter(|_| self.spec.aids != Aids::Hands) {
                            let h: Vec<Hit> = rep.hits.iter().filter(|h| h.time >= part.start - 1.0 && h.time < part.end).cloned().collect();
                            part_row(ui, part, &h);
                        }
                    });
                    if rep.passes.len() > 1 && rep.ladder.is_none() {
                        panel(ui, "Loop passes", |ui| passes_chart(ui, &rep.passes));
                    }
                });
                ui.vertical(|ui| {
                    panel(ui, "Result", |ui| {
                        if let Some(t) = mascot::says(&react) {
                            mascot::bubble(ui, st, &t);
                        }
                        ui.horizontal(|ui| {
                            let k = if ui.available_width() > 330.0 { 1.5 } else { 1.0 };
                            mascot::react(ui, st, sprite, &react, since, k);
                            ui.vertical(|ui| {
                                ui.add(Label::new(RichText::new(format!("{:.1}%", s.accuracy * 100.0)).font(bold(38.0)).color(INK)).extend());
                                ui.label(format!("{:.0}% of notes hit", s.hit_rate() * 100.0)).on_hover_text("Struck in time and in the right colour. The large figure also weighs how close each hit was.");
                                ui.label(small(format!("best run: {} notes", s.max_combo)));
                            });
                        });
                        if let Some(g) = &self.goal {
                            goal_row(ui, g, since, st, sprite);
                        }
                        verdict_bar(ui, s);
                        if s.great + s.ok > 4 {
                            ui.add_space(4.0);
                            ui.label(strong("Timing"));
                            histogram(ui, &rep.hits, 110.0);
                            let side = if s.mean.abs() < 4.0 { "centred".into() } else if s.mean > 0.0 { format!("{:.0} ms late", s.mean) } else { format!("{:.0} ms early", -s.mean) };
                            ui.label(small(format!("average {side}, spread {:.0} ms", s.sd)));
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(label) = next {
                            let b = button(ui, label, Btn::Primary);
                            focus_first(ui, &b);
                            if b.clicked() {
                                ask = Some(Ask::Continue);
                            }
                        }
                        let b = button(ui, "Play again", if next.is_some() { Btn::Plain } else { Btn::Primary });
                        if next.is_none() {
                            focus_first(ui, &b);
                        }
                        if b.clicked() {
                            ask = Some(Ask::Again);
                        }
                        if let Some((a, b)) = rep.trouble.filter(|_| self.spec.parts.is_empty() && self.spec.repeats == 1 && self.spec.ladder.is_none()) {
                            if button(ui, &format!("Loop {}–{} slowly", crate::analyze::clock(a), crate::analyze::clock(b)), Btn::Plain)
                                .on_hover_text("The stretch with the most mistakes, starting at 75% and speeding up as you get it clean.")
                                .clicked()
                            {
                                ask = Some(Ask::LoopTrouble(a, b));
                            }
                        }
                        if button(ui, "Done", Btn::Quiet).clicked() {
                            ask = Some(Ask::Leave);
                        }
                    });
                });
            });
        });
        if ask.is_some() {
            self.pending_ask = ask;
        }
    }
}

fn focus_first(ui: &Ui, r: &Response) {
    if ui.memory(|m| m.focused().is_none()) {
        r.request_focus();
    }
}

pub fn sound(k: Kind, big: bool) -> Sound {
    match (k, big) {
        (Kind::Don, false) => Sound::Don,
        (Kind::Don, true) => Sound::BigDon,
        (Kind::Ka, false) => Sound::Ka,
        (Kind::Ka, true) => Sound::BigKa,
    }
}

fn verdict_text(r: &NoteResult, speed: f64) -> (String, Color32) {
    let side = |d: Option<f64>| match d.map(|d| d / speed) {
        Some(d) if d < -12.0 => "  early",
        Some(d) if d > 12.0 => "  late",
        _ => "",
    };
    match r.verdict {
        Verdict::Great => ("良 Great".into(), Color32::from_rgb(0xB4, 0x74, 0x0C)),
        Verdict::Ok => (format!("可 OK{}", side(r.delta)), INDIGO),
        Verdict::WrongColor => ("other zone".into(), RED),
        Verdict::BadTiming => (format!("off{}", side(r.delta)), RED),
        Verdict::Missed => ("missed".into(), MUTED),
    }
}

/// Clear spots to rejoin: a strong beat with air in front of it.
pub fn recovery_points(c: &Chart, gs: &[Group]) -> Vec<usize> {
    let b = 1.0 / tempo_fold(c.main_bpm());
    gs.iter()
        .filter(|g| {
            let n = &c.notes[g.start];
            let tp = c.timing_at(n.time);
            let beats = (n.time - tp.time) / (tp.beat_len * b);
            let on = (beats - beats.round()).abs() < 0.06 && (beats.round() as i64).rem_euclid(2) == 0;
            on && g.rest_before >= tp.beat_len * b * 0.9
        })
        .map(|g| g.start)
        .collect()
}

/// The two-to-four bar stretch holding the most mistakes, aligned to barlines.
pub fn trouble_spot(c: &Chart, h: &[Hit]) -> Option<(f64, f64)> {
    let m = c.measures(c.last_time());
    let span = if tempo_fold(c.main_bpm()) < 0.9 { 4 } else { 2 };
    let mut best: Option<(usize, f64, f64)> = None;
    for i in 0..m.len() {
        let (a, b) = (m[i], (*m.get(i + span)?).min(c.end()).max(m[i]));
        let bad = h.iter().filter(|x| x.time >= a - 1.0 && x.time < b - 1.0 && !x.verdict.good()).count();
        if bad >= 3 && best.is_none_or(|x| bad > x.0) {
            best = Some((bad, a, m[i + span]));
        }
        if i + span + 1 >= m.len() {
            break;
        }
    }
    best.map(|b| (b.1, b.2))
}

pub fn target_x(lane: Rect, _st: &Settings) -> f32 {
    lane.left() + (lane.width() * 0.17).max(lane.height() * 0.9)
}

pub struct LaneView<'a> {
    pub chart: &'a Chart,
    pub groups: &'a [Group],
    pub hands: &'a [Hand],
    pub recovery: &'a [usize],
    pub results: Option<&'a [Option<NoteResult>]>,
    pub now: f64,
    pub speed: f64,
    pub overlays: Overlays,
    pub effects: &'a [(u64, usize)],
    pub tick: u64,
    pub slipped: bool,
}

/// Lane distance in pixels from the target for an event at `t`.
pub fn lane_px(st: &Settings, c: &Chart, now: f64, t: f64, speed: f64, len: f32) -> f32 {
    let per_ms = len as f64 / st.approach_ms;
    let d = match st.spacing {
        Spacing::Time => (t - now) / speed * per_ms,
        // One beat takes the room 500 ms would, whatever the tempo.
        Spacing::Beat => {
            let fold = tempo_fold(c.main_bpm());
            let (a, b) = (now.min(t), now.max(t));
            let mut beats = 0.0;
            let mut x = a;
            while x < b {
                let tp = c.timing_at(x);
                let next = c.timing.iter().find(|p| p.time > x + 0.6).map(|p| p.time).unwrap_or(f64::MAX).min(b);
                beats += (next - x) / tp.beat_len * fold;
                x = next;
            }
            beats * 500.0 * per_ms * if t < now { -1.0 } else { 1.0 }
        }
    };
    d as f32
}

pub fn draw_lane(p: &Painter, lane: Rect, st: &Settings, v: &LaneView) {
    let l = st.lane_light;
    let bg = NIGHT.lerp_to_gamma(Color32::from_rgb(0xF2, 0xE6, 0xCC), l);
    let dark = l < 0.5;
    let line = if dark { Color32::WHITE } else { INK };
    p.rect_filled(lane, 0.0, bg);
    p.hline(lane.x_range(), lane.top(), Stroke::new(3.0, INDIGO));
    p.hline(lane.x_range(), lane.bottom(), Stroke::new(3.0, INDIGO));
    let tx = target_x(lane, st);
    let len = lane.right() - tx;
    let cy = lane.center().y;
    let r = lane.height() * st.note_size / 2.0;
    let lp = p.with_clip_rect(lane.intersect(p.clip_rect()));
    let x_of = |t: f64| tx + lane_px(st, v.chart, v.now, t, v.speed, len);
    let ov = v.overlays;
    let horizon = v.now + st.approach_ms * v.speed * 1.35;
    let past = v.now - 1200.0;

    // Beat grid
    if ov.beats || ov.measures || ov.downbeats || ov.sixteenths || ov.triplets {
        let fold = tempo_fold(v.chart.main_bpm());
        let mut t = past;
        let mut guard = 0;
        while t < horizon && guard < 64 {
            guard += 1;
            let (a, b) = v.chart.measure_at(t);
            let tp = v.chart.timing_at(a + 1.0);
            let x = x_of(a);
            // At double-time notation only every second written bar is a felt bar.
            let felt = fold > 0.9 || (((a - tp.time) / (tp.beat_len * tp.meter as f64)).round() as i64).rem_euclid(2) == 0;
            if (ov.measures || ov.downbeats) && felt {
                lp.vline(x, lane.y_range(), Stroke::new(if ov.downbeats { 2.5 } else { 1.5 }, line.gamma_multiply(if ov.downbeats { 0.6 } else { 0.38 })));
                if ov.downbeats {
                    lp.text(pos2(x + 5.0, lane.top() + 4.0), Align2::LEFT_TOP, "1", px(14.0), line.gamma_multiply(0.75));
                }
            }
            let beat = tp.beat_len / fold;
            let mut k = 0;
            loop {
                let bt = a + k as f64 * beat;
                if bt >= b - 1.0 || k > 64 {
                    break;
                }
                if ov.beats && k > 0 {
                    lp.vline(x_of(bt), lane.y_range(), Stroke::new(1.0, line.gamma_multiply(0.22)));
                }
                for (on, div, h, col) in [(ov.sixteenths, 4, 0.16, GOLD), (ov.triplets, 3, 0.12, PINK)] {
                    if on {
                        for s in 1..div {
                            let y = if div == 4 { lane.bottom() } else { lane.top() };
                            let q = lane.height() * h * if div == 4 && s == 2 { 1.5 } else { 1.0 };
                            let xx = x_of(bt + beat * s as f64 / div as f64);
                            lp.vline(xx, if div == 4 { (y - q)..=y } else { y..=(y + q) }, Stroke::new(1.5, col.gamma_multiply(0.7)));
                        }
                    }
                }
                k += 1;
            }
            t = b + 1.0;
        }
    }

    // Target
    lp.circle_filled(pos2(tx, cy), r * 1.08, line.gamma_multiply(0.10));
    lp.circle_stroke(pos2(tx, cy), r * 1.08, Stroke::new(3.0, line.gamma_multiply(0.75)));
    lp.circle_stroke(pos2(tx, cy), r * 0.62, Stroke::new(1.5, line.gamma_multiply(0.35)));

    // Rolls and swells
    for s in v.chart.spans.iter().filter(|s| s.end > past && s.start < horizon) {
        let (a, b) = (x_of(s.start), x_of(s.end));
        match s.kind {
            SpanKind::Roll { big } => {
                let rr = if big { r * 1.25 } else { r * 0.85 };
                lp.rect_filled(Rect::from_min_max(pos2(a, cy - rr), pos2(b, cy + rr)), rr, GOLD);
                lp.circle(pos2(a, cy), rr, GOLD, Stroke::new(3.0, CARD));
                lp.text(pos2(a + rr + 6.0, cy), Align2::LEFT_CENTER, "roll, any speed", bold(14.0), NIGHT);
            }
            SpanKind::Swell { hits } => {
                lp.circle(pos2(a.max(tx), cy), r * 1.2, PINK, Stroke::new(4.0, RED));
                lp.text(pos2(a.max(tx), cy), Align2::CENTER_CENTER, format!("×{hits}"), bold(16.0), INK);
            }
        }
    }

    // Brackets sit behind the notes, just inside the top edge.
    let n = &v.chart.notes;
    if ov.brackets {
        for g in v.groups.iter().filter(|g| g.len >= 2) {
            let (a, b) = (n[g.start].time, n[g.start + g.len - 1].time);
            if b < v.now - 60.0 || a > horizon {
                continue;
            }
            let (xa, xb) = (x_of(a) - r * 0.95, x_of(b) + r * 0.95);
            let (y, col) = (lane.top() + (lane.height() / 2.0 - r) * 0.42, if g.is_burst() { GOLD } else { line.gamma_multiply(0.5) });
            let w = if g.is_burst() { 3.0 } else { 1.5 };
            lp.hline(xa..=xb, y, Stroke::new(w, col));
            lp.vline(xa, y..=(y + 7.0), Stroke::new(w, col));
            lp.vline(xb, y..=(y + 7.0), Stroke::new(w, col));
            if g.len >= 3 {
                let c = pos2((xa + xb) / 2.0, y);
                lp.circle_filled(c, 9.5, bg);
                lp.text(c, Align2::CENTER_CENTER, g.len, bold(14.0), col);
            }
        }
    }

    // Notes, last first so earlier ones sit on top.
    for i in (0..n.len()).rev() {
        let t = n[i].time;
        if t > horizon || t < past {
            continue;
        }
        let res = v.results.and_then(|r| r[i]);
        if res.is_some_and(|r| r.verdict.good()) {
            continue;
        }
        let x = x_of(t);
        if x < lane.left() - r * 2.0 || x > lane.right() + r * 2.0 {
            continue;
        }
        let rr = if n[i].big { r * 1.36 } else { r };
        let a = if res.is_some() || t < v.now - 160.0 { 0.28 } else { 1.0 };
        note(&lp, pos2(x, cy), rr, n[i].kind, a);
        if ov.recovery && v.recovery.binary_search(&i).is_ok() && t > v.now {
            let y = lane.bottom() - 4.0;
            let col = if v.slipped { Color32::from_rgb(0x6C, 0xE0, 0x9A) } else { Color32::from_rgb(0x6C, 0xC0, 0x90).gamma_multiply(0.7) };
            let s = if v.slipped { 12.0 } else { 8.0 };
            lp.add(Shape::convex_polygon(vec![pos2(x - s, y), pos2(x + s, y), pos2(x, y - s * 1.3)], col, Stroke::NONE));
        }
        if x > tx - r && a == 1.0 {
            let mut y = lane.bottom() + 15.0;
            if ov.sticking {
                let h = v.hands[i];
                let on = h == st.dominant;
                let q = Rect::from_center_size(pos2(x, y), vec2(20.0, 20.0));
                p.rect(q, 0.0, if on { INDIGO } else { CARD }, Stroke::new(1.5, INDIGO), StrokeKind::Inside);
                p.text(q.center(), Align2::CENTER_CENTER, h.letter(), bold(13.0), if on { PAPER } else { INDIGO });
                y += 21.0;
            }
            if ov.syllables {
                p.text(pos2(x, y), Align2::CENTER_CENTER, if n[i].kind == Kind::Don { "don" } else { "ka" }, bold(13.5), kind_color(n[i].kind));
            }
        }
    }

    for &(ts, i) in v.effects {
        let k = (v.tick.saturating_sub(ts) as f32 / 2.4e8).min(1.0);
        if k < 1.0 {
            let col = kind_color(n[i].kind);
            lp.circle_stroke(pos2(tx, cy), r * (1.0 + 0.42 * k), Stroke::new(6.0 * (1.0 - k), col.lerp_to_gamma(CARD, 0.35)));
        }
    }
}

pub fn timing_meter(p: &Painter, r: Rect, recent: &[(u64, f64)], now: u64, great: f64, ok: f64) {
    let x = |d: f64| r.center().x + (d / ok).clamp(-1.0, 1.0) as f32 * r.width() / 2.0;
    p.rect_filled(r, 0.0, SHADE);
    p.rect_filled(Rect::from_min_max(pos2(x(-great), r.top()), pos2(x(great), r.bottom())), 0.0, Color32::from_rgb(0xF2, 0xD8, 0x92));
    p.vline(r.center().x, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(0.6)));
    for (ts, d) in recent {
        let a = 1.0 - (now.saturating_sub(*ts) as f32 / 5e9).min(1.0);
        p.vline(x(*d), r.expand(3.0).y_range(), Stroke::new(2.0, INK.gamma_multiply(a * 0.85)));
    }
    p.text(r.left_bottom() + vec2(0.0, 3.0), Align2::LEFT_TOP, "early", body(12.0), MUTED);
    p.text(r.right_bottom() + vec2(0.0, 3.0), Align2::RIGHT_TOP, "late", body(12.0), MUTED);
}

/// The current bar and the next on a one-line percussion staff.
pub fn notation(p: &Painter, r: Rect, c: &Chart, t: f64) {
    p.rect(r, 0.0, CARD, Stroke::new(1.0, INDIGO.gamma_multiply(0.5)), StrokeKind::Inside);
    let fold = tempo_fold(c.main_bpm());
    let (a, e) = c.measure_at(t);
    let (_, b) = c.measure_at(e + 1.0);
    let y = r.center().y + 12.0;
    let x = |q: f64| r.left() + 22.0 + ((q - a) / (b - a)) as f32 * (r.width() - 34.0);
    p.hline((r.left() + 8.0)..=(r.right() - 8.0), y, Stroke::new(1.5, INK));
    p.vline(x(e) - 9.0, (y - 14.0)..=(y + 14.0), Stroke::new(1.5, INK));
    let beat = c.timing_at(a + 1.0).beat_len / fold;
    let idx: Vec<usize> = c.note_range(a, b).collect();
    let top = y - 34.0;
    for &i in &idx {
        let n = c.notes[i];
        let (xx, sx) = (x(n.time), x(n.time) + 5.5);
        let col = if n.time < t { MUTED.gamma_multiply(0.6) } else { INK };
        if n.kind == Kind::Don {
            p.add(Shape::Ellipse(epaint::EllipseShape::filled(pos2(xx, y), vec2(6.5, 5.0), col)));
        } else {
            p.line_segment([pos2(xx - 5.0, y - 5.0), pos2(xx + 5.0, y + 5.0)], Stroke::new(2.0, col));
            p.line_segment([pos2(xx - 5.0, y + 5.0), pos2(xx + 5.0, y - 5.0)], Stroke::new(2.0, col));
        }
        p.vline(sx, top..=(y - 2.0), Stroke::new(1.5, col));
        // Beams: within the same beat, one for 8ths, two for 16ths.
        let slot = |q: f64| ((q - a) / beat + 0.02).floor();
        if let Some(m) = idx.iter().find(|j| **j == i + 1).map(|j| c.notes[*j]) {
            if slot(m.time) == slot(n.time) {
                let g = (m.time - n.time) / beat;
                let beams = if g > 0.42 { 1 } else if g > 0.18 { if (g - 0.333).abs() < 0.04 { 1 } else { 2 } } else { 3 };
                for k in 0..beams {
                    p.line_segment([pos2(sx, top + 2.0 + k as f32 * 5.5), pos2(x(m.time) + 5.5, top + 2.0 + k as f32 * 5.5)], Stroke::new(3.2, col));
                }
                if (g - 0.333).abs() < 0.04 && (slot(n.time) - (n.time - a) / beat).abs() < 0.05 {
                    p.text(pos2(x(n.time + beat / 3.0) + 5.0, top - 9.0), Align2::CENTER_CENTER, "3", bold(12.0), col);
                }
            }
        }
    }
    if t >= a {
        p.vline(x(t), (r.top() + 6.0)..=(r.bottom() - 6.0), Stroke::new(2.0, RED.gamma_multiply(0.8)));
    }
}

pub fn insight_row(ui: &mut Ui, i: &Insight) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
        let c = pos2(r.center().x - 2.0, r.top() + 11.0);
        match i.tone {
            coach::Tone::Good => ui.painter().circle_filled(c, 6.0, GREEN),
            coach::Tone::Work => ui.painter().rect_filled(Rect::from_center_size(c, vec2(11.0, 11.0)), 0.0, RED),
            coach::Tone::Info => ui.painter().circle_stroke(c, 5.0, Stroke::new(2.0, INDIGO)),
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(&i.text).font(body(15.5)));
            ui.label(small(&i.evidence));
        });
    });
    ui.add_space(3.0);
}

fn part_row(ui: &mut Ui, part: &drill::Section, h: &[Hit]) {
    if h.is_empty() {
        return;
    }
    let good = h.iter().filter(|x| x.verdict.good()).count() as f32 / h.len() as f32;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(110.0, 12.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, SHADE);
        let col = if good > 0.88 { GREEN } else if good > 0.65 { GOLD } else { RED };
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * good, r.height())), 0.0, col);
        ui.label(format!("{:.0}%", good * 100.0));
        ui.label(&part.label);
        if let Some(l) = part.lead {
            if let Some(f) = coach::lead_followed(h, l) {
                if f < 0.6 {
                    ui.label(small("(groups mostly began on the other side of the drum)"));
                }
            }
        }
    });
}

/// Where the exercise stands: the seal if it is passed, the distance if not.
fn goal_row(ui: &mut Ui, g: &Goal, t: f64, st: &Settings, sprite: mascot::Sprites) {
    let still = st.reduced_motion;
    let (mark, hits) = (crate::training::pass_mark(g.slot), crate::training::passes_on_hits(g.slot));
    let what = if hits { "of notes hit" } else { "accuracy" };
    let passed = g.score >= mark;
    ui.horizontal(|ui| {
        if passed && st.mascot {
            let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            mascot::stamp(ui.painter(), r.center(), 44.0, t, still || !g.first, sprite);
            if g.first && !still && t < 0.8 {
                ui.ctx().request_repaint();
            }
        }
        ui.vertical(|ui| {
            ui.label(strong(format!("Exercise {:02}{}", g.slot, if passed { " passed" } else { "" })));
            ui.label(small(format!("{:.0}% {what}; {:.0}% passes", (g.score * 100.0).floor(), mark * 100.0)));
        });
    });
}

/// One line per block of a ladder.
fn blocks(ui: &mut Ui, l: &Ladder) {
    Grid::new("blocks").num_columns(3).spacing(vec2(18.0, 4.0)).show(ui, |ui| {
        for r in &l.rounds {
            ui.label(RichText::new(format!("{:.0} BPM", r.bpm)).font(px(15.0)));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for i in 0..r.runs {
                    let (q, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    let q = Rect::from_center_size(q.center(), vec2(13.0, 13.0));
                    ui.painter().rect(q, 0.0, if i < r.whole { GREEN } else { SHADE }, Stroke::new(1.0, INDIGO), StrokeKind::Inside);
                }
            });
            ui.label(small(format!("{}{}", r.line(), if r.unseen { " (never drilled)" } else { "" })));
            ui.end_row();
        }
    });
}

fn verdict_bar(ui: &mut Ui, s: &Summary) {
    let parts = [
        (s.great, "great", GOLD),
        (s.ok, "ok", Color32::from_rgb(0x8C, 0x9C, 0xD0)),
        (s.wrong, "wrong zone", PINK),
        (s.bad, "mistimed", RED),
        (s.missed, "never struck", INK),
    ];
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let mut x = r.left();
    for (n, _, c) in parts {
        let w = r.width() * n as f32 / s.notes.max(1) as f32;
        ui.painter().rect_filled(Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())), 0.0, c);
        x += w;
    }
    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, INDIGO), StrokeKind::Outside);
    ui.horizontal_wrapped(|ui| {
        for (n, l, c) in parts {
            if n > 0 {
                let (q, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(q.center(), vec2(10.0, 10.0)), 0.0, c);
                ui.label(small(format!("{n} {l}")));
            }
        }
    });
}

pub fn histogram(ui: &mut Ui, hits: &[Hit], h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(r);
    let mut bins = [0usize; 33];
    for d in hits.iter().filter(|x| x.verdict.good()).filter_map(|x| x.delta) {
        bins[(((d + 82.5) / 5.0).floor().clamp(0.0, 32.0)) as usize] += 1;
    }
    let max = bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let w = r.width() / 33.0;
    let base = r.bottom() - 16.0;
    for (i, b) in bins.iter().enumerate() {
        let hh = (base - r.top() - 4.0) * *b as f32 / max;
        let mid = (i as f32 - 16.0).abs();
        let col = if mid <= 4.0 { GOLD } else { Color32::from_rgb(0x8C, 0x9C, 0xD0) };
        p.rect_filled(Rect::from_min_max(pos2(r.left() + i as f32 * w + 1.0, base - hh), pos2(r.left() + (i + 1) as f32 * w - 1.0, base)), 0.0, col);
    }
    p.hline(r.x_range(), base, Stroke::new(1.0, INK));
    p.vline(r.center().x, r.top()..=base, Stroke::new(1.0, INK.gamma_multiply(0.5)));
    for (x, a, t) in [(r.left(), Align2::LEFT_BOTTOM, "80 ms early"), (r.center().x, Align2::CENTER_BOTTOM, "on time"), (r.right(), Align2::RIGHT_BOTTOM, "80 ms late")] {
        p.text(pos2(x, r.bottom() + 2.0), a, t, body(12.0), MUTED);
    }
}

fn passes_chart(ui: &mut Ui, passes: &[(f64, f64)]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    let p = ui.painter();
    let w = (r.width() / passes.len() as f32).min(56.0);
    let base = r.bottom() - 18.0;
    for (i, (s, a)) in passes.iter().enumerate() {
        let x = r.left() + (i as f32 + 0.5) * w;
        let h = (base - r.top() - 16.0) * *a as f32;
        let col = if *a >= 0.9 { GREEN } else if *a >= 0.65 { GOLD } else { RED };
        p.rect_filled(Rect::from_min_max(pos2(x - w * 0.36, base - h), pos2(x + w * 0.36, base)), 0.0, col);
        if w > 30.0 {
            p.text(pos2(x, base - h - 1.0), Align2::CENTER_BOTTOM, format!("{:.0}%", a * 100.0), body(12.0), INK);
            p.text(pos2(x, base + 2.0), Align2::CENTER_TOP, format!("×{s:.2}"), body(12.0), MUTED);
        }
    }
    p.hline(r.x_range(), base, Stroke::new(1.0, INK));
}

pub fn lane_settings(ui: &mut Ui, st: &mut Settings) {
    ui.label(strong("Lane"));
    let mut secs = st.approach_ms / 1000.0;
    let row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(150.0, 22.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, body(14.5), INK);
            add(ui);
        });
    };
    row(ui, "Scroll", &mut |ui| {
        if ui.add(Slider::new(&mut secs, 0.8..=4.5).suffix(" s ahead").fixed_decimals(1)).on_hover_text("How long you see a note before it arrives. Not affected by playback speed.").changed() {
            st.approach_ms = secs * 1000.0;
        }
    });
    row(ui, "Lane width", &mut |ui| {
        ui.add(Slider::new(&mut st.lane_height, 80.0..=240.0).fixed_decimals(0));
    });
    row(ui, "Note size", &mut |ui| {
        ui.add(Slider::new(&mut st.note_size, 0.3..=0.72).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
    });
    row(ui, "Surround", &mut |ui| {
        ui.add(Slider::new(&mut st.background, 0.0..=1.0).custom_formatter(|v, _| if v < 0.02 { "light".into() } else { format!("{:.0}% darker", v * 100.0) }));
    });
    row(ui, "Lane brightness", &mut |ui| {
        ui.add(Slider::new(&mut st.lane_light, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
    });
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(150.0, 24.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "Note spacing", body(14.5), INK);
        choice(ui, &mut st.spacing, &[(Spacing::Time, "by time"), (Spacing::Beat, "by beat")]);
    });
}

pub fn overlay_settings(ui: &mut Ui, st: &mut Settings) {
    ui.label(strong("Visual aids"));
    ui.checkbox(&mut st.clean, "Clean lane (hide every aid)");
    ui.add_enabled_ui(!st.clean, |ui| {
        let w = ui.available_width();
        Grid::new("aids").num_columns(2).min_col_width(w / 2.0 - 12.0).show(ui, |ui| {
            for (i, (name, help, on)) in st.overlays.list().into_iter().enumerate() {
                ui.checkbox(on, name).on_hover_text(help);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.show_judgment, "Judgment text");
        ui.checkbox(&mut st.show_timing, "Timing meter");
        ui.checkbox(&mut st.hit_effects, "Hit rings");
    });
}

/// Section specs start slow and grow; shared by every "loop this" button.
pub fn loop_spec(mut spec: PlaySpec, a: f64, b: f64, from: f64) -> PlaySpec {
    spec.section = Some((a, b));
    spec.repeats = 0;
    spec.speed = from;
    spec.ramp = Some((1.0, 0.05));
    spec.lead_bars = 1;
    spec.activity = "Section loop".into();
    spec.subtitle = format!("{}–{}, speeds up when clean", crate::analyze::clock(a), crate::analyze::clock(b));
    spec
}

/// Short text for a group's sticking, e.g. "R L R".
pub fn hands_text(h: &[Hand]) -> String {
    h.iter().map(|h| h.letter().to_string()).collect::<Vec<_>>().join(" ")
}

pub fn strokes_for(colors: &str, subdiv: Subdiv, bpm: f64, hands: &[Hand]) -> (Vec<art::Stroke3>, f64) {
    let step = 60.0 / bpm * subdiv.beats();
    let s: Vec<art::Stroke3> = pattern::parse_colors(colors).into_iter().zip(hands).enumerate().map(|(i, (k, h))| (i as f64 * step, k, *h)).collect();
    let beat = 60.0 / bpm;
    let len = ((s.len() as f64 * step / beat).ceil() + 1.0).max(2.0) * beat;
    (s, len)
}
