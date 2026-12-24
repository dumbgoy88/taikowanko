// Ground truth check: do decoded audio and charted notes line up, per container format?
use taikowanko::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = realm::Realm::open(a[1].as_ref()).unwrap();
    let ix = realm::read_lazer(&r).unwrap();
    let f = |h: &str| std::path::PathBuf::from(format!("{}/files/{}/{}/{}", a[2], &h[..1], &h[..2], h));
    let sets: Vec<_> = ix.sets.iter().filter(|s| s.files.keys().any(|k| k.ends_with(".osu"))).cloned().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| for _ in 0..12 { sc.spawn(|| loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(s) = sets.get(i) else { break };
        let charts: Vec<chart::Chart> = s.files.iter().filter(|(k, _)| k.ends_with(".osu")).filter_map(|(_, h)| chart::Chart::parse(&std::fs::read(f(h)).ok()?).ok()).filter(|c| c.mode == 1).collect();
        let Some(c) = charts.iter().max_by_key(|c| c.notes.len()) else { continue };
        let Some(h) = s.files.get(&c.meta.audio) else { println!("no audio {}", c.meta.title); continue };
        let Ok(p) = audio::decode(&f(h)) else { println!("undecodable {}", c.meta.title); continue };
        let ft = music::analyze(&p);
        let score = |off: f64| c.notes.iter().map(|n| { let x = ((n.time + off) / music::HOP_MS).max(0.0); let i = x as usize; let fr = x.fract() as f32; let g = |k: usize| ft.onset.get(k).copied().unwrap_or(0.0).min(2.0); (g(i) * (1.0 - fr) + g(i + 1) * fr) as f64 }).sum::<f64>();
        let best = (-60..=60).map(|k| k as f64).max_by(|x, y| score(*x).total_cmp(&score(*y))).unwrap();
        let g = music::beat_grid(&ft);
        let bpm = c.main_bpm(); let varied = c.timing.iter().any(|t| (t.bpm() / bpm - 1.0).abs() > 0.004);
        let ratio = g.bpm / bpm; let oct = [0.5, 1.0, 2.0].iter().any(|r| (ratio / r - 1.0).abs() < 0.004);
        let tp = c.timing_at(c.notes[c.notes.len() / 2].time); let beat = 60000.0 / g.bpm.max(bpm); let mut ph = (g.offset - tp.time - best).rem_euclid(beat); if ph > beat / 2.0 { ph -= beat; }
        let ext = c.meta.audio.rsplit('.').next().unwrap().to_lowercase();
        out.lock().unwrap().push((ext, best, bpm, g, varied, oct, ph, c.meta.title.clone()));
    }); });
    let mut o = out.into_inner().unwrap(); o.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for e in ["mp3", "ogg"] { let v: Vec<f64> = o.iter().filter(|x| x.0 == e).map(|x| x.1).collect(); if v.is_empty() { continue; } println!("{e}: n {} median {} quartiles {} {}", v.len(), v[v.len() / 2], v[v.len() / 4], v[v.len() * 3 / 4]); }
    let steady: Vec<_> = o.iter().filter(|x| !x.4).collect();
    println!("steady-tempo songs {}: bpm right (allowing half/double) {}; beat phase within 25ms {}", steady.len(), steady.iter().filter(|x| x.5).count(), steady.iter().filter(|x| x.5 && x.6.abs() < 25.0).count());
    for x in &o { if !x.5 || x.6.abs() > 25.0 { println!("  {} off {} chart {:.2} est {:.2} conf {:.2} unsteady {} varied {} phase {:+.0} {}", x.0, x.1, x.2, x.3.bpm, x.3.confidence, x.3.unsteady, x.4, x.6, x.7); } }
}
