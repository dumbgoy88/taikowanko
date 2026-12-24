//! Star ratings via rosu-pp, a maintained port of osu!lazer's calculator.

use anyhow::{Context, Result};
use rosu_pp::model::mode::GameMode;

pub const CALCULATOR: &str = "rosu-pp 4.0.1, osu!taiko, no mods";

/// Star rating of an `.osu` file played as taiko. Standard charts are converted first.
pub fn stars(osu: &[u8]) -> Result<f64> {
    let map = rosu_pp::Beatmap::from_bytes(osu).context("difficulty parse")?;
    if map.check_suspicion().is_err() {
        anyhow::bail!("map refused by calculator");
    }
    let attrs = rosu_pp::Difficulty::new().calculate_for_mode::<rosu_pp::taiko::Taiko>(&map);
    Ok(attrs.ok().context("cannot be converted to taiko")?.stars)
}

pub fn chart_stars(chart: &crate::chart::Chart) -> f64 {
    if chart.notes.len() < 2 {
        return 0.0;
    }
    stars(chart.to_osu().as_bytes()).unwrap_or(0.0)
}

/// Relative strain over time: (window ms, combined values, normalised to the peak).
pub fn strain_curve(osu: &[u8]) -> Option<(f64, Vec<f64>)> {
    let mut map = rosu_pp::Beatmap::from_bytes(osu).ok()?;
    map.check_suspicion().ok()?;
    map.convert_mut(GameMode::Taiko, &rosu_pp::GameMods::from(0u32)).ok()?;
    let s = match rosu_pp::Difficulty::new().strains(&map) {
        rosu_pp::any::Strains::Taiko(s) => s,
        _ => return None,
    };
    let n = s.color.len().min(s.rhythm.len()).min(s.stamina.len());
    let norm = |v: &[f64]| v.iter().cloned().fold(1e-9, f64::max);
    let (a, b, c) = (norm(&s.color), norm(&s.rhythm), norm(&s.stamina));
    let v: Vec<f64> = (0..n).map(|i| s.stamina[i] / c * 0.5 + s.color[i] / a * 0.3 + s.rhythm[i] / b * 0.2).collect();
    Some((rosu_pp::taiko::TaikoStrains::SECTION_LEN, v))
}
