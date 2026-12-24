use taikowanko::*;
fn main() {
    let mut db = db::Db::open_default().unwrap();
    let src = library::discover();
    println!("{src:#?}");
    let t = std::time::Instant::now();
    let r = library::index(&mut db, &src, &Default::default()).unwrap();
    println!("{r:?} {:?}", t.elapsed());
    let all = library::entries(&db, "ORDER BY stars").unwrap();
    println!("rows {} native {} audio missing {}", all.len(), all.iter().filter(|e| e.kind == "native").count(), all.iter().filter(|e| e.audio.is_none()).count());
    for e in all.iter().filter(|e| e.kind == "native" && e.stars < 2.9) {
        let s = &e.stats;
        println!("{:.2} {:>4.0}bpm {:>4.0} n{:<4} nps{:.1}/{:.1} b{:?} tri{} cc{:.2} rv{:.1} rest{:.0} roll{} sv{} | {} [{}]", e.stars, s.bpm, s.length_ms / 1000.0, s.notes, s.nps, s.nps_peak, s.bursts, s.triplet_groups, s.color_change, s.rhythm_variety, s.rests_per_min, s.rolls + s.swells, s.sv_changes, e.meta.title.chars().take(34).collect::<String>(), e.meta.version);
    }
}
