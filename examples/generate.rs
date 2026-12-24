//! Run the installed generator on one song: `cargo run --release --example generate -- song.flac 1.8`
use taikowanko::{profiles::{MAIN, Profiles}, library::Progress, mapgen};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let i = mapgen::find().ok_or(anyhow::anyhow!("no Mapperatorinator found"))?;
    println!("{i:?}");
    let db = Profiles::default().open(MAIN)?;
    let s = taikowanko::ui::charts::analyse_song(&db.path, a[1].clone().into())?;
    println!("{} / {} {:?}", s.artist, s.title, s.grid);
    let r = mapgen::Request { audio: s.path.clone(), title: s.title, artist: s.artist, target: a[2].parse()?, seed: 2, limit_s: Some(90) };
    let t = std::time::Instant::now();
    if a.get(3).is_some_and(|x| x == "cancel") {
        // Cancel mid-run: must return promptly and leave nothing behind.
        let p = Progress::default();
        let r2 = mapgen::Request { seed: 777, ..r };
        std::thread::scope(|s| {
            s.spawn(|| { std::thread::sleep(std::time::Duration::from_secs(7)); p.cancel.store(true, std::sync::atomic::Ordering::Relaxed); });
            println!("{:?} after {:.1?}", mapgen::generate(&i, &r2, &p).map(|x| x.0), t.elapsed());
        });
        return Ok(());
    }
    let (raw, cached) = mapgen::generate(&i, &r, &Progress::default())?;
    println!("raw {} cached {cached} in {:.0?}", raw.display(), t.elapsed());
    let k = mapgen::adopt(&db, &raw, &r)?;
    println!("{k}\n{:#?}", db.get::<taikowanko::training::Info>(&format!("info:{k}")));
    let e = taikowanko::library::entry(&db, &k).unwrap();
    println!("{}", taikowanko::export::osz(&e, &taikowanko::db::data_dir().join("exports"))?.display());
    Ok(())
}
