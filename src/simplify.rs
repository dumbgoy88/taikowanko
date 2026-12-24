//! Derive easier practice versions of an existing chart.
//!
//! Notes are never moved and never added, so whatever survives keeps the original mapper's timing.
//! What survives is decided by musical weight (downbeat > beat > "&" > "e/a"), group boundaries and
//! accents, not by counting every second note. Rhythm and colour are independent controls.

use crate::chart::{Chart, Kind, Note, SpanKind};
use crate::pattern::{Group, groups, tempo_fold};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, PartialOrd, Ord, Hash)]
pub enum Rhythm {
    /// One note per beat at most.
    Beats,
    /// Up to 8th notes, in short runs.
    Eighths,
    /// 8ths plus three-note bursts.
    Bursts3,
    /// 8ths plus bursts up to five.
    Bursts5,
    Original,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, PartialOrd, Ord, Hash)]
pub enum Colors {
    /// Single-note practice: every note is a red Don.
    AllDon,
    /// Single-note practice: every note is a blue Ka.
    AllKa,
    /// Whole phrases of Don, then whole phrases of Ka.
    Runs,
    /// One colour per group.
    PerGroup,
    /// At most one switch inside a group.
    OneSwitch,
    Original,
}

impl Colors {
    pub const ALL: [Colors; 6] = [Colors::Original, Colors::OneSwitch, Colors::PerGroup, Colors::Runs, Colors::AllDon, Colors::AllKa];
    pub fn label(self) -> &'static str {
        match self {
            Colors::AllDon => "Don only",
            Colors::AllKa => "Ka only",
            Colors::Runs => "Don / Ka runs",
            Colors::PerGroup => "One colour per group",
            Colors::OneSwitch => "One switch per group",
            Colors::Original => "As charted",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Colors::AllDon => "Pure rhythm practice, every note on the centre.",
            Colors::AllKa => "Pure rhythm practice, every note on the rim.",
            Colors::Runs => "Two measures of Don, two of Ka. The switch only comes between phrases.",
            Colors::PerGroup => "Every burst is a single colour, so you read its shape and not its contents.",
            Colors::OneSwitch => "Bursts may change colour once.",
            Colors::Original => "The full pattern.",
        }
    }
}

impl Rhythm {
    pub const ALL: [Rhythm; 5] = [Rhythm::Beats, Rhythm::Eighths, Rhythm::Bursts3, Rhythm::Bursts5, Rhythm::Original];
    pub fn label(self) -> &'static str {
        match self {
            Rhythm::Beats => "Beats only",
            Rhythm::Eighths => "Up to 8th notes",
            Rhythm::Bursts3 => "8ths + bursts of 3",
            Rhythm::Bursts5 => "8ths + bursts of 5",
            Rhythm::Original => "As charted",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Recipe {
    pub rhythm: Rhythm,
    pub colors: Colors,
    /// 0..=4: in this many bars out of four, drop off-beat notes. 5..=8: additionally keep only the
    /// strongest beats in (thin - 4) bars out of four. Bursts are never thinned.
    pub thin: u8,
    /// Hold bursts back at the start and let them become more frequent.
    pub gradual: bool,
    pub flat_scroll: bool,
    pub keep_rolls: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe { rhythm: Rhythm::Eighths, colors: Colors::Original, thin: 0, gradual: true, flat_scroll: true, keep_rolls: false }
    }
}

/// Musical position of a note on the folded grid.
fn weight(c: &Chart, fold: f64, n: &Note, g: &Group, pos: usize) -> f64 {
    let tp = c.timing_at(n.time);
    let beat = tp.beat_len / fold;
    let beats = (n.time - tp.time) / beat;
    let on = |div: f64| ((beats * div).round() / div - beats).abs() < 0.07;
    let bar = (beats.round() as i64).rem_euclid(4);
    let mut w = if on(1.0) {
        match bar {
            0 => 5.0,
            2 => 4.2,
            _ => 3.6,
        }
    } else if on(2.0) {
        2.0
    } else {
        1.0
    };
    if n.big {
        w += 1.5;
    }
    if g.len >= 3 {
        // The note a burst lands on, and the one it starts from, carry the phrase.
        if pos + 1 == g.len {
            w += 0.8;
        } else if pos == 0 {
            w += 0.5;
        }
    }
    w
}

pub fn simplify(src: &Chart, r: &Recipe) -> Chart {
    let mut c = src.clone();
    c.mode = 1;
    let fold = tempo_fold(src.main_bpm());
    let gs = groups(src);
    let n = &src.notes;
    let mut keep = vec![true; n.len()];
    let beat = |t: f64| src.timing_at(t).beat_len / fold;
    let measures = src.measures(src.last_time());
    // Bars of four felt beats, whatever tempo the file was written at.
    let bar_of = |t: f64| {
        let i = measures.partition_point(|m| *m <= t + 2.0).saturating_sub(1);
        if fold < 0.9 { i / 2 } else { i }
    };

    if r.rhythm != Rhythm::Original {
        let mut w = vec![0.0; n.len()];
        for g in &gs {
            for p in 0..g.len {
                w[g.start + p] = weight(src, fold, &n[g.start + p], g, p);
            }
        }
        keep.fill(false);
        let mut burst_member = vec![false; n.len()];
        if matches!(r.rhythm, Rhythm::Bursts3 | Rhythm::Bursts5) {
            let max = if r.rhythm == Rhythm::Bursts3 { 3 } else { 5 };
            let total = gs.iter().filter(|g| g.is_burst()).count();
            let (mut seen, mut last_end) = (0usize, f64::MIN);
            for g in gs.iter().filter(|g| g.is_burst()) {
                let progress = seen as f64 / total.max(1) as f64;
                seen += 1;
                // Gradual introduction: none in the first eighth, then every 2nd or 3rd, later all.
                let allowed = !r.gradual || match progress {
                    p if p < 0.12 => false,
                    p if p < 0.4 => seen % 3 == 0,
                    p if p < 0.7 => seen % 2 == 0,
                    _ => true,
                };
                if !allowed {
                    continue;
                }
                // Trim to a stretch that ends on the strongest landing note.
                let len = g.len.min(max);
                let len = if len == 4 { 3 } else { len };
                let best = (0..=g.len - len).max_by(|a, b| {
                    let s = |o: usize| w[g.start + o + len - 1] * 1.5 + w[g.start + o];
                    s(*a).total_cmp(&s(*b))
                });
                let a = g.start + best.unwrap_or(0);
                let rest = beat(n[a].time) * 0.9;
                if n[a].time - last_end < rest {
                    continue;
                }
                for i in a..a + len {
                    keep[i] = true;
                    burst_member[i] = true;
                }
                last_end = n[a + len - 1].time;
            }
        }
        let min_gap = if r.rhythm == Rhythm::Beats { 0.93 } else { 0.46 };
        let mut order: Vec<usize> = (0..n.len()).filter(|i| !keep[*i]).collect();
        order.sort_by(|a, b| w[*b].total_cmp(&w[*a]).then(a.cmp(b)));
        for i in order {
            let gap = beat(n[i].time) * min_gap;
            let ok = |j: usize| {
                let need = if burst_member[j] { gap.max(beat(n[i].time) * 0.46) } else { gap };
                (n[i].time - n[j].time).abs() >= need
            };
            let left = (0..i).rev().take_while(|j| n[i].time - n[*j].time < gap * 2.5).filter(|j| keep[*j]).all(ok);
            let right = (i + 1..n.len()).take_while(|j| n[*j].time - n[i].time < gap * 2.5).filter(|j| keep[*j]).all(ok);
            keep[i] = left && right;
        }
        if r.rhythm != Rhythm::Beats {
            // Long unbroken 8th runs are a stamina test, not a reading exercise: breathe every 7.
            let mut run = 0;
            let mut prev: Option<usize> = None;
            for i in 0..n.len() {
                if !keep[i] {
                    continue;
                }
                let close = prev.is_some_and(|p| n[i].time - n[p].time < beat(n[i].time) * 0.6);
                run = if close { run + 1 } else { 1 };
                if run > 7 && w[i] < 3.0 && !burst_member[i] {
                    keep[i] = false;
                    run = 0;
                } else {
                    prev = Some(i);
                }
            }
        }
        if r.thin > 0 {
            for i in 0..n.len() {
                // Which bars are thinned repeats every four bars, so repeated phrases stay alike.
                let slot = [3, 1, 2, 0][bar_of(n[i].time) % 4];
                if keep[i] && !burst_member[i] && slot < r.thin as usize {
                    let strong_only = r.rhythm == Rhythm::Beats || slot + 4 < r.thin as usize;
                    keep[i] = w[i] >= if strong_only { 4.0 } else { 3.0 };
                }
            }
        }
    }
    c.notes = n.iter().zip(&keep).filter(|(_, k)| **k).map(|(n, _)| *n).collect();
    if r.keep_rolls {
        // Only slow, short rolls are worth practising at this level.
        c.spans.retain(|s| s.end - s.start < 2500.0 && matches!(s.kind, SpanKind::Roll { .. }));
    } else {
        c.spans.clear();
    }
    if r.flat_scroll {
        for s in &mut c.scroll {
            s.sv = 1.0;
        }
    }
    recolor(&mut c, r.colors);
    c
}

/// Apply a colour simplification in place. Also used live, for single-note practice on any chart.
pub fn recolor(c: &mut Chart, mode: Colors) {
    match mode {
        Colors::Original => return,
        Colors::AllDon => c.notes.iter_mut().for_each(|n| n.kind = Kind::Don),
        Colors::AllKa => c.notes.iter_mut().for_each(|n| n.kind = Kind::Ka),
        Colors::Runs => {
            let fold = tempo_fold(c.main_bpm());
            let m = c.measures(c.last_time());
            let per = if fold < 0.9 { 4 } else { 2 };
            let first = c.first_time();
            let start = m.partition_point(|x| *x <= first + 2.0).saturating_sub(1);
            for n in &mut c.notes {
                let i = m.partition_point(|x| *x <= n.time + 2.0).saturating_sub(1);
                n.kind = if (i.saturating_sub(start) / per) % 2 == 0 { Kind::Don } else { Kind::Ka };
            }
        }
        Colors::PerGroup | Colors::OneSwitch => {
            for g in groups(c) {
                let s = &mut c.notes[g.start..g.start + g.len];
                if mode == Colors::PerGroup {
                    let don = s.iter().filter(|n| n.kind == Kind::Don).count() * 2;
                    let k = match don.cmp(&g.len) {
                        std::cmp::Ordering::Greater => Kind::Don,
                        std::cmp::Ordering::Less => Kind::Ka,
                        _ => s[0].kind,
                    };
                    s.iter_mut().for_each(|n| n.kind = k);
                } else if let Some(sw) = s.windows(2).position(|w| w[0].kind != w[1].kind) {
                    let k = s[sw + 1].kind;
                    s[sw + 1..].iter_mut().for_each(|n| n.kind = k);
                }
            }
        }
    }
    // Big notes on a changed colour would be a different accent; keep them as ordinary notes.
    if matches!(mode, Colors::AllDon | Colors::AllKa | Colors::Runs) {
        c.notes.iter_mut().for_each(|n| n.big = false);
    }
}
