//! Run the installed generator on one song: `cargo run --release --example generate -- song.flac 1.8`
use taikowanko::{db::Db, library::Progress, mapgen};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let i = mapgen::find().ok_or(anyhow::anyhow!("no Mapperatorinator found"))?;
    println!("{i:?}");
    let s = taikowanko::ui::charts::analyse_song(a[1].clone().into())?;
    println!("{} / {} {:?}", s.artist, s.title, s.grid);
    let r = mapgen::Request { audio: s.path.clone(), title: s.title, artist: s.artist, target: a[2].parse()?, seed: 1, limit_s: Some(90) };
    let t = std::time::Instant::now();
    let (raw, cached) = mapgen::generate(&i, &r, &Progress::default())?;
    println!("raw {} cached {cached} in {:.0?}", raw.display(), t.elapsed());
    let db = Db::open_default()?;
    let k = mapgen::adopt(&db, &raw, &r)?;
    println!("{k}\n{:#?}", db.get::<taikowanko::training::Info>(&format!("info:{k}")));
    let e = taikowanko::library::entry(&db, &k).unwrap();
    println!("{}", taikowanko::export::osz(&e, &taikowanko::db::data_dir().join("exports"))?.display());
    Ok(())
}
