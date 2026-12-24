//! Chart characteristics and "where will this get hard, and why" for one player's level.

use crate::chart::{Chart, SpanKind};
use crate::pattern::{self, Group, Subdiv, groups, tempo_fold};
use serde::{Deserialize, Serialize};

/// Bump when the meaning of any stored statistic changes; cached rows are then recomputed.
pub const STATS_VERSION: u32 = 4;

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub version: u32,
    pub notes: usize,
    pub don: usize,
    pub ka: usize,
    pub big: usize,
    pub rolls: usize,
    pub swells: usize,
    /// First to last object.
    pub length_ms: f64,
    pub bpm: f64,
    pub bpm_min: f64,
    pub bpm_max: f64,
    /// `bpm` folded into the range where a 16th note is a burst.
    pub felt_bpm: f64,
    pub tempo_changes: usize,
    pub sv_min: f64,
    pub sv_max: f64,
    pub sv_changes: usize,
    pub nps: f64,
    /// Busiest 4 seconds.
    pub nps_peak: f64,
    /// Fraction of neighbouring notes that change colour.
    pub color_change: f64,
    /// Bursts of 3, 4, 5, 6, 7, 8+ notes.
    pub bursts: [usize; 6],
    /// The same sizes at 8th-note spacing. Below ~2.4 stars these are what "groups" look like.
    pub eighth_groups: [usize; 6],
    pub longest_burst: usize,
    pub fastest_burst_ms: f64,
    pub triplet_groups: usize,
    pub bursts_per_min: f64,
    /// Bursts of one colour / strictly alternating / mixed.
    pub mono_bursts: usize,
    pub alternating_bursts: usize,
    pub mixed_bursts: usize,
    /// Groups that start off the beat and run across it.
    pub crossing_groups: usize,
    pub offbeat_starts: usize,
    /// Entropy (bits) of note-to-note spacing: 0 = metronome, ~2+ = varied.
    pub rhythm_variety: f64,
    /// Gaps of two beats or more per minute.
    pub rests_per_min: f64,
    pub longest_run: usize,
    /// Most frequent burst colourings.
    pub top_bursts: Vec<(String, usize)>,
    pub tags: Vec<String>,
}

pub fn stats(c: &Chart) -> Stats {
    let gs = groups(c);
    let n = &c.notes;
    let len = (c.last_time() - c.first_time()).max(1.0);
    let mins = len / 60000.0;
    let bpm = c.main_bpm();
    let mut s = Stats {
        version: STATS_VERSION,
        notes: n.len(),
        don: n.iter().filter(|n| n.kind == crate::chart::Kind::Don).count(),
        big: n.iter().filter(|n| n.big).count(),
        rolls: c.spans.iter().filter(|s| matches!(s.kind, SpanKind::Roll { .. })).count(),
        swells: c.spans.iter().filter(|s| matches!(s.kind, SpanKind::Swell { .. })).count(),
        length_ms: len,
        bpm,
        felt_bpm: bpm * tempo_fold(bpm),
        ..Default::default()
    };
    s.ka = s.notes - s.don;
    let used: Vec<f64> = n.iter().map(|x| c.timing_at(x.time).bpm()).collect();
    s.bpm_min = used.iter().cloned().fold(bpm, f64::min);
    s.bpm_max = used.iter().cloned().fold(bpm, f64::max);
    s.tempo_changes = used.windows(2).filter(|w| (w[0] - w[1]).abs() > 0.5).count();
    let sv: Vec<f64> = n.iter().map(|x| c.sv_at(x.time)).collect();
    s.sv_min = sv.iter().cloned().fold(f64::MAX, f64::min).min(10.0);
    s.sv_max = sv.iter().cloned().fold(0.0, f64::max);
    s.sv_changes = sv.windows(2).filter(|w| (w[0] / w[1] - 1.0).abs() > 0.08).count();
    s.nps = n.len() as f64 / (len / 1000.0).max(1.0);
    let mut j = 0;
    for i in 0..n.len() {
        while n[i].time - n[j].time > 4000.0 {
            j += 1;
        }
        s.nps_peak = s.nps_peak.max((i - j + 1) as f64 / 4.0);
    }
    if n.len() > 1 {
        s.color_change = pattern::color_changes(n) as f64 / (n.len() - 1) as f64;
    }
    s.fastest_burst_ms = f64::MAX;
    let mut top: std::collections::HashMap<String, usize> = Default::default();
    // Ordered, so the sum below is identical on every run.
    let mut spacing: std::collections::BTreeMap<i32, f64> = Default::default();
    for w in n.windows(2) {
        let b = (w[1].time - w[0].time) / c.timing_at(w[0].time).beat_len * (s.felt_bpm / bpm);
        *spacing.entry(((b * 12.0).round() as i32).min(48)).or_default() += 1.0;
    }
    let total: f64 = spacing.values().sum();
    s.rhythm_variety = spacing.values().map(|v| v / total).map(|p| -p * p.log2()).sum::<f64>().max(0.0);
    let beat = 60000.0 / s.felt_bpm;
    let mut run = 0;
    for (i, g) in gs.iter().enumerate() {
        if g.rest_before >= beat * 1.95 && i > 0 {
            s.rests_per_min += 1.0 / mins;
            run = 0;
        }
        run += g.len;
        s.longest_run = s.longest_run.max(run);
        if g.len >= 2 && g.crosses_beat() {
            s.crossing_groups += 1;
        }
        if g.len >= 2 && g.phase > 0.1 {
            s.offbeat_starts += 1;
        }
        if g.len >= 3 && g.subdiv == Subdiv::Triplet {
            s.triplet_groups += 1;
        }
        if g.len >= 3 && g.subdiv == Subdiv::Eighth {
            s.eighth_groups[(g.len - 3).min(5)] += 1;
        }
        if g.is_burst() {
            s.bursts[(g.len - 3).min(5)] += 1;
            s.longest_burst = s.longest_burst.max(g.len);
            s.fastest_burst_ms = s.fastest_burst_ms.min(g.gap_ms);
            let col = g.colors(n);
            let ch = pattern::color_changes(&n[g.start..g.start + g.len]);
            match ch {
                0 => s.mono_bursts += 1,
                c if c == g.len - 1 => s.alternating_bursts += 1,
                _ => s.mixed_bursts += 1,
            }
            if g.len <= 7 {
                *top.entry(col).or_default() += 1;
            }
        }
    }
    if s.fastest_burst_ms == f64::MAX {
        s.fastest_burst_ms = 0.0;
    }
    s.bursts_per_min = s.bursts.iter().sum::<usize>() as f64 / mins.max(0.1);
    let mut t: Vec<_> = top.into_iter().collect();
    t.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    t.truncate(6);
    s.top_bursts = t;
    let mut tag = |b: bool, t: &str| {
        if b {
            s.tags.push(t.into())
        }
    };
    let bursts: usize = s.bursts.iter().sum();
    tag(bursts == 0, "no bursts");
    tag(bursts > 0 && s.longest_burst == 3, "3-note bursts");
    tag((4..=5).contains(&s.longest_burst), "5-note bursts");
    tag(s.longest_burst > 5, "long bursts");
    tag(s.triplet_groups >= 3, "triplets");
    tag(s.sv_changes as f64 > 6.0 * mins && s.sv_max > s.sv_min * 1.4, "scroll changes");
    tag(s.tempo_changes > 1, "tempo changes");
    tag(s.rolls + s.swells > 6, "many rolls");
    tag(s.big > 12, "big notes");
    s
}

/// What we currently believe is comfortable. Starts from defaults or replays, then practice data.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Level {
    /// Star rating the player handles at roughly 90%.
    pub stars: f64,
    pub nps: f64,
    /// Longest burst played reliably.
    pub burst: usize,
    /// Fastest comfortable note spacing inside a burst, ms.
    pub burst_ms: f64,
}

impl Default for Level {
    fn default() -> Self {
        Level { stars: 1.6, nps: 2.2, burst: 2, burst_ms: 190.0 }
    }
}

#[derive(Clone, Debug)]
pub struct HardSpot {
    pub start: f64,
    pub end: f64,
    pub score: f64,
    pub reasons: Vec<String>,
}

/// The sections most likely to be hard for `level`, with reasons that point at the notes.
/// This describes the chart. It is not evidence about the player.
pub fn hard_spots(c: &Chart, level: &Level, max: usize) -> Vec<HardSpot> {
    let gs = groups(c);
    let n = &c.notes;
    if n.is_empty() {
        return vec![];
    }
    let measures = c.measures(c.last_time());
    // Charts written at half/double tempo get windows of similar real length.
    let span = if tempo_fold(c.main_bpm()) < 0.9 { 4 } else { 2 };
    let mut out = Vec::new();
    for i in 0..measures.len() {
        let (a, b) = (measures[i], measures.get(i + span).copied().unwrap_or(c.last_time() + 1.0));
        let r = c.note_range(a, b);
        if r.len() < 3 || b - a > 15000.0 {
            continue;
        }
        let inside: Vec<&Group> = gs.iter().filter(|g| r.contains(&g.start)).collect();
        let mut why: Vec<(f64, String)> = Vec::new();
        let nps = r.len() as f64 / ((b - a) / 1000.0);
        if nps > level.nps * 1.15 {
            why.push(((nps / level.nps - 1.0) * 1.2, format!("{:.1} notes per second, against about {:.1} you are used to", nps, level.nps)));
        }
        let bursts: Vec<&&Group> = inside.iter().filter(|g| g.is_burst()).collect();
        if let Some(g) = bursts.iter().max_by_key(|g| g.len) {
            if g.len > level.burst {
                let col = g.colors(n);
                let shown = if col.len() > 12 { format!("{}…", &col[..12]) } else { col };
                why.push(((g.len - level.burst) as f64 * 0.35, format!("{}-note burst {} ({}, {:.0} ms apart)", g.len, shown, g.subdiv.name(), g.gap_ms)));
            }
            let fast = bursts.iter().map(|g| g.gap_ms).fold(f64::MAX, f64::min);
            if fast < level.burst_ms * 0.85 {
                why.push(((level.burst_ms / fast - 1.0) * 0.8, format!("fast strokes: {fast:.0} ms between notes")));
            }
        }
        if bursts.len() >= 3 {
            why.push((0.12 * bursts.len() as f64, format!("{} bursts close together, little time to reset", bursts.len())));
        }
        let mixed = bursts.iter().filter(|g| pattern::color_changes(&n[g.start..g.start + g.len]) > 0).count();
        if mixed > 0 {
            why.push((0.22 * mixed as f64, format!("{mixed} burst{} switch between centre and rim midway", if mixed == 1 { "" } else { "s" })));
        }
        let cross = inside.iter().filter(|g| g.len >= 3 && g.crosses_beat()).count();
        if cross > 0 {
            why.push((0.15 * cross as f64, "groups that start off the beat".into()));
        }
        let kinds: std::collections::HashSet<Subdiv> = inside.iter().filter(|g| g.len > 1).map(|g| g.subdiv).collect();
        if kinds.contains(&Subdiv::Triplet) && kinds.contains(&Subdiv::Sixteenth) {
            why.push((0.5, "triplets and 16ths mixed: the spacing changes feel".into()));
        }
        let sv: Vec<f64> = n[r.clone()].iter().map(|x| c.sv_at(x.time)).collect();
        let (lo, hi) = sv.iter().fold((f64::MAX, 0f64), |a, b| (a.0.min(*b), a.1.max(*b)));
        if hi > lo * 1.25 {
            why.push(((hi / lo - 1.0) * 0.5, format!("scroll speed changes ×{:.2} mid-section", hi / lo)));
        }
        if c.spans.iter().any(|s| s.end > a - 1.0 && s.end < b - 300.0) {
            why.push((0.25, "you must re-enter cleanly right after a roll".into()));
        }
        why.sort_by(|a, b| b.0.total_cmp(&a.0));
        let score: f64 = why.iter().map(|w| w.0).sum();
        if score > 0.25 {
            out.push(HardSpot { start: a, end: b, score, reasons: why.into_iter().take(4).map(|w| w.1).collect() });
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<HardSpot> = Vec::new();
    for h in out {
        if kept.len() == max {
            break;
        }
        if kept.iter().all(|k| h.end <= k.start + 1.0 || h.start >= k.end - 1.0) {
            kept.push(h);
        }
    }
    kept.sort_by(|a, b| a.start.total_cmp(&b.start));
    kept
}

pub fn clock(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
