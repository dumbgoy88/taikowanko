//! Package a practice chart as an ordinary `.osz` for osu!.

use crate::library::Entry;
use anyhow::{Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

fn safe(s: &str) -> String {
    let t: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    t.trim().trim_matches('.').chars().take(90).collect()
}

/// Writes to `dir` and returns the file. The source audio is copied, never altered.
pub fn osz(e: &Entry, dir: &Path) -> Result<PathBuf> {
    let mut chart = e.load()?;
    let audio = e.audio.as_ref().context("this chart has no audio file to include")?;
    let audio_bytes = audio.read()?;
    let ext = Path::new(&chart.meta.audio).extension().and_then(|x| x.to_str()).unwrap_or("mp3").to_lowercase();
    chart.meta.audio = format!("audio.{ext}");
    let bg = e.background.as_ref().and_then(|b| b.read().ok());
    let bg_name = Path::new(&chart.meta.background).extension().and_then(|x| x.to_str()).map(|x| format!("bg.{}", x.to_lowercase()));
    match (&bg, bg_name) {
        (Some(_), Some(n)) => chart.meta.background = n,
        _ => chart.meta.background.clear(),
    }
    std::fs::create_dir_all(dir)?;
    let base = safe(&format!("{} - {}", chart.meta.artist, chart.meta.title));
    let short: String = safe(&chart.meta.version).chars().take(48).collect();
    let mut out = dir.join(format!("{base} ({}).osz", short.trim()));
    let tmp = out.with_extension("osz.part");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        let deflate = SimpleFileOptions::default();
        let store = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file(format!("{base} ({}) [{short}].osu", safe(&chart.meta.creator)), deflate)?;
        z.write_all(chart.to_osu().as_bytes())?;
        z.start_file(&chart.meta.audio, store)?;
        z.write_all(&audio_bytes)?;
        if let Some(b) = bg {
            z.start_file(&chart.meta.background, store)?;
            z.write_all(&b)?;
        }
        z.finish()?;
    }
    // Never replace a different earlier export; writing the same one again changes nothing.
    let new = std::fs::read(&tmp)?;
    let mut n = 2;
    while out.exists() && std::fs::read(&out).map(|old| old != new).unwrap_or(true) {
        out = dir.join(format!("{base} ({}) {n}.osz", short.trim()));
        n += 1;
    }
    std::fs::rename(&tmp, &out)?;
    Ok(out)
}
