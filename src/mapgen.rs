//! Runs an existing Mapperatorinator checkout as a cancellable child process and turns its output
//! into a checked practice chart. Nothing is installed or downloaded: model weights must already
//! be in the Hugging Face cache, and the run is forced offline.

use crate::chart::Chart;
use crate::db::{Db, data_dir, home};
use crate::library::{self, Entry, Ref, Row, hex};
use crate::simplify::{Colors, Recipe, Rhythm, simplify};
use crate::training::{self, Info};
use crate::{analyze, difficulty};
use anyhow::{Context, Result, bail};
use md5::{Digest, Md5};
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

/// The Windows version comes without this: running and stopping the generator is only known to work here.
pub const AVAILABLE: bool = cfg!(unix);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    pub dir: PathBuf,
    pub python: PathBuf,
    /// Newest inference config that the checkout ships.
    pub config: String,
    pub weights: bool,
}

/// Look next to this project and in the usual home folders.
pub fn find() -> Option<Install> {
    if !AVAILABLE {
        return None;
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("MAPPERATORINATOR_DIR").map(PathBuf::from).into_iter().collect();
    for start in [std::env::current_dir().ok(), std::env::current_exe().ok(), Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")))].into_iter().flatten() {
        dirs.extend(start.ancestors().take(6).map(|a| a.join("Mapperatorinator")));
    }
    for d in ["Mapperatorinator", "Projects/Mapperatorinator", "projects/Mapperatorinator", "src/Mapperatorinator", "git/Mapperatorinator"] {
        dirs.push(home().join(d));
    }
    dirs.into_iter().find_map(|d| {
        if !d.join("inference.py").is_file() {
            return None;
        }
        let python = [d.join(".venv"), d.join("venv"), d.parent()?.join(".venv")].into_iter().map(|v| v.join("bin/python")).find(|p| p.exists())?;
        let mut configs: Vec<(u32, String)> = std::fs::read_dir(d.join("configs/inference"))
            .ok()?
            .flatten()
            .filter_map(|e| {
                let n = e.path().file_stem()?.to_str()?.to_string();
                Some((n.strip_prefix('v')?.parse().ok()?, n))
            })
            .collect();
        configs.sort();
        let config = configs.pop()?.1;
        let hub = std::env::var_os("HF_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache/huggingface")).join("hub");
        let weights = hub.join(format!("models--OliBomby--Mapperatorinator-{config}")).is_dir();
        Some(Install { dir: d.canonicalize().unwrap_or(d), python, config, weights })
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub audio: PathBuf,
    pub title: String,
    pub artist: String,
    /// Stars the player wants.
    pub target: f64,
    pub seed: u32,
    /// Only map this many seconds from the start; keeps GPU time short.
    pub limit_s: Option<u32>,
}

/// Quote a value for Hydra's override grammar.
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub fn args(i: &Install, r: &Request, out: &Path) -> Vec<String> {
    let mut a = vec![
        "inference.py".into(),
        "-cn".into(),
        i.config.clone(),
        format!("audio_path={}", q(&r.audio.display().to_string())),
        format!("output_path={}", q(&out.display().to_string())),
        "gamemode=1".into(),
        // The model tends to overshoot low targets; ask lower and trim the rest ourselves.
        format!("difficulty={:.2}", (r.target * 0.95).max(1.0)),
        "year=2023".into(),
        "overall_difficulty=3".into(),
        "hp_drain_rate=6".into(),
        "slider_multiplier=1.4".into(),
        "scroll_speed_ratio=0.0".into(),
        format!("title={}", q(&r.title)),
        format!("artist={}", q(&r.artist)),
        "creator='Taikowanko'".into(),
        "version='generated'".into(),
        format!("seed={}", r.seed),
        "export_osz=false".into(),
    ];
    if let Some(s) = r.limit_s {
        a.push(format!("end_time={}", s as u64 * 1000));
    }
    a
}

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn cache_key(i: &Install, r: &Request) -> String {
    let m = std::fs::metadata(&r.audio).ok();
    let id = format!("{}|{:?}|{:?}|{}|{:.2}|{}|{:?}", r.audio.display(), m.as_ref().map(|m| m.len()), m.and_then(|m| m.modified().ok()), i.config, r.target, r.seed, r.limit_s);
    hex(&Md5::digest(id))[..12].to_string()
}

/// Run the generator, or return the cached raw chart for an identical request.
pub fn generate(i: &Install, r: &Request, progress: &library::Progress) -> Result<(PathBuf, bool)> {
    let out = data_dir().join("generated").join(cache_key(i, r));
    let find_osu = |d: &Path| std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "osu"));
    if let Some(p) = find_osu(&out) {
        return Ok((p, true));
    }
    std::fs::create_dir_all(&out)?;
    let say = |m: &str| *progress.message.lock().unwrap() = m.to_string();
    say("Starting Mapperatorinator");
    let mut run = Command::new(&i.python);
    // Own process group, so that cancelling also reaches any workers it starts.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut run, 0);
    let mut child = run
        .args(args(i, r, &out))
        .current_dir(&i.dir)
        .envs([("HF_HUB_OFFLINE", "1"), ("TRANSFORMERS_OFFLINE", "1"), ("PYTHONUNBUFFERED", "1"), ("HYDRA_FULL_ERROR", "1")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not start the generator")?;
    let err = child.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        // tqdm redraws with carriage returns, so split on both.
        let mut rd = std::io::BufReader::new(err);
        let mut buf = Vec::new();
        while rd.by_ref().take(65536).read_until(b'\r', &mut buf).is_ok_and(|n| n > 0) {
            for l in String::from_utf8_lossy(&buf).split(['\r', '\n']).filter(|l| !l.trim().is_empty()) {
                let _ = tx.send(l.to_string());
            }
            buf.clear();
        }
    });
    let (mut tail, mut stage) = (Vec::<String>::new(), 0);
    let mut last_pct = 0;
    let status = loop {
        while let Ok(l) = rx.try_recv() {
            if let Some(p) = l.find("%|").and_then(|i| l[..i].trim().parse::<usize>().ok()) {
                // Two bars: timing first, then notes.
                stage += (p + 30 < last_pct) as usize;
                last_pct = p;
                progress.total.store(200, Ordering::Relaxed);
                progress.done.store(stage.min(1) * 100 + p, Ordering::Relaxed);
                say(if stage == 0 { "Finding the beat" } else { "Writing notes" });
            } else {
                tail.push(l);
                if tail.len() > 12 {
                    tail.remove(0);
                }
            }
        }
        if progress.cancel.load(Ordering::Relaxed) {
            // Safety: plain syscall; a negative id addresses the group created above.
            #[cfg(unix)]
            unsafe {
                kill(-(child.id() as i32), 9)
            };
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&out);
            bail!("cancelled");
        }
        if let Some(s) = child.try_wait()? {
            break s;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    };
    while let Ok(l) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
        tail.push(l);
    }
    if !status.success() {
        let _ = std::fs::remove_dir_all(&out);
        bail!("the generator stopped with an error: {}", tail.iter().rev().take(3).rev().cloned().collect::<Vec<_>>().join(" / "));
    }
    find_osu(&out).map(|p| (p, false)).context("the generator finished without producing a chart")
}

/// Bring a chart to a target rating with the gentlest simplification that gets close.
pub fn fit(src: &Chart, target: f64) -> (Chart, Recipe, f64) {
    let base = Recipe { rhythm: Rhythm::Original, colors: Colors::Original, thin: 0, gradual: false, flat_scroll: true, keep_rolls: false };
    let mut best: Option<(f64, Chart, Recipe, f64)> = None;
    for (cost, rhythm) in [Rhythm::Original, Rhythm::Bursts5, Rhythm::Bursts3, Rhythm::Eighths, Rhythm::Beats].into_iter().enumerate() {
        for (cc, colors) in [Colors::Original, Colors::OneSwitch, Colors::PerGroup].into_iter().enumerate() {
            for thin in 0..=(if rhythm == Rhythm::Original { 0 } else { 6 }) {
                let r = Recipe { rhythm, colors, thin, ..base };
                let c = simplify(src, &r);
                if c.notes.len() < 20 {
                    continue;
                }
                let s = difficulty::chart_stars(&c);
                let score = (s - target).abs() + if s > target + 0.15 { 0.4 } else { 0.0 } + cost as f64 * 0.02 + cc as f64 * 0.05 + thin as f64 * 0.012;
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, c, r, s));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3)).unwrap_or_else(|| (src.clone(), base, difficulty::chart_stars(src)))
}

/// Validate a raw generated chart, adapt it, and add it to the player's library.
pub fn adopt(db: &Db, raw: &Path, r: &Request) -> Result<String> {
    let mut chart = Chart::parse(&std::fs::read(raw)?).context("the generator wrote an unreadable chart")?;
    // Collapse exact duplicates the model sometimes emits.
    chart.notes.dedup_by(|b, a| b.time - a.time < 30.0);
    let raw_stars = difficulty::chart_stars(&chart);
    let raw_notes = chart.notes.len();
    let (mut c, recipe, stars) = fit(&chart, r.target);
    let len = crate::audio::decode(&r.audio).ok().map(|p| p.duration_ms());
    let notes = training::validate(&c, len);
    let ext = r.audio.extension().and_then(|e| e.to_str()).unwrap_or("mp3");
    c.meta.audio = format!("audio.{ext}");
    c.meta.creator = "Taikowanko".into();
    c.meta.title = r.title.clone();
    c.meta.title_unicode = r.title.clone();
    c.meta.artist = r.artist.clone();
    c.meta.artist_unicode = r.artist.clone();
    c.meta.version = format!("Generated practice {stars:.2}");
    c.meta.tags = "taikowanko practice ai-generated mapperatorinator".into();
    (c.meta.beatmap_id, c.meta.set_id) = (0, -1);
    let id = hex(&Md5::digest(c.to_osu()))[..10].to_string();
    let src = Entry {
        key: String::new(),
        md5: String::new(),
        kind: "generated".into(),
        set_key: String::new(),
        source: String::new(),
        osu: Ref::File(raw.into()),
        audio: Some(Ref::File(r.audio.clone())),
        background: None,
        stars: raw_stars,
        stars_by: String::new(),
        meta: c.meta.clone(),
        stats: analyze::stats(&chart),
        excluded: false,
        offset_ms: 0.0,
    };
    let dir = data_dir().join("charts");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("gen-{id}.osu"));
    std::fs::write(&path, c.to_osu())?;
    let key = format!("generated:{id}");
    library::insert(&db.conn, &Row {
        key: key.clone(),
        md5: id,
        source: "taikowanko".into(),
        kind: "generated".into(),
        set_key: key.clone(),
        osu: Ref::File(path),
        audio: src.audio.clone(),
        background: None,
        stamp: String::new(),
        stars,
        stars_by: difficulty::CALCULATOR.into(),
        meta: c.meta.clone(),
        stats: analyze::stats(&c),
    })?;
    let info = Info {
        focus: "Generated chart".into(),
        why_song: "You picked this song.".into(),
        skill: "Reading something nobody has played before.".into(),
        patterns: format!("{} notes kept of {raw_notes}", c.notes.len()),
        target: (r.target - 0.15, r.target + 0.15),
        measured: stars,
        original: format!("Mapperatorinator, seed {}, {raw_stars:.2}★ before trimming", r.seed),
        changes: format!("rhythm: {}; colours: {}", recipe.rhythm.label().to_lowercase(), recipe.colors.label().to_lowercase()),
        note: notes.join(" "),
        pass: 0.88,
        generated: true,
        ..Default::default()
    };
    db.set(&format!("info:{key}"), &info)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_quoted_for_hydra() {
        let i = Install { dir: "/m".into(), python: "/p".into(), config: "v32".into(), weights: true };
        let r = Request { audio: "/mnt/P/Music/It's a 夜に/a=b.flac".into(), title: "it's".into(), artist: "x".into(), target: 1.8, seed: 4, limit_s: Some(60) };
        let a = args(&i, &r, Path::new("/out"));
        assert!(a.contains(&"audio_path='/mnt/P/Music/It\\'s a 夜に/a=b.flac'".to_string()));
        assert!(a.contains(&"gamemode=1".to_string()) && a.contains(&"end_time=60000".to_string()));
    }
}
