//! "Why these notes?": a chart next to the sound it was written for.

use super::App;
use super::play::PlaySpec;
use super::theme::*;
use crate::audio::{Pcm, Sound, stretch};
use crate::chart::{Chart, Kind};
use crate::library::Entry;
use crate::music::{Features, Guess, NoteSound, analyze};
use crate::pattern::{Subdiv, groups, tempo_fold};
use egui::*;
use std::sync::mpsc::Receiver;

type Prepared = Result<(Pcm, Features), String>;

pub struct Why {
    title: String,
    entry: Entry,
    chart: Chart,
    rx: Option<Receiver<Prepared>>,
    data: Option<(Pcm, Features)>,
    error: Option<String>,
    /// First measure shown, and how many.
    at: usize,
    count: usize,
    measures: Vec<f64>,
    pub playing: bool,
    speed: f64,
    shift: f64,
    slow: Option<Receiver<(Pcm, f64)>>,
    range: (f64, f64),
}

pub fn open(app: &App, e: &Entry, chart: &Chart, at: Option<f64>) -> Option<Why> {
    let (tx, rx) = std::sync::mpsc::channel();
    let audio = e.audio.clone();
    std::thread::spawn(move || {
        let r = (|| -> anyhow::Result<(Pcm, Features)> {
            let a = audio.ok_or_else(|| anyhow::anyhow!("This chart has no song file."))?;
            let p = crate::audio::decode(&a.local_path()?)?;
            let f = analyze(&p);
            Ok((p, f))
        })();
        let _ = tx.send(r.map_err(|e| format!("{e:#}")));
    });
    let measures = chart.measures(chart.last_time());
    let t = at.unwrap_or(chart.first_time());
    let i = measures.partition_point(|m| *m <= t + 2.0).saturating_sub(1);
    let _ = app;
    Some(Why {
        title: format!("{} [{}]", e.meta.display_title(), e.meta.version),
        entry: e.clone(),
        count: if tempo_fold(chart.main_bpm()) < 0.9 { 4 } else { 2 },
        chart: chart.clone(),
        rx: Some(rx),
        data: None,
        error: None,
        at: i,
        measures,
        playing: false,
        speed: 0.75,
        shift: super::play::CHART_LEAD_MS + e.offset_ms,
        slow: None,
        range: (0.0, 0.0),
    })
}

fn join(v: &[&str]) -> String {
    match v {
        [] => String::new(),
        [a] => a.to_string(),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

/// Plain-language reading of a phrase: what is measured, then what it might mean.
pub fn explain(c: &Chart, f: &Features, a: f64, b: f64, shift: f64) -> (Vec<String>, Vec<String>) {
    let r = c.note_range(a, b);
    let n = &c.notes[r.clone()];
    let (mut seen, mut maybe) = (Vec::new(), Vec::new());
    if n.is_empty() {
        let quiet = (0..20).map(|k| f.at(a + (b - a) * k as f64 / 20.0 + shift).onset).fold(0.0, f32::max);
        seen.push("No notes here.".to_string());
        maybe.push(if quiet < 0.5 { "The song is quiet too, so the chart is probably resting with it.".into() } else { "The song keeps moving, so this is likely a deliberate breather before or after something busier.".into() });
        return (seen, maybe);
    }
    let snd: Vec<NoteSound> = n.iter().map(|x| f.at(x.time + shift)).collect();
    let g: Vec<Guess> = snd.iter().map(|s| s.guess()).collect();
    let on = g.iter().filter(|x| **x != Guess::Weak).count();
    seen.push(format!("{on} of {} notes land on a clear attack in the audio.", n.len()));
    let loud = |k: Kind, pick: fn(&NoteSound) -> f32| {
        let v: Vec<f32> = n.iter().zip(&snd).filter(|(x, _)| x.kind == k).map(|(_, s)| pick(s)).collect();
        if v.is_empty() { None } else { Some(v.iter().sum::<f32>() / v.len() as f32) }
    };
    let share = |k: Kind, q: Guess| {
        let v: Vec<_> = n.iter().zip(&g).filter(|(x, _)| x.kind == k).collect();
        (v.iter().filter(|x| *x.1 == q).count(), v.len())
    };
    if let (Some(dl), Some(kl), Some(dh), Some(kh)) = (loud(Kind::Don, |s| s.low), loud(Kind::Ka, |s| s.low), loud(Kind::Don, |s| s.high), loud(Kind::Ka, |s| s.high)) {
        if dl > kl * 1.35 && dl > 0.3 {
            seen.push("Red notes sit on noticeably more bass than blue ones.".into());
            maybe.push("Red may be following the kick or bass, and blue whatever answers it. That low-high split is the most common way taiko charts choose colours.".into());
        } else if kh > dh * 1.35 && kh > 0.3 {
            seen.push("Blue notes sit on brighter, sharper sounds than red ones.".into());
            maybe.push("Blue may be marking the snare, a clap or a cymbal.".into());
        } else {
            seen.push("Red and blue notes sit on similar sounds here.".into());
            maybe.push("The colours may follow the shape of the melody, or simply make the phrase interesting to play.".into());
        }
    }
    let mut kinds: Vec<(usize, Guess)> = [Guess::KickLike, Guess::SnareLike, Guess::HatLike, Guess::Tonal].into_iter().map(|q| (share(Kind::Don, q).0 + share(Kind::Ka, q).0, q)).collect();
    kinds.sort_by(|a, b| b.0.cmp(&a.0));
    let top: Vec<&str> = kinds.iter().filter(|k| k.0 * 4 >= n.len()).map(|k| k.1.text()).collect();
    if !top.is_empty() {
        let layer = match kinds[0].1 {
            Guess::Tonal if kinds[0].0 * 2 > n.len() => "The rhythm probably follows the singer or a melody instrument.",
            Guess::KickLike | Guess::SnareLike | Guess::HatLike if kinds[0].0 * 2 > n.len() => "The rhythm probably follows the percussion.",
            _ => "It may be drawing on more than one layer of the music.",
        };
        seen.push(format!("Most notes meet {}.", join(&top)));
        maybe.push(layer.into());
    }
    let sec = c.section(a, b);
    for gr in groups(&sec).iter().filter(|g| g.len >= 3) {
        let col = gr.colors(&sec.notes);
        let first = &sec.notes[gr.start];
        let last = &sec.notes[gr.start + gr.len - 1];
        let hit = |t: f64| f.at(t + shift).onset;
        let inner = (gr.start..gr.start + gr.len).map(|i| hit(sec.notes[i].time)).filter(|v| *v > 0.28).count();
        let kind = if gr.subdiv == Subdiv::Triplet { "a real triplet".to_string() } else { format!("a run of {}", gr.subdiv.name()) };
        seen.push(format!("{col} is {kind}, {:.0} ms apart. {inner} of its {} notes have their own attack.", gr.gap_ms, gr.len));
        if inner == gr.len {
            maybe.push(format!("{col} seems to copy a quick run that is really in the song."));
        } else if hit(last.time) > hit(first.time) * 1.2 {
            maybe.push(format!("{col} may be a pickup: the early notes lead your hands into the louder one at the end."));
        } else {
            maybe.push(format!("{col} is probably decoration around one accent, added because it is fun to play."));
        }
        if seen.len() > 6 {
            break;
        }
    }
    // The same rhythm elsewhere
    let shape = |s: f64| -> Vec<i64> { c.notes[c.note_range(s, s + (b - a))].iter().map(|x| ((x.time - s) / 12.0).round() as i64).collect() };
    let me = shape(a);
    if me.len() >= 3 {
        let m = c.measures(c.last_time());
        let same: Vec<String> = m.iter().filter(|s| (**s - a).abs() > 50.0 && shape(**s) == me).map(|s| crate::analyze::clock(*s)).collect();
        if !same.is_empty() {
            seen.push(format!("The same rhythm returns {} more time{}: {}.", same.len(), if same.len() == 1 { "" } else { "s" }, same.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
            maybe.push("Repeated rhythms usually mark a repeated phrase in the song. Learn it once and you have learned it everywhere.".into());
        }
    }
    maybe.dedup();
    maybe.truncate(6);
    (seen, maybe)
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(mut w) = app.why.take() else { return };
    if let Some(rx) = &w.rx {
        match rx.try_recv() {
            Ok(Ok(d)) => (w.data, w.rx) = (Some(d), None),
            Ok(Err(e)) => (w.error, w.rx) = (Some(e), None),
            Err(_) => ui.ctx().request_repaint_after_secs(0.1),
        }
    }
    let mut close = false;
    let i = w.at.min(w.measures.len().saturating_sub(1));
    let a = w.measures.get(i).copied().unwrap_or(0.0);
    let b = w.measures.get(i + w.count).copied().unwrap_or(a + (a - w.measures.get(i.saturating_sub(w.count)).copied().unwrap_or(a - 2000.0)).max(1000.0));
    if let Some(rx) = &w.slow {
        if let Ok((pcm, origin)) = rx.try_recv() {
            w.slow = None;
            app.engine.set_volume(app.st.music_volume);
            let cues: Vec<(f64, Sound, f32)> = w.chart.notes[w.chart.note_range(w.range.0, w.range.1)].iter().map(|n| (n.time - origin, super::play::sound(n.kind, n.big), app.st.hit_volume * 0.8)).collect();
            app.engine.play(Some(pcm), w.speed, 0.0, &cues, 1.0);
            w.playing = true;
        } else {
            ui.ctx().request_repaint_after_secs(0.03);
        }
    }
    let pos = if w.playing { Some(app.engine.position() + w.range.0 - 60.0 - app.st.audio_offset * w.speed) } else { None };
    if pos.is_some_and(|p| p > w.range.1 + 250.0) {
        app.engine.stop();
        // Loop until told otherwise.
        w.playing = false;
        start(&mut w, a, b);
    }
    ScrollArea::vertical().show(ui, |ui| {
        panel(ui, &format!("Why these notes?   {}", w.title), |ui| {
            ui.horizontal_wrapped(|ui| {
                if button(ui, "◀", Btn::Plain).clicked() && w.at >= w.count {
                    w.at -= w.count;
                    app.engine.stop();
                    w.playing = false;
                }
                if button(ui, "▶", Btn::Plain).clicked() && w.at + w.count < w.measures.len() {
                    w.at += w.count;
                    app.engine.stop();
                    w.playing = false;
                }
                ui.label(strong(format!("{}–{}", crate::analyze::clock(a), crate::analyze::clock(b))));
                choice(ui, &mut w.count, &[(1, "1 bar"), (2, "2"), (4, "4"), (8, "8")]);
                let sp = choice(ui, &mut w.speed, &[(0.5, "50%"), (0.75, "75%"), (1.0, "100%")]);
                let label = if w.playing { "Stop" } else { "Listen" };
                if button(ui, label, Btn::Plain).clicked() || (sp && w.playing) {
                    app.engine.stop();
                    let was = w.playing;
                    w.playing = false;
                    if !was || sp {
                        start(&mut w, a, b);
                    }
                }
                if button(ui, "Loop it on the drum", Btn::Plain).clicked() {
                    if let Ok(s) = crate::plan::entry_spec(&w.entry) {
                        let s: PlaySpec = super::play::loop_spec(s, a, b, 0.75);
                        app.start(s, super::Purpose::Free);
                    }
                }
                if button(ui, "Close", Btn::Quiet).clicked() {
                    close = true;
                }
            });
            let whole = overview(ui, &w, a, b);
            if let Some(t) = whole {
                w.at = w.measures.partition_point(|m| *m <= t).saturating_sub(1);
                app.engine.stop();
                w.playing = false;
            }
            timeline(ui, &w, a, b, pos);
            if w.rx.is_some() {
                ui.label("Listening to the song…");
            }
            if let Some(e) = &w.error {
                ui.label(RichText::new(e).color(RED));
            }
        });
        ui.add_space(8.0);
        if let Some((_, f)) = &w.data {
            let (seen, maybe) = explain(&w.chart, f, a, b, w.shift);
            let ww = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ww * 0.49);
                    panel(ui, "What can be measured", |ui| seen.iter().for_each(|s| { ui.label(format!("・{s}")); }));
                });
                ui.vertical(|ui| {
                    panel(ui, "What it might mean", |ui| {
                        maybe.iter().for_each(|s| { ui.label(format!("・{s}")); });
                        ui.label(small("These are guesses from the sound. Only the mapper knows what they had in mind."));
                    });
                });
            });
        }
    });
    if close {
        app.engine.stop();
    } else if app.play.is_none() {
        app.why = Some(w);
    }
}

fn start(w: &mut Why, a: f64, b: f64) {
    let Some((pcm, _)) = &w.data else { return };
    let (pcm, shift, speed) = (pcm.clone(), w.shift, w.speed);
    w.range = (a, b);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let at = |t: f64| (((t + shift).max(0.0) * 48.0) as usize).min(pcm.frames());
        let (x, y) = (at(a - 60.0), at(b + 200.0));
        let cut = Pcm { data: std::sync::Arc::new(pcm.data[x * 2..y.max(x) * 2].to_vec()) };
        let _ = tx.send((stretch(&cut, speed, true), x as f64 / 48.0 - shift));
    });
    w.slow = Some(rx);
}

fn overview(ui: &mut Ui, w: &Why, a: f64, b: f64) -> Option<f64> {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, PAPER);
    let end = w.chart.last_time().max(1.0);
    if let Some((_, f)) = &w.data {
        let n = r.width() as usize;
        for i in 0..n {
            let (s, e) = ((i as f64 / n as f64 * end + w.shift) / 5.0, ((i + 1) as f64 / n as f64 * end + w.shift) / 5.0);
            let m = f.wave.get(s.max(0.0) as usize..(e.max(1.0) as usize).min(f.wave.len())).map(|v| v.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            p.vline(r.left() + i as f32, (r.center().y - m * 15.0)..=(r.center().y + m * 15.0), Stroke::new(1.0, INDIGO.gamma_multiply(0.45)));
        }
    }
    let x = |t: f64| r.left() + (t / end) as f32 * r.width();
    p.rect(Rect::from_min_max(pos2(x(a), r.top()), pos2(x(b).max(x(a) + 4.0), r.bottom())), 0.0, RED.gamma_multiply(0.25), Stroke::new(2.0, RED), StrokeKind::Inside);
    resp.on_hover_text("Click to jump").interact_pointer_pos().filter(|_| ui.input(|i| i.pointer.any_released())).map(|q| ((q.x - r.left()) / r.width()) as f64 * end)
}

fn timeline(ui: &mut Ui, w: &Why, a: f64, b: f64, pos: Option<f64>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 236.0), Sense::hover());
    let p = ui.painter_at(r);
    let x = |t: f64| r.left() + 12.0 + ((t - a) / (b - a)) as f32 * (r.width() - 24.0);
    let wave = Rect::from_min_size(r.min, vec2(r.width(), 96.0));
    let lane = Rect::from_min_size(pos2(r.left(), wave.bottom() + 4.0), vec2(r.width(), 66.0));
    let bands = Rect::from_min_max(pos2(r.left(), lane.bottom() + 4.0), r.max);
    p.rect_filled(wave, 0.0, PAPER);
    p.rect_filled(lane, 0.0, NIGHT);
    p.rect_filled(bands, 0.0, PAPER);
    let fold = tempo_fold(w.chart.main_bpm());
    // Grid across all three strips
    let mut t = a;
    while t < b - 1.0 {
        let tp = w.chart.timing_at(t + 1.0);
        let beat = tp.beat_len / fold;
        let k = ((t - tp.time) / beat).round();
        for s in 0..4 {
            let xx = x(t + beat * s as f64 / 4.0);
            let (h, c) = if s == 0 { (2.0, INDIGO.gamma_multiply(0.55)) } else { (1.0, INDIGO.gamma_multiply(0.16)) };
            p.vline(xx, wave.y_range(), Stroke::new(h * 0.8, c));
            p.vline(xx, bands.y_range(), Stroke::new(h * 0.8, c));
            p.vline(xx, lane.y_range(), Stroke::new(h * 0.8, Color32::WHITE.gamma_multiply(if s == 0 { 0.4 } else { 0.1 })));
            if s > 0 && b - a < 6000.0 {
                p.text(pos2(xx, wave.top() + 2.0), Align2::CENTER_TOP, ["", "e", "&", "a"][s], body(11.5), MUTED);
            }
        }
        p.text(pos2(x(t) + 3.0, wave.top() + 1.0), Align2::LEFT_TOP, (k as i64).rem_euclid(4) + 1, bold(13.0), INDIGO);
        t += beat;
    }
    if let Some((_, f)) = &w.data {
        let n = (r.width() - 24.0) as usize;
        let at = |v: &[f32], i: usize| {
            let ms = |i: usize| (a + (b - a) * i as f64 / n as f64 + w.shift) / 5.0;
            let (s, e) = (ms(i).max(0.0) as usize, (ms(i + 1).max(0.0) as usize + 1).min(v.len()));
            v.get(s.min(e)..e).map(|v| v.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0)
        };
        for i in 0..n {
            let m = at(&f.wave, i);
            p.vline(r.left() + 12.0 + i as f32, (wave.center().y + 6.0 - m * 38.0)..=(wave.center().y + 6.0 + m * 38.0), Stroke::new(1.0, INDIGO.gamma_multiply(0.6)));
        }
        let h = bands.height() / 3.0;
        for (k, (v, name, c)) in [(&f.high, "bright", GOLD), (&f.mid, "voice, melody", GREEN), (&f.low, "bass, kick", RED)].into_iter().enumerate() {
            let base = bands.top() + h * (k + 1) as f32 - 1.0;
            for i in 0..n {
                p.vline(r.left() + 12.0 + i as f32, (base - at(v, i).min(1.4) / 1.4 * (h - 3.0))..=base, Stroke::new(1.0, c.gamma_multiply(0.85)));
            }
            p.text(pos2(bands.left() + 3.0, base - h + 3.0), Align2::LEFT_TOP, name, body(11.5), INK);
        }
    }
    let rr = 17.0f32.min((w.chart.timing_at(a).beat_len / fold / 4.0 / (b - a)) as f32 * r.width() * 0.62).max(7.0);
    let sec = w.chart.section(a, b);
    for g in groups(&sec).iter().filter(|g| g.len >= 2) {
        let (s, e) = (x(sec.notes[g.start].time) - rr, x(sec.notes[g.start + g.len - 1].time) + rr);
        p.hline(s..=e, lane.top() + 5.0, Stroke::new(2.0, if g.is_burst() { GOLD } else { SHADE.gamma_multiply(0.6) }));
    }
    for n in sec.notes.iter().rev() {
        let c = pos2(x(n.time), lane.center().y + 3.0);
        p.vline(c.x, wave.y_range(), Stroke::new(1.5, kind_color(n.kind).gamma_multiply(0.55)));
        note(&p, c, if n.big { rr * 1.3 } else { rr }, n.kind, 1.0);
    }
    if let (Some(q), Some((_, f))) = (resp.hover_pos(), &w.data) {
        if let Some(n) = sec.notes.iter().min_by(|m, n| (x(m.time) - q.x).abs().total_cmp(&(x(n.time) - q.x).abs())).filter(|n| (x(n.time) - q.x).abs() < rr + 4.0) {
            let s = f.at(n.time + w.shift);
            resp.on_hover_text_at_pointer(format!("{} on {}", if n.kind == Kind::Don { "Don" } else { "Ka" }, s.guess().text()));
        }
    }
    if let Some(t) = pos {
        p.vline(x(t), r.y_range(), Stroke::new(2.0, RED));
    }
}
