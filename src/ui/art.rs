//! Original illustrations, drawn with vector shapes: the drum from above, arms and sticks in
//! motion, and side views for posture, grip and rebound.

use super::theme::*;
use crate::chart::Kind;
use crate::judge::Zone;
use crate::pattern::Hand;
use egui::*;

const SKIN: Color32 = Color32::from_rgb(0xF3, 0xCF, 0xAE);
const SKIN_L: Color32 = Color32::from_rgb(0xB9, 0x7E, 0x5C);
const WOOD: Color32 = Color32::from_rgb(0xE6, 0xBC, 0x7A);
const WOOD_L: Color32 = Color32::from_rgb(0x96, 0x66, 0x36);
const SLEEVE: Color32 = RED;

/// The drum seen from above, player at the bottom. `lit` is 0..1 per zone.
pub fn drum(p: &Painter, c: Pos2, r: f32, lit: [f32; 4], labels: bool) {
    p.circle_filled(c + vec2(4.0, 5.0), r * 1.08, INK.gamma_multiply(0.18));
    p.circle_filled(c, r * 1.08, NIGHT);
    let base = [Color32::from_rgb(0xC9, 0xE0, 0xF0), Color32::from_rgb(0xFB, 0xE1, 0xD5)];
    for z in Zone::ALL {
        let ka = z.kind() == Kind::Ka;
        let l = lit[z.index()];
        let col = base[(!ka) as usize].lerp_to_gamma(kind_color(z.kind()), l);
        let (r0, r1) = if ka { (r * 0.70, r * 1.0) } else { (0.0, r * 0.66) };
        half_ring(p, c, r0, r1, z.side() == Hand::L, col);
    }
    // Strokes also hide the unsmoothed edges of the filled halves.
    p.circle_stroke(c, r * 0.68, Stroke::new((r * 0.045).max(2.0), NIGHT));
    p.circle_stroke(c, r * 1.0, Stroke::new(2.0, NIGHT));
    p.vline(c.x, (c.y - r)..=(c.y + r), Stroke::new((r * 0.014).max(1.0), NIGHT.gamma_multiply(0.35)));
    // Tacks around the rim
    for i in 0..24 {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        p.circle_filled(c + vec2(a.cos(), a.sin()) * r * 1.04, (r * 0.022).max(1.0), GOLD);
    }
    if labels {
        let f = bold((r * 0.13).clamp(11.0, 22.0));
        p.text(c + vec2(-r * 0.33, 0.0), Align2::CENTER_CENTER, "Don", f.clone(), RED_D);
        p.text(c + vec2(r * 0.33, 0.0), Align2::CENTER_CENTER, "Don", f.clone(), RED_D);
        p.text(c + vec2(-r * 0.85, 0.0), Align2::CENTER_CENTER, "Ka", f.clone(), INDIGO);
        p.text(c + vec2(r * 0.85, 0.0), Align2::CENTER_CENTER, "Ka", f, INDIGO);
    }
}

fn half_ring(p: &Painter, c: Pos2, r0: f32, r1: f32, left: bool, col: Color32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let start = if left { FRAC_PI_2 } else { -FRAC_PI_2 };
    let n = 36;
    let mut m = Mesh::default();
    for i in 0..=n {
        let a = start + PI * i as f32 / n as f32;
        let d = vec2(a.cos(), a.sin());
        m.colored_vertex(c + d * r0, col);
        m.colored_vertex(c + d * r1, col);
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(m));
}

/// Tapered limb with round ends and an outline.
pub fn limb(p: &Painter, a: Pos2, b: Pos2, wa: f32, wb: f32, fill: Color32, line: Color32) {
    for (g, col) in [(1.6, line), (0.0, fill)] {
        let d = (b - a).normalized();
        let n = vec2(-d.y, d.x);
        let (wa, wb) = (wa / 2.0 + g, wb / 2.0 + g);
        p.circle_filled(a, wa, col);
        p.circle_filled(b, wb, col);
        p.add(Shape::convex_polygon(vec![a + n * wa, b + n * wb, b - n * wb, a - n * wa], col, Stroke::NONE));
    }
}

fn mirror(c: Pos2, v: Vec2, h: Hand) -> Pos2 {
    pos2(c.x + if h == Hand::R { v.x } else { -v.x }, c.y + v.y)
}

/// Where a stick is: over which zone (0 = centre, 1 = rim) and how high (0 = touching, 1 = raised).
#[derive(Clone, Copy, Debug)]
pub struct StickPose {
    pub zone: f32,
    pub height: f32,
}

pub const REST: StickPose = StickPose { zone: 0.35, height: 0.42 };

/// One arm and stick from above.
pub fn arm(p: &Painter, c: Pos2, r: f32, h: Hand, s: StickPose, highlight: Option<Color32>) {
    let l = |a: Vec2, b: Vec2, t: f32| a + (b - a) * t;
    let tip_v = l(vec2(0.25, 0.02), vec2(0.85, -0.10), s.zone) * r;
    // The rim is reached mostly by turning the wrist; the hand itself barely travels.
    let hand_v = l(vec2(0.86, 1.02), vec2(1.16, 0.92), s.zone) * r;
    let lift = s.height * 0.16 * r;
    let tip = mirror(c, tip_v, h) - vec2(0.0, lift);
    let ground = mirror(c, tip_v, h);
    let hand = mirror(c, hand_v, h) - vec2(0.0, lift * 0.25);
    let elbow = mirror(c, vec2(1.72, 1.86) * r, h);
    // Shadow tells height: far when raised, meeting the tip on contact.
    let sh = INK.gamma_multiply(0.20 - 0.08 * s.height);
    p.line_segment([hand + vec2(0.0, r * 0.10), ground + vec2(r * 0.02 * s.height, r * 0.03)], Stroke::new(r * 0.05, sh));
    limb(p, elbow, hand, r * 0.30, r * 0.19, SLEEVE, RED_D);
    let dir = (tip - hand).normalized();
    let butt = hand - dir * r * 0.20;
    limb(p, butt, tip, r * 0.075, r * 0.06, WOOD, WOOD_L);
    // Fist: palm down, thumb along the stick towards the body.
    p.circle(hand, r * 0.125, SKIN, Stroke::new(1.6, SKIN_L));
    let side = vec2(-dir.y, dir.x) * if h == Hand::R { -1.0 } else { 1.0 };
    limb(p, hand + side * r * 0.05, hand + dir * r * 0.15 + side * r * 0.055, r * 0.06, r * 0.05, SKIN, SKIN_L);
    if let Some(col) = highlight {
        p.circle_stroke(ground, r * 0.10, Stroke::new(r * 0.03, col));
    }
}

/// A stroke to be demonstrated: time (s), zone, hand.
pub type Stroke3 = (f64, Kind, Hand);

/// Stick position at time `t` for one hand, from the strokes it has to play.
pub fn pose_at(strokes: &[Stroke3], hand: Hand, t: f64) -> StickPose {
    let zone = |k: Kind| if k == Kind::Ka { 1.0f32 } else { 0.0 };
    let mine: Vec<&Stroke3> = strokes.iter().filter(|s| s.2 == hand).collect();
    let prev = mine.iter().rev().find(|s| s.0 <= t);
    let next = mine.iter().find(|s| s.0 > t);
    let mut pose = REST;
    if let Some(s) = prev {
        let dt = (t - s.0) as f32;
        // Bounce: quick rise, then settle at a ready height.
        let up = (dt / 0.085).min(1.0);
        let settle = ((dt - 0.12) / 0.35).clamp(0.0, 1.0);
        pose = StickPose { zone: zone(s.1) + (REST.zone - zone(s.1)) * settle, height: 0.62 * (1.0 - (1.0 - up).powi(2)) + (REST.height - 0.62) * settle };
    }
    if let Some(s) = next {
        let left = (s.0 - t) as f32;
        let span = prev.map(|p| (s.0 - p.0) as f32).unwrap_or(1.0).min(0.5);
        let k = 1.0 - (left / (span * 0.75)).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        pose.zone += (zone(s.1) - pose.zone) * (k * 1.5).min(1.0);
        // Lift a little before dropping; the last part is the stick falling, not being pushed.
        let fall = (left / 0.075).min(1.0);
        let lift = pose.height + (0.85 - pose.height) * k;
        pose.height = if fall < 1.0 { lift * fall.powf(0.8) } else { lift };
    }
    pose
}

/// Drum with both arms playing `strokes`, looping every `len` seconds.
pub fn demo(p: &Painter, rect: Rect, strokes: &[Stroke3], len: f64, t: f64) {
    let r = (rect.height() / 3.05).min(rect.width() / 4.2);
    let c = pos2(rect.center().x, rect.top() + r * 1.18);
    let t = t.rem_euclid(len.max(0.1));
    // Unroll neighbours so motion is continuous across the loop point.
    let all: Vec<Stroke3> = [-1.0, 0.0, 1.0].iter().flat_map(|k| strokes.iter().map(move |s| (s.0 + k * len, s.1, s.2))).collect();
    let mut lit = [0.0f32; 4];
    for s in &all {
        let dt = t - s.0;
        if (0.0..0.22).contains(&dt) {
            let z = match (s.1, s.2) {
                (Kind::Don, Hand::L) => Zone::LeftDon,
                (Kind::Don, Hand::R) => Zone::RightDon,
                (Kind::Ka, Hand::L) => Zone::LeftKa,
                (Kind::Ka, Hand::R) => Zone::RightKa,
            };
            lit[z.index()] = 1.0 - dt as f32 / 0.22;
        }
    }
    drum(p, c, r, lit, false);
    for h in [Hand::L, Hand::R] {
        let hit = all.iter().find(|s| s.2 == h && (0.0..0.10).contains(&(t - s.0))).map(|s| kind_color(s.1));
        arm(p, c, r, h, pose_at(&all, h, t), hit);
    }
    let f = bold((r * 0.17).clamp(11.0, 16.0));
    p.text(mirror(c, vec2(1.55, 1.25) * r, Hand::L), Align2::RIGHT_CENTER, "L", f.clone(), INDIGO);
    p.text(mirror(c, vec2(1.55, 1.25) * r, Hand::R), Align2::LEFT_CENTER, "R", f, INDIGO);
}

fn label(p: &Painter, at: Pos2, a: Align2, s: &str, col: Color32) {
    p.text(at, a, s, body(13.0), col);
}

fn pointer(p: &Painter, from: Pos2, to: Pos2, col: Color32) {
    p.line_segment([from, to], Stroke::new(1.2, col));
    p.circle_filled(to, 2.5, col);
}

/// Side view of a player. `sit` lowers the hips onto a stool; `height` moves the drum
/// (0 right, -1 too low, +1 too high) and `reach` moves it away.
pub fn posture(p: &Painter, rect: Rect, sit: bool, height: f32, reach: f32, tense: f32) {
    let u = rect.height() / 10.0;
    let floor = rect.bottom() - u * 0.5;
    p.hline(rect.x_range(), floor, Stroke::new(2.0, SHADE));
    let hip = pos2(rect.left() + rect.width() * 0.30, floor - u * if sit { 3.0 } else { 4.3 });
    let lean = reach * 0.55;
    let shoulder = hip + vec2(u * (0.15 + lean), -u * (2.9 + tense * 0.25));
    let head = shoulder + vec2(u * (0.25 + lean * 0.5), -u * (1.35 - tense * 0.35));
    // Legs: seated thighs are level, standing knees stay soft.
    let (knee, ankle) = if sit { (hip + vec2(u * 2.0, u * 0.15), hip + vec2(u * 2.0, u * 2.75)) } else { (hip + vec2(u * 0.42, u * 2.1), hip + vec2(u * 0.05, u * 4.05)) };
    if sit {
        let s = hip + vec2(-u * 0.2, u * 0.65);
        p.rect_filled(Rect::from_center_size(s, vec2(u * 1.9, u * 0.35)), 0.0, WOOD_L);
        p.line_segment([s, pos2(s.x, floor)], Stroke::new(u * 0.22, WOOD_L));
    }
    limb(p, hip, knee, u * 0.95, u * 0.72, INDIGO, NIGHT);
    limb(p, knee, ankle, u * 0.72, u * 0.5, INDIGO, NIGHT);
    limb(p, ankle + vec2(0.0, u * 0.1), ankle + vec2(u * 0.65, u * 0.12), u * 0.4, u * 0.3, CARD, INK);
    limb(p, hip, shoulder, u * 1.35, u * 1.5, SLEEVE, RED_D);
    // Drum on a stand, tilted towards the player
    let elbow = shoulder + vec2(u * (0.25 + reach * 0.9 + tense * 0.35), u * (1.85 - tense * 0.25));
    let dc = pos2(hip.x + u * (4.55 + reach * 1.7), elbow.y + u * (0.55 - height * 1.75));
    let a = 0.62f32; // about 35 degrees
    let (ax, ay) = (vec2(a.cos(), -a.sin()), vec2(a.sin(), a.cos()));
    p.line_segment([dc + ay * u * 0.5, pos2(dc.x + u * 0.5, floor)], Stroke::new(u * 0.2, MUTED));
    p.line_segment([pos2(dc.x - u * 0.6, floor), pos2(dc.x + u * 1.6, floor)], Stroke::new(u * 0.25, MUTED));
    let q = |x: f32, y: f32| dc + ax * u * x + ay * u * y;
    p.add(Shape::convex_polygon(vec![q(-1.35, 0.0), q(1.35, 0.0), q(1.2, 0.95), q(-1.2, 0.95)], NIGHT, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![q(-1.35, -0.18), q(1.35, -0.18), q(1.35, 0.05), q(-1.35, 0.05)], Color32::from_rgb(0xF4, 0xE2, 0xC6), Stroke::new(1.5, NIGHT)));
    // Arm and stick: forearm roughly level, stick meeting the head at a shallow angle.
    let target = q(-0.1, -0.2);
    let dir = target - elbow;
    let wrist = elbow + dir.normalized() * u * 1.95 + vec2(0.0, -u * 0.22);
    limb(p, shoulder, elbow, u * 0.78, u * 0.62, SLEEVE, RED_D);
    limb(p, elbow, wrist, u * 0.6, u * 0.42, SKIN, SKIN_L);
    let sd = (target - wrist).normalized();
    limb(p, wrist - sd * u * 0.4, wrist + sd * (target - wrist).length().min(u * 2.6), u * 0.17, u * 0.14, WOOD, WOOD_L);
    p.circle(wrist + sd * u * 0.12, u * 0.33, SKIN, Stroke::new(1.5, SKIN_L));
    // Neck and head
    limb(p, shoulder + vec2(u * 0.05, -u * 0.4), head + vec2(-u * 0.05, u * 0.5), u * 0.45, u * 0.45, SKIN, SKIN_L);
    // Hair first, a little larger and set back, then the face over it.
    p.circle_filled(head + vec2(-0.13, -0.13) * u, u * 0.84, INK);
    p.circle(head + vec2(0.13, 0.14) * u, u * 0.62, SKIN, Stroke::new(1.4, SKIN_L));
    p.circle_filled(head + vec2(0.42, -0.02) * u, u * 0.07, INK);
}

/// A hand holding a bachi from the side. `squeeze` 0 = loose, 1 = clenched. `swing` in radians.
pub fn grip(p: &Painter, rect: Rect, squeeze: f32, swing: f32, notes: bool) {
    let u = rect.height() / 7.0;
    let w = rect.center() + vec2(u * 0.6, -u * 0.1);
    let turn = |v: Vec2| {
        let (s, c) = (-swing).sin_cos();
        w + vec2(v.x * c - v.y * s, v.x * s + v.y * c) * u
    };
    let elbow = w + vec2(5.6, 1.1) * u;
    limb(p, elbow, w + vec2(0.9, 0.12) * u, u * 1.9, u * 1.15, SLEEVE, RED_D);
    limb(p, w + vec2(1.3, 0.18) * u, turn(vec2(0.25, 0.0)), u * 1.0, u * 1.05, SKIN, SKIN_L);
    // Stick through the hand
    limb(p, turn(vec2(1.35, 0.55)), turn(vec2(-6.0, 0.1)), u * 0.42, u * 0.36, WOOD, WOOD_L);
    // Back of the hand
    limb(p, turn(vec2(0.3, -0.05)), turn(vec2(-0.85, -0.12)), u * 1.0, u * 0.85, SKIN, SKIN_L);
    // Three support fingers: hanging open when loose, wrapped hard when clenched.
    let gap = 0.42 * (1.0 - squeeze);
    for i in 0..3 {
        let x = 0.42 - i as f32 * 0.46;
        let a = turn(vec2(x, 0.25));
        let b = turn(vec2(x - 0.08 - gap * 0.4, 0.80 + gap));
        limb(p, a, b, u * 0.42, u * 0.38, SKIN, SKIN_L);
    }
    // Thumb and index finger pinch: the hinge the stick turns on
    limb(p, turn(vec2(-0.75, 0.15)), turn(vec2(-1.25, 0.52)), u * 0.42, u * 0.38, SKIN, SKIN_L);
    limb(p, turn(vec2(-0.35, -0.10)), turn(vec2(-1.35, 0.02)), u * 0.42, u * 0.36, SKIN, SKIN_L);
    if squeeze > 0.5 {
        for k in 0..3 {
            let o = w + vec2(0.9 + k as f32 * 0.35, -1.35 - k as f32 * 0.12) * u;
            p.line_segment([o, o + vec2(0.22, -0.4) * u], Stroke::new(2.5, RED));
        }
    }
    if notes {
        let f = turn(vec2(-1.2, 0.2));
        pointer(p, f + vec2(-u * 0.6, -u * 1.7), f, INDIGO);
        label(p, f + vec2(-u * 0.6, -u * 1.75), Align2::CENTER_BOTTOM, "thumb + index: the hinge", INDIGO);
        let g = turn(vec2(-0.1, 1.05));
        pointer(p, g + vec2(-u * 0.2, u * 1.0), g, INDIGO);
        label(p, g + vec2(-u * 0.2, u * 1.05), Align2::CENTER_TOP, "three fingers: only a cushion", INDIGO);
    }
}

/// Stick rebound from the side over one second: drop, touch, return.
pub fn rebound(p: &Painter, rect: Rect, t: f64, forced: bool) {
    let u = rect.height() / 7.0;
    let y = rect.bottom() - u * 1.5;
    let head = Rect::from_min_max(pos2(rect.left() + u * 0.6, y), pos2(rect.left() + u * 6.2, y + u * 0.35));
    p.rect(head, 0.0, Color32::from_rgb(0xF4, 0xE2, 0xC6), Stroke::new(1.5, NIGHT), StrokeKind::Outside);
    p.rect_filled(Rect::from_min_max(pos2(head.left() + 6.0, head.bottom() + 2.0), pos2(head.right() - 6.0, head.bottom() + u * 0.9)), 0.0, NIGHT);
    let ph = (t.rem_euclid(1.25) / 1.25) as f32;
    // Free: falls, bounces to ~70% on its own. Forced: pressed into the head and lifted by the arm.
    let h = if forced {
        match ph {
            x if x < 0.22 => 1.0 - (x / 0.22).powi(2),
            x if x < 0.55 => 0.0,
            x => (x - 0.55) / 0.45,
        }
    } else {
        match ph {
            x if x < 0.22 => 1.0 - (x / 0.22).powi(2),
            x if x < 0.45 => 0.78 * (1.0 - (1.0 - (x - 0.22) / 0.23).powi(2)),
            x => 0.78 + 0.22 * (x - 0.45) / 0.55,
        }
    };
    let pivot = pos2(rect.left() + u * 8.6, y - u * (0.75 + if forced { 0.35 * h } else { 0.0 }));
    let tip = pos2(rect.left() + u * 3.2, y - u * (0.18 + h * 3.3));
    // Trail of the tip's path
    for k in 0..7 {
        let q = k as f32 / 6.0;
        p.circle_filled(pos2(rect.left() + u * 2.7, y - u * (0.2 + q * 3.3)), 1.8, INDIGO.gamma_multiply(0.35));
    }
    limb(p, pivot + (pivot - tip).normalized() * u * 0.9, tip, u * 0.34, u * 0.28, WOOD, WOOD_L);
    limb(p, pivot + vec2(u * 3.4, u * (0.9 + if forced { 0.6 * h } else { 0.0 })), pivot + vec2(u * 0.6, u * 0.12), u * 1.1, u * 0.75, SLEEVE, RED_D);
    p.circle(pivot, u * 0.62, SKIN, Stroke::new(1.6, SKIN_L));
    if h < 0.06 {
        let col = if forced { RED } else { GOLD };
        for k in 0..5 {
            let a = -0.5 - k as f32 * 0.53;
            p.line_segment([tip + vec2(a.cos(), a.sin()) * u * 0.35, tip + vec2(a.cos(), a.sin()) * u * 0.75], Stroke::new(2.0, col));
        }
    }
}
