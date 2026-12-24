//! Short structured practice sessions built from what the player needs next.

use crate::analyze::hard_spots;
use crate::coach::{self, Hit};
use crate::db::Db;
use crate::drill;
use crate::encyclopedia::{LESSONS, PATTERNS, Category, Pattern};
use crate::library;
use crate::pattern::Subdiv;
use crate::simplify::Colors;
use crate::training;
use crate::ui::play::{PlaySpec, loop_spec};
use anyhow::Result;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Length {
    Quick,
    Standard,
    Extended,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub title: String,
    pub why: String,
    pub spec: PlaySpec,
    pub rest_after: bool,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub name: &'static str,
    pub steps: Vec<Step>,
    pub at: usize,
}

fn bars(title: &str, bpm: f64, text: &[&str], repeat: usize) -> PlaySpec {
    let all: Vec<&str> = std::iter::repeat_n(text.iter().copied(), repeat).flatten().collect();
    PlaySpec::drill(title, drill::drill_chart(title, bpm, drill::bars_to_notes(&all, bpm, 0.0)))
}

/// Small deterministic generator, so a session can be repeated and tests are stable.
pub struct Rng(pub u64);
impl Rng {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// How reliably a colour pattern has been played recently: (share hit, groups seen).
pub fn mastery(h: &[Hit], colors: &str, subdiv: Subdiv) -> (f64, usize) {
    let v: Vec<&Hit> = h.iter().filter(|x| x.group == colors && x.subdiv == subdiv).collect();
    let n = v.len() / colors.len().max(1);
    (v.iter().filter(|x| x.verdict.good()).count() as f64 / v.len().max(1) as f64, n)
}

/// The next pattern worth drilling: one the evidence flags, else the first not yet solid.
pub fn next_pattern(db: &Db) -> (String, Subdiv, f64, String) {
    let h = coach::recent_hits(db, 14).unwrap_or_default();
    if let Some((i, (c, s, gap))) = coach::insights(&h).into_iter().find_map(|i| i.drill.clone().map(|d| (i, d))) {
        let bpm = (60000.0 * s.beats() / gap * 0.8).clamp(50.0, 170.0).round();
        return (c, s, bpm, i.text);
    }
    for p in PATTERNS.iter().filter(|p| p.category == Category::Three) {
        let (rate, n) = mastery(&h, &p.colors(), p.subdiv);
        if n < 10 || rate < 0.9 {
            let why = if n < 10 { format!("{} is the next three-note burst you have not practised much.", p.colors()) } else { format!("You hit {:.0}% of the notes in {}.", rate * 100.0, p.colors()) };
            return (p.colors(), p.subdiv, p.bpm, why);
        }
    }
    let p = PATTERNS.iter().find(|p| p.category == Category::Five).unwrap();
    (p.core(), p.subdiv, p.bpm, "All eight three-note bursts are solid. On to fives.".into())
}

pub fn pattern_spec(colors: &str, subdiv: Subdiv, bpm: f64, repeats: usize) -> PlaySpec {
    let mut s = PlaySpec::drill(&format!("{colors} drill"), drill::pattern_drill(colors, subdiv, bpm, repeats));
    s.activity = "Pattern drill".into();
    s.subtitle = format!("{} at {bpm:.0} BPM", subdiv.name());
    s
}

/// Unpredictable three-note bursts with room to breathe: trains recognition, not memory.
pub fn reading_spec(seed: u64, bpm: f64, count: usize) -> PlaySpec {
    let mut r = Rng(seed | 1);
    let set: Vec<&Pattern> = PATTERNS.iter().filter(|p| p.category == Category::Three).collect();
    let text: Vec<String> = (0..count).map(|_| format!("{}-----{}-----", set[r.below(8)].colors(), if r.below(3) == 0 { "D-K".into() } else { set[r.below(8)].colors() })).collect();
    let t: Vec<&str> = text.iter().map(|s| s.as_str()).collect();
    let mut s = bars("Burst reading", bpm, &t, 1);
    s.activity = "Reading drill".into();
    s
}

/// Two bars that are too much on purpose, then an easy place to come back in.
pub fn recovery_spec(seed: u64, bpm: f64) -> PlaySpec {
    let mut r = Rng(seed | 1);
    let mut text = Vec::new();
    for _ in 0..5 {
        let mess: String = (0..16).map(|i| if i % 4 != 3 && r.below(5) > 0 { ['D', 'K'][r.below(2)] } else { '-' }).collect();
        text.extend([mess, "D---D---K---D---".into(), "D-D-K---D---D---".into()]);
    }
    let t: Vec<&str> = text.iter().map(|s| s.as_str()).collect();
    let mut s = bars("Getting back in", bpm, &t, 1);
    s.activity = "Recovery drill".into();
    s
}

pub fn entry_spec(e: &library::Entry) -> Result<PlaySpec> {
    Ok(PlaySpec {
        title: format!("{} – {}", e.meta.display_artist(), e.meta.display_title()),
        subtitle: format!("{}   ★{:.2}", e.meta.version, e.stars),
        key: e.key.clone(),
        activity: if e.kind == "training" { "Exercise".into() } else { "Song".into() },
        stars: e.stars,
        chart: e.load()?,
        audio: e.audio.clone(),
        offset_ms: e.offset_ms,
        colors: Colors::Original,
        any_zone: false,
        speed: 1.0,
        section: None,
        repeats: 1,
        lead_bars: 1,
        ramp: None,
        demo: false,
        parts: vec![],
        clicks: false,
    })
}

fn hard_loop(db: &Db, key: &str, level: &crate::analyze::Level) -> Option<PlaySpec> {
    let e = library::entry(db, key)?;
    let s = entry_spec(&e).ok()?;
    let h = hard_spots(&s.chart, level, 3).into_iter().max_by(|a, b| a.score.total_cmp(&b.score))?;
    let mut l = loop_spec(s, h.start, h.end, 0.75);
    l.repeats = 6;
    Some(l)
}

pub fn build(db: &Db, len: Length, seed: u64) -> Result<Plan> {
    let level = coach::estimate_level(db);
    let set = training::list(db)?;
    let sessions = coach::sessions(db, 80)?;
    let passed = |k: &str, need: f64| sessions.iter().any(|s| s.chart_key == k && s.summary.accuracy >= need && !s.config.looped);
    let current = set.iter().find(|t| !passed(&t.key, t.info.pass)).or(set.last());
    let mut steps: Vec<Step> = Vec::new();
    let mut add = |title: &str, why: String, spec: PlaySpec, rest| steps.push(Step { title: title.into(), why, spec, rest_after: rest });

    let warm = if len == Length::Quick { 2 } else { 3 };
    add("Warm-up", "Loose hands, small strokes. Centre, rim, then trading places.".into(), bars("Warm-up", 92.0, &["D-D-D-D-", "K-K-K-K-", "D-D-K-K-", "D-K-D-K-"], warm), false);

    if len != Length::Quick {
        let with: Vec<_> = LESSONS.iter().filter(|l| l.practice.is_some()).collect();
        let l = with[(seed / 86_400) as usize % with.len()];
        let p = l.practice.unwrap();
        add(&format!("Technique: {}", l.title), l.intro.into(), bars(p.label, p.bpm, p.bars, p.repeat), false);
    }

    let (c, sd, bpm, why) = next_pattern(db);
    add(&format!("One pattern: {c}"), why, pattern_spec(&c, sd, bpm, if len == Length::Quick { 16 } else { 20 }), len != Length::Quick);

    if len != Length::Quick {
        add("Burst reading", "The order is random, so you have to read. Look at the shape, name it, play it.".into(), reading_spec(seed, 76.0, 10), false);
    }
    if let Some(t) = current {
        if let Some(s) = hard_loop(db, &t.key, &level) {
            add("The hard part of your current song", "Starts at 75% and speeds up each time you get it clean.".into(), s, true);
        }
        if len != Length::Quick {
            if let Some(s) = library::entry(db, &t.key).and_then(|e| entry_spec(&e).ok()) {
                add(&format!("Exercise {:02}: {}", t.slot, t.info.focus), t.info.approach.clone(), s, true);
            }
        }
    }
    if len != Length::Quick {
        let played: std::collections::HashSet<&str> = sessions.iter().map(|s| s.chart_key.as_str()).collect();
        let near: Vec<_> = library::entries(db, "WHERE kind='native' AND excluded=0 AND audio_ref IS NOT NULL")?
            .into_iter()
            .filter(|e| (level.stars - 0.45..=level.stars + 0.05).contains(&e.stars) && !played.contains(e.key.as_str()) && e.stats.tempo_changes == 0)
            .collect();
        if !near.is_empty() {
            let e = &near[Rng(seed | 1).below(near.len())];
            let mut s = entry_spec(e)?;
            // About a minute is enough to practise reading something new.
            let m = s.chart.measures(s.chart.last_time());
            let a = m.iter().copied().find(|x| *x >= s.chart.first_time() - 1.0).unwrap_or(0.0);
            let b = m.iter().copied().find(|x| *x >= a + 55_000.0).unwrap_or(s.chart.last_time());
            s.section = Some((a, b));
            s.activity = "Sight-reading".into();
            add("Something new", "A chart you have not played. One try, no restarts. Keep going whatever happens.".into(), s, true);
        }
    }
    if len == Length::Extended {
        add("Getting back in", "Two bars that are too much, then an easy one. Let the hard bar go and re-enter on the marked beat.".into(), recovery_spec(seed, 96.0), false);
        if let Some(t) = set.iter().rev().find(|t| passed(&t.key, t.info.pass)).or(set.first()) {
            if let Some(s) = library::entry(db, &t.key).and_then(|e| entry_spec(&e).ok()) {
                add("Play for fun", "Something you can already do. Finish on a good note.".into(), s, false);
            }
        }
    }
    let name = match len {
        Length::Quick => "Quick practice",
        Length::Standard => "Standard practice",
        Length::Extended => "Long practice",
    };
    Ok(Plan { name, steps, at: 0 })
}
