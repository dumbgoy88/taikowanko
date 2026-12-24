use taikowanko::*;
fn main() {
    let mut db = db::Db::open_default().unwrap();
    let src = library::discover();
    library::index(&mut db, &src, &Default::default()).unwrap();
    println!("replays imported: {}", coach::import_replays(&mut db, &src[0].path).unwrap());
    let lv = coach::estimate_level(&db);
    println!("level {lv:?}");
    let h = coach::recent_hits(&db, 10).unwrap();
    for i in coach::insights(&h) { println!("  [{:?} {:.1}] {}  ({})", i.tone, i.weight, i.text, i.evidence); }
    let t = std::time::Instant::now();
    for e in training::build_batch(&db, &lv, &Default::default()).unwrap() {
        println!("\n#{} {}  {:.2}* target {:.2}-{:.2}\n  {}\n  why: {}\n  patterns: {}\n  changes: {}\n  warn: {}", e.slot, e.info.focus, e.info.measured, e.info.target.0, e.info.target.1, e.info.original, e.info.why_song, e.info.patterns, e.info.changes, e.info.note);
    }
    println!("{:?}\n{:?}", t.elapsed(), coach::advise(&db));
}
