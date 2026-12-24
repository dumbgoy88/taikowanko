use taikowanko::{chart::*, judge::*, *};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = realm::Realm::open(a[1].as_ref()).unwrap();
    let ix = realm::read_lazer(&r).unwrap();
    let f = |h: &str| std::fs::read(format!("{}/files/{}/{}/{}", a[2], &h[..1], &h[..2], h)).unwrap();
    for s in &ix.scores {
        let c = Chart::parse(&f(&s.osu_hash)).unwrap();
        let rep = osr::parse(&f(&s.replay_hash)).unwrap();
        println!("\n== {} [{}] {:.2}* bpm {:.0} od {} mode {}", c.meta.title, c.meta.version, ix.stars[&s.osu_hash], c.main_bpm(), c.od, c.mode);
        println!("   osu says great {} ok {} miss {}", rep.great, rep.ok, rep.miss);
        for m in [Matching::Osu, Matching::Nearest] {
            let mut j = Judge::new(c.notes.clone(), Windows::from_od(c.od), m);
            for p in &rep.presses { j.press(*p); }
            j.finish();
            let d: Vec<f64> = j.results.iter().flatten().filter(|r| r.verdict.good()).filter_map(|r| r.delta).collect();
            let mean = d.iter().sum::<f64>() / d.len() as f64;
            let sd = (d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / d.len() as f64).sqrt();
            println!("   {m:?}: great {} ok {} wrong {} bad {} missed {} | mean {mean:+.1} sd {sd:.1} | presses {} strays {} notes {}", j.count(Verdict::Great), j.count(Verdict::Ok), j.count(Verdict::WrongColor), j.count(Verdict::BadTiming), j.count(Verdict::Missed), j.presses.len(), j.strays.len(), c.notes.len());
            if m == Matching::Nearest {
                let gs = pattern::groups(&c);
                let mut by: std::collections::BTreeMap<String, (usize, usize, usize, usize)> = Default::default();
                for g in &gs { for i in g.start..g.start + g.len { let k = format!("{:?} len {}", g.subdiv, g.len.min(8)); let e = by.entry(k).or_default(); e.0 += 1; match j.results[i].unwrap().verdict { Verdict::Great | Verdict::Ok => e.1 += 1, Verdict::WrongColor => e.2 += 1, _ => e.3 += 1 } } }
                for (k, v) in by { println!("      {k:22} n {:3} ok {:3.0}% wrong {} miss {}", v.0, v.1 as f64 / v.0 as f64 * 100.0, v.2, v.3); }
                let mut z = [0; 4]; for p in &rep.presses { z[p.zone.index()] += 1; }
                let dbl = rep.presses.windows(2).filter(|w| w[1].time - w[0].time < 35.0).count();
                println!("      zones LK {} LD {} RD {} RK {} | press pairs <35ms: {dbl}", z[0], z[1], z[2], z[3]);
            }
        }
    }
}
