//! Internal Taiko chart representation plus `.osu` reading and writing.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Kind {
    Don,
    Ka,
}

impl Kind {
    pub fn letter(self) -> char {
        match self {
            Kind::Don => 'D',
            Kind::Ka => 'K',
        }
    }
    pub fn flip(self) -> Kind {
        match self {
            Kind::Don => Kind::Ka,
            Kind::Ka => Kind::Don,
        }
    }
    pub fn from_letter(c: char) -> Option<Kind> {
        match c.to_ascii_uppercase() {
            'D' => Some(Kind::Don),
            'K' => Some(Kind::Ka),
            _ => None,
        }
    }
}

/// Times are milliseconds in the audio file, exactly as charted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    pub time: f64,
    pub kind: Kind,
    pub big: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SpanKind {
    Roll { big: bool },
    Swell { hits: u32 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub kind: SpanKind,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TimingPoint {
    pub time: f64,
    pub beat_len: f64,
    pub meter: u32,
}

impl TimingPoint {
    pub fn bpm(&self) -> f64 {
        60000.0 / self.beat_len
    }
}

/// Inherited ("green") point: scroll multiplier and kiai flag.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScrollPoint {
    pub time: f64,
    pub sv: f64,
    pub kiai: bool,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub title: String,
    pub title_unicode: String,
    pub artist: String,
    pub artist_unicode: String,
    pub creator: String,
    pub version: String,
    pub source: String,
    pub tags: String,
    pub audio: String,
    pub background: String,
    pub preview: i64,
    pub beatmap_id: i64,
    pub set_id: i64,
}

impl Meta {
    pub fn display_title(&self) -> &str {
        if self.title_unicode.is_empty() { &self.title } else { &self.title_unicode }
    }
    pub fn display_artist(&self) -> &str {
        if self.artist_unicode.is_empty() { &self.artist } else { &self.artist_unicode }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub meta: Meta,
    /// osu! mode of the source file: 0 standard, 1 taiko, 2 catch, 3 mania.
    pub mode: u8,
    pub hp: f64,
    pub od: f64,
    pub cs: f64,
    pub ar: f64,
    pub slider_multiplier: f64,
    pub tick_rate: f64,
    pub timing: Vec<TimingPoint>,
    pub scroll: Vec<ScrollPoint>,
    pub notes: Vec<Note>,
    pub spans: Vec<Span>,
}

impl Default for Chart {
    fn default() -> Self {
        Chart {
            meta: Meta::default(),
            mode: 1,
            hp: 5.0,
            od: 3.0,
            cs: 5.0,
            ar: 5.0,
            slider_multiplier: 1.4,
            tick_rate: 1.0,
            timing: vec![TimingPoint { time: 0.0, beat_len: 500.0, meter: 4 }],
            scroll: Vec::new(),
            notes: Vec::new(),
            spans: Vec::new(),
        }
    }
}

fn num(s: &str) -> f64 {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0)
}

impl Chart {
    /// Parse a native taiko chart, or convert an osu!standard chart with osu!'s own rules.
    pub fn parse(bytes: &[u8]) -> Result<Chart> {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_start_matches('\u{feff}');
        if !text.trim_start().starts_with("osu file format") {
            bail!("not an .osu file");
        }
        let mut c = Chart { mode: 0, timing: Vec::new(), ..Default::default() };
        let (mut ar_set, mut section) = (false, "");
        let mut objects: Vec<&str> = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = &line[1..line.len() - 1];
                continue;
            }
            match section {
                "General" | "Metadata" | "Difficulty" => {
                    let Some((k, v)) = line.split_once(':') else { continue };
                    let v = v.trim();
                    let m = &mut c.meta;
                    match k.trim() {
                        "AudioFilename" => m.audio = v.replace('\\', "/"),
                        "PreviewTime" => m.preview = num(v) as i64,
                        "Mode" => c.mode = num(v) as u8,
                        "Title" => m.title = v.into(),
                        "TitleUnicode" => m.title_unicode = v.into(),
                        "Artist" => m.artist = v.into(),
                        "ArtistUnicode" => m.artist_unicode = v.into(),
                        "Creator" => m.creator = v.into(),
                        "Version" => m.version = v.into(),
                        "Source" => m.source = v.into(),
                        "Tags" => m.tags = v.into(),
                        "BeatmapID" => m.beatmap_id = num(v) as i64,
                        "BeatmapSetID" => m.set_id = num(v) as i64,
                        "HPDrainRate" => c.hp = num(v),
                        "CircleSize" => c.cs = num(v),
                        "OverallDifficulty" => {
                            c.od = num(v);
                            if !ar_set {
                                c.ar = c.od;
                            }
                        }
                        "ApproachRate" => {
                            c.ar = num(v);
                            ar_set = true;
                        }
                        "SliderMultiplier" => c.slider_multiplier = num(v).clamp(0.4, 3.6),
                        "SliderTickRate" => c.tick_rate = num(v).clamp(0.5, 8.0),
                        _ => {}
                    }
                }
                "Events" => {
                    let f: Vec<&str> = line.splitn(4, ',').collect();
                    if f.len() >= 3 && f[0] == "0" && c.meta.background.is_empty() {
                        c.meta.background = f[2].trim_matches('"').replace('\\', "/");
                    }
                }
                "TimingPoints" => {
                    let f: Vec<&str> = line.split(',').collect();
                    if f.len() < 2 {
                        continue;
                    }
                    let (time, len) = (num(f[0]), num(f[1]));
                    let meter = f.get(2).map(|v| num(v) as u32).filter(|m| (1..=32).contains(m)).unwrap_or(4);
                    let uninherited = f.get(6).map(|v| v.trim() != "0").unwrap_or(len > 0.0);
                    let kiai = f.get(7).map(|v| num(v) as u32 & 1 != 0).unwrap_or(false);
                    if uninherited {
                        if len > 0.0 {
                            c.timing.push(TimingPoint { time, beat_len: len.clamp(6.0, 60000.0), meter });
                            c.scroll.push(ScrollPoint { time, sv: 1.0, kiai });
                        }
                    } else {
                        let sv = if len < 0.0 { (100.0 / -len).clamp(0.1, 10.0) } else { 1.0 };
                        // An inherited point at the same time overrides the implicit one.
                        c.scroll.retain(|s| s.time != time);
                        c.scroll.push(ScrollPoint { time, sv, kiai });
                    }
                }
                "HitObjects" => objects.push(line),
                _ => {}
            }
        }
        c.timing.retain(|t| t.time.abs() < 1e8);
        c.scroll.retain(|t| t.time.abs() < 1e8);
        c.timing.sort_by(|a, b| a.time.total_cmp(&b.time));
        c.scroll.sort_by(|a, b| a.time.total_cmp(&b.time));
        if c.timing.is_empty() {
            bail!("chart has no timing points");
        }
        match c.mode {
            1 => c.read_taiko_objects(&objects),
            0 => c.convert_standard(bytes)?,
            m => bail!("mode {m} has no taiko conversion"),
        }
        c.normalize();
        Ok(c)
    }

    fn read_taiko_objects(&mut self, lines: &[&str]) {
        for line in lines {
            let f: Vec<&str> = line.split(',').collect();
            if f.len() < 5 {
                continue;
            }
            let (time, ty, sound) = (num(f[2]), num(f[3]) as u32, num(f[4]) as u32);
            let big = sound & 4 != 0;
            if ty & 1 != 0 {
                let kind = if sound & (2 | 8) != 0 { Kind::Ka } else { Kind::Don };
                self.notes.push(Note { time, kind, big });
            } else if ty & 2 != 0 && f.len() >= 8 {
                let (slides, length) = (num(f[6]).max(1.0), num(f[7]));
                let tp = self.timing_at(time);
                let velocity = self.slider_multiplier * 100.0 * self.sv_at(time) / tp.beat_len;
                let end = time + slides * length / velocity;
                self.spans.push(Span { start: time, end, kind: SpanKind::Roll { big } });
            } else if ty & 8 != 0 && f.len() >= 6 {
                let end = num(f[5]).max(time);
                self.spans.push(Span { start: time, end, kind: SpanKind::Swell { hits: self.swell_hits(end - time) } });
            }
        }
    }

    fn swell_hits(&self, duration: f64) -> u32 {
        // osu!: required hits scale with OD, times 1.65 for taiko swells.
        let per_second = if self.od > 5.0 { 5.0 + 2.5 * (self.od - 5.0) / 5.0 } else { 3.0 + 2.0 * self.od / 5.0 };
        ((duration / 1000.0 * per_second * 1.65) as u32).max(1)
    }

    fn convert_standard(&mut self, bytes: &[u8]) -> Result<()> {
        use rosu_pp::model::{hit_object::HitObjectKind, mode::GameMode};
        let mut map = rosu_pp::Beatmap::from_bytes(bytes).context("parsing for conversion")?;
        if map.check_suspicion().is_err() {
            bail!("refusing to convert a pathological map");
        }
        map.convert_mut(GameMode::Taiko, &rosu_pp::GameMods::from(0u32)).ok().context("taiko conversion")?;
        for (h, s) in map.hit_objects.iter().zip(&map.hit_sounds) {
            let s = u8::from(*s);
            let big = s & 4 != 0;
            match &h.kind {
                HitObjectKind::Circle => {
                    let kind = if s & (2 | 8) != 0 { Kind::Ka } else { Kind::Don };
                    self.notes.push(Note { time: h.start_time, kind, big });
                }
                HitObjectKind::Slider(sl) => {
                    let tp = self.timing_at(h.start_time);
                    let v = self.slider_multiplier * 100.0 * self.sv_at(h.start_time) / tp.beat_len;
                    let end = h.start_time + sl.expected_dist.unwrap_or(0.0) * (sl.repeats + 1) as f64 / v;
                    self.spans.push(Span { start: h.start_time, end, kind: SpanKind::Roll { big } });
                }
                HitObjectKind::Spinner(sp) => {
                    let hits = self.swell_hits(sp.duration);
                    self.spans.push(Span { start: h.start_time, end: h.start_time + sp.duration, kind: SpanKind::Swell { hits } });
                }
                HitObjectKind::Hold(_) => {}
            }
        }
        Ok(())
    }

    /// Sort, and drop non-finite garbage. Never moves a note.
    pub fn normalize(&mut self) {
        self.notes.retain(|n| n.time.is_finite() && n.time.abs() < 1e8);
        self.spans.retain(|s| s.start.is_finite() && s.end.is_finite() && s.end >= s.start && s.end < 1e8);
        self.notes.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.spans.sort_by(|a, b| a.start.total_cmp(&b.start));
    }

    pub fn timing_at(&self, t: f64) -> TimingPoint {
        let i = self.timing.partition_point(|p| p.time <= t + 0.5);
        self.timing[i.saturating_sub(1)]
    }

    pub fn sv_at(&self, t: f64) -> f64 {
        let i = self.scroll.partition_point(|p| p.time <= t + 0.5);
        if i == 0 { 1.0 } else { self.scroll[i - 1].sv }
    }

    pub fn kiai_at(&self, t: f64) -> bool {
        let i = self.scroll.partition_point(|p| p.time <= t + 0.5);
        i > 0 && self.scroll[i - 1].kiai
    }

    pub fn first_time(&self) -> f64 {
        let n = self.notes.first().map(|n| n.time).unwrap_or(f64::MAX);
        let s = self.spans.first().map(|s| s.start).unwrap_or(f64::MAX);
        if n.min(s) == f64::MAX { 0.0 } else { n.min(s) }
    }

    pub fn last_time(&self) -> f64 {
        let n = self.notes.last().map(|n| n.time).unwrap_or(0.0);
        self.spans.iter().map(|s| s.end).fold(n, f64::max)
    }

    /// A section end that safely includes the last object (section ends are exclusive).
    pub fn end(&self) -> f64 {
        self.last_time() + 2.0
    }

    /// The BPM covering most of the played length.
    pub fn main_bpm(&self) -> f64 {
        let (first, last) = (self.first_time(), self.last_time());
        let mut acc: Vec<(f64, f64)> = Vec::new();
        for (i, tp) in self.timing.iter().enumerate() {
            let end = self.timing.get(i + 1).map(|n| n.time).unwrap_or(last).min(last);
            let begin = if i == 0 { first.min(tp.time) } else { tp.time.max(first) };
            let span = (end - begin).max(0.0) + 0.001;
            match acc.iter_mut().find(|a| (a.0 - tp.bpm()).abs() < 0.05) {
                Some(a) => a.1 += span,
                None => acc.push((tp.bpm(), span)),
            }
        }
        acc.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0).unwrap_or(120.0)
    }

    /// Start times of every measure from the first timing point to `until`.
    pub fn measures(&self, until: f64) -> Vec<f64> {
        let mut out = Vec::new();
        for (i, tp) in self.timing.iter().enumerate() {
            let len = tp.beat_len * tp.meter as f64;
            let end = self.timing.get(i + 1).map(|n| n.time).unwrap_or(until + len);
            let mut k = 0u32;
            // Extend the first section backwards so lead-ins and pickups have barlines too.
            if i == 0 {
                // Bounded, because a broken file can put the first timing point hours in.
                let back = ((tp.time + 4000.0) / len).floor().clamp(0.0, 2000.0) as i64;
                for b in (1..=back).rev() {
                    out.push(tp.time - b as f64 * len);
                }
            }
            loop {
                let t = tp.time + k as f64 * len;
                if t >= end - 1.0 || t > until + len || out.len() > 20000 {
                    break;
                }
                out.push(t);
                k += 1;
            }
        }
        out
    }

    /// The measure (start, end) that contains `t`.
    pub fn measure_at(&self, t: f64) -> (f64, f64) {
        let tp = self.timing_at(t);
        let len = tp.beat_len * tp.meter as f64;
        let k = ((t - tp.time + 1.0) / len).floor();
        let start = tp.time + k * len;
        let next = self.timing.iter().find(|p| p.time > start + 1.0).map(|p| p.time).unwrap_or(f64::MAX);
        (start, (start + len).min(next))
    }

    /// Serialize as a standalone osu!taiko chart.
    pub fn to_osu(&self) -> String {
        let m = &self.meta;
        let mut o = String::with_capacity(4096 + self.notes.len() * 24);
        let clean = |s: &str| s.replace(['\n', '\r'], " ");
        let _ = write!(
            o,
            "osu file format v14\r\n\r\n[General]\r\nAudioFilename: {}\r\nAudioLeadIn: 0\r\nPreviewTime: {}\r\nCountdown: 0\r\n\
             SampleSet: Normal\r\nStackLeniency: 0.7\r\nMode: 1\r\nLetterboxInBreaks: 0\r\nWidescreenStoryboard: 0\r\n\r\n\
             [Editor]\r\nDistanceSpacing: 1\r\nBeatDivisor: 4\r\nGridSize: 4\r\nTimelineZoom: 1\r\n\r\n",
            clean(&m.audio), m.preview
        );
        let _ = write!(
            o,
            "[Metadata]\r\nTitle:{}\r\nTitleUnicode:{}\r\nArtist:{}\r\nArtistUnicode:{}\r\nCreator:{}\r\nVersion:{}\r\n\
             Source:{}\r\nTags:{}\r\nBeatmapID:{}\r\nBeatmapSetID:{}\r\n\r\n",
            clean(&m.title), clean(&m.title_unicode), clean(&m.artist), clean(&m.artist_unicode), clean(&m.creator),
            clean(&m.version), clean(&m.source), clean(&m.tags), m.beatmap_id, m.set_id
        );
        let _ = write!(
            o,
            "[Difficulty]\r\nHPDrainRate:{}\r\nCircleSize:{}\r\nOverallDifficulty:{}\r\nApproachRate:{}\r\nSliderMultiplier:{}\r\nSliderTickRate:{}\r\n\r\n[Events]\r\n",
            self.hp, self.cs, self.od, self.ar, self.slider_multiplier, self.tick_rate
        );
        if !m.background.is_empty() {
            let _ = write!(o, "0,0,\"{}\",0,0\r\n", clean(&m.background));
        }
        o.push_str("\r\n[TimingPoints]\r\n");
        for tp in &self.timing {
            let kiai = self.scroll.iter().any(|s| s.time == tp.time && s.kiai) as u8;
            let _ = write!(o, "{},{},{},1,0,70,1,{}\r\n", tp.time, tp.beat_len, tp.meter, kiai);
        }
        for s in &self.scroll {
            if s.sv == 1.0 && self.timing.iter().any(|t| t.time == s.time) {
                continue;
            }
            let meter = self.timing_at(s.time).meter;
            let _ = write!(o, "{},{},{},1,0,70,0,{}\r\n", s.time, -100.0 / s.sv, meter, s.kiai as u8);
        }
        o.push_str("\r\n[HitObjects]\r\n");
        enum Obj {
            N(Note),
            S(Span),
        }
        let mut all: Vec<(f64, Obj)> = self.notes.iter().map(|n| (n.time, Obj::N(*n))).collect();
        all.extend(self.spans.iter().map(|s| (s.start, Obj::S(*s))));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (t, obj) in all {
            let t = t.round() as i64;
            match obj {
                Obj::N(n) => {
                    let s = if n.kind == Kind::Ka { 8 } else { 0 } | if n.big { 4 } else { 0 };
                    let _ = write!(o, "256,192,{t},1,{s},0:0:0:0:\r\n");
                }
                Obj::S(s) => match s.kind {
                    SpanKind::Roll { big } => {
                        let v = self.slider_multiplier * 100.0 * self.sv_at(s.start) / self.timing_at(s.start).beat_len;
                        let len = (s.end - s.start) * v;
                        let _ = write!(o, "0,192,{t},2,{},L|{}:192,1,{len}\r\n", if big { 4 } else { 0 }, len.round());
                    }
                    SpanKind::Swell { .. } => {
                        let _ = write!(o, "256,192,{t},12,0,{},0:0:0:0:\r\n", s.end.round() as i64);
                    }
                },
            }
        }
        o
    }

    /// Notes with `start <= time < end`, as an index range.
    pub fn note_range(&self, start: f64, end: f64) -> std::ops::Range<usize> {
        let a = self.notes.partition_point(|n| n.time < start - 1.0);
        let b = self.notes.partition_point(|n| n.time < end - 1.0);
        a..b.max(a)
    }

    /// Independent copy limited to a section; times are left untouched.
    pub fn section(&self, start: f64, end: f64) -> Chart {
        let r = self.note_range(start, end);
        let mut c = self.clone();
        c.notes = self.notes[r].to_vec();
        c.spans.retain(|s| s.start >= start - 1.0 && s.end <= end + 1.0);
        c
    }
}
