//! Decoding, time-stretching, synthesized drum sounds, and a transport driven by the audio device.
//!
//! Timing model: the audio callback counts every frame it hands to the device and records when it
//! was asked. `Clock` fits a smoothed line through those points, so song position is always derived
//! from what the sound card consumed. Nothing is accumulated per rendered frame, so dropped video
//! frames cannot cause drift.

use anyhow::{Context, Result, bail, ensure};
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub const RATE: u32 = 48000;

/// Interleaved stereo f32 at 48 kHz.
#[derive(Clone)]
pub struct Pcm {
    pub data: Arc<Vec<f32>>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }
    pub fn duration_ms(&self) -> f64 {
        self.frames() as f64 * 1000.0 / RATE as f64
    }
    pub fn mono(&self) -> Vec<f32> {
        self.data.chunks_exact(2).map(|c| (c[0] + c[1]) * 0.5).collect()
    }
}

/// FFmpeg or ffprobe: the copy next to this program if there is one, otherwise the system's.
pub fn tool(name: &str) -> Command {
    let near = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))).filter(|p| p.is_file());
    #[allow(unused_mut)]
    let mut c = near.map(Command::new).unwrap_or_else(|| Command::new(name));
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console flashing up for every song.
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    }
    c
}

/// Decode any audio file with FFmpeg. The source is only ever read.
pub fn decode(path: &Path) -> Result<Pcm> {
    ensure!(path.is_file(), "audio file is not available: {}", path.display());
    let mut url = std::ffi::OsString::from("file:");
    url.push(path);
    let out = tool("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(url)
        .args(["-map", "0:a:0", "-ac", "2", "-ar", "48000", "-f", "f32le", "-"])
        .stdin(Stdio::null())
        .output()
        .context("ffmpeg is required for audio decoding")?;
    if out.stdout.len() < 8 {
        bail!("could not decode {}: {}", path.display(), String::from_utf8_lossy(&out.stderr).trim());
    }
    let data = out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(Pcm { data: Arc::new(data) })
}

mod rb {
    use std::ffi::{c_double, c_int, c_uint, c_void};
    // Built into the program on Windows, see tools/windows.sh.
    #[cfg_attr(windows, link(name = "rubberband", kind = "static"))]
    #[cfg_attr(windows, link(name = "stdc++", kind = "static"))]
    #[cfg_attr(windows, link(name = "winpthread", kind = "static"))]
    #[cfg_attr(not(windows), link(name = "rubberband"))]
    unsafe extern "C" {
        pub fn rubberband_new(rate: c_uint, ch: c_uint, opts: c_int, time: c_double, pitch: c_double) -> *mut c_void;
        pub fn rubberband_delete(s: *mut c_void);
        pub fn rubberband_set_expected_input_duration(s: *mut c_void, n: c_uint);
        pub fn rubberband_study(s: *mut c_void, input: *const *const f32, n: c_uint, last: c_int);
        pub fn rubberband_process(s: *mut c_void, input: *const *const f32, n: c_uint, last: c_int);
        pub fn rubberband_available(s: *mut c_void) -> c_int;
        pub fn rubberband_retrieve(s: *mut c_void, output: *const *mut f32, n: c_uint) -> c_uint;
    }
}

/// Change playback speed. `speed` 0.5 plays half as fast. Offline processing keeps the ratio exact.
pub fn stretch(src: &Pcm, speed: f64, keep_pitch: bool) -> Pcm {
    // Offline, channels together, "finer" R3 engine. Measured on click tracks (see
    // `stretch_report`): R3 keeps attacks within ~1 ms at half speed, while the default R2 engine
    // moves them by up to 27 ms, which would poison timing practice.
    stretch_with(src, speed, keep_pitch, 0x3000_0000)
}

fn stretch_with(src: &Pcm, speed: f64, keep_pitch: bool, opts: i32) -> Pcm {
    let speed = speed.clamp(0.25, 2.0);
    if (speed - 1.0).abs() < 1e-4 {
        return src.clone();
    }
    let frames = src.frames();
    let target = (frames as f64 / speed).round() as usize;
    if !keep_pitch {
        let mut out = Vec::with_capacity(target * 2);
        for i in 0..target {
            let x = i as f64 * speed;
            let (k, f) = (x as usize, x.fract() as f32);
            for c in 0..2 {
                let a = src.data.get(k * 2 + c).copied().unwrap_or(0.0);
                let b = src.data.get(k * 2 + 2 + c).copied().unwrap_or(0.0);
                out.push(a + (b - a) * f);
            }
        }
        return Pcm { data: Arc::new(out) };
    }
    let l: Vec<f32> = src.data.chunks_exact(2).map(|c| c[0]).collect();
    let r: Vec<f32> = src.data.chunks_exact(2).map(|c| c[1]).collect();
    let mut out: Vec<f32> = Vec::with_capacity(target * 2 + 8192);
    const BLOCK: usize = 8192;
    // Safety: the stretcher is created, used and freed on this thread, and every pointer handed
    // over refers to buffers that outlive the call with at least `n` samples available.
    unsafe {
        let s = rb::rubberband_new(RATE, 2, opts, 1.0 / speed, 1.0);
        rb::rubberband_set_expected_input_duration(s, frames as u32);
        for pass in 0..2 {
            let mut at = 0;
            while at < frames {
                let n = BLOCK.min(frames - at);
                let ptr = [l[at..].as_ptr(), r[at..].as_ptr()];
                let last = (at + n >= frames) as i32;
                if pass == 0 {
                    rb::rubberband_study(s, ptr.as_ptr(), n as u32, last);
                } else {
                    rb::rubberband_process(s, ptr.as_ptr(), n as u32, last);
                    loop {
                        let avail = rb::rubberband_available(s);
                        if avail <= 0 {
                            break;
                        }
                        let (mut a, mut b) = (vec![0f32; avail as usize], vec![0f32; avail as usize]);
                        let op = [a.as_mut_ptr(), b.as_mut_ptr()];
                        let got = rb::rubberband_retrieve(s, op.as_ptr(), avail as u32) as usize;
                        for i in 0..got {
                            out.push(a[i]);
                            out.push(b[i]);
                        }
                    }
                }
                at += n;
            }
        }
        rb::rubberband_delete(s);
    }
    out.resize(target * 2, 0.0);
    Pcm { data: Arc::new(out) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Don,
    Ka,
    BigDon,
    BigKa,
    Tick,
    Tock,
    Soft,
}

/// Original synthesized percussion; nothing is sampled from any game.
fn synth(s: Sound) -> Vec<f32> {
    let sr = RATE as f32;
    let mut seed = 0x9E3779B9u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let tau = std::f32::consts::TAU;
    let (len, gain) = match s {
        Sound::Don => (0.22, 0.85),
        Sound::BigDon => (0.38, 1.0),
        Sound::Ka => (0.09, 0.55),
        Sound::BigKa => (0.14, 0.7),
        Sound::Tick => (0.045, 0.5),
        Sound::Tock => (0.045, 0.32),
        Sound::Soft => (0.06, 0.2),
    };
    let n = (len * sr) as usize;
    let (mut p1, mut p2, mut lp) = (0f32, 0f32, 0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let v = match s {
                Sound::Don | Sound::BigDon => {
                    let big = s == Sound::BigDon;
                    let f = if big { 62.0 } else { 82.0 } + 95.0 * (-t * 38.0).exp();
                    p1 += tau * f / sr;
                    p2 += tau * f * 1.59 / sr;
                    lp += (noise() - lp) * 0.22;
                    let d = if big { 9.0 } else { 15.0 };
                    p1.sin() * (-t * d).exp() + p2.sin() * 0.3 * (-t * 30.0).exp() + lp * 0.9 * (-t * 170.0).exp()
                }
                Sound::Ka | Sound::BigKa => {
                    let f = if s == Sound::BigKa { 910.0 } else { 1080.0 };
                    let d = if s == Sound::BigKa { 42.0 } else { 62.0 };
                    (tau * f * t).sin() * 0.7 * (-t * d).exp()
                        + (tau * f * 2.41 * t).sin() * 0.35 * (-t * d * 1.7).exp()
                        + noise() * 0.5 * (-t * 420.0).exp()
                }
                Sound::Tick => (tau * 1760.0 * t).sin() * (-t * 110.0).exp(),
                Sound::Tock => (tau * 1175.0 * t).sin() * (-t * 110.0).exp(),
                Sound::Soft => (tau * 220.0 * t).sin() * (-t * 60.0).exp(),
            };
            // One-millisecond fade-in avoids clicks without smearing the attack.
            v * gain * (t * 1000.0).min(1.0)
        })
        .collect()
}

/// A sound placed on the transport, in output frames.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub frame: i64,
    pub sound: Sound,
    pub gain: f32,
}

enum Cmd {
    Play { pcm: Option<Pcm>, from: i64, cues: Vec<Cue>, gain: f32 },
    Pause(bool),
    Stop,
    Hit(Sound, f32),
    Volume { music: f32 },
}

#[derive(Clone, Copy, Default, Debug)]
struct Shared {
    /// Smoothed: device frame that corresponds to tick 0, at nominal rate.
    offset: f64,
    primed: bool,
    delivered: i64,
    /// Device frame at which transport frame 0 lies.
    origin: i64,
    playing: bool,
    paused_at: Option<i64>,
}

impl Shared {
    fn observe(&mut self, ticks_ns: u64) {
        let o = self.delivered as f64 - ticks_ns as f64 * RATE as f64 / 1e9;
        let err = o - self.offset;
        if !self.primed || err.abs() > RATE as f64 * 0.12 {
            self.offset = o;
            self.primed = true;
        } else {
            // Callback jitter is averaged away; genuine clock-rate differences are still tracked.
            self.offset += err * 0.02;
        }
    }
    fn device_frame(&self, ticks_ns: u64) -> f64 {
        ticks_ns as f64 * RATE as f64 / 1e9 + self.offset
    }
}

struct Mixer {
    rx: Receiver<Cmd>,
    shared: Arc<Mutex<Shared>>,
    bank: Vec<Vec<f32>>,
    voices: Vec<(usize, usize, f32)>,
    track: Option<Pcm>,
    pos: i64,
    playing: bool,
    cues: Vec<Cue>,
    cue_at: usize,
    music_gain: f32,
    volume: f32,
    buf: Vec<f32>,
}

impl Mixer {
    fn render(&mut self, frames: usize) {
        self.buf.clear();
        self.buf.resize(frames * 2, 0.0);
        let mut origin = None;
        while let Ok(c) = self.rx.try_recv() {
            match c {
                Cmd::Play { pcm, from, mut cues, gain } => {
                    cues.sort_by_key(|c| c.frame);
                    self.cue_at = cues.partition_point(|c| c.frame < from);
                    (self.track, self.pos, self.cues, self.music_gain) = (pcm, from, cues, gain);
                    self.playing = true;
                    origin = Some(());
                }
                Cmd::Pause(p) => {
                    self.playing = !p;
                    origin = Some(());
                }
                Cmd::Stop => {
                    self.playing = false;
                    self.track = None;
                    self.cues.clear();
                    self.cue_at = 0;
                    origin = Some(());
                }
                Cmd::Hit(s, g) => self.voices.push((s as usize, 0, g)),
                Cmd::Volume { music } => self.volume = music,
            }
        }
        if let Ok(mut s) = self.shared.lock() {
            s.observe(sdl3_ticks_ns());
            if origin.is_some() {
                s.origin = s.delivered - self.pos;
                s.playing = self.playing;
                s.paused_at = (!self.playing).then_some(self.pos);
            }
            s.delivered += frames as i64;
        }
        if self.playing {
            if let Some(t) = &self.track {
                let g = self.music_gain * self.volume;
                for i in 0..frames as i64 {
                    let p = self.pos + i;
                    if p >= 0 {
                        let k = p as usize * 2;
                        if k + 1 < t.data.len() {
                            self.buf[i as usize * 2] += t.data[k] * g;
                            self.buf[i as usize * 2 + 1] += t.data[k + 1] * g;
                        }
                    }
                }
            }
            let end = self.pos + frames as i64;
            while let Some(c) = self.cues.get(self.cue_at).filter(|c| c.frame < end) {
                let delay = (c.frame - self.pos).max(0) as usize;
                // Sample-accurate start: mix the first part here, continue as a voice.
                let smp = &self.bank[c.sound as usize];
                for (k, v) in smp.iter().take(frames - delay.min(frames)).enumerate() {
                    self.buf[(delay + k) * 2] += v * c.gain;
                    self.buf[(delay + k) * 2 + 1] += v * c.gain;
                }
                let used = frames - delay.min(frames);
                if used < smp.len() {
                    self.voices.push((c.sound as usize, usize::MAX - used, c.gain));
                }
                self.cue_at += 1;
            }
            self.pos = end;
        }
        for v in &mut self.voices {
            // Voices created by cues this block already contributed; start them next block.
            if v.1 > usize::MAX / 2 {
                v.1 = usize::MAX - v.1;
                continue;
            }
            let smp = &self.bank[v.0];
            let n = frames.min(smp.len() - v.1);
            for k in 0..n {
                let s = smp[v.1 + k] * v.2;
                self.buf[k * 2] += s;
                self.buf[k * 2 + 1] += s;
            }
            v.1 += n;
        }
        let bank = &self.bank;
        self.voices.retain(|v| v.1 < bank[v.0].len());
        for s in &mut self.buf {
            // Gentle limiter so stacked hits never clip harshly.
            if s.abs() > 0.8 {
                *s = s.signum() * (0.8 + 0.2 * ((s.abs() - 0.8) / 0.2).tanh());
            }
        }
    }
}

impl AudioCallback<f32> for Mixer {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        let frames = (requested as usize / 2).max(1);
        self.render(frames);
        let _ = stream.put_data_f32(&self.buf);
    }
}

/// Nanoseconds on the clock SDL stamps input events with.
pub fn sdl3_ticks_ns() -> u64 {
    // Safety: SDL_GetTicksNS has no preconditions.
    unsafe { sdl3::sys::timer::SDL_GetTicksNS() }
}

pub struct Engine {
    stream: Option<AudioStreamWithCallback<Mixer>>,
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    running: bool,
    last_use: u64,
    pub error: Option<String>,
    speed: f64,
}

impl Engine {
    pub fn new(audio: Option<&sdl3::AudioSubsystem>, buffer_frames: u32) -> Engine {
        let (tx, rx) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let all = [Sound::Don, Sound::Ka, Sound::BigDon, Sound::BigKa, Sound::Tick, Sound::Tock, Sound::Soft];
        let mixer = Mixer {
            rx,
            shared: shared.clone(),
            bank: all.iter().map(|s| synth(*s)).collect(),
            voices: Vec::with_capacity(64),
            track: None,
            pos: 0,
            playing: false,
            cues: Vec::new(),
            cue_at: 0,
            music_gain: 1.0,
            volume: 0.8,
            buf: Vec::new(),
        };
        let mut e = Engine { stream: None, tx, shared, running: false, last_use: 0, error: None, speed: 1.0 };
        let Some(audio) = audio else { return e };
        sdl3::hint::set("SDL_AUDIO_DEVICE_SAMPLE_FRAMES", &buffer_frames.to_string());
        sdl3::hint::set("SDL_AUDIO_DEVICE_STREAM_ROLE", "Game");
        let spec = AudioSpec::new(Some(RATE as i32), Some(2), Some(AudioFormat::f32_sys()));
        match audio.open_playback_stream(&spec, mixer) {
            Ok(s) => e.stream = Some(s),
            Err(err) => e.error = Some(err.to_string()),
        }
        e
    }

    /// Start the device if needed. Called ahead of play so the clock settles during the lead-in.
    pub fn wake(&mut self) {
        self.last_use = sdl3_ticks_ns();
        if !self.running {
            if let Some(s) = &self.stream {
                if let Ok(mut sh) = self.shared.lock() {
                    sh.primed = false;
                }
                self.running = s.resume().is_ok();
            }
        }
    }

    /// Release the device after a quiet spell so an idle window costs nothing.
    pub fn idle(&mut self) {
        let playing = self.shared.lock().map(|s| s.playing).unwrap_or(false);
        if self.running && !playing && sdl3_ticks_ns().saturating_sub(self.last_use) > 15_000_000_000 {
            if let Some(s) = &self.stream {
                let _ = s.pause();
            }
            self.running = false;
        }
    }

    pub fn is_awake(&self) -> bool {
        self.running
    }

    /// Start the transport. `from_ms` and cue times are song time; negative values are lead-in silence.
    pub fn play(&mut self, pcm: Option<Pcm>, speed: f64, from_ms: f64, cues: &[(f64, Sound, f32)], gain: f32) {
        self.wake();
        self.speed = speed;
        let to = |ms: f64| (ms / speed * RATE as f64 / 1000.0).round() as i64;
        let cues = cues.iter().map(|c| Cue { frame: to(c.0), sound: c.1, gain: c.2 }).collect();
        // Until the callback picks the command up, report the start position. This must be in place
        // before the command is visible, or a fast callback's "playing" would be overwritten and the
        // clock would stand still while the music runs.
        let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        s.paused_at = Some(to(from_ms));
        s.playing = false;
        let _ = self.tx.send(Cmd::Play { pcm, from: to(from_ms), cues, gain });
    }

    pub fn pause(&mut self, p: bool) {
        self.wake();
        let _ = self.tx.send(Cmd::Pause(p));
    }

    pub fn stop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }

    pub fn hit(&mut self, s: Sound, gain: f32) {
        self.wake();
        let _ = self.tx.send(Cmd::Hit(s, gain));
    }

    pub fn set_volume(&mut self, music: f32) {
        let _ = self.tx.send(Cmd::Volume { music });
    }

    /// Song position in ms at an SDL timestamp.
    pub fn position_at(&self, ticks_ns: u64) -> f64 {
        let s = *self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let frame = match s.paused_at {
            Some(p) => p as f64,
            None => s.device_frame(ticks_ns) - s.origin as f64,
        };
        frame * 1000.0 / RATE as f64 * self.speed
    }

    pub fn position(&self) -> f64 {
        self.position_at(sdl3_ticks_ns())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clicks(times_ms: &[f64], len_ms: f64) -> Pcm {
        let mut d = vec![0f32; (len_ms * 48.0) as usize * 2];
        let s = synth(Sound::Ka);
        for t in times_ms {
            let at = (t * 48.0) as usize;
            for (i, v) in s.iter().enumerate() {
                if (at + i) * 2 + 1 < d.len() {
                    d[(at + i) * 2] += v;
                    d[(at + i) * 2 + 1] += v;
                }
            }
        }
        Pcm { data: Arc::new(d) }
    }

    /// Time of the loudest sample near each expected click, minus the click's own attack time.
    fn peaks(p: &Pcm, expect: &[f64]) -> Vec<f64> {
        let m = p.mono();
        let near = |t: f64| {
            let (a, b) = (((t - 60.0) * 48.0) as usize, ((t + 60.0) * 48.0) as usize);
            let i = (a..b.min(m.len())).max_by(|x, y| m[*x].abs().total_cmp(&m[*y].abs())).unwrap();
            i as f64 / 48.0
        };
        expect.iter().map(|t| near(*t) - t).collect()
    }

    #[test]
    #[ignore]
    fn stretch_report() {
        let times: Vec<f64> = (0..20).map(|i| 500.0 + i as f64 * 400.0).collect();
        for (name, o) in [("r2", 0x1000_0000), ("r2 short", 0x1010_0000), ("r2 perc", 0x1000_0400), ("r2 mixed", 0x1000_0100), ("r3", 0x3000_0000), ("r3 short", 0x3010_0000)] {
            for speed in [0.5, 0.6, 0.75, 0.9] {
                let t0 = std::time::Instant::now();
                let out = stretch_with(&clicks(&times, 9000.0), speed, true, o);
                let e: Vec<f64> = times.iter().map(|t| t / speed).collect();
                let d = peaks(&out, &e);
                let m = d.iter().sum::<f64>() / d.len() as f64;
                let w = d.iter().map(|x| (x - m).abs()).fold(0.0, f64::max);
                println!("{name:9} {speed}: mean {m:+.1} worst spread {w:.1} ms   ({:.0} ms cpu)", t0.elapsed().as_secs_f64() * 1e3);
            }
        }
    }

    #[test]
    fn stretching_keeps_note_times_exact() {
        let times: Vec<f64> = (0..20).map(|i| 500.0 + i as f64 * 400.0).collect();
        let src = clicks(&times, 9000.0);
        for keep in [true, false] {
            for speed in [0.5, 0.75, 0.9, 1.25] {
                let out = stretch(&src, speed, keep);
                assert!((out.duration_ms() - 9000.0 / speed).abs() < 0.1);
                let expect: Vec<f64> = times.iter().map(|t| t / speed).collect();
                for d in peaks(&out, &expect) {
                    assert!(d.abs() < 6.0, "keep {keep} speed {speed}: off by {d} ms");
                }
            }
        }
    }

    #[test]
    fn clock_is_smooth_and_does_not_drift() {
        // Jittery 512-frame callbacks on a device running 40 ppm fast, for ten minutes.
        let mut s = Shared::default();
        let mut seed = 12345u32;
        let real_rate = RATE as f64 * 1.00004;
        let mut worst: f64 = 0.0;
        for k in 0..56250u64 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let jitter = (seed >> 16) as f64 / 65536.0 * 3e6;
            let t = (k as f64 * 512.0 / real_rate * 1e9 + jitter) as u64;
            s.observe(t);
            s.delivered += 512;
            if k > 200 {
                let truth = (t as f64 / 1e9) * real_rate;
                // Constant bias from average jitter is what calibration removes.
                worst = worst.max((s.device_frame(t) - truth + 1.5e6 * 48e-6).abs());
            }
        }
        assert!(worst / 48.0 < 1.0, "clock error {} ms", worst / 48.0);
    }

    #[test]
    fn cues_start_on_the_exact_frame() {
        let (tx, rx) = channel();
        let mut m = Mixer {
            rx,
            shared: Arc::new(Mutex::new(Shared::default())),
            bank: vec![vec![1.0; 700]; 7],
            voices: vec![],
            track: None,
            pos: 0,
            playing: false,
            cues: vec![],
            cue_at: 0,
            music_gain: 1.0,
            volume: 1.0,
            buf: vec![],
        };
        tx.send(Cmd::Play { pcm: None, from: -100, cues: vec![Cue { frame: 300, sound: Sound::Don, gain: 0.5 }], gain: 1.0 }).unwrap();
        let mut all = Vec::new();
        for _ in 0..6 {
            m.render(256);
            all.extend(m.buf.chunks(2).map(|c| c[0]));
        }
        let on: Vec<usize> = all.iter().enumerate().filter(|(_, v)| **v > 0.1).map(|(i, _)| i).collect();
        assert_eq!((on[0], on.len()), (400, 700), "cue must be contiguous and sample accurate");
        assert_eq!(*on.last().unwrap(), 1099);
    }
}
