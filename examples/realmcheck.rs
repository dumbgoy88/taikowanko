fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = taikowanko::realm::Realm::open(a[1].as_ref()).unwrap();
    let ix = taikowanko::realm::read_lazer(&r).unwrap();
    let mut mine: Vec<Vec<(String, String)>> = ix.sets.iter().map(|s| { let mut v: Vec<_> = s.files.clone().into_iter().collect(); v.sort(); v }).collect();
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let mut refs: Vec<Vec<(String, String)>> = j.as_array().unwrap().iter().map(|s| { let mut v: Vec<_> = s["files"].as_array().unwrap().iter().map(|f| (f[0].as_str().unwrap().to_string(), f[1].as_str().unwrap().to_string())).collect(); v.sort(); v }).collect();
    mine.sort(); refs.sort();
    println!("mine {} ref {} equal {}", mine.len(), refs.len(), mine == refs);
    let missing = refs.iter().filter(|r| !mine.contains(r)).count();
    println!("sets differing {missing}");
    let rf: std::collections::HashSet<_> = refs.iter().flatten().collect();
    let mf: std::collections::HashSet<_> = mine.iter().flatten().collect();
    println!("pairs ref {} mine {} common {}", rf.len(), mf.len(), rf.intersection(&mf).count());
    for t in ["File", "RealmNamedFileUsage", "BeatmapSet", "Beatmap", "Score"] {
        let t2 = r.table(t).unwrap(); let rows = t2.rows().unwrap();
        println!("{t} rows {} keys {:?}..{:?}", rows.len(), rows.iter().take(3).map(|r| r.key).collect::<Vec<_>>(), rows.last().map(|r| r.key));
    }
    println!("scores {:#?}", ix.scores);
    println!("stars {}", ix.stars.len());
}
