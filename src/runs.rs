//! Seven-note runs that change colour: a ladder that follows the player, and a later check of what
//! stayed. Tempo moves on repeated success, not on one lucky round, and the work stops when it no
//! longer goes anywhere.

use crate::chart::Chart;
use crate::coach::{Hit, Session};
use crate::db::Db;
use crate::drill::{bars_to_notes, drill_chart};
use crate::plan::Rng;
use crate::ui::play::{Aids, PlaySpec};
use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Four routes over the drum, two starting in the centre and two on the rim.
pub const ROUTES: [&str; 4] = ["D-D-K-K-D-D-K---", "K-K-D-D-K-K-D---", "D-K-D-D-K-D-D---", "K-D-K-K-D-K-K---"];
/// Never drilled, so that playing them says something about runs in general.
const UNSEEN: [&str; 2] = ["D-K-K-D-K-D-D---", "K-D-D-K-D-K-K---"];
pub const NOTES: usize = 28;
const START: f64 = 76.0;
const STEP: f64 = 4.0;
const RANGE: (f64, f64) = (60.0, 112.0);
pub const LADDER: &str = "Run drill";
pub const RECALL: &str = "Run recall";
const MEMORY: &str = "runs";
const HOUR: i64 = 3600;

fn tempo(b: f64) -> f64 {
    b.clamp(RANGE.0, RANGE.1)
}

/// One block as it was played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub bpm: f64,
    pub right: usize,
    pub notes: usize,
    /// Runs without a single slip.
    pub whole: usize,
    pub runs: usize,
    pub unseen: bool,
}

impl Round {
    pub fn of(bpm: f64, h: &[Hit], unseen: bool) -> Round {
        let runs: Vec<&[Hit]> = h.chunk_by(|_, b| b.pos != 0).collect();
        Round {
            bpm,
            right: h.iter().filter(|x| x.verdict.good()).count(),
            notes: h.len(),
            whole: runs.iter().filter(|r| r.iter().all(|x| x.verdict.good())).count(),
            runs: runs.len(),
            unseen,
        }
    }
    pub fn clean(&self) -> bool {
        self.right + 2 >= NOTES && self.whole >= 3
    }
    pub fn line(&self) -> String {
        format!("{} of {} notes, {} of {} runs whole", self.right, self.notes, self.whole, self.runs)
    }
}

/// Decides what comes after each block.
#[derive(Clone, Debug, PartialEq)]
pub struct Ladder {
    seed: u64,
    pub bpm: f64,
    pub blocks: usize,
    pub rounds: Vec<Round>,
    streak: u32,
    drops: u32,
    pub unseen: bool,
    pub done: bool,
}

impl Ladder {
    pub fn new(seed: u64, bpm: f64, blocks: usize) -> Ladder {
        Ladder { seed, bpm: tempo(bpm), blocks, rounds: vec![], streak: 0, drops: 0, unseen: false, done: false }
    }

    /// The first block repeats each route once so there is something to hold on to; after that the
    /// order is shuffled and has to be read.
    pub fn bars(&self) -> Vec<&'static str> {
        if self.unseen {
            return UNSEEN.to_vec();
        }
        if self.rounds.is_empty() {
            return vec![ROUTES[0], ROUTES[0], ROUTES[1], ROUTES[1]];
        }
        let mut r = Rng((self.seed ^ (self.rounds.len() as u64 * 0x9E37_79B9)) | 1);
        let mut v = ROUTES.to_vec();
        (1..4).rev().for_each(|i| v.swap(i, r.below(i + 1)));
        v
    }

    pub fn chart(&self) -> Chart {
        drill_chart("Colour runs", self.bpm, bars_to_notes(&self.bars(), self.bpm, 0.0))
    }

    /// Tempo of the last block that held together.
    pub fn held(&self) -> Option<Round> {
        self.rounds.iter().rev().find(|r| !r.unseen && r.clean()).copied()
    }

    pub fn record(&mut self, r: Round) {
        self.rounds.push(r);
        if self.unseen {
            self.done = true;
            return;
        }
        if r.clean() {
            (self.streak, self.drops) = (self.streak + 1, 0);
            if self.streak == 2 {
                (self.streak, self.bpm) = (0, tempo(self.bpm + STEP));
            }
        } else {
            self.streak = 0;
            if r.right < 22 {
                (self.drops, self.bpm) = (self.drops + 1, tempo(self.bpm - STEP));
            } else {
                self.drops = 0;
            }
        }
        if self.rounds.len() >= self.blocks || self.drops == 2 {
            match self.held() {
                Some(h) => (self.unseen, self.bpm) = (true, h.bpm),
                None => self.done = true,
            }
        }
    }

    /// Shown while the next block is counted in.
    pub fn status(&self) -> (String, String) {
        let title = if self.unseen { "Different road".into() } else { format!("Block {} of {}, {:.0} BPM", self.rounds.len() + 1, self.blocks, self.bpm) };
        let tip = match self.rounds.last() {
            _ if self.unseen => "Two runs you have not drilled, at a tempo you held.".into(),
            None => "Keep the bounce going. The colour changes underneath it.".into(),
            Some(r) => r.line(),
        };
        (title, tip)
    }

    /// What the whole drill amounts to, in one sentence.
    pub fn verdict(&self) -> String {
        let mut s = match self.held() {
            Some(h) => format!("You held these runs at {:.0} BPM.", h.bpm),
            None if self.drops == 2 => "Two blocks in a row came apart, so this stopped early. Next time starts slower.".into(),
            None => "No block held together yet, so the tempo stayed down. That is what it is for.".into(),
        };
        if let Some(u) = self.rounds.last().filter(|r| r.unseen) {
            s += &format!(" On the two you had never drilled: {} of {} notes.", u.right, u.notes);
        }
        s
    }
}

/// What to check again later.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub bpm: f64,
    /// Notes hit in the block it comes from, when that block had the same four routes.
    pub right: Option<usize>,
    pub at: i64,
    /// Hours until it is worth asking; grows each time the runs are still there.
    pub wait: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// Where the next ladder starts.
    pub start: Option<f64>,
    pub probe: Option<Probe>,
}

pub fn memory(db: &Db) -> Memory {
    db.get(MEMORY).unwrap_or_default()
}

/// A probe is due after a night's sleep, not after a good warm-up.
pub fn due(m: &Memory, now: i64) -> Option<Probe> {
    m.probe.filter(|p| now - p.at >= p.wait * HOUR)
}

/// The same, unless something was played within the hour: warm hands answer a different question.
pub fn offered(m: &Memory, newest_first: &[Session], now: i64) -> Option<Probe> {
    due(m, now).filter(|_| newest_first.first().is_none_or(|s| now - s.started > HOUR))
}

/// A second go, or one that was restarted, says nothing about last night. Ask again tomorrow.
pub fn postpone(db: &Db, p: &Probe, now: i64) -> Result<()> {
    db.set(MEMORY, &Memory { probe: Some(Probe { at: now, wait: 18, ..*p }), ..memory(db) })
}

pub fn after_ladder(db: &Db, l: &Ladder, now: i64) -> Result<()> {
    let mut m = memory(db);
    match l.held() {
        Some(h) => {
            let mixed = l.rounds.iter().skip(1).any(|r| *r == h);
            m = Memory { start: Some(h.bpm), probe: Some(Probe { bpm: h.bpm, right: mixed.then_some(h.right), at: now, wait: 18 }) };
        }
        None => m.start = Some(l.bpm),
    }
    db.set(MEMORY, &m)
}

fn stayed(p: &Probe, right: usize) -> bool {
    right >= p.right.unwrap_or(NOTES).min(24)
}

pub fn after_recall(db: &Db, p: &Probe, right: usize, now: i64) -> Result<()> {
    let ok = stayed(p, right);
    let wait = if ok { (p.wait * 4).min(24 * 14) } else { 18 };
    let start = tempo(if ok { p.bpm } else { p.bpm - 2.0 * STEP });
    db.set(MEMORY, &Memory { start: Some(start), probe: Some(Probe { bpm: start, right: ok.then_some(right), at: now, wait }) })
}

fn days(p: &Probe, now: i64) -> &'static str {
    if now - p.at < 40 * HOUR { "Yesterday" } else { "Last time" }
}

pub fn recall_text(p: &Probe, right: usize, now: i64) -> String {
    let mut s = match p.right {
        Some(b) => format!("{} {b} of {NOTES} at {:.0} BPM. Today, first thing: {right}.", days(p, now), p.bpm),
        None => format!("{right} of {NOTES} at {:.0} BPM, first thing.", p.bpm),
    };
    s += if stayed(p, right) { " It stayed." } else { " Some of it went, as it does. The next runs start a little slower." };
    s
}

pub fn ladder_spec(db: &Db, seed: u64, blocks: usize) -> PlaySpec {
    let l = Ladder::new(seed, memory(db).start.unwrap_or(START), blocks);
    let mut s = PlaySpec::drill("Colour runs", l.chart());
    s.activity = LADDER.into();
    s.subtitle = "Seven notes, changing colour. The tempo follows you.".into();
    s.ladder = Some(l);
    s
}

/// The four routes once, cold, with nothing on the lane to lean on.
pub fn recall_spec(p: &Probe) -> PlaySpec {
    let bars = [ROUTES[0], ROUTES[2], ROUTES[1], ROUTES[3]];
    let mut s = PlaySpec::drill("Colour runs, from memory", drill_chart("Colour runs, from memory", p.bpm, bars_to_notes(&bars, p.bpm, 0.0)));
    s.activity = RECALL.into();
    s.aids = Aids::Hidden;
    s
}

/// Seconds a ladder takes if every block is played at its starting tempo, count-ins included.
pub fn seconds(l: &Ladder) -> f64 {
    l.blocks as f64 * (5.0 * 240.0 / l.bpm + 0.9) + 3.0 * 240.0 / l.bpm
}
