//! Short structured practice sessions built from what the player needs next.

use crate::analyze::hard_spots;
use crate::coach::{self, Hit};
use crate::db::Db;
use crate::drill;
use crate::encyclopedia::{Category, Figure, LESSONS, Lesson, PATTERNS, Pattern};
use crate::library;
use crate::pattern::{Hand, Subdiv};
use crate::runs;
use crate::simplify::Colors;
use crate::training;
use crate::ui::play::{Aids, PlaySpec, loop_spec};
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
    /// Steps the player chose not to play.
    pub skipped: Vec<usize>,
}

/// Bars repeated until the drill lasts about `secs`.
fn bars(title: &str, bpm: f64, text: &[&str], secs: f64) -> PlaySpec {
    let round = text.len() as f64 * 240.0 / bpm;
    let n = (secs / round).round().max(1.0) as usize;
    let all: Vec<&str> = std::iter::repeat_n(text.iter().copied(), n).flatten().collect();
    PlaySpec::drill(title, drill::drill_chart(title, bpm, drill::bars_to_notes(&all, bpm, 0.0)))
}

/// Actual playing time of a step in seconds.
pub fn seconds(s: &PlaySpec) -> f64 {
    if let Some(l) = &s.ladder {
        return runs::seconds(l);
    }
    let (a, b) = s.section.unwrap_or((s.chart.first_time(), s.chart.last_time()));
    (b - a) / 1000.0 / s.speed * s.repeats.max(1) as f64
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

/// A pattern against its colour-swapped twin: the same hands, the opposite route.
pub fn contrast_spec(colors: &str, subdiv: Subdiv, bpm: f64, repeats: usize) -> PlaySpec {
    let twin: String = colors.chars().map(|c| if c == 'D' { 'K' } else { 'D' }).collect();
    let mut s = pattern_spec(colors, subdiv, bpm, repeats);
    let swap = |i: usize| (repeats / 4..repeats / 2).contains(&i) || (i >= repeats / 2 && i % 2 == 1);
    for (i, g) in s.chart.notes.chunks_mut(colors.len()).enumerate() {
        if swap(i) {
            g.iter_mut().for_each(|n| n.kind = n.kind.flip());
        }
    }
    s.title = format!("{colors} and {twin}");
    s
}

/// How many repeats of a pattern fill `secs`.
fn reps(colors: &str, subdiv: Subdiv, bpm: f64, secs: f64) -> usize {
    let one = drill::pattern_drill(colors, subdiv, bpm, 2);
    let step = (one.notes[colors.len()].time - one.notes[0].time) / 1000.0;
    ((secs / step).round() as usize).clamp(8, 60)
}

pub const SIDES: &str = "Both sides";

/// Quarter notes, then a run, alternating hands throughout and beginning on the left, then the right.
/// The lane shows a hand under every note, because where the strokes land is the exercise.
pub fn sides_spec(bpm: f64) -> PlaySpec {
    let phrase = ["D---K---D---K---", "D-D-K-K-D-D-K---"];
    let mut s = bars("Both sides", bpm, &phrase, 8.0 * 240.0 / bpm);
    let two = 2.0 * 240_000.0 / bpm;
    s.parts = (0..4)
        .map(|i| {
            let (lead, side) = if i % 2 == 0 { (Hand::L, "left") } else { (Hand::R, "right") };
            drill::Section { start: i as f64 * two, end: (i + 1) as f64 * two, label: format!("Start on the {side}"), tip: "Then take turns. Each hand stays on its own half.".into(), lead: Some(lead) }
        })
        .collect();
    s.activity = SIDES.into();
    s.aids = Aids::Hands;
    s
}

/// Tempo for the next time, kept per player.
pub fn sides_bpm(db: &Db) -> f64 {
    db.get("sides_bpm").unwrap_or(72.0)
}

/// Faster next time only if the notes were hit and the strokes really were shared out.
pub fn after_sides(db: &Db, bpm: f64, hit_rate: f64, on_side: f64) -> Result<()> {
    if hit_rate >= 0.9 && on_side >= 0.75 {
        // From the tempo that was played: the same one again proves nothing new.
        db.set("sides_bpm", &(bpm + 4.0).min(92.0).max(sides_bpm(db)))?;
    }
    Ok(())
}

/// A lesson's own exercise. Sessions ask for about a minute of it, the lesson page for less.
pub fn lesson_spec(l: &Lesson, secs: Option<f64>) -> Option<PlaySpec> {
    let p = l.practice?;
    let n = secs.map(|s| (s / (p.bars.len() as f64 * 240.0 / p.bpm)).round().max(1.0) as usize).unwrap_or(p.repeat);
    let all: Vec<&str> = std::iter::repeat_n(p.bars.iter().copied(), n).flatten().collect();
    let mut s = PlaySpec::drill(p.label, drill::drill_chart(p.label, p.bpm, drill::bars_to_notes(&all, p.bpm, 0.0)));
    s.activity = "Technique".into();
    if l.figure == Figure::Big {
        s.chart.notes.iter_mut().for_each(|n| n.big = true);
    }
    Some(s)
}

/// Unpredictable three-note bursts with room to breathe: trains recognition, not memory.
pub fn reading_spec(seed: u64, bpm: f64, count: usize) -> PlaySpec {
    let mut r = Rng(seed | 1);
    let set: Vec<&Pattern> = PATTERNS.iter().filter(|p| p.category == Category::Three).collect();
    let text: Vec<String> = (0..count).map(|_| format!("{}-----{}-----", set[r.below(8)].colors(), if r.below(3) == 0 { "D-K".into() } else { set[r.below(8)].colors() })).collect();
    let t: Vec<&str> = text.iter().map(|s| s.as_str()).collect();
    let mut s = bars("Burst reading", bpm, &t, 0.0);
    s.activity = "Reading drill".into();
    s
}

/// Two bars that are too much on purpose, then an easy place to come back in.
pub fn recovery_spec(seed: u64, bpm: f64) -> PlaySpec {
    let mut r = Rng(seed | 1);
    let mut text = Vec::new();
    for _ in 0..8 {
        let mess: String = (0..16).map(|i| if i % 4 != 3 && r.below(5) > 0 { ['D', 'K'][r.below(2)] } else { '-' }).collect();
        text.extend([mess, "D---D---K---D---".into(), "D-D-K---D---D---".into()]);
    }
    let t: Vec<&str> = text.iter().map(|s| s.as_str()).collect();
    let mut s = bars("Getting back in", bpm, &t, 0.0);
    s.activity = "Recovery drill".into();
    s
}

pub fn entry_spec(e: &library::Entry) -> Result<PlaySpec> {
    Ok(PlaySpec {
        title: format!("{} – {}", e.meta.display_artist(), e.meta.display_title()),
        subtitle: match e.meta.version.split_once(" (from ") {
            // Our own charts carry a long provenance name; the lane only needs the short part.
            Some((short, _)) if e.kind == "training" => format!("{}   ★{:.2}", short.rsplit_once(' ').map(|s| s.0).unwrap_or(short), e.stars),
            _ => format!("{}   ★{:.2}", e.meta.version, e.stars),
        },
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
        ladder: None,
        aids: Aids::Chosen,
    })
}

/// The hardest passage of a chart as a loop that speeds up, about `secs` long in total.
fn hard_loop(db: &Db, key: &str, level: &crate::analyze::Level, secs: f64) -> Option<PlaySpec> {
    let e = library::entry(db, key)?;
    let s = entry_spec(&e).ok()?;
    let hard = hard_spots(&s.chart, level, 3).into_iter().max_by(|a, b| a.score.total_cmp(&b.score)).map(|h| (h.start, h.end));
    let (a, b) = hard.unwrap_or_else(|| busiest(&s.chart));
    let mut l = loop_spec(s, a, b, 0.75);
    // The lead-in bar plays every time as well.
    let pass = (b - a) * 1.5 / 1000.0 / 0.85;
    l.repeats = ((secs / pass).round() as u32).clamp(4, 14);
    Some(l)
}

/// Densest four-to-eight second stretch, for charts where nothing is hard.
fn busiest(c: &crate::chart::Chart) -> (f64, f64) {
    let m = c.measures(c.last_time());
    m.windows(3).map(|w| (w[0], w[2])).max_by_key(|w| c.note_range(w.0, w.1).len()).unwrap_or((c.first_time(), c.last_time()))
}

/// The first `secs` of a chart, cut on a barline.
fn opening(mut s: PlaySpec, secs: f64) -> PlaySpec {
    let m = s.chart.measures(s.chart.last_time());
    let a = m.iter().copied().rfind(|x| *x <= s.chart.first_time() + 1.0).unwrap_or(0.0);
    if let Some(b) = m.iter().copied().find(|x| *x >= a + secs * 1000.0).filter(|b| *b < s.chart.last_time()) {
        s.section = Some((a, b));
    }
    s
}

pub fn build(db: &Db, len: Length, seed: u64) -> Result<Plan> {
    use Length::*;
    let level = coach::estimate_level(db);
    let set = training::list(db)?;
    let sessions = coach::sessions(db, 80)?;
    let passed = |t: &training::Exercise| training::best(db, t) >= training::pass_mark(t.slot);
    let recent = coach::recent_hits(db, 12)?;
    let notes = coach::insights(&recent);
    let at = set.iter().position(|t| !passed(t)).unwrap_or(set.len().saturating_sub(1));
    let spec_of = |k: &str| library::entry(db, k).filter(|e| e.audio.as_ref().is_none_or(library::Ref::exists)).and_then(|e| entry_spec(&e).ok());
    let mut steps: Vec<Step> = Vec::new();
    let mut add = |title: &str, why: String, spec: PlaySpec, rest| steps.push(Step { title: title.into(), why, spec, rest_after: rest });

    // Before anything else, while it still says what stayed and not what was just practised.
    if let Some(p) = runs::offered(&runs::memory(db), &sessions, seed as i64) {
        add("What stayed", "Four runs from before, once, without help on the lane. Not a test; it decides where the next ones start.".into(), runs::recall_spec(&p), false);
    }
    // Somebody who uses one half of the drum spends part of the warm-up finding the other.
    let one_sided = notes.iter().any(|i| i.text.contains("half of the drum"));
    let warm = ["D-D-D-D-", "K-K-K-K-", "D-D-K-K-", "D-K-D-K-"];
    let warm_secs = if one_sided { 21.0 } else if len == Quick { 42.0 } else { 63.0 };
    add("Warm-up", "Loose hands, small strokes. Centre, rim, then trading places.".into(), bars("Warm-up", 92.0, &warm, warm_secs), false);
    if one_sided {
        add("Both sides of the drum", "Most of your strokes land on one half. Try starting on the other, and take turns from there.".into(), sides_spec(sides_bpm(db)), false);
    }

    if len != Quick {
        let with: Vec<_> = LESSONS.iter().filter(|l| l.practice.is_some()).collect();
        // The lesson the evidence points to; otherwise a different one each day. Every third day is
        // always from the rotation, so one weakness does not crowd out everything else.
        let day = (seed / 86_400) as usize;
        let wanted = notes.iter().find_map(|i| match &i.text {
            t if t.contains("half of the drum") => Some("Alternating throughout"),
            t if t.contains("Switching between") => Some("Moving between zones"),
            _ => None,
        });
        let l = with.iter().find(|l| day % 3 != 0 && Some(l.title) == wanted).unwrap_or(&with[day % with.len()]);
        add(&format!("Technique: {}", l.title), l.intro.into(), lesson_spec(l, Some(60.0)).unwrap(), false);
    }

    // Sound three-note bursts and shaky longer runs call for runs, not for more bursts.
    let runs: Vec<&Hit> = recent.iter().filter(|x| coach::long_mixed(x)).collect();
    let run_rate = runs.iter().filter(|x| x.verdict.good()).count() as f64 / runs.len().max(1) as f64;
    let weak_runs = runs.len() >= 40 && run_rate < 0.85;
    if weak_runs {
        add("Colour runs", format!("You hit {:.0}% in runs of five or more that change colour, so they get the time that short patterns would. The tempo follows you.", run_rate * 100.0), runs::ladder_spec(db, seed, if len == Quick { 4 } else { 6 }), len != Quick);
    }

    let (c, sd, bpm, why) = next_pattern(db);
    let flagged = notes.iter().any(|i| i.drill.is_some());
    if !weak_runs || (flagged && len != Quick) {
        add(&format!("One pattern: {c}"), why, pattern_spec(&c, sd, bpm, reps(&c, sd, bpm, if len == Quick { 55.0 } else { 70.0 })), len != Quick);
    }
    if !weak_runs && len != Quick && c.contains('D') && c.contains('K') {
        add("The same shape, both ways", "The hands do the same thing; only the zones trade places.".into(), contrast_spec(&c, sd, bpm, reps(&c, sd, bpm, 55.0)), false);
    }
    if len != Quick {
        add("Burst reading", "The order is random, so you have to read. Look at the shape, name it, play it.".into(), reading_spec(seed, 76.0, 18), true);
    }

    if let Some(t) = set.get(at) {
        if let Some(s) = hard_loop(db, &t.key, &level, if len == Quick { 60.0 } else { 80.0 }) {
            add("The busiest part of your current song", "Starts at 75% and speeds up each time you get it clean.".into(), s, false);
        }
        if let Some(s) = spec_of(&t.key) {
            let s = if len == Quick { opening(s, 60.0) } else { s };
            add(&format!("Exercise {:02}: {}", t.slot, t.info.focus), t.info.approach.clone(), s, true);
        }
    }
    if len != Quick {
        let played: std::collections::HashSet<&str> = sessions.iter().map(|s| s.chart_key.as_str()).collect();
        let mut near: Vec<_> = library::entries(db, "WHERE kind='native' AND excluded=0 AND audio_ref IS NOT NULL ORDER BY stars")?
            .into_iter()
            .filter(|e| e.stars <= level.stars.max(1.3) + 0.05 && !played.contains(e.key.as_str()) && e.stats.tempo_changes == 0)
            .filter(|e| e.audio.as_ref().is_some_and(library::Ref::exists))
            .collect();
        // Sorted by rating: the half closest to the player's level from below.
        let near = near.split_off(near.len() / 2);
        if !near.is_empty() {
            let e = &near[Rng(seed | 1).below(near.len())];
            let mut s = opening(entry_spec(e)?, 75.0);
            s.activity = "Sight-reading".into();
            add("Something new", "A chart you have not played. One try, no restarts. Keep going whatever happens.".into(), s, true);
        }
    }
    if len == Extended {
        let h = coach::recent_hits(db, 14).unwrap_or_default();
        let second = PATTERNS.iter().filter(|p| p.category == Category::Three && p.colors() != c).find(|p| {
            let (rate, n) = mastery(&h, &p.colors(), p.subdiv);
            n < 10 || rate < 0.9
        });
        if let Some(p) = second {
            let k = p.colors();
            add(&format!("A second pattern: {k}"), p.tip.into(), pattern_spec(&k, p.subdiv, p.bpm, reps(&k, p.subdiv, p.bpm, 70.0)), false);
        }
        add("Getting back in", "A bar that is too much, then two easy ones. Let the hard bar go and re-enter on the first strong beat.".into(), recovery_spec(seed, 88.0), false);
        if let Some(t) = set.get(at + 1) {
            if let Some(s) = hard_loop(db, &t.key, &level, 80.0) {
                add("A look at the next song", "Its busiest bars, slowly. No need to finish at full speed today.".into(), s, false);
            }
            if let Some(s) = spec_of(&t.key) {
                add(&format!("Exercise {:02}: {}", t.slot, t.info.focus), t.info.approach.clone(), s, true);
            }
        }
        // A whole human-made chart a little below the current level.
        let known = library::entries(db, "WHERE kind='native' AND excluded=0 AND audio_ref IS NOT NULL")?;
        let easy: Vec<_> = known
            .iter()
            .filter(|e| e.stars < (level.stars - 0.2).max(1.4) && e.stats.length_ms > 100_000.0 && e.stats.length_ms < 240_000.0)
            .filter(|e| e.audio.as_ref().is_some_and(library::Ref::exists))
            .collect();
        if !easy.is_empty() {
            let e = easy[Rng(seed.rotate_left(9) | 1).below(easy.len())];
            add("A whole song, for fun", "Something comfortable from your own collection. Finish on a good note.".into(), entry_spec(e)?, false);
        }
    }
    let name = match len {
        Quick => "Quick practice",
        Standard => "Standard practice",
        Extended => "Long practice",
    };
    Ok(Plan { name, steps, at: 0, skipped: vec![] })
}
