// Cross-check our star ratings with the ones lazer stored.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = taikowanko::realm::Realm::open(a[1].as_ref()).unwrap();
    let ix = taikowanko::realm::read_lazer(&r).unwrap();
    let (mut low, mut lowworst) = (0, 0f64);
    let (mut n, mut worst, mut bad, mut conv) = (0, 0f64, 0, 0);
    for (h, s) in &ix.stars {
        let p = format!("{}/files/{}/{}/{}", a[2], &h[..1], &h[..2], h);
        let Ok(b) = std::fs::read(&p) else { println!("missing {p}"); continue };
        match taikowanko::chart::Chart::parse(&b) {
            Ok(c) if c.mode == 1 => {
                let mine = taikowanko::difficulty::stars(&b).unwrap();
                let round = taikowanko::difficulty::chart_stars(&c);
                n += 1; if *s < 2.6 { low += 1; lowworst = lowworst.max((mine - s).abs()); }
                worst = worst.max((mine - s).abs());
                if (mine - s).abs() > 0.05 || (round - mine).abs() > 0.05 { bad += 1; if bad < 8 { println!("{:.3} lazer {:.3} ours {:.3} roundtrip  {} [{}]", s, mine, round, c.meta.title, c.meta.version); } }
            }
            Ok(_) => conv += 1,
            Err(e) => drop(e),
        }
    }
    println!("under 2.6 stars: {low} charts, worst deviation {lowworst:.4}");
    println!("native {n} worst {worst:.4} bad {bad} converted {conv}");
}
