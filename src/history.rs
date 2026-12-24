//! The long view: every session ever played, and one stretch of time against another.
//!
//! Material gets harder as people get better, so raw averages hide progress. Notes are therefore only
//! compared with notes that left the hands similar time and asked for the same kind of colour change.
//! Hits are measured the same way whatever the chart's own windows were.

use crate::coach::{self, Hit, Session};
use crate::db::Db;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};

const DAY: i64 = 86_400;
/// Shortest history that can be split into then and now.
pub const MIN_SPAN: i64 = 7 * DAY;
const WINDOW: i64 = 30 * DAY;
/// With less than this, "the month before" and "the start" are nearly the same days.
const TWO_VIEWS: i64 = 75 * DAY;
/// One yardstick for all charts, in ms.
const REACH: f64 = 80.0;
/// Notes of one song resemble each other, so they count for less than independent ones.
const CLUSTER: f64 = 3.0;
const HELD: f64 = 0.85;
const MIN_GROUPS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Cell {
    notes: f64,
    hit: f64,
    wrong: f64,
    /// Squared distance from the session's own average, so that a new audio offset is not progress.
    sq: f64,
}

/// A colour-changing group as it was played: notes per second, length, notes hit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Group {
    rate: f64,
    len: usize,
    good: usize,
}

/// What is kept of a session in memory. Years of single hits would be slow to go through again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Digest {
    pub notes: usize,
    pub seconds: f64,
    cells: BTreeMap<(i32, bool), Cell>,
    groups: Vec<Group>,
}

/// A song or exercise from beginning to end, as written.
fn whole_song(s: &Session) -> bool {
    s.stars > 0.3 && s.counts() && s.summary.notes >= 40
}

impl Digest {
    pub fn of(s: &Session, h: &[Hit]) -> Digest {
        let mut d = Digest { notes: h.len(), seconds: h.iter().map(|x| x.prev_gap.clamp(0.0, 3000.0)).sum::<f64>() / 1000.0, ..Default::default() };
        let hit = |x: &Hit| x.verdict.good() && x.delta.is_some_and(|d| d.abs() <= REACH);
        if whole_song(s) {
            let t: Vec<f64> = h.iter().filter(|x| hit(x)).filter_map(|x| x.delta).collect();
            let mean = t.iter().sum::<f64>() / t.len().max(1) as f64;
            for x in h {
                let c = d.cells.entry((coach::bucket(x.prev_gap), x.switched)).or_default();
                c.notes += 1.0;
                if hit(x) {
                    c.hit += 1.0;
                    c.sq += (x.delta.unwrap_or(mean) - mean).powi(2);
                } else if x.verdict == crate::judge::Verdict::WrongColor {
                    c.wrong += 1.0;
                }
            }
        }
        for g in h.chunk_by(|_, b| b.pos != 0) {
            let mixed = g[0].group.contains('D') && g[0].group.contains('K');
            if g[0].pos == 0 && g.len() >= 3 && mixed && g[0].group_gap > 0.0 {
                d.groups.push(Group { rate: 1000.0 / g[0].group_gap, len: g.len(), good: g.iter().filter(|x| x.verdict.good()).count() });
            }
        }
        d
    }
}

/// The player's local calendar day of each session, as YYYY-MM-DD.
pub fn days(db: &Db) -> Result<HashMap<i64, String>> {
    let mut q = db.conn.prepare("SELECT id, strftime('%Y-%m-%d', started, 'unixepoch', 'localtime') FROM sessions")?;
    Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn parts(day: &str) -> (&str, &'static str, &str) {
    let mut p = day.split('-');
    let (y, m, d) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
    (y, m.parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1))).copied().unwrap_or(""), d.trim_start_matches('0'))
}

/// "21 December", with the year when it is not the one of `today`.
pub fn date(day: &str, today: &str) -> String {
    let (y, m, d) = parts(day);
    if y == parts(today).0 { format!("{d} {m}") } else { format!("{d} {m} {y}") }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Against {
    #[default]
    Start,
    MonthBefore,
}

/// Two stretches of equal length, the later one ending with the last session and not today: after a
/// break the comparison should still be there. None while there is less than a week to look at.
pub fn periods(first: i64, last: i64, a: Against) -> Option<((i64, i64), (i64, i64))> {
    let span = last - first;
    if span < MIN_SPAN {
        return None;
    }
    let w = WINDOW.min(span / 2);
    let now = (last + 1 - w, last + 1);
    Some((if a == Against::Start { (first, first + w) } else { (now.0 - w, now.0) }, now))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trend {
    Better,
    Same,
    Worse,
    /// Not enough to go on; the note says what is missing.
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub what: &'static str,
    pub then: String,
    pub now: String,
    pub trend: Trend,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Month {
    pub name: String,
    pub days: usize,
    pub minutes: f64,
    pub notes: usize,
    /// Working level after its last rated song.
    pub level: Option<f64>,
}

/// One chart played on different days.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    pub key: String,
    pub title: String,
    pub plays: usize,
    pub first: (String, f64),
    pub last: (String, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub at: i64,
    /// What this play points to, and the level after it.
    pub play: f64,
    pub level: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub since: String,
    pub days: usize,
    pub minutes: f64,
    pub notes: usize,
    pub line: Vec<Point>,
    /// Newest first.
    pub months: Vec<Month>,
    /// Start of every month on the line, for its axis.
    pub ticks: Vec<(i64, String)>,
    pub changes: Vec<Change>,
    pub then: String,
    pub now: String,
    pub two_views: bool,
    pub again: Vec<Again>,
}

/// Share of something, compared cell by cell: (then, now, notes on each side, z of now minus then).
fn share(a: &BTreeMap<(i32, bool), Cell>, b: &BTreeMap<(i32, bool), Cell>, f: impl Fn(&Cell) -> (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let (mut w, mut x, mut y, mut var) = (0.0, 0.0, 0.0, 0.0);
    for (k, ca) in a {
        let Some(cb) = b.get(k) else { continue };
        let ((ka, na), (kb, nb)) = (f(ca), f(cb));
        let n = na.min(nb);
        if n >= 10.0 {
            let p = (ka + kb) / (na + nb);
            w += n;
            x += n * ka / na;
            y += n * kb / nb;
            var += n * n * p * (1.0 - p) * (1.0 / na + 1.0 / nb) * CLUSTER;
        }
    }
    (w >= 150.0).then(|| (x / w, y / w, w, (y - x) / var.sqrt().max(1e-9)))
}

/// The same for the spread of the timing, in ms.
fn spread(a: &BTreeMap<(i32, bool), Cell>, b: &BTreeMap<(i32, bool), Cell>) -> Option<(f64, f64, f64, f64)> {
    let (mut w, mut x, mut y) = (0.0, 0.0, 0.0);
    for (k, ca) in a {
        let Some(cb) = b.get(k) else { continue };
        let n = ca.hit.min(cb.hit);
        if n >= 10.0 {
            w += n;
            x += n * ca.sq / ca.hit;
            y += n * cb.sq / cb.hit;
        }
    }
    let (x, y) = ((x / w).sqrt(), (y / w).sqrt());
    (w >= 150.0).then(|| (x, y, w, (y - x) / ((x * x + y * y) / (2.0 * w) * CLUSTER).sqrt().max(1e-9)))
}

/// Fastest speed at which groups held together, in notes per second.
fn fastest(g: &[Group]) -> Option<f64> {
    let mut v: Vec<&Group> = g.iter().collect();
    v.sort_by(|a, b| a.rate.total_cmp(&b.rate));
    // Running totals, so that every starting speed can be tried without adding up again.
    let mut sum = vec![(0usize, 0usize, 0.0)];
    for x in &v {
        let l = sum[sum.len() - 1];
        sum.push((l.0 + x.len, l.1 + x.good, l.2 + x.rate));
    }
    (0..v.len()).rev().find_map(|i| {
        let j = v.partition_point(|x| x.rate < v[i].rate * 1.15);
        let (n, k) = (sum[j].0 - sum[i].0, sum[j].1 - sum[i].1);
        (j - i >= MIN_GROUPS && k as f64 >= HELD * n as f64).then(|| (sum[j].2 - sum[i].2) / (j - i) as f64)
    })
}

/// Whether some speed up to `top` came up often enough for its result to mean something.
fn tried(g: &[Group], top: f64) -> bool {
    let mut v: Vec<f64> = g.iter().map(|x| x.rate).filter(|r| *r <= top).collect();
    v.sort_by(f64::total_cmp);
    v.windows(MIN_GROUPS).any(|w| w[MIN_GROUPS - 1] < w[0] * 1.15)
}

pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    s.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(",")
}

fn speed(what: &'static str, a: &[Group], b: &[Group]) -> Change {
    let (x, y) = (fastest(a), fastest(b));
    let show = |v: Option<f64>| v.map(|v| format!("{v:.1}/s")).unwrap_or("–".into());
    let (trend, note) = match (x, y) {
        (Some(x), Some(y)) if y >= x * 1.08 => (Trend::Better, "notes per second, 85% of them hit".to_string()),
        (Some(x), y) if y.is_none_or(|y| y <= x * 0.93) => {
            // Slower is only a finding if the old speed was tried again.
            let tried: Vec<&Group> = b.iter().filter(|g| g.rate >= x * 0.93).collect();
            if tried.len() >= MIN_GROUPS { (Trend::Worse, format!("{} groups at the old speed or faster did not hold", tried.len())) } else { (Trend::Open, "The old speed has hardly come up lately.".into()) }
        }
        (Some(_), Some(_)) => (Trend::Same, "notes per second, 85% of them hit".into()),
        (None, Some(y)) if tried(a, y * 1.05) => (Trend::Better, "notes per second. Back then none held together, even slower.".into()),
        (None, Some(_)) => (Trend::Open, "These hardly came up back then.".into()),
        _ => (Trend::Open, "Needs eight groups at one speed with 85% of the notes hit.".into()),
    };
    Change { what, then: show(x), now: show(y), trend, note }
}

fn judged(what: &'static str, r: Option<(f64, f64, f64, f64)>, least: f64, up_is_good: bool, show: impl Fn(f64) -> String) -> Change {
    let Some((a, b, n, z)) = r else {
        return Change { what, then: "–".into(), now: "–".into(), trend: Trend::Open, note: "Not enough similar notes on both sides yet.".into() };
    };
    let trend = if z.abs() < 2.6 || (b - a).abs() < least {
        Trend::Same
    } else if (b > a) == up_is_good {
        Trend::Better
    } else {
        Trend::Worse
    };
    Change { what, then: show(a), now: show(b), trend, note: format!("{} similar notes on each side", thousands(n as usize)) }
}

impl View {
    /// `sessions` newest first, all of them; `digests` by session id.
    pub fn new(sessions: &[Session], days: &HashMap<i64, String>, digests: &HashMap<i64, Digest>, a: Against) -> View {
        let (Some(newest), Some(oldest)) = (sessions.first(), sessions.last()) else { return View::default() };
        let none = Digest::default();
        let digest = |s: &Session| digests.get(&s.id).unwrap_or(&none);
        let day = |s: &Session| days.get(&s.id).map(String::as_str).unwrap_or("");
        let today = day(newest);
        let mut v = View { since: date(day(oldest), today), two_views: newest.started - oldest.started >= TWO_VIEWS, ..Default::default() };

        let history = coach::level_history(sessions);
        v.line = history
            .iter()
            .map(|(play, level, s)| Point { at: s.started, play: *play, level: coach::shown(*level), text: format!("{}\n{}, ★{:.2} at {:.0}%", s.title, date(day(s), today), s.stars, s.summary.accuracy * 100.0) })
            .collect();
        let levels: HashMap<i64, f64> = history.iter().map(|h| (h.2.id, coach::shown(h.1))).collect();
        let level_at = |t: i64| v.line.iter().take_while(|p| p.at < t).last().map(|p| p.level);

        let mut last_day = "";
        for s in sessions.iter().rev() {
            let (y, m, _) = parts(day(s));
            let name = format!("{m} {y}");
            if v.months.last().is_none_or(|x| x.name != name) {
                if !v.line.is_empty() && s.started > v.line[0].at {
                    v.ticks.push((s.started, m.get(..3).unwrap_or("").to_string()));
                }
                v.months.push(Month { name, days: 0, minutes: 0.0, notes: 0, level: None });
            }
            let k = v.months.last_mut().unwrap();
            let d = digest(s);
            let fresh = day(s) != last_day;
            last_day = day(s);
            (k.days, k.minutes, k.notes) = (k.days + fresh as usize, k.minutes + d.seconds / 60.0, k.notes + d.notes);
            k.level = levels.get(&s.id).copied().or(k.level);
        }
        v.days = v.months.iter().map(|m| m.days).sum();
        v.minutes = v.months.iter().map(|m| m.minutes).sum();
        v.notes = v.months.iter().map(|m| m.notes).sum();
        v.months.reverse();

        let mut songs: Vec<Again> = Vec::new();
        let mut at: HashMap<&str, usize> = HashMap::new();
        for s in sessions.iter().filter(|s| whole_song(s)) {
            let here = (day(s).to_string(), s.summary.accuracy);
            let i = *at.entry(&s.chart_key).or_insert_with(|| {
                songs.push(Again { key: s.chart_key.clone(), title: s.title.clone(), plays: 0, first: here.clone(), last: here.clone() });
                songs.len() - 1
            });
            (songs[i].plays, songs[i].first) = (songs[i].plays + 1, here);
        }
        songs.retain(|s| s.first.0 != s.last.0);
        songs.iter_mut().for_each(|s| (s.first.0, s.last.0) = (date(&s.first.0, today), date(&s.last.0, today)));
        v.again = songs;

        let Some((then, now)) = periods(oldest.started, newest.started, a) else { return v };
        let within = |p: (i64, i64)| -> Vec<&Session> { sessions.iter().filter(|s| (p.0..p.1).contains(&s.started)).collect() };
        let (sa, sb) = (within(then), within(now));
        let label = |s: &[&Session]| match (s.last(), s.first()) {
            (Some(x), Some(y)) if day(x) != day(y) => format!("{} to {}", date(day(x), today), date(day(y), today)),
            (Some(x), _) => date(day(x), today),
            _ => String::new(),
        };
        (v.then, v.now) = (label(&sa), label(&sb));
        if sa.is_empty() {
            return v;
        }
        let cells = |s: &[&Session]| {
            // Three songs, so that one good or bad evening is not a trend.
            let songs = s.iter().filter(|s| whole_song(s)).count();
            let mut m: BTreeMap<(i32, bool), Cell> = BTreeMap::new();
            for (k, c) in s.iter().filter(|_| songs >= 3).flat_map(|s| &digest(s).cells) {
                let e = m.entry(*k).or_default();
                *e = Cell { notes: e.notes + c.notes, hit: e.hit + c.hit, wrong: e.wrong + c.wrong, sq: e.sq + c.sq };
            }
            m
        };
        let groups = |s: &[&Session], long: bool| -> Vec<Group> { s.iter().flat_map(|s| &digest(s).groups).filter(|g| (g.len >= 5) == long).copied().collect() };
        let (ca, cb) = (cells(&sa), cells(&sb));

        // The level begins as a guess and needs a few songs before it means anything.
        let settled = v.line.iter().filter(|p| p.at < then.1).count() >= 5;
        let fresh = v.line.iter().any(|p| p.at >= now.0);
        let level = match (level_at(then.1), level_at(now.1)) {
            (Some(a), Some(b)) if settled && fresh => {
                let trend = if (b - a).abs() < 0.1 { Trend::Same } else if b > a { Trend::Better } else { Trend::Worse };
                Change { what: "Working level", then: format!("{a:.1}★"), now: format!("{b:.1}★"), trend, note: "from whole songs at full speed".into() }
            }
            _ => Change { what: "Working level", then: "–".into(), now: "–".into(), trend: Trend::Open, note: "Needs five whole songs back then and one lately.".into() },
        };
        let pct = |x: f64| format!("{:.0}%", x * 100.0);
        v.changes = vec![
            level,
            judged("Notes hit", share(&ca, &cb, |c| (c.hit, c.notes)), 0.03, true, pct),
            judged("Don and Ka mixed up", share(&ca, &cb, |c| (c.wrong, c.hit + c.wrong)), 0.02, false, pct),
            judged("Timing spread", spread(&ca, &cb), 3.0, false, |x| format!("{x:.0} ms")),
            speed("Fastest groups of 3 or 4", &groups(&sa, false), &groups(&sb, false)),
            speed("Fastest runs of 5 or more", &groups(&sa, true), &groups(&sb, true)),
        ];
        v
    }

    /// What Wanko has to say about it. Praise needs a finding behind it.
    pub fn remark(&self) -> (&'static str, String) {
        if self.changes.is_empty() {
            let line = if self.now.is_empty() { "This is where it starts. In a week there will be something to compare it with." } else { "Nothing to compare with in that month. The other view has something." };
            return ("neutral", line.into());
        }
        let line = |c: &Change| match c.what {
            "Working level" => "Old you would find these songs scary.",
            "Notes hit" => "Old you says hi. Old you missed more.",
            "Don and Ka mixed up" => "Old you mixed up more colours. I remember.",
            "Timing spread" => "You wobble less than you used to. I don't.",
            _ => "Your hands got faster. I had to wag to keep up.",
        };
        match self.changes.iter().find(|c| c.trend == Trend::Better) {
            Some(c) => ("proud", line(c).into()),
            None if self.changes.iter().any(|c| c.trend == Trend::Worse) => ("encouraging", "Some of this got rusty. Rust comes off.".into()),
            None if self.changes.iter().all(|c| c.trend == Trend::Open) => ("neutral", "I need a few more songs before I can say anything about this.".into()),
            None => ("content", "Much the same as then. That happens for weeks, and then it doesn't.".into()),
        }
    }
}
