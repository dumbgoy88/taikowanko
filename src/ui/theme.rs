//! Look and feel: festival paper, indigo ink, square corners and pixel type.

use egui::*;
use std::sync::Arc;

pub const PAPER: Color32 = Color32::from_rgb(0xF9, 0xF0, 0xDA);
pub const CARD: Color32 = Color32::from_rgb(0xFF, 0xFB, 0xF0);
pub const SHADE: Color32 = Color32::from_rgb(0xEB, 0xDC, 0xBC);
pub const INK: Color32 = Color32::from_rgb(0x2B, 0x2A, 0x4C);
pub const INDIGO: Color32 = Color32::from_rgb(0x30, 0x3C, 0x74);
pub const NIGHT: Color32 = Color32::from_rgb(0x1E, 0x20, 0x40);
pub const RED: Color32 = Color32::from_rgb(0xD9, 0x41, 0x2C);
pub const RED_D: Color32 = Color32::from_rgb(0xA8, 0x2A, 0x20);
pub const GOLD: Color32 = Color32::from_rgb(0xD9, 0xA3, 0x3A);
pub const PINK: Color32 = Color32::from_rgb(0xF6, 0xCF, 0xC6);
pub const MUTED: Color32 = Color32::from_rgb(0x72, 0x69, 0x74);
pub const GREEN: Color32 = Color32::from_rgb(0x3E, 0x86, 0x5C);
pub const DON: Color32 = Color32::from_rgb(0xE4, 0x49, 0x32);
pub const KA: Color32 = Color32::from_rgb(0x2F, 0x86, 0xC8);

pub fn kind_color(k: crate::chart::Kind) -> Color32 {
    if k == crate::chart::Kind::Don { DON } else { KA }
}

pub fn px(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("pixel".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    let mut add = |n: &str, b: &'static [u8]| {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    };
    add("round", include_bytes!("../../assets/fonts/MPLUSRounded1c-Medium.ttf"));
    add("round-b", include_bytes!("../../assets/fonts/MPLUSRounded1c-ExtraBold.ttf"));
    add("dot", include_bytes!("../../assets/fonts/DotGothic16-Regular.ttf"));
    // Korean and rarer kanji come from the system font when there is one.
    // Each line is one script and the places its font may be in.
    let sets: &[&[&str]] = if cfg!(windows) {
        &[&["C:/Windows/Fonts/YuGothM.ttc", "C:/Windows/Fonts/msgothic.ttc"], &["C:/Windows/Fonts/malgun.ttf"], &["C:/Windows/Fonts/msyh.ttc"]]
    } else {
        &[&["/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"]]
    };
    let mut extra = Vec::new();
    for (i, b) in sets.iter().filter_map(|s| s.iter().find_map(|p| std::fs::read(p).ok())).enumerate() {
        extra.push(format!("system{i}"));
        f.font_data.insert(extra[i].clone(), Arc::new(FontData::from_owned(b)));
    }
    let chain = |v: &[&str]| -> Vec<String> { v.iter().map(|s| s.to_string()).chain(extra.clone()).collect() };
    f.families.insert(FontFamily::Proportional, chain(&["round", "dot"]));
    f.families.insert(FontFamily::Monospace, chain(&["dot", "round"]));
    f.families.insert(FontFamily::Name("bold".into()), chain(&["round-b", "dot"]));
    f.families.insert(FontFamily::Name("pixel".into()), chain(&["dot", "round"]));
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, body(12.5)),
            (TextStyle::Body, body(15.0)),
            (TextStyle::Button, body(15.0)),
            (TextStyle::Heading, px(22.0)),
            (TextStyle::Monospace, px(15.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size = vec2(40.0, 26.0);
        s.spacing.slider_width = 190.0;
        s.spacing.scroll = style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 10.0;
        s.interaction.selectable_labels = false;
        s.animation_time = 0.08;
        let v = &mut s.visuals;
        v.dark_mode = false;
        v.override_text_color = Some(INK);
        v.panel_fill = PAPER;
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(0xFF, 0xFD, 0xF7);
        v.faint_bg_color = Color32::from_rgb(0xF5, 0xEB, 0xD2);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.window_stroke = Stroke::new(2.0, INDIGO);
        v.window_shadow = Shadow { offset: [4, 4], blur: 0, spread: 0, color: INK.gamma_multiply(0.25) };
        v.popup_shadow = Shadow { offset: [3, 3], blur: 0, spread: 0, color: INK.gamma_multiply(0.25) };
        v.selection.bg_fill = PINK;
        v.selection.stroke = Stroke::new(1.0, INK);
        v.slider_trailing_fill = true;
        for (w, bg, line) in [
            (&mut v.widgets.noninteractive, CARD, SHADE),
            (&mut v.widgets.inactive, SHADE, INDIGO.gamma_multiply(0.6)),
            (&mut v.widgets.hovered, PINK, INDIGO),
            (&mut v.widgets.active, GOLD, INK),
            (&mut v.widgets.open, PINK, INDIGO),
        ] {
            w.corner_radius = CornerRadius::ZERO;
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.5, INK);
            w.expansion = 0.0;
        }
    });
}

/// Titled box with an indigo header strip and a hard drop shadow.
pub fn panel<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(2.0, INDIGO))
        .shadow(Shadow { offset: [3, 3], blur: 0, spread: 0, color: INDIGO.gamma_multiply(0.22) })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !title.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::hover());
                let p = ui.painter_at(r);
                p.rect_filled(r, 0.0, INDIGO);
                // A stitched edge, like the seam on a happi collar.
                let mut x = r.left() + 4.0;
                while x < r.right() - 4.0 {
                    p.rect_filled(Rect::from_min_size(pos2(x, r.bottom() - 4.0), vec2(5.0, 1.0)), 0.0, GOLD.gamma_multiply(0.7));
                    x += 9.0;
                }
                p.text(r.left_center() + vec2(12.0, -1.0), Align2::LEFT_CENTER, title, px(16.0), PAPER);
            }
            Frame::new().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 7.0);
                ui.set_width(ui.available_width());
                add(ui)
            })
            .inner
        })
        .inner
}

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Primary,
    Plain,
    Quiet,
}

/// Bevelled button in the spirit of early-2000s desktop software.
pub fn button(ui: &mut Ui, text: &str, kind: Btn) -> Response {
    sized_button(ui, text, kind, if kind == Btn::Primary { 18.0 } else { 15.0 }, 0.0)
}

pub fn sized_button(ui: &mut Ui, text: &str, kind: Btn, size: f32, min_w: f32) -> Response {
    let font = if kind == Btn::Primary { bold(size) } else { body(size) };
    let g = ui.painter().layout_no_wrap(text.into(), font, INK);
    let pad = if kind == Btn::Primary { vec2(20.0, 10.0) } else { vec2(12.0, 6.0) };
    let want = (g.size() + pad * 2.0).max(vec2(min_w, 0.0));
    let (r, resp) = ui.allocate_exact_size(want, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    if ui.is_rect_visible(r) {
        let down = resp.is_pointer_button_down_on();
        let hot = resp.hovered();
        let (fill, fg, lo) = match kind {
            Btn::Primary => (if hot { Color32::from_rgb(0xE8, 0x55, 0x3C) } else { RED }, Color32::WHITE, RED_D),
            Btn::Plain => (if hot { PINK } else { SHADE }, INK, Color32::from_rgb(0xC4, 0xAE, 0x86)),
            Btn::Quiet => (if hot { PINK } else { Color32::TRANSPARENT }, INDIGO, Color32::TRANSPARENT),
        };
        let op = if ui.is_enabled() { 1.0 } else { 0.45 };
        let p = ui.painter();
        p.rect_filled(r, 0.0, fill.gamma_multiply(op));
        if kind != Btn::Quiet {
            let (a, b) = if down { (lo, Color32::WHITE) } else { (Color32::WHITE, lo) };
            let i = r.shrink(1.0);
            p.hline(i.x_range(), i.top() + 0.5, Stroke::new(2.0, a.gamma_multiply(0.7 * op)));
            p.vline(i.left() + 0.5, i.y_range(), Stroke::new(2.0, a.gamma_multiply(0.7 * op)));
            p.hline(i.x_range(), i.bottom() - 0.5, Stroke::new(2.0, b.gamma_multiply(op)));
            p.vline(i.right() - 0.5, i.y_range(), Stroke::new(2.0, b.gamma_multiply(op)));
            p.rect_stroke(r, 0.0, Stroke::new(1.0, INK.gamma_multiply(op)), StrokeKind::Outside);
        }
        if resp.has_focus() {
            p.rect_stroke(r.expand(3.0), 0.0, Stroke::new(2.0, GOLD), StrokeKind::Outside);
        }
        let o = if down { 1.0 } else { 0.0 };
        p.galley(r.center() - g.size() / 2.0 + vec2(o, o), ui.painter().layout_no_wrap(text.into(), g.job.sections[0].format.font_id.clone(), fg.gamma_multiply(op)), fg);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Row of mutually exclusive choices.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        for (v, label) in options {
            let on = *value == *v;
            let g = ui.painter().layout_no_wrap(label.to_string(), body(14.0), if on { PAPER } else { INK });
            let (r, resp) = ui.allocate_exact_size(g.size() + vec2(20.0, 9.0), Sense::click());
            let fill = if on { INDIGO } else if resp.hovered() { PINK } else { CARD };
            ui.painter().rect(r, 0.0, fill, Stroke::new(1.0, INDIGO), StrokeKind::Inside);
            ui.painter().galley(r.center() - g.size() / 2.0, g, INK);
            if resp.has_focus() {
                ui.painter().rect_stroke(r.shrink(2.0), 0.0, Stroke::new(2.0, GOLD), StrokeKind::Inside);
            }
            if resp.clicked() && !on {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).font(body(13.0)).color(MUTED)
}
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(bold(15.0))
}
pub fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text).font(px(22.0)).color(INK)
}

/// Star rating chip.
pub fn stars(ui: &mut Ui, v: f64) -> Response {
    let g = ui.painter().layout_no_wrap(format!("★{v:.2}"), bold(14.0), NIGHT);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(12.0, 4.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, star_color(v));
    ui.painter().galley(r.center() - g.size() / 2.0, g, NIGHT);
    resp
}

pub fn star_color(v: f64) -> Color32 {
    match v {
        v if v < 1.5 => Color32::from_rgb(0xBF, 0xDD, 0xB4),
        v if v < 2.0 => Color32::from_rgb(0xF2, 0xDC, 0x8C),
        v if v < 2.7 => Color32::from_rgb(0xF4, 0xBE, 0x86),
        v if v < 4.0 => Color32::from_rgb(0xF0, 0xA0, 0x96),
        _ => Color32::from_rgb(0xD0, 0xB0, 0xDC),
    }
}

pub fn tag(ui: &mut Ui, text: &str) {
    let g = ui.painter().layout_no_wrap(text.into(), body(12.5), INDIGO);
    let (r, _) = ui.allocate_exact_size(g.size() + vec2(12.0, 4.0), Sense::hover());
    ui.painter().rect(r, 0.0, PAPER, Stroke::new(1.0, INDIGO.gamma_multiply(0.45)), StrokeKind::Inside);
    ui.painter().galley(r.center() - g.size() / 2.0, g, INDIGO);
}

/// Note blobs for a colour pattern, e.g. "DDK".
pub fn pattern_icon(ui: &mut Ui, colors: &str, d: f32) -> Response {
    let n = colors.chars().count().max(1) as f32;
    let (r, resp) = ui.allocate_exact_size(vec2(d * (1.0 + (n - 1.0) * 0.86) + 4.0, d + 4.0), Sense::hover());
    for (i, c) in colors.chars().enumerate().collect::<Vec<_>>().into_iter().rev() {
        if let Some(k) = crate::chart::Kind::from_letter(c) {
            note(ui.painter(), pos2(r.left() + 2.0 + d / 2.0 + i as f32 * d * 0.86, r.center().y), d / 2.0, k, 1.0);
        }
    }
    resp
}

/// One note. Don is a full disc; Ka carries an inner ring as well, so colour is never the only cue.
pub fn note(p: &Painter, c: Pos2, r: f32, k: crate::chart::Kind, alpha: f32) {
    let col = kind_color(k);
    p.circle_filled(c, r, NIGHT.gamma_multiply(alpha));
    p.circle_filled(c, r * 0.94, Color32::from_rgb(0xFF, 0xF8, 0xE8).gamma_multiply(alpha));
    p.circle_filled(c, r * 0.76, col.gamma_multiply(alpha));
    if k == crate::chart::Kind::Ka {
        p.circle_stroke(c, r * 0.44, Stroke::new((r * 0.13).max(1.0), Color32::from_rgb(0xDC, 0xF0, 0xFF).gamma_multiply(alpha)));
    }
}

/// Faint repeating hemp-leaf motif, drawn once into a small seamless tile.
pub fn hemp_tile() -> ColorImage {
    let (w, h) = (96usize, 168usize); // one lattice period at 2x
    let (s, dy) = (96.0f32, 84.0f32);
    let mut segs = Vec::new();
    for j in -1..=3 {
        for i in -1..=2 {
            let o = vec2(i as f32 * s + if j % 2 == 0 { 0.0 } else { s / 2.0 }, j as f32 * dy);
            for k in 0..6 {
                let dir = |a: f32| vec2(a.cos() * s, a.sin() * s * dy / (s * 0.866));
                let a = k as f32 * std::f32::consts::FRAC_PI_3;
                let (mid, tip) = (o + dir(a) * 0.5, o + dir(a + std::f32::consts::FRAC_PI_6) * 0.577);
                segs.push((o, mid));
                segs.push((mid, tip));
            }
        }
    }
    let mut img = ColorImage::filled([w, h], Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let d = segs.iter().map(|(a, b)| { let ab = *b - *a; let t = ((p - *a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0); (p - *a - ab * t).length() }).fold(f32::MAX, f32::min);
            let cover = (1.6 - d).clamp(0.0, 1.0);
            img[(x, y)] = SHADE.gamma_multiply(0.33 * cover);
        }
    }
    img
}

pub fn hemp(p: &Painter, r: Rect, tile: &TextureHandle) {
    let uv = Rect::from_min_size(pos2(0.0, 0.0), vec2(r.width() / 48.0, r.height() / 84.0));
    p.image(tile.id(), r, uv, Color32::WHITE);
}
