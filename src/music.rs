//! Lightweight music analysis: waveform, banded onset strength, tempo and beat grid.
//! Used for "Why these notes?" and for songs that have no chart. No models, no GPU.

use crate::audio::{Pcm, RATE};
use rustfft::{FftPlanner, num_complex::Complex};
use serde::{Deserialize, Serialize};

const WIN: usize = 1024;
const HOP: usize = 240; // 5 ms
pub const HOP_MS: f64 = HOP as f64 * 1000.0 / RATE as f64;
const BANDS: usize = 24;

/// Per-5ms features. Values are normalised so that a typical strong onset is about 1.
#[derive(Clone, Serialize, Deserialize)]
pub struct Features {
    pub duration_ms: f64,
    /// Peak absolute amplitude per hop, 0..1.
    pub wave: Vec<f32>,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
    pub onset: Vec<f32>,
    /// Share of the spectrum that rose together: high for drums, low for a sung or held pitch.
    pub broad: Vec<f32>,
}

pub fn analyze(pcm: &Pcm) -> Features {
    let x = pcm.mono();
    let hops = x.len() / HOP + 1;
    let mut plan = FftPlanner::<f32>::new();
    let fft = plan.plan_fft_forward(WIN);
    let window: Vec<f32> = (0..WIN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WIN as f32).cos()).collect();
    // Log-spaced band edges from 40 Hz to 16 kHz.
    let edge = |b: usize| (40.0 * (400f32).powf(b as f32 / BANDS as f32) * WIN as f32 / RATE as f32).max(b as f32 + 1.0) as usize;
    let edges: Vec<usize> = (0..=BANDS).map(edge).collect();
    let hz = |bin: usize| bin as f32 * RATE as f32 / WIN as f32;
    let mut f = Features {
        duration_ms: pcm.duration_ms(),
        wave: Vec::with_capacity(hops),
        low: vec![0.0; hops],
        mid: vec![0.0; hops],
        high: vec![0.0; hops],
        onset: vec![0.0; hops],
        broad: vec![0.0; hops],
    };
    let mut buf = vec![Complex::new(0.0, 0.0); WIN];
    let mut hist = vec![vec![0f32; BANDS]; 3];
    for h in 0..hops {
        let c = h * HOP;
        let seg = &x[c.min(x.len())..(c + HOP).min(x.len())];
        f.wave.push(seg.iter().fold(0f32, |a, b| a.max(b.abs())));
        for i in 0..WIN {
            let k = c as isize + i as isize - WIN as isize / 2;
            let v = if k >= 0 { x.get(k as usize).copied().unwrap_or(0.0) } else { 0.0 };
            buf[i] = Complex::new(v * window[i], 0.0);
        }
        fft.process(&mut buf);
        let mut bands = vec![0f32; BANDS];
        for b in 0..BANDS {
            let (lo, hi) = (edges[b], edges[b + 1].max(edges[b] + 1).min(WIN / 2));
            let e: f32 = buf[lo.min(hi - 1)..hi].iter().map(|c| c.norm_sqr()).sum::<f32>() / (hi - lo.min(hi - 1)) as f32;
            bands[b] = (1.0 + e * 40.0).ln();
        }
        let old = &hist[h % 3]; // three hops ago
        let mut rising = 0;
        for b in 0..BANDS {
            let d = (bands[b] - old[b]).max(0.0);
            let center = hz(edges[b]);
            if center < 160.0 {
                f.low[h] += d;
            } else if center < 3000.0 {
                f.mid[h] += d;
            } else {
                f.high[h] += d;
            }
            f.onset[h] += d;
            rising += (d > 0.35) as usize;
        }
        f.broad[h] = rising as f32 / BANDS as f32;
        hist[h % 3] = bands;
    }
    for v in [&mut f.low, &mut f.mid, &mut f.high, &mut f.onset] {
        // Subtract the local average, then scale by the 98th percentile.
        let n = v.len();
        let mut pre = vec![0f64; n + 1];
        for i in 0..n {
            pre[i + 1] = pre[i] + v[i] as f64;
        }
        let w = 40;
        let mut out: Vec<f32> = (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(w), (i + w + 1).min(n));
                (v[i] - ((pre[b] - pre[a]) / (b - a) as f64) as f32).max(0.0)
            })
            .collect();
        let mut s = out.clone();
        s.sort_by(f32::total_cmp);
        let p = s[(s.len() as f64 * 0.98) as usize % s.len()].max(1e-6);
        out.iter_mut().for_each(|x| *x /= p);
        *v = out;
    }
    f
}

impl Features {
    fn idx(&self, ms: f64) -> usize {
        ((ms / HOP_MS).round().max(0.0) as usize).min(self.onset.len().saturating_sub(1))
    }
    /// Peak of an envelope within +-25 ms.
    pub fn peak(v: &[f32], center: usize) -> f32 {
        let a = center.saturating_sub(5);
        v[a.min(v.len())..(center + 6).min(v.len())].iter().cloned().fold(0.0, f32::max)
    }
    pub fn at(&self, ms: f64) -> NoteSound {
        let i = self.idx(ms);
        NoteSound {
            low: Self::peak(&self.low, i),
            mid: Self::peak(&self.mid, i),
            high: Self::peak(&self.high, i),
            onset: Self::peak(&self.onset, i),
            broad: Self::peak(&self.broad, i),
        }
    }
}

/// What the audio measurably does at a note.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoteSound {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub onset: f32,
    pub broad: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Guess {
    KickLike,
    SnareLike,
    HatLike,
    Tonal,
    Weak,
}

impl NoteSound {
    pub fn guess(&self) -> Guess {
        if self.onset < 0.28 {
            Guess::Weak
        } else if self.broad > 0.5 && self.high > 0.4 {
            Guess::SnareLike
        } else if self.low > 0.45 && self.low >= self.mid * 0.8 {
            Guess::KickLike
        } else if self.high > 0.4 && self.high > self.mid * 1.2 {
            Guess::HatLike
        } else {
            Guess::Tonal
        }
    }
}

impl Guess {
    pub fn text(self) -> &'static str {
        match self {
            Guess::KickLike => "a low thump (often a kick drum or bass note)",
            Guess::SnareLike => "a sharp, full-range hit (often a snare or clap)",
            Guess::HatLike => "a bright tick (often a hi-hat or consonant)",
            Guess::Tonal => "a new pitch or syllable (often voice or melody)",
            Guess::Weak => "no clear attack in the audio",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Guess::KickLike => "low thump",
            Guess::SnareLike => "sharp hit",
            Guess::HatLike => "bright tick",
            Guess::Tonal => "pitch/voice",
            Guess::Weak => "quiet",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BeatGrid {
    pub bpm: f64,
    /// Time of a downbeat, ms.
    pub offset: f64,
    /// 0..1, how much sharper the grid is than a random one.
    pub confidence: f64,
    /// Local tempo disagrees with the global one in places.
    pub unsteady: bool,
    /// Set when the player corrected it by hand.
    pub manual: bool,
}

fn grid_score(env: &[f32], bpm: f64, phase_ms: f64) -> f64 {
    let step = 60000.0 / bpm / HOP_MS;
    let (mut t, mut s, mut n) = (phase_ms / HOP_MS, 0.0, 0);
    while t < env.len() as f64 - 1.0 {
        if t >= 0.0 {
            let i = t as usize;
            let f = (t - i as f64) as f32;
            s += (env[i] * (1.0 - f) + env[i + 1] * f) as f64;
            n += 1;
        }
        t += step;
    }
    s / n.max(1) as f64
}

fn best_phase(env: &[f32], bpm: f64) -> (f64, f64) {
    let period = 60000.0 / bpm;
    let steps = (period / 2.5) as usize;
    (0..steps)
        .map(|k| k as f64 * 2.5)
        .map(|p| (grid_score(env, bpm, p), p))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, 0.0))
}

/// Fraction of 20 s stretches whose own best phase disagrees with the global grid.
fn wander(env: &[f32], bpm: f64, phase: f64) -> f64 {
    let period = 60000.0 / bpm;
    let seg = (20000.0 / HOP_MS) as usize;
    let mean = env.iter().sum::<f32>() as f64 / env.len().max(1) as f64;
    let (mut off, mut total) = (0, 0);
    for s in (0..env.len().saturating_sub(seg)).step_by(seg) {
        let (ls, lp) = best_phase(&env[s..s + seg], bpm);
        if ls < mean * 1.5 {
            continue;
        }
        let d = (lp - (phase - s as f64 * HOP_MS).rem_euclid(period)).abs();
        let d = d.min(period - d);
        total += 1;
        // Half a beat off is an accent choice, not a tempo change.
        off += (d > period * 0.12 && (d - period / 2.0).abs() > period * 0.12) as usize;
    }
    if total < 3 { 0.0 } else { off as f64 / total as f64 }
}

/// Estimate a constant-tempo grid. Always presented as an estimate the player can correct.
pub fn beat_grid(f: &Features) -> BeatGrid {
    // Light smoothing makes the fine search tolerant of 5 ms quantisation.
    let e = &f.onset;
    let env: Vec<f32> = (0..e.len())
        .map(|i| {
            let g = |k: isize| e.get((i as isize + k).max(0) as usize).copied().unwrap_or(0.0).min(2.0);
            g(0) * 0.4 + (g(-1) + g(1)) * 0.22 + (g(-2) + g(2)) * 0.08
        })
        .collect();
    let mean = env.iter().sum::<f32>() / env.len().max(1) as f32;
    let max_lag = (60000.0 / 60.0 / HOP_MS) as usize;
    let ac: Vec<f64> = (0..=max_lag * 4)
        .map(|lag| {
            let n = env.len().saturating_sub(lag);
            (0..n).step_by(2).map(|i| ((env[i] - mean) * (env[i + lag] - mean)) as f64).sum::<f64>() / n.max(1) as f64
        })
        .collect();
    let at = |lag: f64| {
        let i = lag as usize;
        if i + 1 >= ac.len() { 0.0 } else { ac[i] + (ac[i + 1] - ac[i]) * lag.fract() }
    };
    let mut cands: Vec<(f64, f64)> = (0..=1400)
        .map(|k| 60.0 + k as f64 * 0.1)
        .map(|bpm| {
            let lag = 60000.0 / bpm / HOP_MS;
            // Support from the beat, its multiples up to a bar, and its even subdivisions (which
            // is what separates 180 BPM from a spurious 120), with a mild preference near 130.
            let s = at(lag) + at(lag * 2.0) * 0.6 + at(lag * 4.0) * 0.8 + at(lag / 2.0) * 0.35 + at(lag / 4.0) * 0.2;
            let prior = (-0.5 * ((bpm / 130.0).log2() / 0.7).powi(2)).exp();
            (s * prior, bpm)
        })
        .collect();
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut tops: Vec<f64> = Vec::new();
    for (_, b) in &cands {
        if tops.iter().all(|t| (t / b - 1.0).abs() > 0.03) {
            tops.push(*b);
            if tops.len() == 4 {
                break;
            }
        }
    }
    let rough = tops.first().copied().unwrap_or(120.0);
    let search = |lo: f64, hi: f64, step: f64| {
        let n = ((hi - lo) / step) as usize;
        (0..=n)
            .map(|k| lo + k as f64 * step)
            .map(|b| {
                let (s, p) = best_phase(&env, b);
                (s, b, p)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    };
    // A 3:2 mistake (120 for 180) fits locally but its phase wanders; prefer a steady alternative.
    let fine = |r: f64| {
        let c = search(r * 0.985, r * 1.015, 0.05);
        search(c.1 - 0.06, c.1 + 0.06, 0.01)
    };
    let mut pick = fine(rough);
    let first_wander = wander(&env, pick.1, pick.2);
    if first_wander > 0.25 {
        for r in [1.5, 4.0 / 3.0, 2.0 / 3.0, 0.75] {
            if (60.0..=215.0).contains(&(rough * r)) {
                let alt = fine(rough * r);
                if wander(&env, alt.1, alt.2) < 0.15 && alt.0 > pick.0 * 0.75 {
                    pick = alt;
                    break;
                }
            }
        }
    }
    let (score, mut bpm, mut phase) = pick;
    // Produced music is overwhelmingly at whole (sometimes half) BPM; accept it if it costs nothing.
    for q in [1.0, 2.0] {
        let r = (bpm * q).round() / q;
        let (s, p) = best_phase(&env, r);
        if s > score * 0.97 {
            (bpm, phase) = (r, p);
            break;
        }
    }
    // Off-beat hi-hats can outweigh the beat itself; the low end usually knows better.
    let half = 30000.0 / bpm;
    let weigh = |p: f64| grid_score(&env, bpm, p) + 1.3 * grid_score(&f.low, bpm, p);
    if weigh(phase + half) > weigh(phase) * 1.12 {
        phase += half;
    }
    let random = mean as f64;
    let confidence = ((score / random.max(1e-6) - 1.0) / 4.0).clamp(0.0, 1.0);
    // Downbeat: the beat-in-four carrying the most low-frequency energy.
    let period = 60000.0 / bpm;
    let down = (0..4)
        .map(|k| (grid_score(&f.low, bpm / 4.0, phase + k as f64 * period) + 0.4 * grid_score(&f.onset, bpm / 4.0, phase + k as f64 * period), k))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|v| v.1)
        .unwrap_or(0);
    BeatGrid { bpm, offset: phase + down as f64 * period, confidence, unsteady: wander(&env, bpm, phase) > 0.25, manual: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A click track with known beat times.
    pub fn click_track(bpm: f64, first: f64, beats: usize) -> Pcm {
        let period = 60000.0 / bpm;
        let len = ((first + period * beats as f64 + 500.0) * 48.0) as usize;
        let mut d = vec![0f32; len * 2];
        for b in 0..beats {
            let at = ((first + b as f64 * period) * 48.0) as usize;
            let f = if b % 4 == 0 { 70.0 } else { 900.0 };
            for i in 0..2400 {
                let t = i as f32 / 48000.0;
                let v = (std::f32::consts::TAU * f * t).sin() * (-t * 60.0).exp() * 0.6 + if i < 40 { 0.4 } else { 0.0 };
                if (at + i) * 2 + 1 < d.len() {
                    d[(at + i) * 2] += v;
                    d[(at + i) * 2 + 1] += v;
                }
            }
        }
        Pcm { data: Arc::new(d) }
    }

    #[test]
    fn finds_tempo_and_reports_onsets_without_bias() {
        for (bpm, first) in [(128.0, 312.0), (174.0, 40.0), (150.0, 777.0)] {
            let f = analyze(&click_track(bpm, first, 160));
            let g = beat_grid(&f);
            let r = g.bpm / bpm;
            assert!([0.5, 1.0, 2.0].iter().any(|k| (r / k - 1.0).abs() < 0.002), "{bpm}: {g:?}");
            let p = 60000.0 / g.bpm.max(bpm);
            let mut d = (g.offset - first).rem_euclid(p);
            if d > p / 2.0 {
                d -= p;
            }
            assert!(d.abs() <= 4.0, "{bpm}: phase error {d}");
        }
    }
}
