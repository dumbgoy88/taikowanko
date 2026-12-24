//! The personalised practice set: a handful of charts derived from songs already installed.

use crate::analyze::{Level, Stats, stats};
use crate::chart::Chart;
use crate::db::{Db, data_dir};
use crate::library::{self, Entry, Ref, Row};
use crate::simplify::{Colors, Recipe, Rhythm, simplify};
use crate::{difficulty, pattern};
use anyhow::{Context, Result, bail};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Everything the player is told about an exercise.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Info {
    pub focus: String,
    pub why_song: String,
    pub skill: String,
    pub patterns: String,
    pub target: (f64, f64),
    pub measured: f64,
    pub approach: String,
    pub success: String,
    /// Accuracy that counts as "passed".
    pub pass: f64,
    pub original: String,
    pub changes: String,
    /// Set when no installed chart could meet the target range.
    pub note: String,
    pub generated: bool,
}

#[derive(Clone, Debug)]
pub struct Exercise {
    pub slot: usize,
    pub key: String,
    pub info: Info,
}

struct Slot {
    focus: &'static str,
    range: (f64, f64),
    rhythms: &'static [Rhythm],
    colors: &'static [Colors],
    source: (f64, f64),
    /// Wanted bursts per minute.
    bursts: (f64, f64),
    /// Slowest useful / fastest allowed spacing inside bursts, ms.
    burst_ms: f64,
    /// Minimum share of bursts that change colour.
    mixed: f64,
    skill: &'static str,
    approach: &'static str,
    success: &'static str,
    pass: f64,
}

const SLOTS: [Slot; 6] = [
    Slot {
        focus: "Comfortable reading",
        range: (1.0, 1.3),
        rhythms: &[Rhythm::Beats, Rhythm::Eighths],
        colors: &[Colors::PerGroup, Colors::Original],
        source: (1.0, 2.7),
        bursts: (0.0, 0.0),
        burst_ms: 0.0,
        mixed: 0.0,
        skill: "Looking ahead calmly and learning where the drum's zones are without checking.",
        approach: "Let the stick drop from the wrist and bounce back by itself. Rest your eyes a hand's width right of the target, not on it. Use whichever hand is comfortable.",
        success: "Nearly every note struck, with shoulders still relaxed at the end. If you glanced at the drum, play it once more.",
        pass: 0.93,
    },
    Slot {
        focus: "Centre and rim transitions",
        range: (1.2, 1.5),
        rhythms: &[Rhythm::Beats, Rhythm::Eighths],
        colors: &[Colors::Original],
        source: (1.2, 2.8),
        bursts: (0.0, 0.0),
        burst_ms: 0.0,
        mixed: 0.0,
        skill: "Moving between Don and Ka without tensing up or reaching.",
        approach: "Keep both sticks hovering between centre and rim, so either zone is a small wrist turn away. For the rim, tip the hand outward; the arm barely moves.",
        success: "Fewer than 1 wrong colour in 25 notes. Wrong colours matter more than timing here.",
        pass: 0.93,
    },
    Slot {
        focus: "Three-note burst recognition",
        range: (1.4, 1.7),
        rhythms: &[Rhythm::Bursts3],
        colors: &[Colors::PerGroup, Colors::Runs],
        source: (2.3, 4.2),
        bursts: (4.0, 16.0),
        burst_ms: 108.0,
        mixed: 0.0,
        skill: "Seeing three close notes as one thing. Every burst here is a single colour, so only the shape matters.",
        approach: "Lead with your strong hand: strong-weak-strong. Think \"da-da-DUM\", with the last note landing on the beat. Three small bounces, not three big hits.",
        success: "You notice a burst before it reaches the middle of the lane, and the note after it is still on time.",
        pass: 0.9,
    },
    Slot {
        focus: "Mixed-colour bursts",
        range: (1.5, 1.8),
        rhythms: &[Rhythm::Bursts3],
        colors: &[Colors::OneSwitch, Colors::Original],
        source: (2.3, 4.2),
        bursts: (4.0, 18.0),
        burst_ms: 108.0,
        mixed: 0.6,
        skill: "Same bursts, now with one colour change inside. Reading DDK as a word instead of three letters.",
        approach: "The hands still go strong-weak-strong; only the target moves. In DDK the third stroke, by your strong hand, tips out to the rim. Say \"don-don-ka\" as you play.",
        success: "Wrong colours inside bursts drop below 1 in 8, without the rhythm getting uneven.",
        pass: 0.88,
    },
    Slot {
        focus: "Combinations and recovery",
        range: (1.7, 2.0),
        rhythms: &[Rhythm::Bursts3, Rhythm::Bursts5],
        colors: &[Colors::OneSwitch, Colors::Original],
        source: (2.4, 4.6),
        bursts: (4.0, 20.0),
        burst_ms: 100.0,
        mixed: 0.4,
        skill: "Bursts next to ordinary 8ths, and getting back in after a mistake.",
        approach: "Decide in advance: when you lose it, stop, let two notes go, and come back on the next strong beat. Alternate through 8th-note runs so neither arm tires.",
        success: "A slip costs you two notes or fewer. That matters more than the total.",
        pass: 0.87,
    },
    Slot {
        focus: "Controlled challenge",
        range: (1.9, 2.2),
        rhythms: &[Rhythm::Bursts5, Rhythm::Bursts3],
        colors: &[Colors::Original],
        source: (2.4, 4.8),
        bursts: (5.0, 24.0),
        burst_ms: 95.0,
        mixed: 0.5,
        skill: "A real chart at the edge of what you can do, with the original colours and bursts up to five notes.",
        approach: "Five-note bursts are strong-weak-strong-weak-strong: one relaxed ripple that starts and ends on the same hand. Loop the hardest section at 75% first.",
        success: "Above 85% once, without gripping harder. After that, a 2.2 to 2.4 star native chart is a fair next step.",
        pass: 0.85,
    },
];

/// The first four exercises are about seeing the note and choosing the zone, so they pass on notes
/// hit in the right colour. Only the last two ask for tight timing as well. Always read from here and
/// not from the stored exercise, so that existing sets follow the current rule.
pub fn passes_on_hits(slot: usize) -> bool {
    (1..=4).contains(&slot)
}

pub fn pass_mark(slot: usize) -> f64 {
    SLOTS[slot.clamp(1, 6) - 1].pass
}

/// The figure an exercise is judged by.
pub fn score(slot: usize, s: &crate::coach::Summary) -> f64 {
    if passes_on_hits(slot) { s.hit_rate() } else { s.accuracy }
}

pub fn success_text(slot: usize) -> String {
    let m = pass_mark(slot) * 100.0;
    let rule = if passes_on_hits(slot) { format!("To pass: hit {m:.0}% of the notes in the right colour. A little early or late is fine here.") } else { format!("To pass: {m:.0}% accuracy, where an OK counts half.") };
    format!("{} {rule}", SLOTS[slot.clamp(1, 6) - 1].success)
}

pub const SLOT_COUNT: usize = SLOTS.len();

pub fn slot_focus(i: usize) -> &'static str {
    SLOTS[i.min(5)].focus
}

fn vocaloid(e: &Entry) -> bool {
    let t = format!("{} {} {}", e.meta.artist, e.meta.title, e.meta.tags).to_lowercase();
    ["hatsune miku", "vocaloid", "kagamine", "megurine", "kasane teto", "初音ミク"].iter().any(|k| t.contains(k))
}

/// Cut long songs at the best breath between 1:30 and 2:20, so an exercise stays short.
fn trim(c: &mut Chart) {
    let first = c.first_time();
    if c.last_time() - first < 145_000.0 {
        return;
    }
    let best = c
        .notes
        .windows(2)
        .filter(|w| (90_000.0..140_000.0).contains(&(w[0].time - first)))
        .max_by(|a, b| (a[1].time - a[0].time).total_cmp(&(b[1].time - b[0].time)))
        .map(|w| w[0].time);
    if let Some(end) = best {
        c.notes.retain(|n| n.time <= end + 1.0);
        c.spans.retain(|s| s.end <= end + 1.0);
    }
}

struct Pick {
    score: f64,
    entry: Entry,
    chart: Chart,
    stars: f64,
    stats: Stats,
    recipe: Recipe,
}

fn try_slot(e: &Entry, src: &Chart, s: &Slot, range: (f64, f64), min_gap: f64, played: bool) -> Option<Pick> {
    let mut best: Option<Pick> = None;
    let mid = (range.0 + range.1) / 2.0;
    for &rhythm in s.rhythms {
        for &colors in s.colors {
            for thin in 0..=(if rhythm == Rhythm::Beats { 4 } else { 8 }) {
                let recipe = Recipe { rhythm, colors, thin, gradual: rhythm >= Rhythm::Bursts3, flat_scroll: true, keep_rolls: false };
                let mut c = simplify(src, &recipe);
                trim(&mut c);
                if c.notes.len() < 60 {
                    continue;
                }
                let stars = difficulty::chart_stars(&c);
                let st = stats(&c);
                let miss = (range.0 - stars).max(stars - range.1).max(0.0);
                if miss > 0.12 {
                    continue;
                }
                let b = st.bursts_per_min;
                if b < s.bursts.0 || b > s.bursts.1 || (s.bursts.1 > 0.0 && st.fastest_burst_ms < if min_gap > 0.0 { min_gap.min(s.burst_ms + 16.0).max(s.burst_ms - 8.0) } else { s.burst_ms }) {
                    continue;
                }
                let total = st.bursts.iter().sum::<usize>().max(1) as f64;
                let mixed = (st.mixed_bursts + st.alternating_bursts) as f64 / total;
                if mixed < s.mixed {
                    continue;
                }
                let mut score = 3.0 - (stars - mid).abs() * 5.0 - miss * 20.0;
                score -= thin as f64 * 0.1;
                score += if vocaloid(e) { 0.45 } else { 0.0 };
                score += if played { 0.35 } else { 0.0 };
                if s.bursts.1 > 0.0 {
                    // Slower bursts first: 130-150 ms apart is a comfortable place to learn them.
                    score -= ((132.0 - st.fastest_burst_ms).max(0.0)) / 40.0;
                    score += (b / 10.0).min(1.0) * 0.5;
                }
                score += mixed.min(0.8) * if s.mixed > 0.0 { 0.8 } else { 0.0 };
                if s.focus.contains("transitions") {
                    score += (st.color_change - 0.4) * 1.2;
                }
                if s.focus.contains("challenge") {
                    score += (st.longest_burst >= 5) as u8 as f64 * 0.6;
                }
                // Regular songs with a moderate pulse are easier to feel.
                score -= ((st.felt_bpm - 165.0).max(0.0) + (105.0 - st.felt_bpm).max(0.0)) / 60.0;
                if best.as_ref().is_none_or(|b| score > b.score) {
                    best = Some(Pick { score, entry: e.clone(), chart: c, stars, stats: st, recipe });
                }
            }
        }
    }
    best
}

fn describe(s: &Slot, range: (f64, f64), p: &Pick, played: bool) -> Info {
    let (e, st) = (&p.entry, &p.stats);
    let mut why = Vec::new();
    if played {
        why.push("you have already played it in osu!".to_string());
    }
    if vocaloid(e) {
        why.push("it is a Vocaloid track, so its phrasing is probably close to what you know from Project DIVA".into());
    }
    why.push(format!("it holds a steady {:.0} BPM", st.felt_bpm));
    let total: usize = st.bursts.iter().sum();
    if total > 0 {
        why.push(format!("its {}★ chart really does use bursts, {:.0} ms apart at the fastest", (e.stars * 10.0).round() / 10.0, st.fastest_burst_ms));
    }
    let mut pats = Vec::new();
    if total > 0 {
        let sizes: Vec<String> = [3, 4, 5].iter().zip(st.bursts).filter(|(_, n)| *n > 0).map(|(l, n)| format!("{n} × {l}-note")).collect();
        pats.push(format!("bursts: {}", sizes.join(", ")));
        pats.push(st.top_bursts.iter().take(4).map(|(c, n)| format!("{c} ×{n}")).collect::<Vec<_>>().join(", "));
    }
    let eg: usize = st.eighth_groups.iter().sum();
    if eg > 0 {
        pats.push(format!("{eg} 8th-note group{} of three or more", if eg == 1 { "" } else { "s" }));
    }
    pats.push(format!("{} notes, {:.1} per second, {:.0}% colour changes", st.notes, st.nps, st.color_change * 100.0));
    let mut ch = vec![format!("rhythm: {}", p.recipe.rhythm.label().to_lowercase()), format!("colours: {}", p.recipe.colors.label().to_lowercase())];
    if p.recipe.gradual && total > 0 {
        ch.push("bursts appear gradually".into());
    }
    if p.recipe.thin > 0 {
        ch.push(if p.recipe.thin < 4 { format!("lighter in {} of every 4 bars", p.recipe.thin) } else { "a sparse frame between bursts".into() });
    }
    ch.push("constant scroll, no drumrolls".into());
    Info {
        focus: s.focus.into(),
        why_song: { let t = why.join("; "); let mut c = t.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() + "." },
        skill: s.skill.into(),
        patterns: pats.join(" · "),
        target: range,
        measured: p.stars,
        approach: s.approach.into(),
        success: s.success.into(),
        pass: s.pass,
        original: format!("{} – {} [{}] mapped by {}", e.meta.display_artist(), e.meta.display_title(), e.meta.version, e.meta.creator),
        changes: ch.join("; "),
        note: String::new(),
        generated: false,
    }
}

/// Automatic sanity checks applied to everything we generate or import from a generator.
pub fn validate(c: &Chart, audio_ms: Option<f64>) -> Vec<String> {
    let mut v = Vec::new();
    if c.notes.is_empty() {
        return vec!["The chart has no notes.".into()];
    }
    if let Some(len) = audio_ms {
        if c.last_time() > len + 50.0 {
            v.push(format!("Notes continue {:.1} s past the end of the audio.", (c.last_time() - len) / 1000.0));
        }
    }
    if c.first_time() < 0.0 {
        v.push("Notes start before the audio does.".into());
    }
    let close = c.notes.windows(2).filter(|w| w[1].time - w[0].time < 45.0).count();
    if close > 0 {
        v.push(format!("{close} notes overlap or are closer than 45 ms, which a drum cannot play."));
    }
    let inside = c.notes.iter().filter(|n| c.spans.iter().any(|s| n.time > s.start + 1.0 && n.time < s.end - 1.0)).count();
    if inside > 0 {
        v.push(format!("{inside} notes sit inside drumrolls."));
    }
    let fold = pattern::tempo_fold(c.main_bpm());
    let off = c
        .notes
        .iter()
        .filter(|n| {
            let tp = c.timing_at(n.time);
            let b = (n.time - tp.time) / (tp.beat_len / fold);
            [4.0, 3.0, 6.0, 8.0].iter().all(|d| ((b * d).round() / d - b).abs() * tp.beat_len / fold > 9.0)
        })
        .count();
    if off * 25 > c.notes.len() {
        v.push(format!("{}% of notes are off the beat grid; the timing may be wrong.", off * 100 / c.notes.len()));
    }
    let st = stats(c);
    if st.nps_peak > (st.nps * 3.2).max(4.5) {
        v.push(format!("Difficulty spike: {:.1} notes per second at the busiest, {:.1} on average.", st.nps_peak, st.nps));
    }
    if st.fastest_burst_ms > 0.0 && st.fastest_burst_ms < 80.0 {
        v.push(format!("Very fast bursts ({:.0} ms apart) for a physical drum.", st.fastest_burst_ms));
    }
    if st.sv_max > st.sv_min * 1.6 {
        v.push("Scroll speed changes a lot; constant scroll is recommended.".into());
    }
    v
}

pub fn store(db: &Db, slot: usize, chart: &Chart, src: &Entry, info: &Info, file: &str) -> Result<String> {
    let dir = data_dir().join("charts");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{file}.osu"));
    std::fs::write(&path, chart.to_osu()).with_context(|| format!("writing {}", path.display()))?;
    let key = format!("training:{file}");
    library::insert(&db.conn, &Row {
        key: key.clone(),
        md5: file.into(),
        source: "taikowanko".into(),
        kind: "training".into(),
        set_key: key.clone(),
        osu: Ref::File(path),
        audio: src.audio.clone(),
        background: src.background.clone(),
        stamp: String::new(),
        stars: info.measured,
        stars_by: difficulty::CALCULATOR.into(),
        meta: chart.meta.clone(),
        stats: stats(chart),
    })?;
    library::set_offset(db, &key, src.offset_ms)?;
    db.conn.execute(
        "INSERT INTO training(slot,chart_key,created,info) VALUES(?1,?2,?3,?4) ON CONFLICT(chart_key) DO UPDATE SET slot=excluded.slot, info=excluded.info",
        params![slot as i64, key, now(), serde_json::to_string(info)?],
    )?;
    Ok(key)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Best score so far on an exercise, over every play that counts.
pub fn best(db: &Db, t: &Exercise) -> f64 {
    let v = crate::coach::sessions_of(db, &t.key).unwrap_or_default();
    v.iter().filter(|s| s.counts()).map(|s| score(t.slot, &s.summary)).fold(0.0, f64::max)
}

/// Metadata for a derived chart: the song's own credits stay, provenance is explicit.
pub fn brand(c: &mut Chart, src: &Entry, slot: usize, focus: &str, stars: f64) {
    c.meta.creator = "Taikowanko".into();
    c.meta.version = format!("Practice {slot:02} {focus} {stars:.2} (from {} by {})", src.meta.version, src.meta.creator);
    c.meta.tags = format!("taikowanko practice simplified derivative original-mapper:{} {}", src.meta.creator.replace(' ', "_"), src.meta.tags);
    c.meta.beatmap_id = 0;
    c.meta.set_id = -1;
}

/// What the last assessment says about bursts, used to place the set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    pub shift: f64,
    /// Bursts tighter than this are left out of the burst exercises, ms.
    pub min_gap: f64,
    pub note: String,
}

pub fn placement(h: &[crate::coach::Hit]) -> Placement {
    let rate = |f: &dyn Fn(&crate::coach::Hit) -> bool| {
        let v: Vec<_> = h.iter().filter(|x| x.subdiv.is_burst() && f(x)).collect();
        (v.len() >= 9).then(|| v.iter().filter(|x| x.verdict.good()).count() as f64 / v.len() as f64)
    };
    let mono = |x: &crate::coach::Hit| x.group.chars().all(|c| Some(c) == x.group.chars().next());
    let one = rate(&|x| x.group.len() == 3 && mono(x));
    let mix = rate(&|x| x.group.len() == 3 && !mono(x));
    let five = rate(&|x| x.group.len() == 5);
    let (Some(one), Some(mix)) = (one, mix) else { return Placement::default() };
    let p = |x: f64| format!("{:.0}%", x * 100.0);
    if one < 0.65 {
        Placement { shift: -0.1, min_gap: 122.0, note: format!("Your assessment showed bursts are still new ({} hit), so this set uses slower ones.", p(one)) }
    } else if mix < one - 0.15 {
        Placement { shift: 0.0, min_gap: 112.0, note: format!("In your assessment one-colour bursts held ({}) and mixed ones slipped ({}), so colour changes come in slowly.", p(one), p(mix)) }
    } else if mix > 0.9 && five.is_some_and(|f| f > 0.85) {
        Placement { shift: 0.15, min_gap: 95.0, note: "Your assessment went well through the five-note bursts, so this set starts a little higher.".into() }
    } else {
        Placement { shift: 0.0, min_gap: 105.0, note: String::new() }
    }
}

/// Build the set. `shift` moves every target range, e.g. +0.2 for the next set.
pub fn build_batch(db: &Db, level: &Level, avoid: &HashSet<String>) -> Result<Vec<Exercise>> {
    // Follow the player: a level around 1.8 uses the ranges as written.
    let place = crate::coach::sessions(db, 200)?
        .into_iter()
        .find(|s| s.activity == "Assessment")
        .and_then(|s| crate::coach::session_hits(db, s.id).ok())
        .map(|h| placement(&h))
        .unwrap_or_default();
    let shift = ((level.stars - 1.8) * 0.5).clamp(-0.15, 0.6) + place.shift;
    let all: Vec<Entry> = library::entries(db, "WHERE kind='native' AND excluded=0 AND audio_ref IS NOT NULL")?
        .into_iter()
        .filter(|e| e.stats.tempo_changes == 0 && e.stats.length_ms > 60_000.0 && !avoid.contains(&e.set_key))
        .filter(|e| e.audio.as_ref().is_some_and(Ref::exists))
        .collect();
    if all.is_empty() {
        bail!("No native taiko charts with audio were found. Scan your library first.");
    }
    let played: HashSet<String> = {
        let mut q = db.conn.prepare(&format!("SELECT DISTINCT c.set_key FROM (SELECT chart_key FROM sessions WHERE {}) s JOIN charts c ON c.key=s.chart_key", crate::coach::OWN))?;
        q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::<(usize, Pick)>::new());
    let threads = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 8);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                while let Some(e) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let Ok(src) = e.load() else { continue };
                    for (i, s) in SLOTS.iter().enumerate() {
                        if e.stars < s.source.0 || e.stars > s.source.1 + shift {
                            continue;
                        }
                        let range = (s.range.0 + shift, s.range.1 + shift);
                        if let Some(p) = try_slot(e, &src, s, range, place.min_gap, played.contains(&e.set_key)) {
                            found.lock().unwrap().push((i, p));
                        }
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort_by(|a, b| b.1.score.total_cmp(&a.1.score).then_with(|| a.1.entry.key.cmp(&b.1.entry.key)));
    let mut used: HashSet<String> = HashSet::new();
    let mut chosen: Vec<(usize, Pick)> = Vec::new();
    // Burst exercises have the fewest candidates, so they choose first.
    for i in [2, 3, 5, 4, 1, 0] {
        let title = |p: &Pick| p.entry.meta.title.to_lowercase();
        let Some(k) = found.iter().position(|(j, p)| *j == i && !used.contains(&p.entry.set_key) && !used.contains(&title(p))) else { continue };
        let (_, p) = found.remove(k);
        used.insert(p.entry.set_key.clone());
        used.insert(title(&p));
        chosen.push((i, p));
    }
    if chosen.is_empty() {
        bail!("None of the installed charts could be simplified into the target range. Your current set was kept.");
    }
    // Swap old for new in one step: a failure anywhere leaves the current set in place.
    let tx = db.conn.unchecked_transaction()?;
    tx.execute("DELETE FROM charts WHERE key IN (SELECT chart_key FROM training WHERE slot > 0)", [])?;
    tx.execute("DELETE FROM training WHERE slot > 0", [])?;
    let mut out = Vec::new();
    for (i, mut p) in chosen {
        let s = &SLOTS[i];
        let range = (s.range.0 + shift, s.range.1 + shift);
        let mut info = describe(s, range, &p, played.contains(&p.entry.set_key));
        if s.bursts.1 > 0.0 && !place.note.is_empty() {
            info.why_song = format!("{} {}", info.why_song, place.note);
        }
        info.note = validate(&p.chart, None).join(" ");
        brand(&mut p.chart, &p.entry, i + 1, s.focus, p.stars);
        let id = library::hex(&<md5::Md5 as md5::Digest>::digest(p.chart.to_osu()))[..10].to_string();
        let key = store(db, i + 1, &p.chart, &p.entry, &info, &format!("tw{:02}-{id}", i + 1))?;
        db.set(&format!("source:{key}"), &p.entry.set_key)?;
        out.push(Exercise { slot: i + 1, key, info });
    }
    tx.commit()?;
    out.sort_by_key(|e| e.slot);
    Ok(out)
}

pub fn list(db: &Db) -> Result<Vec<Exercise>> {
    let mut q = db.conn.prepare("SELECT slot,chart_key,info FROM training ORDER BY slot,created")?;
    let v = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(v.filter_map(|r| r.ok()).filter_map(|(s, key, i)| Some(Exercise { slot: s as usize, key, info: serde_json::from_str(&i).ok()? })).collect())
}
