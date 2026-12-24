//! Wanko's small life. He mostly stands still: a blink, a few wags, then quiet. Anything more than
//! that has a reason, and the reason is something the player did.

use super::theme::*;
use crate::chart::Kind;
use crate::coach::Hit;
use crate::settings::Settings;
use egui::*;

pub type Sprites<'a> = &'a dyn Fn(&str) -> Option<TextureHandle>;
pub const SIZE: Vec2 = vec2(100.0, 92.0);
/// Where the blank leaf of the fan and the blank card are, in sprite pixels. See tools/make_wanko.py.
const FAN: (Pos2, f32) = (pos2(50.5, 88.5), 22.5);
const CARD_AT: (Pos2, f32) = (pos2(36.0, 72.5), 10.0);

/// How far a pose lifts or lowers the head, so that worn things follow.
fn lift(name: &str) -> f32 {
    match name {
        n if n.starts_with("excited") || n == "fan_1" || n == "fan_2" => -2.0,
        n if n.starts_with("celebrating") || n == "fan_3" => -3.0,
        n if n.starts_with("sleepy") || n == "nod_2" => 2.0,
        _ => 0.0,
    }
}

/// Something to wear for the time of year (northern, as in the festivals he dresses for).
pub fn season(month: u32, day: u32) -> Option<&'static str> {
    match (month, day) {
        (1, 1..=7) => Some("season_mikan"),
        (12 | 1 | 2, _) => Some("season_scarf"),
        (3, 20..) | (4, _) => Some("season_sakura"),
        (7 | 8, _) => Some("season_asagao"),
        (10, 15..) | (11, _) => Some("season_momiji"),
        _ => None,
    }
}

/// Month and day in local time.
pub fn today() -> (u32, u32) {
    let mut now = 0;
    let mut d: sdl3::sys::time::SDL_DateTime = unsafe { std::mem::zeroed() };
    // Safety: both out-pointers are valid for the calls, which only write to them.
    let ok = unsafe { sdl3::sys::time::SDL_GetCurrentTime(&mut now) && sdl3::sys::time::SDL_TimeToDateTime(now, &mut d, true) };
    if ok { (d.month as u32, d.day as u32) } else { (6, 1) }
}

/// Frame of an ordinary mood at time `t`, and how long it stays that way.
/// Seven seconds: three wags at the start, one blink near the end.
pub fn idle(mood: &str, t: f64, still: bool) -> (String, f64) {
    if still {
        return (mood.into(), f64::INFINITY);
    }
    let x = t.rem_euclid(7.0);
    let wags = 6.0 * 0.22;
    if x < wags {
        let k = (x / 0.22) as usize;
        return (if k % 2 == 0 { format!("{mood}_wag") } else { mood.into() }, (k + 1) as f64 * 0.22 - x);
    }
    match x {
        x if x < 5.4 => (mood.into(), 5.4 - x),
        x if x < 5.55 && matches!(mood, "neutral" | "excited" | "encouraging") => (format!("{mood}_blink"), 5.55 - x),
        x => (mood.into(), 7.0 - x),
    }
}

/// A short scene that plays once and holds its last frame: (frame, seconds each).
pub fn scene(frames: &[(&'static str, f64)], t: f64, still: bool) -> (&'static str, f64) {
    let last = frames.last().map(|f| f.0).unwrap_or("neutral");
    if still {
        return (last, f64::INFINITY);
    }
    let mut end = 0.0;
    for (n, d) in frames {
        end += d;
        if t < end {
            return (n, end - t);
        }
    }
    (last, f64::INFINITY)
}

pub const FAN_OPENS: [(&str, f64); 3] = [("fan_1", 0.14), ("fan_2", 0.14), ("fan_3", 0.14)];
pub const NOD: [(&str, f64); 6] = [("nod_1", 0.5), ("nod_2", 0.2), ("nod_1", 0.25), ("nod_2", 0.2), ("nod_1", 0.3), ("nod_1", 0.1)];
pub const TOWEL: [(&str, f64); 2] = [("towel_1", 1.6), ("towel_2", 0.1)];

pub fn paint(p: &Painter, r: Rect, name: &str, sprites: Sprites) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let Some(t) = sprites(name) else { return };
    p.image(t.id(), r, uv, Color32::WHITE);
    let k = r.width() / SIZE.x;
    let busy = ["fan", "towel", "card"].iter().any(|x| name.starts_with(x));
    let (m, d) = today();
    if let Some(s) = season(m, d).filter(|s| !(busy && *s == "season_scarf")) {
        if let Some(t) = sprites(s) {
            p.image(t.id(), r.translate(vec2(0.0, lift(name) * k)), uv, Color32::WHITE);
        }
    }
}

/// A note as hard-edged pixels, to sit on pixel art.
fn note(p: &Painter, c: Pos2, k: f32, kind: Kind) {
    let c = pos2((c.x / k).round() * k, (c.y / k).round() * k);
    for (w, h, col) in [(7.0, 5.0, INK), (5.0, 7.0, INK), (5.0, 3.0, kind_color(kind)), (3.0, 5.0, kind_color(kind))] {
        p.rect_filled(Rect::from_center_size(c, vec2(w, h) * k), 0.0, col);
    }
    p.rect_filled(Rect::from_min_size(c + vec2(-1.5, -1.5) * k, vec2(1.0, 1.0) * k), 0.0, Color32::from_white_alpha(170));
}

fn kinds(s: &str) -> Vec<Kind> {
    s.chars().filter_map(Kind::from_letter).collect()
}

/// The run, along the arc of the open fan.
pub fn on_fan(p: &Painter, r: Rect, run: &str) {
    let (k, v) = (r.width() / SIZE.x, kinds(run));
    for (i, kind) in v.iter().enumerate() {
        let a = std::f32::consts::PI * (0.10 + 0.80 * i as f32 / (v.len() - 1).max(1) as f32);
        note(p, r.min + (FAN.0.to_vec2() + vec2(-a.cos(), -a.sin()) * FAN.1) * k, k, *kind);
    }
}

/// The first notes of a run, on the pattern card.
pub fn on_card(p: &Painter, r: Rect, run: &str) {
    let k = r.width() / SIZE.x;
    for (i, kind) in kinds(run).into_iter().take(4).enumerate() {
        note(p, r.min + (CARD_AT.0.to_vec2() + vec2(i as f32 * CARD_AT.1, 0.0)) * k, k, kind);
    }
}

pub fn bubble(ui: &mut Ui, st: &Settings, text: &str) {
    if !st.mascot || !st.mascot_talk {
        return;
    }
    let r = Frame::new().fill(CARD).stroke(Stroke::new(2.0, INDIGO)).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.label(RichText::new(text).font(body(14.5)));
    });
    let b = r.response.rect;
    let a = pos2(b.center().x - 6.0, b.bottom());
    ui.painter().add(Shape::convex_polygon(vec![a + vec2(-9.0, -1.0), a + vec2(9.0, -1.0), a + vec2(2.0, 11.0)], CARD, Stroke::NONE));
    ui.painter().line_segment([a + vec2(-9.0, 0.0), a + vec2(2.0, 11.0)], Stroke::new(2.0, INDIGO));
    ui.painter().line_segment([a + vec2(9.0, 0.0), a + vec2(2.0, 11.0)], Stroke::new(2.0, INDIGO));
    ui.add_space(8.0);
}

/// The longest colour-changing run played without a slip, latest first among equals. Only once at
/// least four such runs were attempted, so that it is about this playing and not about one bar.
pub fn whole_run(h: &[Hit]) -> Option<String> {
    let whole = |r: &&[Hit]| r[0].pos == 0 && r.len() == r[0].group.len() && (5..=9).contains(&r.len()) && r[0].group.contains('D') && r[0].group.contains('K');
    let runs: Vec<&[Hit]> = h.chunk_by(|_, b| b.pos != 0).filter(whole).collect();
    if runs.len() < 4 {
        return None;
    }
    let mut best: Option<&str> = None;
    for r in runs.iter().filter(|r| r.iter().all(|x| x.verdict.good())) {
        if best.is_none_or(|b| r[0].group.len() >= b.len()) {
            best = Some(&r[0].group);
        }
    }
    best.map(String::from)
}

/// A slip with seven clean notes right behind it.
pub fn came_back(h: &[Hit]) -> bool {
    h.windows(8).any(|w| !w[0].verdict.good() && w[1..].iter().all(|x| x.verdict.good()) && w.windows(2).all(|p| p[1].time > p[0].time))
}

/// What a result deserves, in order of how much it means.
#[derive(Clone, Debug, PartialEq)]
pub enum Reaction {
    /// An exercise passed for the first time.
    Stamp,
    Fan(String),
    Nod,
    Plain(&'static str),
}

pub fn reaction(first_pass: bool, h: &[Hit], accuracy: f64) -> Reaction {
    if first_pass {
        return Reaction::Stamp;
    }
    if let Some(r) = whole_run(h) {
        return Reaction::Fan(r);
    }
    if came_back(h) {
        return Reaction::Nod;
    }
    Reaction::Plain(if accuracy >= 0.95 { "proud" } else { "neutral" })
}

pub fn number(n: usize) -> &'static str {
    ["None", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"].get(n).copied().unwrap_or("Many")
}

/// Wanko next to the numbers. `t` is seconds since the page opened.
pub fn react(ui: &mut Ui, st: &Settings, sprites: Sprites, what: &Reaction, t: f64, k: f32) {
    if !st.mascot {
        return;
    }
    let (r, _) = ui.allocate_exact_size(SIZE * k, Sense::hover());
    let still = st.reduced_motion;
    let p = ui.painter().clone();
    let next = match what {
        Reaction::Stamp => {
            let (n, d) = idle("celebrating", t, still);
            paint(&p, r, &n, sprites);
            d
        }
        Reaction::Fan(run) => {
            let (n, d) = scene(&FAN_OPENS, t - 0.35, still);
            paint(&p, r, n, sprites);
            if n == "fan_3" {
                on_fan(&p, r, run);
            }
            // The scene holds its last frame, but that frame still has to be reached.
            if t < 0.35 + 0.42 && !still { d.min(0.05) } else { d }
        }
        Reaction::Nod => {
            let (n, d) = scene(&NOD, t, still);
            paint(&p, r, n, sprites);
            d
        }
        Reaction::Plain(m) => {
            let (n, d) = idle(m, t, still);
            paint(&p, r, &n, sprites);
            d
        }
    };
    if next.is_finite() {
        ui.ctx().request_repaint_after_secs(next.max(0.02) as f32);
    }
}

pub fn says(what: &Reaction) -> Option<String> {
    match what {
        Reaction::Stamp => Some("Hold still. The stamp has to be straight.".into()),
        Reaction::Fan(r) => Some(format!("{} in one piece.", number(r.chars().count()))),
        Reaction::Nod => Some("Back in on the next note.".into()),
        Reaction::Plain(_) => None,
    }
}

/// The paw seal coming down: large and faint, then in place.
pub fn stamp(p: &Painter, c: Pos2, size: f32, t: f64, still: bool, sprites: Sprites) {
    let x = if still { 1.0 } else { ((t - 0.5) / 0.16).clamp(0.0, 1.0) as f32 };
    if x <= 0.0 {
        return;
    }
    if let Some(tex) = sprites("stamp") {
        let r = Rect::from_center_size(c, Vec2::splat(size * (1.7 - 0.7 * x)));
        p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(0.3 + 0.7 * x));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_is_still_most_of_the_time() {
        let (mut moving, mut t) = (0.0, 0.0);
        while t < 70.0 {
            let (n, d) = idle("neutral", t, false);
            assert!(d > 0.0 && d < 7.0);
            moving += if n != "neutral" { 0.05 } else { 0.0 };
            t += 0.05;
        }
        assert!(moving < 70.0 * 0.2, "{moving}");
        assert_eq!(idle("neutral", 0.1, true), ("neutral".into(), f64::INFINITY));
        assert_eq!(scene(&FAN_OPENS, 0.0, true).0, "fan_3", "reduced motion shows the end");
        assert_eq!([0.0, 0.2, 0.3, 9.0].map(|t| scene(&FAN_OPENS, t, false).0), ["fan_1", "fan_2", "fan_3", "fan_3"]);
    }

    #[test]
    fn he_dresses_for_the_date() {
        assert_eq!(season(1, 3), Some("season_mikan"));
        assert_eq!(season(1, 8), Some("season_scarf"));
        assert_eq!((season(3, 19), season(3, 20)), (None, Some("season_sakura")));
        assert_eq!((season(8, 31), season(9, 1), season(11, 30)), (Some("season_asagao"), None, Some("season_momiji")));
    }
}
