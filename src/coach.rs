//! Turns recorded hits into feedback. Every statement carries its evidence and is only made when
//! the sample supports it; comparisons are made between notes of similar spacing.

use crate::analyze::Level;
use crate::chart::{Chart, Kind};
use crate::db::Db;
use crate::judge::{Judge, Verdict, Zone};
use crate::pattern::{Hand, Subdiv, groups};
use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One judged note together with everything needed to explain it later.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Hit {
    #[serde(rename = "t")]
    pub time: f64,
    #[serde(rename = "k")]
    pub kind: Kind,
    #[serde(rename = "v")]
    pub verdict: Verdict,
    #[serde(rename = "d")]
    pub delta: Option<f64>,
    #[serde(rename = "z")]
    pub zone: Option<Zone>,
    /// Colours of the group this note belongs to, and the note's place in it.
    #[serde(rename = "g")]
    pub group: String,
    #[serde(rename = "p")]
    pub pos: usize,
    #[serde(rename = "s")]
    pub subdiv: Subdiv,
    /// Real-time spacing inside the group, after playback speed. 0 for single notes.
    #[serde(rename = "gg")]
    pub group_gap: f64,
    /// Real time since the previous note.
    #[serde(rename = "pg")]
    pub prev_gap: f64,
    #[serde(rename = "c")]
    pub switched: bool,
    #[serde(rename = "r")]
    pub after_roll: bool,
    /// Notes per second in the surrounding two seconds.
    #[serde(rename = "n")]
    pub nps: f64,
    /// Which session this came from, when several are looked at together.
    #[serde(skip)]
    pub session: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    pub notes: usize,
    pub great: usize,
    pub ok: usize,
    pub wrong: usize,
    pub bad: usize,
    pub missed: usize,
    pub strays: usize,
    pub accuracy: f64,
    pub mean: f64,
    pub sd: f64,
    pub max_combo: usize,
    /// Extra inputs within 35 ms of a counted hit: suspected double or cross-zone triggers.
    pub suspect_double: usize,
}

impl Summary {
    /// Share of notes struck in time and in the right colour, however tightly.
    pub fn hit_rate(&self) -> f64 {
        (self.great + self.ok) as f64 / self.notes.max(1) as f64
    }
}

/// Settings that matter when comparing sessions.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub aids: Vec<String>,
    pub colors: String,
    pub scroll: f64,
    pub looped: bool,
    /// (speed, accuracy) of each completed round.
    #[serde(default)]
    pub passes: Vec<(f64, f64)>,
}

pub fn hits(chart: &Chart, judge: &Judge, speed: f64) -> Vec<Hit> {
    let gs = groups(chart);
    let n = &chart.notes;
    let mut out = Vec::with_capacity(n.len());
    for g in &gs {
        let col = g.colors(n);
        for p in 0..g.len {
            let i = g.start + p;
            let Some(r) = judge.results.get(i).copied().flatten() else { continue };
            let t = n[i].time;
            let prev = if i > 0 { t - n[i - 1].time } else { 1e5 };
            let near = chart.note_range(t - 1000.0 * speed, t + 1000.0 * speed).len();
            out.push(Hit {
                time: t,
                kind: n[i].kind,
                verdict: r.verdict,
                delta: r.delta.map(|d| (d / speed * 10.0).round() / 10.0),
                zone: r.zone,
                group: if g.len <= 12 { col.clone() } else { format!("{}…", &col[..12]) },
                pos: p,
                subdiv: g.subdiv,
                group_gap: (g.gap_ms / speed).round(),
                prev_gap: (prev / speed).round(),
                switched: i > 0 && n[i].kind != n[i - 1].kind,
                after_roll: chart.spans.iter().any(|s| t > s.end && t - s.end < 1200.0),
                nps: near as f64 / 2.0,
                session: 0,
            });
        }
    }
    out.sort_by(|a, b| a.time.total_cmp(&b.time));
    out
}

fn mean_sd(v: &[f64]) -> (f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() as f64 - 1.0).max(1.0);
    (m, var.sqrt())
}

pub fn summarize(h: &[Hit], judge: &Judge) -> Summary {
    let c = |v| h.iter().filter(|x| x.verdict == v).count();
    let d: Vec<f64> = h.iter().filter(|x| x.verdict.good()).filter_map(|x| x.delta).collect();
    let (mean, sd) = mean_sd(&d);
    // Real milliseconds, and only next to a strike that counted: strays near strays prove nothing.
    let counted: Vec<f64> = judge.notes().iter().zip(&judge.results).filter_map(|(n, r)| Some(n.time + r.as_ref()?.delta?)).collect();
    let suspect = judge.strays.iter().filter(|s| counted.iter().any(|t| *t < s.time && (s.time - t) / judge.speed < 35.0)).count();
    Summary {
        notes: h.len(),
        great: c(Verdict::Great),
        ok: c(Verdict::Ok),
        wrong: c(Verdict::WrongColor),
        bad: c(Verdict::BadTiming),
        missed: c(Verdict::Missed),
        strays: judge.strays.len(),
        accuracy: h.iter().map(|x| x.verdict.accuracy()).sum::<f64>() / h.len().max(1) as f64,
        mean,
        sd,
        max_combo: judge.max_combo(),
        suspect_double: suspect,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tone {
    Good,
    Work,
    Info,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Insight {
    pub tone: Tone,
    pub text: String,
    /// Plain-language evidence: counts and averages behind the claim.
    pub evidence: String,
    /// Larger is more worth showing.
    pub weight: f64,
    /// A colour pattern worth drilling because of this, with its real spacing in ms.
    pub drill: Option<(String, Subdiv, f64)>,
}

/// Part of a run of five or more that changes colour on the way.
pub fn long_mixed(x: &Hit) -> bool {
    x.group.len() >= 5 && x.group.contains('D') && x.group.contains('K')
}

fn rate(h: &[&Hit]) -> f64 {
    h.iter().filter(|x| x.verdict.good()).count() as f64 / h.len().max(1) as f64
}

/// Two-proportion z score of success(a) - success(b).
fn z(a: &[&Hit], b: &[&Hit]) -> f64 {
    let (na, nb) = (a.len() as f64, b.len() as f64);
    if na < 1.0 || nb < 1.0 {
        return 0.0;
    }
    let p = (rate(a) * na + rate(b) * nb) / (na + nb);
    let se = (p * (1.0 - p) * (1.0 / na + 1.0 / nb)).sqrt();
    if se < 1e-9 { 0.0 } else { (rate(a) - rate(b)) / se }
}

fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

/// Spacing bucket: notes are only compared with notes that leave the hands similar time.
pub(crate) fn bucket(gap: f64) -> i32 {
    (gap.clamp(40.0, 2000.0).ln() / 1.35f64.ln()).round() as i32
}

/// Success difference between two classes, averaged over matching spacing buckets.
fn matched<'a>(h: &'a [Hit], is_a: impl Fn(&Hit) -> bool, is_b: impl Fn(&Hit) -> bool) -> (Vec<&'a Hit>, Vec<&'a Hit>) {
    let mut by: BTreeMap<i32, (Vec<&Hit>, Vec<&Hit>)> = BTreeMap::new();
    for x in h {
        let e = by.entry(bucket(x.prev_gap)).or_default();
        if is_a(x) {
            e.0.push(x);
        } else if is_b(x) {
            e.1.push(x);
        }
    }
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for (_, (x, y)) in by {
        // Take equal amounts so that one crowded tempo cannot dominate the comparison.
        let k = x.len().min(y.len());
        if k >= 4 {
            let pick = |v: Vec<&'a Hit>| -> Vec<&'a Hit> { (0..k).map(|i| v[i * v.len() / k]).collect() };
            a.extend(pick(x));
            b.extend(pick(y));
        }
    }
    (a, b)
}

pub fn insights(h: &[Hit]) -> Vec<Insight> {
    let mut out: Vec<Insight> = Vec::new();
    if h.len() < 20 {
        return out;
    }
    let mut add = |tone, weight: f64, text: String, evidence: String, drill| out.push(Insight { tone, text, evidence, weight, drill });
    let bad: Vec<&Hit> = h.iter().filter(|x| !x.verdict.good()).collect();
    let acc = 1.0 - bad.len() as f64 / h.len() as f64;

    // What kind of mistake dominates?
    if bad.len() >= 8 {
        let late: Vec<f64> = bad.iter().filter(|x| x.verdict == Verdict::BadTiming).filter_map(|x| x.delta).collect();
        if late.len() >= 8 && late.len() * 5 > h.len() {
            let m = late.iter().sum::<f64>() / late.len() as f64;
            let side = if m > 0.0 { "after" } else { "before" };
            add(
                Tone::Info,
                4.0,
                format!("Many strokes landed well {side} the note, by about {:.0} ms. When it is this regular, the usual cause is sound delay. Run the calibration on the Controller page before trusting anything else here.", m.abs()),
                format!("{} of {} notes", late.len(), h.len()),
                None,
            );
        }
        let missed = bad.iter().filter(|x| x.verdict == Verdict::Missed).count();
        let wrong = bad.iter().filter(|x| x.verdict == Verdict::WrongColor).count();
        let share = |k: usize| k as f64 / bad.len() as f64;
        let ev = format!("{} mistakes: {missed} never struck, {wrong} wrong colour, {} badly timed", bad.len(), bad.len() - missed - wrong);
        if share(missed) > 0.6 {
            add(Tone::Work, 2.6, "Most of your mistakes are notes you never swung at. That points to losing your place or reading late, not to bad timing.".into(), ev, None);
        } else if share(wrong) > 0.5 {
            add(Tone::Work, 2.6, "Most of your mistakes are the right moment on the wrong zone. Your rhythm is fine; the colour is arriving late.".into(), ev, None);
        }
    }

    // Timing bias and steadiness.
    let d: Vec<f64> = h.iter().filter(|x| x.verdict.good()).filter_map(|x| x.delta).collect();
    let (m, sd) = mean_sd(&d);
    if d.len() >= 40 {
        let t = m / (sd / (d.len() as f64).sqrt()).max(0.1);
        if m.abs() > 9.0 && t.abs() > 4.0 {
            let w = if m > 0.0 { "late" } else { "early" };
            add(
                Tone::Info,
                1.2 + m.abs() / 25.0,
                format!("You land {:.0} ms {w} on average. If that stays the same on easy material, run the calibration: it may be your speakers and not you.", m.abs()),
                format!("{} hits, average {m:+.1} ms", d.len()),
                None,
            );
        }
        if sd < 24.0 && acc > 0.85 {
            add(Tone::Good, 1.0, "Your timing is steady.".into(), format!("spread of {sd:.0} ms over {} hits", d.len()), None);
        }
    }

    // Drift inside three-note groups: compare each note with the first of its own group.
    for (name, burst) in [("three-note bursts", true), ("three-note groups at 8th-note speed", false)] {
        // Hits are stored in playing order, so a group is three neighbours. Matching by chart time
        // instead would mix up the rounds of a loop.
        let sel: Vec<&[Hit]> = h
            .windows(3)
            .filter(|w| w[0].group.len() == 3 && w[0].subdiv.is_burst() == burst && (0..3).all(|k| w[k].pos == k && w[k].group == w[0].group && w[k].verdict.good()))
            .collect();
        for p in [1usize, 2] {
            let diffs: Vec<f64> = sel.iter().filter_map(|w| Some(w[p].delta? - w[0].delta?)).collect();
            let (m, sd) = mean_sd(&diffs);
            let t = m / (sd / (diffs.len() as f64).sqrt()).max(0.1);
            if diffs.len() >= 10 && m.abs() > 10.0 && t.abs() > 2.6 {
                let nth = ["", "second", "third"][p];
                let verb = if m < 0.0 { "rush" } else { "drag" };
                add(Tone::Work, 2.2 + m.abs() / 20.0, format!("You {verb} the {nth} note of {name}."), format!("{} groups, {m:+.0} ms relative to the first note", diffs.len()), None);
            }
        }
    }

    // Burst accuracy against single notes.
    let burst: Vec<&Hit> = h.iter().filter(|x| x.group.len() >= 3 && x.subdiv.is_burst()).collect();
    let single: Vec<&Hit> = h.iter().filter(|x| x.group.len() == 1).collect();
    if burst.len() >= 24 && single.len() >= 24 {
        let zz = z(&burst, &single);
        if zz < -2.6 && rate(&single) - rate(&burst) > 0.08 {
            add(Tone::Work, 2.4, "Bursts are where accuracy drops.".into(), format!("{} on burst notes ({}), {} on single notes ({})", pct(rate(&burst)), burst.len(), pct(rate(&single)), single.len()), None);
        } else if rate(&burst) > 0.92 {
            add(Tone::Good, 1.6, "You are holding your bursts together.".into(), format!("{} over {} burst notes", pct(rate(&burst)), burst.len()), None);
        }
    }

    // Colour switches, at matched spacing.
    let (sw, same) = matched(h, |x| x.switched, |x| !x.switched);
    if sw.len() >= 24 {
        let zz = z(&sw, &same);
        if zz < -2.3 && rate(&same) - rate(&sw) > 0.05 {
            add(Tone::Work, 2.0 - zz / 4.0, "Switching between centre and rim costs you accuracy, even at the same speed.".into(), format!("{} after a switch, {} on a repeat ({} notes each, matched spacing)", pct(rate(&sw)), pct(rate(&same)), sw.len()), None);
        }
    }
    let (don, ka) = matched(h, |x| x.kind == Kind::Don, |x| x.kind == Kind::Ka);
    if don.len() >= 24 {
        let zz = z(&don, &ka);
        if zz.abs() > 2.4 && (rate(&don) - rate(&ka)).abs() > 0.05 {
            let (weak, strong) = if zz > 0.0 { ("rim (Ka)", "centre (Don)") } else { ("centre (Don)", "rim (Ka)") };
            add(Tone::Work, 1.8, format!("The {weak} is less reliable for you than the {strong}."), format!("Don {}, Ka {} ({} each, matched spacing)", pct(rate(&don)), pct(rate(&ka)), don.len()), None);
        }
    }

    // Long runs that keep changing colour, against short groups at similar spacing.
    let runs: Vec<&Hit> = h.iter().filter(|x| long_mixed(x)).collect();
    let short: Vec<&Hit> = h.iter().filter(|x| x.group.len() <= 3 && x.prev_gap < 500.0).collect();
    if runs.len() >= 40 && short.len() >= 40 && z(&runs, &short) < -2.6 && rate(&short) - rate(&runs) > 0.08 {
        add(Tone::Work, 2.7, "Longer runs that change colour are where notes go missing. Short groups are holding.".into(), format!("{} in runs of five or more ({}), {} in short groups ({})", pct(rate(&runs)), runs.len(), pct(rate(&short)), short.len()), None);
    }

    // One half of the drum doing nearly everything. This is about the drum: hands are not visible.
    // Habits change, so only the latest few hundred count. Sessions arrive newest first, but the hits
    // inside each run forwards.
    let struck: Vec<&Hit> = h.chunk_by(|a, b| a.session == b.session).flat_map(|c| c.iter().rev()).filter(|x| x.zone.is_some()).take(600).collect();
    if struck.len() >= 200 {
        let right = struck.iter().filter(|x| x.zone.is_some_and(|z| z.side() == Hand::R)).count() as f64 / struck.len() as f64;
        if !(0.2..=0.8).contains(&right) {
            let (busy, idle, share) = if right > 0.5 { ("right", "left", right) } else { ("left", "right", 1.0 - right) };
            add(Tone::Work, 2.4, format!("Nearly all your hits land on the {busy} half of the drum. If your {idle} hand is mostly resting, giving it a turn will make faster runs much easier."), format!("{} of your last {} hits", pct(share), struck.len()), None);
        }
    }

    // Pattern against pattern, at similar tempo. Notes of one group are not independent, so the
    // unit here is the whole group: the share of its notes that were hit.
    let mut pats: BTreeMap<(String, i32), Vec<(f64, &Hit)>> = BTreeMap::new();
    let mut i = 0;
    while i < h.len() {
        let len = h[i].group.len();
        let whole = h[i].pos == 0 && (2..=5).contains(&len) && i + len <= h.len() && (0..len).all(|k| h[i + k].pos == k && h[i + k].group == h[i].group);
        if !whole {
            i += 1;
            continue;
        }
        if h[i].group_gap > 0.0 && h[i].group_gap < 420.0 {
            let ok = h[i..i + len].iter().filter(|x| x.verdict.good()).count() as f64 / len as f64;
            pats.entry((h[i].group.clone(), bucket(h[i].group_gap))).or_default().push((ok, &h[i]));
        }
        i += len;
    }
    let mut worst: Option<(f64, Insight)> = None;
    for ((a, ba), ga) in &pats {
        let rest: Vec<f64> = pats.iter().filter(|((b, bb), _)| b != a && bb == ba && b.len() == a.len()).flat_map(|(_, v)| v.iter().map(|x| x.0)).collect();
        if ga.len() < 6 || rest.len() < 6 {
            continue;
        }
        let own: Vec<f64> = ga.iter().map(|x| x.0).collect();
        let ((ma, sa), (mb, sb)) = (mean_sd(&own), mean_sd(&rest));
        // A floor on the spread keeps small, lucky samples from looking certain.
        let se = (sa.max(0.2).powi(2) / own.len() as f64 + sb.max(0.2).powi(2) / rest.len() as f64).sqrt();
        let t = (ma - mb) / se;
        if t < -2.4 && mb - ma > 0.12 && worst.as_ref().is_none_or(|w| t < w.0) {
            let gap = ga.iter().map(|x| x.1.group_gap).sum::<f64>() / ga.len() as f64;
            let early = ga.len() < 15;
            let ins = Insight {
                tone: Tone::Work,
                text: format!("{}{a} gives you more trouble than other {}-note groups at the same speed.", if early { "Early sign: " } else { "" }, a.len()),
                evidence: format!("{} of its notes hit over {} groups, {} on {} other groups, about {gap:.0} ms apart{}", pct(ma), ga.len(), pct(mb), rest.len(), if early { ". Small sample; a short drill will settle it" } else { "" }),
                weight: if early { 1.9 } else { 2.8 },
                drill: Some((a.clone(), ga[0].1.subdiv, gap)),
            };
            worst = Some((t, ins));
        }
    }

    // Recovery: after a mistake, how many notes until three clean ones in a row?
    // Counted inside each session: nobody recovers in a song they played yesterday.
    let mut costs = Vec::new();
    for h in h.chunk_by(|a, b| a.session == b.session) {
        let mut i = 0;
        while i < h.len() {
            if h[i].verdict.good() {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while j + 2 < h.len() && !(h[j].verdict.good() && h[j + 1].verdict.good() && h[j + 2].verdict.good()) {
                j += 1;
            }
            if j + 2 >= h.len() {
                break;
            }
            costs.push((j - i - 1) as f64);
            i = j;
        }
    }
    if costs.len() >= 6 {
        let (m, _) = mean_sd(&costs);
        let long = costs.iter().filter(|c| **c >= 4.0).count();
        if m < 0.8 {
            add(Tone::Good, 1.7, "You recover quickly: one mistake rarely turns into two.".into(), format!("{} slips, {m:.1} further notes lost on average", costs.len()), None);
        } else if long * 4 >= costs.len() {
            add(Tone::Work, 2.3, "One mistake tends to pull others with it. Practise letting go: skip to the next clear beat instead of chasing the lost note.".into(), format!("{long} of {} slips cost four or more further notes", costs.len()), None);
        }
    }

    // Re-entry after rolls.
    let ar: Vec<&Hit> = h.iter().filter(|x| x.after_roll).collect();
    let nar: Vec<&Hit> = h.iter().filter(|x| !x.after_roll).collect();
    if ar.len() >= 15 && z(&ar, &nar) < -2.6 {
        add(Tone::Work, 2.1, "Notes right after a drumroll are getting lost. End the roll early and be ready for the next beat.".into(), format!("{} within 1.2 s of a roll ({} notes), {} elsewhere", pct(rate(&ar)), ar.len(), pct(rate(&nar))), None);
    }

    // Density.
    let (mut lo, mut hi): (Vec<&Hit>, Vec<&Hit>) = (vec![], vec![]);
    let mut dens: Vec<f64> = h.iter().map(|x| x.nps).collect();
    dens.sort_by(f64::total_cmp);
    let cut = dens[dens.len() * 2 / 3];
    if cut > dens[dens.len() / 4] * 1.3 {
        h.iter().for_each(|x| if x.nps > cut { hi.push(x) } else { lo.push(x) });
        if hi.len() >= 20 && z(&hi, &lo) < -2.6 && rate(&lo) - rate(&hi) > 0.07 {
            add(Tone::Work, 2.0, format!("Accuracy falls once it gets busier than about {cut:.1} notes per second."), format!("{} in busy parts ({}), {} elsewhere", pct(rate(&hi)), hi.len(), pct(rate(&lo))), None);
        }
    }
    out.extend(worst.map(|w| w.1));
    out.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    out
}

pub struct NewSession<'a> {
    pub chart_key: &'a str,
    pub title: &'a str,
    pub activity: &'a str,
    pub speed: f64,
    pub config: Config,
    pub summary: Summary,
    pub stars: f64,
    pub started: i64,
    pub hits: &'a [Hit],
    /// Autoplay or scripted input: kept out of every statistic.
    pub simulated: bool,
}

pub fn save(db: &mut Db, s: &NewSession) -> Result<i64> {
    let tx = db.conn.transaction()?;
    tx.execute(
        "INSERT INTO sessions(started,chart_key,title,activity,speed,config,summary,stars,simulated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![s.started, s.chart_key, s.title, s.activity, s.speed, serde_json::to_string(&s.config)?, serde_json::to_string(&s.summary)?, s.stars, s.simulated],
    )?;
    let id = tx.last_insert_rowid();
    {
        let mut q = tx.prepare("INSERT INTO hits(session_id,idx,data) VALUES(?1,?2,?3)")?;
        for (i, h) in s.hits.iter().enumerate() {
            q.execute(params![id, i as i64, serde_json::to_string(h)?])?;
        }
    }
    tx.commit()?;
    Ok(id)
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: i64,
    pub started: i64,
    pub chart_key: String,
    pub title: String,
    pub activity: String,
    pub speed: f64,
    pub config: Config,
    pub summary: Summary,
    pub stars: f64,
}

impl Session {
    /// A play that can pass an exercise: the whole chart, as written, at full speed.
    pub fn counts(&self) -> bool {
        self.speed > 0.95 && !self.config.looped && self.config.colors.is_empty()
    }
}

/// Whether the osu! plays on this computer are this player's. Kept apart from the settings because
/// queries read it too. Turning it off hides plays already imported; nothing is deleted.
pub const OSU_PLAYS: &str = "osu_plays";

/// SQL condition on `sessions`: played by this person, for real.
pub const OWN: &str = "simulated=0 AND (activity<>'osu! play' OR COALESCE((SELECT value FROM kv WHERE key='osu_plays'),'true')='true')";

pub fn sessions(db: &Db, limit: usize) -> Result<Vec<Session>> {
    query(db, "1", &[&(limit as i64)])
}

/// Plays that say something about the working level, however many drills lie between them.
pub fn rated(db: &Db, limit: usize) -> Result<Vec<Session>> {
    query(db, "stars>0.3 AND speed>0.95", &[&(limit as i64)])
}

/// The latest whole assessment, however long ago.
pub fn last_assessment(db: &Db) -> Result<Option<Session>> {
    Ok(query(db, "activity='Assessment'", &[&1i64])?.pop())
}

/// Every play of one chart, however long ago.
pub fn sessions_of(db: &Db, chart_key: &str) -> Result<Vec<Session>> {
    query(db, "chart_key=?2", &[&-1i64, &chart_key])
}

fn query(db: &Db, filter: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Session>> {
    let mut q = db.conn.prepare(&format!(
        "SELECT id,started,chart_key,title,activity,speed,config,summary,stars FROM sessions WHERE {OWN} AND {filter} ORDER BY started DESC, id DESC LIMIT ?1",
    ))?;
    let v = q.query_map(args, |r| {
        Ok(Session {
            id: r.get(0)?,
            started: r.get(1)?,
            chart_key: r.get(2)?,
            title: r.get(3)?,
            activity: r.get(4)?,
            speed: r.get(5)?,
            config: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
            summary: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
            stars: r.get(8)?,
        })
    })?;
    Ok(v.collect::<rusqlite::Result<_>>()?)
}

pub fn session_hits(db: &Db, id: i64) -> Result<Vec<Hit>> {
    let mut q = db.conn.prepare("SELECT data FROM hits WHERE session_id=?1 ORDER BY idx")?;
    let v = q.query_map([id], |r| r.get::<_, String>(0))?;
    Ok(v.filter_map(|s| s.ok().and_then(|s| serde_json::from_str(&s).ok())).collect())
}

/// Hits from the most recent sessions, for trends across plays.
pub fn recent_hits(db: &Db, sessions_back: usize) -> Result<Vec<Hit>> {
    let mut all = Vec::new();
    for s in sessions(db, sessions_back)? {
        all.extend(session_hits(db, s.id)?.into_iter().map(|h| Hit { session: s.id, ..h }));
    }
    Ok(all)
}

/// Import local osu!lazer taiko plays once. Returns how many were new.
pub fn import_replays(db: &mut Db, lazer_root: &std::path::Path) -> Result<usize> {
    if db.get(OSU_PLAYS) == Some(false) {
        return Ok(0);
    }
    let ix = crate::library::lazer_index(lazer_root)?;
    let mut new = 0;
    for s in ix.scores.iter().filter(|s| s.ruleset == "taiko") {
        let key = format!("replay:{}", s.replay_hash);
        if db.get::<bool>(&key).unwrap_or(false) {
            continue;
        }
        let r: Result<()> = (|| {
            let read = |h: &str| -> Result<Vec<u8>> {
                Ok(std::fs::read(crate::library::lazer_file(lazer_root, h).ok_or_else(|| anyhow::anyhow!("bad hash"))?)?)
            };
            let rep = crate::osr::parse(&read(&s.replay_hash)?)?;
            // Speed-changing mods would need rescaled times; skip rather than misreport.
            anyhow::ensure!(s.mods.is_empty() || s.mods == "[]", "played with mods");
            let bytes = read(&s.osu_hash)?;
            let chart = Chart::parse(&bytes)?;
            // For converted charts lazer stores the osu!standard rating, which says nothing here.
            let native = ix.stars.get(&s.osu_hash).copied().filter(|v| chart.mode == 1 && *v > 0.0);
            let stars = native.map(Ok).unwrap_or_else(|| crate::difficulty::stars(&bytes))?;
            let mut j = Judge::new(chart.notes.clone(), crate::judge::Windows::from_od(chart.od), crate::judge::Matching::Nearest);
            j.spans = chart.spans.iter().map(|s| (s.start, s.end)).collect();
            rep.presses.iter().for_each(|p| {
                j.press(*p);
            });
            j.finish();
            let h = hits(&chart, &j, 1.0);
            let mut sum = summarize(&h, &j);
            sum.suspect_double = 0; // drumroll mashing makes this meaningless for full plays
            save(db, &NewSession {
                chart_key: &format!("lazer:{}", s.osu_hash),
                title: &format!("{} [{}]", chart.meta.display_title(), chart.meta.version),
                activity: "osu! play",
                speed: 1.0,
                config: Config { scroll: 1.0, ..Default::default() },
                summary: sum,
                stars,
                started: rep.ticks / 10_000_000 - 62_135_596_800,
                hits: &h,
                simulated: false,
            })?;
            Ok(())
        })();
        if r.is_ok() {
            new += 1;
        }
        db.set(&key, &true)?;
    }
    Ok(new)
}

/// Working level after each rated full play, oldest first: (rating this play points to, level).
///
/// Measured halfway between accuracy and notes hit: loose timing should cost something, but not hide
/// that the chart was read correctly. 90% on a chart means its rating is the level. A clean run on something easy only proves a floor,
/// and a rough run on something hard only a ceiling, so neither may pull the level the wrong way.
pub fn level_history<'a>(newest_first: &'a [Session]) -> Vec<(f64, f64, &'a Session)> {
    let mut lv = Level::default().stars;
    let mut out = Vec::new();
    for s in newest_first.iter().rev().filter(|s| s.stars > 0.3 && s.speed > 0.95 && s.summary.notes >= 40 && !s.config.looped) {
        let a = (s.summary.accuracy + s.summary.hit_rate()) / 2.0;
        let points_to = s.stars + ((a - 0.9) * 3.0).clamp(-0.9, 0.35);
        let floor_only = a >= 0.9 && points_to < lv;
        let ceiling_only = a < 0.75 && points_to > lv;
        if !floor_only && !ceiling_only {
            lv += (points_to - lv) * 0.3;
        }
        out.push((points_to, lv, s));
    }
    out
}

/// The level in the range that songs and exercises are chosen from.
pub fn shown(level: f64) -> f64 {
    level.clamp(0.8, 6.0)
}

pub fn estimate_level(db: &Db) -> Level {
    let mut lv = Level::default();
    let ss = rated(db, 60).unwrap_or_default();
    if let Some(h) = level_history(&ss).last() {
        lv.stars = shown(h.1);
    }
    lv.nps = 1.3 + (lv.stars - 1.0).max(0.0) * 1.45;
    if let Ok(h) = recent_hits(db, 25) {
        for len in 3..=7 {
            let b: Vec<&Hit> = h.iter().filter(|x| x.group.len() == len && x.subdiv.is_burst()).collect();
            if b.len() >= len * 6 && rate(&b) >= 0.88 {
                lv.burst = len;
                let mut g: Vec<f64> = b.iter().map(|x| x.group_gap).collect();
                g.sort_by(f64::total_cmp);
                lv.burst_ms = g[g.len() / 4].min(lv.burst_ms);
            }
        }
    }
    lv
}

/// What to do next, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Assessment,
    MakeBatch,
    Training(String),
    Pattern { colors: String, subdiv: Subdiv, bpm: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub title: String,
    pub why: String,
    pub action: Action,
}

pub fn advise(db: &Db) -> Advice {
    let ss = sessions(db, 60).unwrap_or_default();
    if db.get::<bool>("assessment_done") != Some(true) && db.get::<bool>("assessment_skipped") != Some(true) {
        return Advice {
            title: "Take the short assessment".into(),
            why: "Two and a half minutes, no score. It separates reading, colour choice and stroke speed so practice starts in the right place.".into(),
            action: Action::Assessment,
        };
    }
    let batch = crate::training::list(db).unwrap_or_default();
    if batch.is_empty() {
        return Advice { title: "Build your practice set".into(), why: "Up to six charts made from songs you already have.".into(), action: Action::MakeBatch };
    }
    // A pattern the evidence singles out, unless it was just drilled.
    let h = recent_hits(db, 8).unwrap_or_default();
    let last = ss.first().map(|s| s.activity.clone()).unwrap_or_default();
    if last != "Pattern drill" {
        if let Some((i, d)) = insights(&h).into_iter().find_map(|i| i.drill.clone().map(|d| (i, d))) {
            let bpm = 60000.0 * d.1.beats() / d.2;
            return Advice {
                title: format!("Drill {}", d.0),
                why: format!("{} ({})", i.text, i.evidence),
                action: Action::Pattern { colors: d.0, subdiv: d.1, bpm: (bpm * 0.8).clamp(50.0, 180.0).round() },
            };
        }
    }
    // Otherwise the first exercise not yet passed.
    for t in &batch {
        let best = crate::training::best(db, t);
        let mark = crate::training::pass_mark(t.slot);
        if best < mark {
            let why = if best == 0.0 {
                format!("Next step in your set: {}.", t.info.focus.to_lowercase())
            } else {
                let what = if crate::training::passes_on_hits(t.slot) { "of the notes hit" } else { "accuracy" };
                format!("Your best is {} {what}; {} moves you on. Slowing the hard section down is allowed.", pct(best), pct(mark))
            };
            return Advice { title: format!("Exercise {:02}: {}", t.slot, t.info.focus), why, action: Action::Training(t.key.clone()) };
        }
    }
    Advice { title: "Make a fresh set, one step up".into(), why: "You have passed every exercise in this one.".into(), action: Action::MakeBatch }
}

/// Side of the drum used to start each group, against the hand an exercise asked for.
/// Only meaningful for exercises that prescribe the lead hand.
pub fn lead_followed(h: &[Hit], lead: Hand) -> Option<f64> {
    let first: Vec<&Hit> = h.iter().filter(|x| x.pos == 0 && x.zone.is_some()).collect();
    (first.len() >= 3).then(|| first.iter().filter(|x| x.zone.unwrap().side() == lead).count() as f64 / first.len() as f64)
}
