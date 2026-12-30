//! Finding osu! installations and indexing their charts. Everything here only reads.

use crate::analyze::{STATS_VERSION, Stats, stats};
use crate::chart::{Chart, Meta};
use crate::db::{Db, data_dir, home};
use crate::{difficulty, realm};
use anyhow::{Context, Result, bail};
use md5::{Digest, Md5};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A file on disk, or a member of an `.osz` archive.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ref {
    File(PathBuf),
    Zip(PathBuf, String),
}

impl Ref {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    pub fn decode(s: &str) -> Option<Ref> {
        serde_json::from_str(s).ok()
    }
    pub fn exists(&self) -> bool {
        match self {
            Ref::File(p) | Ref::Zip(p, _) => p.is_file(),
        }
    }
    pub fn read(&self) -> Result<Vec<u8>> {
        match self {
            Ref::File(p) => std::fs::read(p).with_context(|| format!("reading {}", p.display())),
            Ref::Zip(p, name) => {
                let mut z = zip::ZipArchive::new(std::fs::File::open(p).with_context(|| format!("opening {}", p.display()))?)?;
                let mut f = z.by_name(name)?;
                anyhow::ensure!(f.size() < 256 << 20, "archive member is unreasonably large");
                let mut v = Vec::with_capacity(f.size() as usize);
                f.read_to_end(&mut v)?;
                Ok(v)
            }
        }
    }
    /// A real path for tools that need one; archive members are unpacked into our cache.
    pub fn local_path(&self) -> Result<PathBuf> {
        match self {
            Ref::File(p) => Ok(p.clone()),
            Ref::Zip(p, name) => {
                let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("bin");
                let dir = data_dir().join("cache");
                let out = dir.join(format!("{}.{ext}", hex(&Md5::digest(format!("{}\0{name}\0{}", p.display(), stamp(p))))));
                if !out.is_file() {
                    std::fs::create_dir_all(&dir)?;
                    let tmp = out.with_extension("part");
                    std::fs::write(&tmp, self.read()?)?;
                    std::fs::rename(tmp, &out)?;
                }
                Ok(out)
            }
        }
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum SourceKind {
    Lazer,
    Stable,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: SourceKind,
    pub path: PathBuf,
    pub enabled: bool,
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self.kind {
            SourceKind::Lazer => "osu!lazer",
            SourceKind::Stable => "osu!stable",
            SourceKind::Folder if self.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("osz")) => ".osz",
            SourceKind::Folder => "Folder",
        }
    }
}

/// The path as programs and people write it. Windows answers with a `\\?\` form that FFmpeg cannot open.
pub fn real(path: PathBuf) -> PathBuf {
    let p = path.canonicalize().unwrap_or(path);
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) => match s.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}").into(),
            None => s.into(),
        },
        None => p,
    }
}

/// Songs folder of an osu!stable installation, which its settings may have moved.
fn songs(root: &Path) -> Option<PathBuf> {
    let moved = std::fs::read_dir(root).ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !n.starts_with("osu!.") || !n.ends_with(".cfg") || n == "osu!.cfg" {
            return None;
        }
        let t = std::fs::read(e.path()).ok()?;
        let t = String::from_utf8_lossy(&t);
        let dir = t.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == "BeatmapDirectory"))?.1.trim().to_string();
        Some(root.join(&dir)).filter(|d| !dir.is_empty() && d.is_dir())
    });
    moved.or_else(|| Some(root.join("Songs"))).filter(|d| d.is_dir())
}

/// Where osu!lazer keeps its data and where osu!stable may be installed.
#[cfg(windows)]
fn places() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let dir = |k: &str, or: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_else(|| home().join(or));
    let local = dir("LOCALAPPDATA", "AppData/Local");
    let mut roots = vec![local.join("osu!")];
    for d in 'C'..='H' {
        for p in ["osu!", "osu", "Games/osu!", "Games/osu", "Program Files/osu!", "Program Files (x86)/osu!"] {
            roots.push(PathBuf::from(format!("{d}:/")).join(p));
        }
    }
    (vec![dir("APPDATA", "AppData/Roaming").join("osu")], roots)
}

#[cfg(not(windows))]
fn places() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let h = home();
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| h.join(".local/share"));
    let mut roots = vec![h.join(".osu"), h.join("osu"), h.join("osu!"), h.join("Games/osu"), data.join("osu-stable"), data.join("osu-wine/OSU")];
    let mut prefixes = vec![h.join(".wine"), data.join("osu-wine/pfx"), data.join("osu-wine")];
    for d in [data.join("wineprefixes"), data.join("bottles/bottles"), h.join("Games"), h.join("Faugus"), data.join("Steam/steamapps/compatdata")] {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            prefixes.push(e.path().join("pfx"));
            prefixes.push(e.path());
        }
    }
    for p in prefixes {
        let c = p.join("drive_c");
        roots.push(c.join("osu!"));
        for e in std::fs::read_dir(c.join("users")).into_iter().flatten().flatten() {
            roots.push(e.path().join("AppData/Local/osu!"));
        }
    }
    (vec![data.join("osu"), h.join(".var/app/sh.ppy.osu/data/osu")], roots)
}

/// Look in the places osu! is known to live. Bounded: never walks whole drives.
pub fn discover() -> Vec<Source> {
    let (lazer, stable) = places();
    found(lazer, stable)
}

/// The installations that really are in the given places.
pub fn found(lazer: Vec<PathBuf>, stable: Vec<PathBuf>) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let mut add = |kind, path: PathBuf| {
        let path = real(path);
        if !out.iter().any(|s: &Source| s.path == path) {
            out.push(Source { kind, path, enabled: true });
        }
    };
    for base in lazer {
        // lazer records a relocated library in storage.ini.
        let moved = std::fs::read_to_string(base.join("storage.ini")).ok().and_then(|t| {
            t.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == "FullPath").map(|(_, v)| PathBuf::from(v.trim())))
        });
        for p in moved.into_iter().chain([base]) {
            if p.join("client.realm").is_file() && p.join("files").is_dir() {
                add(SourceKind::Lazer, p);
            }
        }
    }
    for r in stable.iter().filter_map(|r| songs(r)) {
        add(SourceKind::Stable, r);
    }
    out
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
    pub finished: AtomicBool,
    pub message: Mutex<String>,
}

#[derive(Default, Debug, Clone)]
pub struct IndexReport {
    pub added: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub unsupported: usize,
    pub errors: Vec<String>,
}

struct Candidate {
    key: String,
    source: String,
    set_key: String,
    osu: Ref,
    /// Case-insensitive file lookup within the set.
    files: Arc<HashMap<String, Ref>>,
    stamp: String,
    stars: Option<f64>,
}

fn stamp(p: &Path) -> String {
    let m = std::fs::metadata(p).ok();
    let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!("{}-{}", m.map(|m| m.len()).unwrap_or(0), t.map(|t| t.as_millis()).unwrap_or(0))
}

/// Read a consistent copy of the live realm. lazer may be mid-commit, so retry on parse errors.
pub fn lazer_index(root: &Path) -> Result<realm::LazerIndex> {
    let mut last = None;
    for _ in 0..4 {
        match realm::Realm::open(&root.join("client.realm")).and_then(|r| realm::read_lazer(&r)) {
            Ok(ix) => return Ok(ix),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    Err(last.unwrap()).context("could not read osu!lazer's database")
}

pub fn lazer_file(root: &Path, hash: &str) -> Option<PathBuf> {
    (hash.len() == 64 && hash.is_ascii()).then(|| root.join("files").join(&hash[..1]).join(&hash[..2]).join(hash))
}

fn collect(source: &Source, out: &mut Vec<Candidate>) -> Result<()> {
    let name = source.path.display().to_string();
    match source.kind {
        SourceKind::Lazer => {
            let ix = lazer_index(&source.path)?;
            for (i, s) in ix.sets.iter().enumerate() {
                let files: HashMap<String, Ref> = s
                    .files
                    .iter()
                    .filter_map(|(n, h)| Some((n.to_lowercase(), Ref::File(lazer_file(&source.path, h)?))))
                    .collect();
                let files = Arc::new(files);
                let mut hashes: Vec<&String> = s.files.iter().filter(|f| f.0.to_lowercase().ends_with(".osu")).map(|f| f.1).collect();
                hashes.sort();
                let set_key = format!("lazer:{}", hashes.first().map(|h| h.as_str()).unwrap_or(&i.to_string()));
                for h in hashes {
                    let Some(p) = lazer_file(&source.path, h) else { continue };
                    out.push(Candidate {
                        key: format!("lazer:{h}"),
                        source: name.clone(),
                        set_key: set_key.clone(),
                        osu: Ref::File(p),
                        files: files.clone(),
                        stamp: h.clone(),
                        stars: ix.stars.get(h).copied().filter(|s| *s > 0.0),
                    });
                }
            }
        }
        SourceKind::Stable | SourceKind::Folder => {
            if !source.path.exists() {
                bail!("{} is not available (drive not mounted?)", name);
            }
            walk(&source.path, 0, &name, out);
        }
    }
    Ok(())
}

fn walk(dir: &Path, depth: usize, source: &str, out: &mut Vec<Candidate>) {
    if dir.is_file() {
        add_archive(dir, source, out);
        return;
    }
    if depth > 6 || out.len() > 60_000 {
        return;
    }
    let mut osu = Vec::new();
    let mut files = HashMap::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        if t.is_dir() {
            walk(&p, depth + 1, source, out);
            continue;
        }
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.ends_with(".osz") {
            add_archive(&p, source, out);
        } else if n.ends_with(".osu") {
            osu.push(p.clone());
        }
        files.insert(n, Ref::File(p));
    }
    let files = Arc::new(files);
    for p in osu {
        out.push(Candidate {
            key: format!("file:{}", p.display()),
            source: source.into(),
            set_key: format!("dir:{}", dir.display()),
            stamp: stamp(&p),
            osu: Ref::File(p),
            files: files.clone(),
            stars: None,
        });
    }
}

fn add_archive(p: &Path, source: &str, out: &mut Vec<Candidate>) {
    let Some(z) = std::fs::File::open(p).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return };
    let names: Vec<String> = z.file_names().map(String::from).collect();
    let files: Arc<HashMap<String, Ref>> =
        Arc::new(names.iter().map(|n| (n.to_lowercase(), Ref::Zip(p.into(), n.clone()))).collect());
    for n in names.iter().filter(|n| n.to_lowercase().ends_with(".osu")) {
        out.push(Candidate {
            key: format!("zip:{}!{n}", p.display()),
            source: source.into(),
            set_key: format!("zip:{}", p.display()),
            osu: Ref::Zip(p.into(), n.clone()),
            files: files.clone(),
            stamp: stamp(p),
            stars: None,
        });
    }
}

pub struct Row {
    pub key: String,
    pub md5: String,
    pub source: String,
    pub kind: String,
    pub set_key: String,
    pub osu: Ref,
    pub audio: Option<Ref>,
    pub background: Option<Ref>,
    pub stamp: String,
    pub stars: f64,
    pub stars_by: String,
    pub meta: Meta,
    pub stats: Stats,
}

pub fn insert(conn: &rusqlite::Connection, r: &Row) -> Result<()> {
    conn.execute(
        "INSERT INTO charts(key,md5,source,kind,set_key,osu_ref,audio_ref,bg_ref,stamp,stars,stars_by,stats_version,meta,stats)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
         ON CONFLICT(key) DO UPDATE SET md5=excluded.md5, source=excluded.source, kind=excluded.kind, set_key=excluded.set_key,
           osu_ref=excluded.osu_ref, audio_ref=excluded.audio_ref, bg_ref=excluded.bg_ref, stamp=excluded.stamp, stars=excluded.stars,
           stars_by=excluded.stars_by, stats_version=excluded.stats_version, meta=excluded.meta, stats=excluded.stats",
        params![
            r.key, r.md5, r.source, r.kind, r.set_key, r.osu.encode(), r.audio.as_ref().map(Ref::encode),
            r.background.as_ref().map(Ref::encode), r.stamp, r.stars, r.stars_by, STATS_VERSION,
            serde_json::to_string(&r.meta)?, serde_json::to_string(&r.stats)?
        ],
    )?;
    Ok(())
}

fn examine(c: &Candidate) -> Result<Row> {
    let bytes = c.osu.read()?;
    let chart = Chart::parse(&bytes)?;
    if chart.notes.is_empty() {
        bail!("no notes");
    }
    let (stars, by) = match c.stars {
        Some(s) if chart.mode == 1 => (s, "osu!lazer".to_string()),
        _ => (difficulty::stars(&bytes)?, difficulty::CALCULATOR.to_string()),
    };
    let find = |n: &str| c.files.get(&n.to_lowercase()).cloned();
    Ok(Row {
        key: c.key.clone(),
        md5: hex(&Md5::digest(&bytes)),
        source: c.source.clone(),
        kind: if chart.mode == 1 { "native" } else { "converted" }.into(),
        set_key: c.set_key.clone(),
        osu: c.osu.clone(),
        audio: find(&chart.meta.audio).filter(Ref::exists),
        background: find(&chart.meta.background),
        stamp: c.stamp.clone(),
        stars,
        stars_by: by,
        stats: stats(&chart),
        meta: chart.meta,
    })
}

/// Index every enabled source. Unchanged charts are skipped; vanished ones are only dropped when
/// their source was readable, so an unplugged drive does not wipe history.
pub fn index(db: &mut Db, sources: &[Source], progress: &Progress) -> Result<IndexReport> {
    let mut rep = IndexReport::default();
    let say = |m: &str| *progress.message.lock().unwrap() = m.into();
    let known: HashMap<String, (String, u32, String)> = {
        let mut q = db.conn.prepare("SELECT key,stamp,stats_version,source FROM charts WHERE kind IN ('native','converted')")?;
        q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<rusqlite::Result<_>>()?
    };
    let (mut all, mut readable) = (Vec::new(), HashSet::new());
    for s in sources.iter().filter(|s| s.enabled) {
        say(&format!("Reading {}", s.path.display()));
        match collect(s, &mut all) {
            Ok(()) => {
                readable.insert(s.path.display().to_string());
            }
            Err(e) => rep.errors.push(format!("{e:#}")),
        }
    }
    // The same .osu can belong to two sets; index it once.
    let mut seen: HashSet<String> = HashSet::new();
    all.retain(|c| seen.insert(c.key.clone()));
    let todo: Vec<Candidate> = all
        .into_iter()
        .filter(|c| !known.get(&c.key).is_some_and(|k| k.0 == c.stamp && k.1 == STATS_VERSION))
        .collect();
    rep.unchanged = seen.len() - todo.len();
    progress.total.store(todo.len(), Ordering::Relaxed);
    say("Analysing charts");
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 8);
    let (tx, rx) = std::sync::mpsc::channel::<Result<Row, String>>();
    std::thread::scope(|sc| -> Result<()> {
        for _ in 0..threads {
            let tx = tx.clone();
            let (next, todo) = (&next, &todo);
            sc.spawn(move || {
                while !progress.cancel.load(Ordering::Relaxed) {
                    let Some(c) = todo.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    // One broken beatmap must never take the index down with it.
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| examine(c)))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("analysis failed")));
                    let _ = tx.send(r.map_err(|e| format!("{e:#}")));
                }
            });
        }
        drop(tx);
        let t = db.conn.transaction()?;
        for r in rx {
            progress.done.fetch_add(1, Ordering::Relaxed);
            match r {
                Ok(row) => {
                    insert(&t, &row)?;
                    rep.added += 1;
                }
                Err(_) => rep.unsupported += 1,
            }
        }
        t.commit()?;
        Ok(())
    })?;
    if !progress.cancel.load(Ordering::Relaxed) {
        for (k, v) in &known {
            if !seen.contains(k) && readable.contains(&v.2) {
                rep.removed += db.conn.execute("DELETE FROM charts WHERE key=?1", [k])?;
            }
        }
    }
    Ok(rep)
}

/// A chart row as the UI and trainers use it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub md5: String,
    pub kind: String,
    pub set_key: String,
    pub source: String,
    pub osu: Ref,
    pub audio: Option<Ref>,
    pub background: Option<Ref>,
    pub stars: f64,
    pub stars_by: String,
    pub meta: Meta,
    pub stats: Stats,
    pub excluded: bool,
    pub offset_ms: f64,
}

impl Entry {
    pub fn load(&self) -> Result<Chart> {
        Chart::parse(&self.osu.read()?)
    }
}

pub fn entries(db: &Db, filter: &str) -> Result<Vec<Entry>> {
    let sql = format!(
        "SELECT key,md5,kind,set_key,source,osu_ref,audio_ref,bg_ref,stars,stars_by,meta,stats,excluded,offset_ms FROM charts {filter}"
    );
    let mut q = db.conn.prepare(&sql)?;
    let rows = q.query_map([], |r| {
        let s = |i: usize| r.get::<_, String>(i);
        let o = |i: usize| r.get::<_, Option<String>>(i);
        Ok((
            s(5)?, s(10)?, s(11)?,
            Entry {
                key: s(0)?,
                md5: s(1)?,
                kind: s(2)?,
                set_key: s(3)?,
                source: s(4)?,
                osu: Ref::File(PathBuf::new()),
                audio: o(6)?.and_then(|v| Ref::decode(&v)),
                background: o(7)?.and_then(|v| Ref::decode(&v)),
                stars: r.get(8)?,
                stars_by: s(9)?,
                meta: Meta::default(),
                stats: Stats::default(),
                excluded: r.get(12)?,
                offset_ms: r.get(13)?,
            },
        ))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (osu, meta, st, mut e) = r?;
        let (Some(osu), Ok(meta), Ok(st)) = (Ref::decode(&osu), serde_json::from_str(&meta), serde_json::from_str(&st)) else { continue };
        (e.osu, e.meta, e.stats) = (osu, meta, st);
        out.push(e);
    }
    Ok(out)
}

pub fn entry(db: &Db, key: &str) -> Option<Entry> {
    let q = key.replace('\'', "''");
    entries(db, &format!("WHERE key='{q}'")).ok()?.pop()
}

pub fn set_excluded(db: &Db, set_key: &str, on: bool) -> Result<()> {
    db.conn.execute("UPDATE charts SET excluded=?2 WHERE set_key=?1", params![set_key, on])?;
    Ok(())
}

pub fn set_offset(db: &Db, set_key: &str, ms: f64) -> Result<()> {
    db.conn.execute("UPDATE charts SET offset_ms=?2 WHERE set_key=?1", params![set_key, ms])?;
    Ok(())
}
