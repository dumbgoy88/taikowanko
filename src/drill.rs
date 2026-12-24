//! Click-backed exercises written as small text grids, plus the introductory assessment.

use crate::chart::{Chart, Kind, Note, TimingPoint};
use crate::pattern::{Hand, Subdiv};

/// A titled stretch of a drill, shown to the player and used to split the results.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub start: f64,
    pub end: f64,
    pub label: String,
    pub tip: String,
    /// The hand asked to begin each group, when the exercise prescribes one.
    pub lead: Option<Hand>,
}

/// One bar: 'D', 'K' (upper-case = big via 'B'/'P' is not needed), '-' rest. The number of cells
/// sets the subdivision: 4, 8, 12 (triplets) or 16 per bar.
pub fn bars_to_notes(bars: &[&str], bpm: f64, start: f64) -> Vec<Note> {
    let bar = 240_000.0 / bpm;
    let mut out = Vec::new();
    for (b, text) in bars.iter().enumerate() {
        let cells: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && *c != '|').collect();
        for (i, c) in cells.iter().enumerate() {
            if let Some(kind) = Kind::from_letter(*c) {
                out.push(Note { time: start + b as f64 * bar + i as f64 * bar / cells.len() as f64, kind, big: false });
            }
        }
    }
    out
}

pub fn drill_chart(title: &str, bpm: f64, notes: Vec<Note>) -> Chart {
    let mut c = Chart { od: 3.0, timing: vec![TimingPoint { time: 0.0, beat_len: 60000.0 / bpm, meter: 4 }], notes, ..Default::default() };
    c.meta.title = title.into();
    c.meta.artist = "Taikowanko".into();
    c.meta.creator = "Taikowanko".into();
    c.meta.version = format!("{bpm:.0} BPM drill");
    c
}

/// A looping exercise for one colour pattern.
pub fn pattern_drill(colors: &str, subdiv: Subdiv, bpm: f64, repeats: usize) -> Chart {
    let cells = match subdiv {
        Subdiv::Eighth => 8,
        Subdiv::Triplet => 12,
        Subdiv::Sextuplet => 24,
        Subdiv::ThirtySecond => 32,
        _ => 16,
    };
    // Leave at least one beat of rest after the group; long groups get a whole bar each.
    let beat = cells / 4;
    let span = colors.len().div_ceil(beat) * beat + beat;
    let slot = if span <= cells / 2 { cells / 2 } else { span.div_ceil(cells) * cells };
    let bar_ms = 240_000.0 / bpm;
    let mut notes = Vec::new();
    for r in 0..repeats {
        for (i, c) in colors.chars().enumerate() {
            if let Some(kind) = Kind::from_letter(c) {
                notes.push(Note { time: (r * slot + i) as f64 * bar_ms / cells as f64, kind, big: false });
            }
        }
    }
    drill_chart(&format!("{colors} ({})", subdiv.name()), bpm, notes)
}

/// The introductory assessment: about two and a half minutes, one idea at a time.
pub fn assessment(bpm: f64, dominant: Hand) -> (Chart, Vec<Section>) {
    let lead = |h: Hand| if h == Hand::R { "right" } else { "left" };
    let off = dominant.flip();
    let parts: Vec<(&str, String, Option<Hand>, Vec<&str>)> = vec![
        ("Centre, on the beat", "Red notes, middle of the drum. Let the stick fall and bounce.".into(), None, vec!["DDDD", "DDDD", "DDDD"]),
        ("Rim, on the beat", "Blue notes, outer edge.".into(), None, vec!["KKKK", "KKKK", "KKKK"]),
        ("Centre and rim, taking turns", "Same speed, only the zone changes.".into(), None, vec!["DKDK", "DKDK", "DKDK"]),
        ("Repeated colours, twice as fast", "Alternate your hands: it halves the work.".into(), None, vec!["D-D-DDD-", "K-K-KKK-", "DDDDD---"]),
        ("Switching inside 8ths", "Read pairs, not single notes.".into(), None, vec!["DDKKDDK-", "KKDDKKD-", "DKKDDKK-"]),
        (
            "Bursts of three, one colour",
            "One quick phrase, then breathe. da-da-DUM.".into(),
            None,
            vec!["DDD-----DDD-----", "KKK-----KKK-----", "DDD-----KKK-----"],
        ),
        ("Bursts of three, mixed", "See the whole shape before you swing.".into(), None, vec!["DDK-----KKD-----", "DKD-----KDK-----", "DKK-----KDD-----"]),
        ("Bursts of five", "Loose wrists. Let the sticks do it.".into(), None, vec!["DDDDD-----------", "KKKKK-----------", "DDKDD-----------"]),
        ("Spaced sight-reading", "Something you have not seen. Plenty of time.".into(), None, vec!["D-K-", "-KD-", "KD-D", "K--K"]),
        ("Dense sight-reading", "Something new again, closer together. Missing some is expected.".into(), None, vec!["D-KDK-D-", "KDD-DKK-", "D-KKD-DK"]),
        (
            "Your leading hand",
            format!("Start every group with your {} hand.", lead(dominant)),
            Some(dominant),
            vec!["DDD-----DDD-----", "DDD-----DDD-----"],
        ),
        ("Your other hand", format!("Same groups, but start with your {} hand.", lead(off)), Some(off), vec!["DDD-----DDD-----", "DDD-----DDD-----"]),
    ];
    let bar = 240_000.0 / bpm;
    let (mut t, mut notes, mut sections) = (0.0, Vec::new(), Vec::new());
    for (label, tip, lead, bars) in parts {
        let end = t + bars.len() as f64 * bar;
        notes.extend(bars_to_notes(&bars, bpm, t));
        sections.push(Section { start: t, end, label: label.into(), tip, lead });
        t = end + bar; // one bar of rest, during which the next title is readable
    }
    (drill_chart("First assessment", bpm, notes), sections)
}

/// Even strokes for calibration and warm-ups.
pub fn steady(bpm: f64, beats: usize, kinds: &[Kind], per_beat: usize) -> Chart {
    let step = 60000.0 / bpm / per_beat as f64;
    let notes = (0..beats * per_beat).map(|i| Note { time: i as f64 * step, kind: kinds[i % kinds.len()], big: false }).collect();
    drill_chart("Steady strokes", bpm, notes)
}
