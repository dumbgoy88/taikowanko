//! Hit judging. The same state machine runs live practice, replay analysis and tests.

use crate::chart::{Kind, Note};
use crate::pattern::Hand;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Zone {
    LeftKa,
    LeftDon,
    RightDon,
    RightKa,
}

impl Zone {
    pub const ALL: [Zone; 4] = [Zone::LeftKa, Zone::LeftDon, Zone::RightDon, Zone::RightKa];
    pub fn kind(self) -> Kind {
        match self {
            Zone::LeftDon | Zone::RightDon => Kind::Don,
            _ => Kind::Ka,
        }
    }
    /// The side of the drum. Only equals the striking hand if the player keeps hands on their own side.
    pub fn side(self) -> Hand {
        match self {
            Zone::LeftKa | Zone::LeftDon => Hand::L,
            _ => Hand::R,
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        ["Left Ka", "Left Don", "Right Don", "Right Ka"][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Windows {
    pub great: f64,
    pub ok: f64,
    pub miss: f64,
}

impl Windows {
    /// osu!taiko windows (half width, ms) for an overall difficulty.
    pub fn from_od(od: f64) -> Windows {
        let r = |a: f64, b: f64, c: f64| if od > 5.0 { b + (c - b) * (od - 5.0) / 5.0 } else { b - (b - a) * (5.0 - od) / 5.0 };
        Windows { great: r(50.0, 35.0, 20.0), ok: r(120.0, 80.0, 50.0), miss: r(135.0, 95.0, 70.0) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Verdict {
    Great,
    Ok,
    /// Struck in time, but on the other zone.
    WrongColor,
    /// Struck, but outside the OK window.
    BadTiming,
    /// Never struck.
    Missed,
}

impl Verdict {
    pub fn good(self) -> bool {
        matches!(self, Verdict::Great | Verdict::Ok)
    }
    pub fn accuracy(self) -> f64 {
        match self {
            Verdict::Great => 1.0,
            Verdict::Ok => 0.5,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NoteResult {
    pub verdict: Verdict,
    /// Hit time minus note time; negative is early.
    pub delta: Option<f64>,
    pub zone: Option<Zone>,
    /// Both hands landed on a large note.
    pub strong: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Matching {
    /// osu!: only the oldest unjudged note can be struck.
    Osu,
    /// Practice: if you skipped a note and hit the next one cleanly, credit the one you hit.
    /// Otherwise one missed note makes the following hits look "early", hiding the real error.
    Nearest,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Press {
    pub time: f64,
    pub zone: Zone,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    /// Index of the note judged by this press.
    Note(usize, NoteResult),
    StrongBonus(usize),
    /// Counted towards a drumroll or spinner.
    Roll,
    /// Nothing nearby to hit.
    Stray,
}

pub struct Judge {
    notes: Vec<Note>,
    pub results: Vec<Option<NoteResult>>,
    pub windows: Windows,
    pub matching: Matching,
    /// Rhythm-only practice: either zone is accepted.
    pub any_zone: bool,
    pub strays: Vec<Press>,
    pub presses: Vec<Press>,
    /// Drumrolls and spinners (start, end): strikes inside belong to them, not to the next note.
    pub spans: Vec<(f64, f64)>,
    pub roll_hits: usize,
    /// Playback speed. Note times are chart time; hardware limits are real time.
    pub speed: f64,
    missed: Vec<usize>,
    front: usize,
    last_big: Option<(usize, Press)>,
}

pub const STRONG_WINDOW_MS: f64 = 30.0;

impl Judge {
    pub fn new(notes: Vec<Note>, windows: Windows, matching: Matching) -> Judge {
        Judge {
            results: vec![None; notes.len()],
            notes,
            windows,
            matching,
            any_zone: false,
            strays: Vec::new(),
            presses: Vec::new(),
            spans: Vec::new(),
            roll_hits: 0,
            speed: 1.0,
            missed: Vec::new(),
            front: 0,
            last_big: None,
        }
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    fn miss(&mut self, i: usize) {
        self.results[i] = Some(NoteResult { verdict: Verdict::Missed, delta: None, zone: None, strong: false });
        self.missed.push(i);
    }

    /// Notes missed since the last call, however they were found out.
    pub fn take_missed(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.missed)
    }

    /// Mark notes whose window has passed.
    pub fn advance(&mut self, now: f64) {
        while self.front < self.notes.len() {
            let i = self.front;
            if self.results[i].is_none() {
                if now <= self.notes[i].time + self.windows.ok {
                    break;
                }
                self.miss(i);
            }
            self.front += 1;
        }
    }

    /// A strike with nothing left to hit may still be a very late attempt at the note before it.
    /// Calling that "never struck" would hide what is usually uncorrected audio delay.
    fn late_attempt(&mut self, p: Press) -> Option<Outcome> {
        let i = (0..self.front).rev().next()?;
        let d = p.time - self.notes[i].time;
        let old = self.results[i]?;
        if self.matching != Matching::Nearest || old.verdict != Verdict::Missed || d > self.windows.ok + 90.0 * self.speed {
            return None;
        }
        let r = NoteResult { verdict: Verdict::BadTiming, delta: Some(d), zone: Some(p.zone), strong: false };
        self.results[i] = Some(r);
        Some(Outcome::Note(i, r))
    }

    pub fn press(&mut self, p: Press) -> Outcome {
        self.advance(p.time);
        self.presses.push(p);
        if let Some((i, first)) = self.last_big {
            if p.time - first.time <= STRONG_WINDOW_MS * self.speed && p.zone != first.zone && p.zone.kind() == first.zone.kind() {
                self.last_big = None;
                if let Some(r) = &mut self.results[i] {
                    r.strong = true;
                }
                return Outcome::StrongBonus(i);
            }
        }
        let open = |s: &Self, from: usize| (from..s.notes.len()).find(|&i| s.results[i].is_none());
        if self.matching == Matching::Nearest {
            // Mashing a roll must not eat the note that follows it. A note from before the roll may
            // still be struck late.
            if let Some(&(start, _)) = self.spans.iter().find(|s| p.time >= s.0 - 1.0 && p.time < s.1) {
                if open(self, self.front).is_none_or(|i| self.notes[i].time > start) {
                    self.roll_hits += 1;
                    return Outcome::Roll;
                }
            }
        }
        let Some(mut i) = open(self, self.front) else {
            return self.late_attempt(p).unwrap_or_else(|| {
                self.strays.push(p);
                Outcome::Stray
            });
        };
        if self.matching == Matching::Nearest {
            while let Some(j) = open(self, i + 1) {
                let next = self.notes[j];
                let (a, b) = ((p.time - self.notes[i].time).abs(), (p.time - next.time).abs());
                let color_fix = next.kind == p.zone.kind() && self.notes[i].kind != p.zone.kind();
                if p.time > self.notes[i].time && (b < a * 0.6 || (color_fix && b < a)) {
                    // Striking a later note settles the earlier one: hands do not go back in time.
                    self.miss(i);
                    i = j;
                } else {
                    break;
                }
            }
        }
        let n = self.notes[i];
        let delta = p.time - n.time;
        if delta < -self.windows.miss {
            return self.late_attempt(p).unwrap_or_else(|| {
                self.strays.push(p);
                Outcome::Stray
            });
        }
        let verdict = if !self.any_zone && p.zone.kind() != n.kind {
            Verdict::WrongColor
        } else if delta.abs() < self.windows.great {
            Verdict::Great
        } else if delta.abs() < self.windows.ok {
            Verdict::Ok
        } else {
            Verdict::BadTiming
        };
        let r = NoteResult { verdict, delta: Some(delta), zone: Some(p.zone), strong: false };
        self.results[i] = Some(r);
        self.last_big = (n.big && verdict.good()).then_some((i, p));
        Outcome::Note(i, r)
    }

    /// Close the run: everything not yet struck is a miss.
    pub fn finish(&mut self) {
        self.advance(f64::INFINITY);
    }

    pub fn accuracy(&self) -> f64 {
        let done: Vec<_> = self.results.iter().flatten().collect();
        if done.is_empty() {
            return 1.0;
        }
        done.iter().map(|r| r.verdict.accuracy()).sum::<f64>() / done.len() as f64
    }

    pub fn count(&self, v: Verdict) -> usize {
        self.results.iter().flatten().filter(|r| r.verdict == v).count()
    }

    pub fn combo(&self) -> usize {
        self.results[..].iter().rev().skip_while(|r| r.is_none()).take_while(|r| r.is_some_and(|r| r.verdict.good())).count()
    }

    pub fn max_combo(&self) -> usize {
        let (mut best, mut run) = (0, 0);
        for r in self.results.iter().flatten() {
            run = if r.verdict.good() { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    }
}
