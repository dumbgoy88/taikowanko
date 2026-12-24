//! Player settings, stored as one JSON document in the local database.

use crate::judge::{Windows, Zone};
use crate::library::Source;
use crate::pattern::{Hand, Sticking};
use serde::{Deserialize, Serialize};

/// A physical input. Keys are SDL scancodes, so bindings survive keyboard layout changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Bind {
    Key(i32),
    Joy(u8),
}

impl Bind {
    pub fn label(self) -> String {
        match self {
            Bind::Key(k) => sdl3::keyboard::Scancode::from_i32(k).map(|s| s.name().to_string()).unwrap_or(format!("key {k}")),
            Bind::Joy(b) => format!("Pad {b}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Spacing {
    /// Distance on the lane means time.
    #[default]
    Time,
    /// Distance on the lane means beats: a given rhythm looks the same at any tempo.
    Beat,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum WindowRule {
    #[default]
    Chart,
    Relaxed,
    Strict,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlays {
    pub beats: bool,
    pub measures: bool,
    pub downbeats: bool,
    pub sixteenths: bool,
    pub triplets: bool,
    pub sticking: bool,
    pub syllables: bool,
    pub brackets: bool,
    pub preview: bool,
    pub notation: bool,
    pub recovery: bool,
}

impl Default for Overlays {
    fn default() -> Self {
        Overlays {
            beats: true,
            measures: true,
            downbeats: true,
            sixteenths: false,
            triplets: false,
            sticking: true,
            syllables: false,
            brackets: true,
            preview: true,
            notation: false,
            recovery: false,
        }
    }
}

impl Overlays {
    pub const NONE: Overlays = Overlays {
        beats: false,
        measures: false,
        downbeats: false,
        sixteenths: false,
        triplets: false,
        sticking: false,
        syllables: false,
        brackets: false,
        preview: false,
        notation: false,
        recovery: false,
    };
    pub fn list(&mut self) -> [(&'static str, &'static str, &mut bool); 11] {
        [
            ("Group brackets", "Joins close notes so you read them as one shape.", &mut self.brackets),
            ("R / L sticking", "A suggested hand under each note.", &mut self.sticking),
            ("Don / Ka syllables", "Say them while you play.", &mut self.syllables),
            ("Next pattern preview", "Shows the next group, larger, before it arrives.", &mut self.preview),
            ("Barlines", "A line at the start of each measure.", &mut self.measures),
            ("Beat lines", "A faint line on every beat.", &mut self.beats),
            ("Highlighted downbeats", "Counts and lights up beat one.", &mut self.downbeats),
            ("16th-note grid", "Four ticks per beat: 1 e & a.", &mut self.sixteenths),
            ("Triplet grid", "Three ticks per beat: 1 trip let.", &mut self.triplets),
            ("Drum notation", "The current bar as ordinary one-line percussion notation.", &mut self.notation),
            ("Recovery points", "Marks good places to jump back in after a slip.", &mut self.recovery),
        ]
    }
    pub fn active(&self) -> Vec<String> {
        let mut c = *self;
        c.list().iter().filter(|x| *x.2).map(|x| x.0.to_string()).collect()
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub zones: [Vec<Bind>; 4],
    pub pause: Vec<Bind>,
    pub retry: Vec<Bind>,
    /// Positive: sound reaches the ears this much after the transport says so.
    pub audio_offset: f64,
    /// Positive: draw notes this much earlier, to cancel display delay.
    pub visual_offset: f64,
    pub calibrated: bool,
    pub music_volume: f32,
    pub hit_volume: f32,
    pub tick_volume: f32,
    /// Real milliseconds a note is visible before it reaches the target. Independent of playback speed.
    pub approach_ms: f64,
    pub spacing: Spacing,
    pub lane_height: f32,
    /// Note diameter as a share of the lane.
    pub note_size: f32,
    /// 0 dark .. 1 light.
    pub lane_light: f32,
    pub background: f32,
    pub show_judgment: bool,
    pub show_timing: bool,
    pub hit_effects: bool,
    pub windows: WindowRule,
    /// Stop after this many misses in a row; 0 means practice never fails.
    pub fail_after: u32,
    pub keep_pitch: bool,
    pub overlays: Overlays,
    pub clean: bool,
    pub dominant: Hand,
    pub sticking: Sticking,
    pub mascot: bool,
    pub mascot_talk: bool,
    pub reduced_motion: bool,
    /// Requested audio device buffer, frames.
    pub buffer: u32,
    pub ui_scale: f32,
    pub sources: Vec<Source>,
    /// Optional debounce, ms. Off unless the player turns it on.
    pub debounce_ms: f64,
}

impl Default for Settings {
    fn default() -> Self {
        // Scancodes for D F J K: what osu! uses, and what the TDC10 sends in keyboard mode.
        let k = |c: i32| vec![Bind::Key(c)];
        Settings {
            zones: [k(7), k(9), k(13), k(14)],
            pause: k(41), // Escape
            retry: k(53), // Grave
            audio_offset: 25.0,
            visual_offset: 0.0,
            calibrated: false,
            music_volume: 0.75,
            hit_volume: 0.7,
            tick_volume: 0.6,
            // With this note size, 16ths at 130 BPM (115 ms) sit side by side instead of overlapping.
            approach_ms: 1900.0,
            spacing: Spacing::Time,
            lane_height: 132.0,
            note_size: 0.47,
            lane_light: 0.12,
            background: 0.0,
            show_judgment: true,
            show_timing: true,
            hit_effects: true,
            windows: WindowRule::Chart,
            fail_after: 0,
            keep_pitch: true,
            overlays: Overlays::default(),
            clean: false,
            dominant: Hand::R,
            sticking: Sticking::LeadReset,
            mascot: true,
            mascot_talk: true,
            reduced_motion: false,
            buffer: 256,
            ui_scale: 1.0,
            sources: Vec::new(),
            debounce_ms: 0.0,
        }
    }
}

impl Settings {
    /// Keep what describes this computer and its drum; the rest is personal and starts fresh.
    pub fn for_new_player(&self) -> Settings {
        let s = self.clone();
        Settings {
            zones: s.zones,
            pause: s.pause,
            retry: s.retry,
            audio_offset: s.audio_offset,
            visual_offset: s.visual_offset,
            calibrated: s.calibrated,
            music_volume: s.music_volume,
            hit_volume: s.hit_volume,
            tick_volume: s.tick_volume,
            buffer: s.buffer,
            ui_scale: s.ui_scale,
            sources: s.sources,
            debounce_ms: s.debounce_ms,
            ..Default::default()
        }
    }
    pub fn zone_of(&self, b: Bind) -> Option<Zone> {
        Zone::ALL.into_iter().find(|z| self.zones[z.index()].contains(&b))
    }
    pub fn overlays_now(&self) -> Overlays {
        if self.clean { Overlays::NONE } else { self.overlays }
    }
    pub fn hit_windows(&self, od: f64) -> Windows {
        match self.windows {
            WindowRule::Chart => Windows::from_od(od),
            WindowRule::Relaxed => Windows::from_od(1.0),
            WindowRule::Strict => Windows::from_od(od.max(6.0)),
        }
    }
}
