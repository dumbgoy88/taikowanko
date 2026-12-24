//! Rhythm grid, note grouping, burst/triplet classification and sticking suggestions.

use crate::chart::{Chart, Kind, Note};
use serde::{Deserialize, Serialize};

/// Spacing of a group relative to the beat.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Subdiv {
    /// Half a beat: "1 & 2 &".
    Eighth,
    /// A third of a beat: a genuine musical triplet, "1 trip let".
    Triplet,
    /// A quarter of a beat: "1 e & a". Three of these in a row are a burst, not a triplet.
    Sixteenth,
    /// A sixth of a beat.
    Sextuplet,
    ThirtySecond,
    /// A full beat or slower.
    Beat,
    Other,
}

impl Subdiv {
    pub fn from_beats(b: f64) -> Subdiv {
        const T: [(f64, Subdiv); 5] = [
            (0.5, Subdiv::Eighth),
            (1.0 / 3.0, Subdiv::Triplet),
            (0.25, Subdiv::Sixteenth),
            (1.0 / 6.0, Subdiv::Sextuplet),
            (0.125, Subdiv::ThirtySecond),
        ];
        if b >= 0.9 {
            return Subdiv::Beat;
        }
        let (d, s) = T.iter().map(|(v, s)| ((b - v).abs() / v, *s)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        if d < 0.12 { s } else { Subdiv::Other }
    }
    pub fn beats(self) -> f64 {
        match self {
            Subdiv::Eighth => 0.5,
            Subdiv::Triplet => 1.0 / 3.0,
            Subdiv::Sixteenth => 0.25,
            Subdiv::Sextuplet => 1.0 / 6.0,
            Subdiv::ThirtySecond => 0.125,
            Subdiv::Beat | Subdiv::Other => 1.0,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Subdiv::Eighth => "8th notes",
            Subdiv::Triplet => "triplets",
            Subdiv::Sixteenth => "16th notes",
            Subdiv::Sextuplet => "fast triplets (sextuplets)",
            Subdiv::ThirtySecond => "32nd notes",
            Subdiv::Beat => "whole beats",
            Subdiv::Other => "mixed spacing",
        }
    }
    pub fn is_burst(self) -> bool {
        matches!(self, Subdiv::Sixteenth | Subdiv::Sextuplet | Subdiv::ThirtySecond | Subdiv::Triplet)
    }
}

/// Fast charts are often timed at double the felt tempo. Halving those keeps "16th note" meaning
/// the same physical thing across the library. Slow tempos are left alone: a 60 BPM drill of 16ths
/// is still 16ths.
pub fn tempo_fold(bpm: f64) -> f64 {
    let mut f = 1.0;
    if !(1.0..5000.0).contains(&bpm) {
        return 1.0;
    }
    while bpm * f >= 215.0 {
        f /= 2.0;
    }
    while bpm * f < 38.0 {
        f *= 2.0;
    }
    f
}

/// A run of evenly spaced notes that reads (and is played) as one unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub start: usize,
    pub len: usize,
    /// Average spacing in ms (0 for single notes).
    pub gap_ms: f64,
    pub subdiv: Subdiv,
    /// Position of the first note inside its beat, 0.0..1.0, on the folded grid.
    pub phase: f64,
    /// Silence before the group in ms.
    pub rest_before: f64,
}

impl Group {
    pub fn colors(&self, notes: &[Note]) -> String {
        notes[self.start..self.start + self.len].iter().map(|n| n.kind.letter()).collect()
    }
    /// Fast enough that it must be read and struck as a unit.
    pub fn is_burst(&self) -> bool {
        self.len >= 3 && self.subdiv.is_burst()
    }
    /// Starts off the beat and lands on or runs past the next one.
    pub fn crosses_beat(&self) -> bool {
        self.len > 1 && self.phase > 0.02 && self.phase + self.subdiv.beats() * (self.len - 1) as f64 > 0.98
    }
}

pub fn groups(chart: &Chart) -> Vec<Group> {
    let n = &chart.notes;
    let fold = tempo_fold(chart.main_bpm());
    let mut out: Vec<Group> = Vec::new();
    if n.is_empty() {
        return out;
    }
    let beat = |t: f64| chart.timing_at(t).beat_len / fold;
    let gaps: Vec<f64> = n.windows(2).map(|w| w[1].time - w[0].time).collect();
    // A gap joins two notes when it is at most ~half a beat and not clearly longer than
    // either neighbouring gap; that is how the eye chunks them on the lane.
    let joined = |i: usize| -> bool {
        let g = gaps[i];
        if g > beat(n[i].time) * 0.56 {
            return false;
        }
        let left = if i > 0 { gaps[i - 1] } else { f64::MAX };
        let right = gaps.get(i + 1).copied().unwrap_or(f64::MAX);
        g <= left * 1.3 && g <= right * 1.3
    };
    let mut start = 0;
    for i in 0..n.len() {
        let last = i + 1 == n.len();
        if last || !joined(i) {
            let len = i + 1 - start;
            let gap_ms = if len > 1 { (n[i].time - n[start].time) / (len - 1) as f64 } else { 0.0 };
            let tp = chart.timing_at(n[start].time);
            let b = tp.beat_len / fold;
            let mut phase = ((n[start].time - tp.time) / b).rem_euclid(1.0);
            if phase > 0.97 {
                phase = 0.0;
            }
            out.push(Group {
                start,
                len,
                gap_ms,
                subdiv: if len > 1 { Subdiv::from_beats(gap_ms / b) } else { Subdiv::Beat },
                phase,
                rest_before: if start == 0 { 1e6 } else { gaps[start - 1] },
            });
            start = i + 1;
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Hand {
    L,
    R,
}

impl Hand {
    pub fn flip(self) -> Hand {
        if self == Hand::L { Hand::R } else { Hand::L }
    }
    pub fn letter(self) -> char {
        if self == Hand::L { 'L' } else { 'R' }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize, Default)]
pub enum Sticking {
    /// Alternate inside a group, restart every group with the lead hand (利き手始動).
    #[default]
    LeadReset,
    /// Never play the same hand twice in a row (交互).
    Alternate,
}

/// Suggested hands. These are a teaching aid, not a rule.
pub fn sticking(chart: &Chart, groups: &[Group], style: Sticking, lead: Hand) -> Vec<Hand> {
    let mut out = vec![lead; chart.notes.len()];
    let mut next = lead;
    for g in groups {
        if style == Sticking::LeadReset {
            // Reset only when there is time to do so; after a very short breath, keep alternating.
            let b = chart.timing_at(chart.notes[g.start].time).beat_len / tempo_fold(chart.main_bpm());
            if g.rest_before >= (b * 0.45).max(170.0) {
                next = lead;
            }
        }
        for i in g.start..g.start + g.len {
            out[i] = next;
            if chart.notes[i].big && style == Sticking::LeadReset {
                next = lead;
            } else {
                next = next.flip();
            }
        }
    }
    out
}

/// Sticking for a bare colour pattern, used by the pattern library.
pub fn alternate_from(len: usize, lead: Hand) -> Vec<Hand> {
    (0..len).map(|i| if i % 2 == 0 { lead } else { lead.flip() }).collect()
}

pub fn color_changes(notes: &[Note]) -> usize {
    notes.windows(2).filter(|w| w[0].kind != w[1].kind).count()
}

pub fn parse_colors(s: &str) -> Vec<Kind> {
    s.chars().filter_map(Kind::from_letter).collect()
}

/// Counting syllables for a 4/4 bar in 16ths or triplets.
pub fn count_label(subdiv: Subdiv, step: usize) -> String {
    match subdiv {
        Subdiv::Triplet => {
            let b = step / 3 % 4 + 1;
            [b.to_string(), "trip".into(), "let".into()][step % 3].clone()
        }
        _ => {
            let b = step / 4 % 4 + 1;
            [b.to_string(), "e".into(), "&".into(), "a".into()][step % 4].clone()
        }
    }
}
