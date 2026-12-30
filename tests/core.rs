//! Behavioural tests on synthetic charts. No personal files are needed or committed.

use taikowanko::analyze::{Level, hard_spots, stats};
use taikowanko::chart::{Chart, Kind, Note, SpanKind};
use taikowanko::coach::{self, Hit, NewSession};
use taikowanko::db::Db;
use taikowanko::difficulty;
use taikowanko::drill::{assessment, bars_to_notes, drill_chart, pattern_drill};
use taikowanko::judge::{Judge, Matching, Outcome, Press, Verdict, Windows, Zone};
use taikowanko::library::{self, Progress, Ref, Source, SourceKind};
use taikowanko::pattern::{Hand, Sticking, Subdiv, groups, sticking};
use taikowanko::simplify::{Colors, Recipe, Rhythm, recolor, simplify};
use taikowanko::training::validate;

fn osu(timing: &str, objects: &str) -> String {
    format!(
        "osu file format v14\n\n[General]\nAudioFilename: a b.mp3\nMode: 1\n\n[Metadata]\nTitle:Test\nTitleUnicode:テスト: 夜\nArtist:Someone\nCreator:Mapper\nVersion:Oni\n\n\
         [Difficulty]\nHPDrainRate:5\nCircleSize:5\nOverallDifficulty:4\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[Events]\n0,0,\"bg.jpg\",0,0\n\n[TimingPoints]\n{timing}\n\n[HitObjects]\n{objects}\n"
    )
}

/// A busy chart: 16th bursts, colour changes and 8ths over 32 bars at 120 BPM.
fn busy() -> Chart {
    let bars = ["D-K-DDK-K-D-KKD-", "D-DKDDK-D-K-D---", "DDKDK---K-K-DDD-", "D-K-D-KKDKD-D---"];
    let t: Vec<&str> = bars.iter().copied().cycle().take(32).collect();
    drill_chart("busy", 120.0, bars_to_notes(&t, 120.0, 0.0))
}

// ---- parsing ---------------------------------------------------------------------------------

#[test]
fn parses_objects_metadata_and_events() {
    let c = Chart::parse(osu("0,500,4,1,0,70,1,0", "256,192,0,1,0\n256,192,500,1,8\n256,192,1000,1,4\n256,192,1500,1,14,0:0:0:0:\n100,100,2000,2,0,L|240:100,2,140\n256,192,4000,12,0,5000").as_bytes()).unwrap();
    let k: Vec<(f64, Kind, bool)> = c.notes.iter().map(|n| (n.time, n.kind, n.big)).collect();
    assert_eq!(k, [(0.0, Kind::Don, false), (500.0, Kind::Ka, false), (1000.0, Kind::Don, true), (1500.0, Kind::Ka, true)]);
    assert_eq!(c.meta.title_unicode, "テスト: 夜");
    assert_eq!((c.meta.audio.as_str(), c.meta.background.as_str()), ("a b.mp3", "bg.jpg"));
    // 140 px at 140 px per 500 ms, there and back.
    assert!((c.spans[0].end - 3000.0).abs() < 0.01);
    assert!(matches!(c.spans[1].kind, SpanKind::Swell { hits } if hits > 1));
}

#[test]
fn bpm_changes_and_inherited_points() {
    let t = "0,500,4,1,0,70,1,0\n2000,-50,4,1,0,70,0,1\n4000,300,3,1,0,70,1,0\n5000,-200,3,1,0,70,0,0";
    let c = Chart::parse(osu(t, "256,192,0,1,0\n256,192,9000,1,0").as_bytes()).unwrap();
    assert_eq!(c.timing.len(), 2);
    assert_eq!((c.timing_at(3999.0).bpm(), c.timing_at(4000.0).bpm()), (120.0, 200.0));
    assert_eq!((c.sv_at(0.0), c.sv_at(2500.0), c.sv_at(4500.0), c.sv_at(5000.0)), (1.0, 2.0, 1.0, 0.5));
    assert!(c.kiai_at(2500.0) && !c.kiai_at(4500.0));
    assert_eq!(c.measure_at(4950.0), (4900.0, 5800.0));
    let m = c.measures(9000.0);
    assert!(m.contains(&2000.0) && m.contains(&4000.0) && m.contains(&4900.0) && !m.contains(&6000.0));
}

#[test]
fn malformed_charts_never_panic() {
    let bad = [
        "",
        "not an osu file",
        "osu file format v14",
        "osu file format v14\n[TimingPoints]\n,,,\n[HitObjects]\n1,2",
        "osu file format v14\n[General]\nMode: 1\n[TimingPoints]\n0,NaN\n0,inf,4\n0,0,4\n[HitObjects]\nx,y,z,1,0",
        "osu file format v14\n[General]\nMode: 3\n[TimingPoints]\n0,500\n",
        "osu file format v14\n[General]\nMode: 99\n[TimingPoints]\n0,500\n",
    ];
    for b in bad {
        assert!(Chart::parse(b.as_bytes()).is_err() || Chart::parse(b.as_bytes()).unwrap().notes.is_empty(), "{b}");
    }
    let c = Chart::parse(osu("0,500,4", "256,192,nope,1,0\n256,192\n,,,,\n256,192,1e99,1,0\n256,192,700,1,8\n0,0,800,2,0,L|1:1").as_bytes()).unwrap();
    // Unreadable numbers fall back to 0 like osu!; absurd times are dropped.
    assert!(c.notes.iter().any(|n| n.time == 700.0) && c.notes.iter().all(|n| n.time.abs() < 1e8));
    let _ = (stats(&c), groups(&c), hard_spots(&c, &Level::default(), 3), c.to_osu());
    let _ = Chart::parse(&[0xff, 0xfe, 0x00, 0x6f]).is_err();
}

#[test]
fn export_round_trips_exactly() {
    let src = Chart::parse(
        osu("-20,461.538461538462,4,1,0,70,1,0\n1000,-80,4,1,0,70,0,1\n8000,400,4,1,0,70,1,0", "256,192,-20,1,0\n256,192,441,1,12\n0,192,2000,2,4,L|300:192,1,300\n256,192,8000,1,2\n256,192,9000,12,0,9900").as_bytes(),
    )
    .unwrap();
    let back = Chart::parse(src.to_osu().as_bytes()).unwrap();
    assert_eq!(back.notes, src.notes);
    assert_eq!(back.timing, src.timing);
    assert_eq!(back.meta, src.meta);
    for (a, b) in back.spans.iter().zip(&src.spans) {
        assert!((a.start - b.start).abs() < 1e-6 && (a.end - b.end).abs() < 1e-6);
    }
    for t in [0.0, 500.0, 1000.0, 7000.0, 8000.0, 9000.0] {
        assert!((back.sv_at(t) - src.sv_at(t)).abs() < 1e-9 && back.kiai_at(t) == src.kiai_at(t), "at {t}");
    }
    assert!((difficulty::chart_stars(&src) - difficulty::chart_stars(&back)).abs() < 1e-9);
}

#[test]
fn audio_offset_moves_nothing_but_the_first_beat() {
    // The same song with its timing point 137 ms later must group and rate identically.
    let a = busy();
    let mut b = a.clone();
    b.timing[0].time += 137.0;
    b.notes.iter_mut().for_each(|n| n.time += 137.0);
    assert_eq!(stats(&a), stats(&b));
    assert!((difficulty::chart_stars(&a) - difficulty::chart_stars(&b)).abs() < 1e-3);
}

// ---- patterns --------------------------------------------------------------------------------

#[test]
fn all_three_note_groups_are_recognised_as_bursts() {
    for p in ["DDD", "DDK", "DKD", "DKK", "KDD", "KDK", "KKD", "KKK"] {
        for bpm in [70.0, 120.0, 180.0] {
            let c = pattern_drill(p, Subdiv::Sixteenth, bpm, 8);
            let g = groups(&c);
            assert_eq!(g.len(), 8, "{p} at {bpm}");
            assert!(g.iter().all(|g| g.colors(&c.notes) == p && g.is_burst()), "{p} at {bpm}");
        }
        let c = pattern_drill(p, Subdiv::Sixteenth, 120.0, 8);
        let s = stats(&c);
        assert_eq!((s.bursts[0], s.longest_burst, s.triplet_groups), (8, 3, 0));
        assert_eq!(s.top_bursts, vec![(p.to_string(), 8)]);
    }
}

#[test]
fn a_triplet_is_not_a_burst_of_sixteenths() {
    let bpm = 120.0;
    let trip = drill_chart("t", bpm, bars_to_notes(&["DDD---DDD---", "DKK---DKK---"], bpm, 0.0));
    let sixt = drill_chart("s", bpm, bars_to_notes(&["DDD-----DDD-----", "DKK-----DKK-----"], bpm, 0.0));
    assert!(groups(&trip).iter().all(|g| g.len == 3 && g.subdiv == Subdiv::Triplet));
    assert!(groups(&sixt).iter().all(|g| g.len == 3 && g.subdiv == Subdiv::Sixteenth));
    assert_eq!((stats(&trip).triplet_groups, stats(&sixt).triplet_groups), (4, 0));
    // Decimal beat lengths and millisecond rounding, as found in real files.
    let bpm = 173.0;
    let mut c = drill_chart("r", bpm, bars_to_notes(&["DDD---KKK---"], bpm, 0.0));
    c.notes.iter_mut().for_each(|n| n.time = n.time.round());
    assert!(groups(&c).iter().all(|g| g.subdiv == Subdiv::Triplet));
}

#[test]
fn groups_split_where_the_eye_splits_them() {
    let c = drill_chart("m", 120.0, bars_to_notes(&["D-K-DDK-K---DDDD"], 120.0, 0.0));
    let g: Vec<(String, Subdiv)> = groups(&c).iter().map(|g| (g.colors(&c.notes), g.subdiv)).collect();
    assert_eq!(g, [("DK".into(), Subdiv::Eighth), ("DDK".into(), Subdiv::Sixteenth), ("K".into(), Subdiv::Beat), ("DDDD".into(), Subdiv::Sixteenth)]);
    // The same music written at double tempo reads the same.
    let mut d = c.clone();
    d.timing[0].beat_len /= 2.0;
    assert_eq!(groups(&d).iter().map(|g| g.subdiv).collect::<Vec<_>>(), groups(&c).iter().map(|g| g.subdiv).collect::<Vec<_>>());
}

#[test]
fn offbeat_groups_are_marked_as_crossing() {
    let c = drill_chart("x", 100.0, bars_to_notes(&["--DDD-----------", "DDD-------------"], 100.0, 0.0));
    let g = groups(&c);
    assert!(g[0].crosses_beat() && !g[1].crosses_beat());
}

#[test]
fn sticking_styles() {
    let c = drill_chart("s", 100.0, bars_to_notes(&["DDK-DDK-D-------"], 100.0, 0.0));
    let g = groups(&c);
    let t = |s, l| sticking(&c, &g, s, l).iter().map(|h| h.letter()).collect::<String>();
    assert_eq!(t(Sticking::LeadReset, Hand::R), "RLRRLRR");
    assert_eq!(t(Sticking::Alternate, Hand::R), "RLRLRLR");
    assert_eq!(t(Sticking::LeadReset, Hand::L), "LRLLRLL");
}

// ---- simplification --------------------------------------------------------------------------

#[test]
fn simplification_only_removes_notes() {
    let src = busy();
    for rhythm in Rhythm::ALL {
        for thin in [0, 2, 4, 7] {
            let c = simplify(&src, &Recipe { rhythm, thin, ..Default::default() });
            assert!(c.notes.iter().all(|n| src.notes.iter().any(|m| m.time == n.time && m.kind == n.kind)), "{rhythm:?}: a note moved");
            assert_eq!(c.timing, src.timing);
        }
    }
}

#[test]
fn each_rhythm_level_keeps_its_promise() {
    let src = busy();
    let make = |rhythm| simplify(&src, &Recipe { rhythm, gradual: false, ..Default::default() });
    let beat = 500.0;
    let gap = |c: &Chart| c.notes.windows(2).map(|w| w[1].time - w[0].time).fold(f64::MAX, f64::min);
    assert!(gap(&make(Rhythm::Beats)) >= beat * 0.9);
    assert!(gap(&make(Rhythm::Eighths)) >= beat * 0.45);
    assert_eq!(stats(&make(Rhythm::Bursts3)).longest_burst, 3);
    assert!(stats(&make(Rhythm::Bursts3)).bursts[0] > 10);
    assert!(stats(&make(Rhythm::Bursts5)).longest_burst <= 5);
    assert_eq!(make(Rhythm::Original).notes, src.notes);
    let s: Vec<f64> = [Rhythm::Beats, Rhythm::Eighths, Rhythm::Original].map(|r| difficulty::chart_stars(&make(r))).to_vec();
    assert!(s[0] < s[1] && s[1] < s[2], "{s:?}");
}

#[test]
fn downbeats_and_repeated_phrases_survive() {
    let src = busy();
    let c = simplify(&src, &Recipe { rhythm: Rhythm::Beats, ..Default::default() });
    for n in src.notes.iter().filter(|n| (n.time / 2000.0).fract() == 0.0) {
        assert!(c.notes.iter().any(|m| m.time == n.time), "downbeat at {} was lost", n.time);
    }
    // The source repeats every four bars, and so must the result.
    let part = |k: f64| -> Vec<i64> { c.notes.iter().filter(|n| n.time >= k * 8000.0 && n.time < (k + 1.0) * 8000.0).map(|n| (n.time - k * 8000.0) as i64).collect() };
    assert_eq!(part(1.0), part(2.0));
}

#[test]
fn bursts_can_be_introduced_gradually() {
    let c = simplify(&busy(), &Recipe { rhythm: Rhythm::Bursts3, gradual: true, ..Default::default() });
    let g: Vec<f64> = groups(&c).iter().filter(|g| g.is_burst()).map(|g| c.notes[g.start].time).collect();
    let half = c.last_time() / 2.0;
    let (early, late) = (g.iter().filter(|t| **t < half).count(), g.iter().filter(|t| **t >= half).count());
    assert!(late > early && c.notes[0].time < g[0], "{early} early, {late} late");
}

#[test]
fn single_note_modes_change_colour_only() {
    let src = busy();
    for (m, k) in [(Colors::AllDon, Kind::Don), (Colors::AllKa, Kind::Ka)] {
        let mut c = src.clone();
        recolor(&mut c, m);
        assert!(c.notes.iter().all(|n| n.kind == k));
        assert_eq!(c.notes.iter().map(|n| n.time).collect::<Vec<_>>(), src.notes.iter().map(|n| n.time).collect::<Vec<_>>());
    }
    let mut c = src.clone();
    recolor(&mut c, Colors::Runs);
    let changes: Vec<f64> = c.notes.windows(2).filter(|w| w[0].kind != w[1].kind).map(|w| w[1].time).collect();
    assert_eq!(changes.len(), 15);
    assert!(changes.iter().all(|t| (t / 4000.0).fract() < 0.01), "switches only between two-bar phrases");
    let mut c = src.clone();
    recolor(&mut c, Colors::PerGroup);
    assert!(groups(&c).iter().all(|g| { let s = g.colors(&c.notes); s.chars().all(|x| x == s.chars().next().unwrap()) }));
    let mut c = src;
    recolor(&mut c, Colors::OneSwitch);
    assert!(groups(&c).iter().all(|g| taikowanko::pattern::color_changes(&c.notes[g.start..g.start + g.len]) <= 1));
}

#[test]
fn validation_reports_real_problems() {
    assert!(validate(&busy(), Some(70_000.0)).is_empty(), "{:?}", validate(&busy(), Some(70_000.0)));
    let mut c = busy();
    c.notes.insert(5, Note { time: c.notes[4].time + 20.0, kind: Kind::Don, big: false });
    let v = validate(&c, Some(30_000.0)).join(" ");
    assert!(v.contains("overlap") && v.contains("past the end"), "{v}");
}

// ---- judging ---------------------------------------------------------------------------------

fn line(times: &[(f64, Kind)]) -> Vec<Note> {
    times.iter().map(|(t, k)| Note { time: *t, kind: *k, big: false }).collect()
}
const W: Windows = Windows { great: 40.0, ok: 90.0, miss: 110.0 };

#[test]
fn hit_windows_follow_osu() {
    let w = |od| { let w = Windows::from_od(od); (w.great, w.ok, w.miss) };
    assert_eq!(w(0.0), (50.0, 120.0, 135.0));
    assert_eq!(w(5.0), (35.0, 80.0, 95.0));
    assert_eq!(w(10.0), (20.0, 50.0, 70.0));
    assert_eq!(w(3.0), (41.0, 96.0, 111.0));
}

#[test]
fn verdicts_and_accuracy() {
    let mut j = Judge::new(line(&[(1000.0, Kind::Don), (2000.0, Kind::Ka), (3000.0, Kind::Don), (4000.0, Kind::Don), (5000.0, Kind::Don)]), W, Matching::Osu);
    for (t, z) in [(985.0, Zone::LeftDon), (2060.0, Zone::RightKa), (3010.0, Zone::RightKa), (3895.0, Zone::LeftDon)] {
        j.press(Press { time: t, zone: z });
    }
    j.finish();
    let v: Vec<Verdict> = j.results.iter().map(|r| r.unwrap().verdict).collect();
    assert_eq!(v, [Verdict::Great, Verdict::Ok, Verdict::WrongColor, Verdict::BadTiming, Verdict::Missed]);
    assert!((j.accuracy() - 0.3).abs() < 1e-9);
    assert_eq!(j.max_combo(), 2);
}

#[test]
fn early_strikes_far_from_any_note_are_strays() {
    let mut j = Judge::new(line(&[(1000.0, Kind::Don)]), W, Matching::Osu);
    assert_eq!(j.press(Press { time: 700.0, zone: Zone::LeftDon }), Outcome::Stray);
    assert!(matches!(j.press(Press { time: 1000.0, zone: Zone::LeftDon }), Outcome::Note(0, r) if r.verdict == Verdict::Great));
}

#[test]
fn a_skipped_note_does_not_poison_the_rest_of_a_burst() {
    let n = line(&[(1000.0, Kind::Don), (1110.0, Kind::Don), (1220.0, Kind::Ka)]);
    let play = |m| {
        let mut j = Judge::new(n.clone(), Windows { great: 41.0, ok: 116.0, miss: 125.0 }, m);
        j.press(Press { time: 1112.0, zone: Zone::RightDon });
        j.press(Press { time: 1223.0, zone: Zone::RightKa });
        j.finish();
        j.results.iter().map(|r| r.unwrap().verdict).collect::<Vec<_>>()
    };
    assert_eq!(play(Matching::Nearest), [Verdict::Missed, Verdict::Great, Verdict::Great]);
    assert_ne!(play(Matching::Osu), play(Matching::Nearest));
}

#[test]
fn large_notes_accept_one_or_two_hands() {
    let mut n = line(&[(1000.0, Kind::Don), (1200.0, Kind::Don)]);
    n[0].big = true;
    let mut j = Judge::new(n, W, Matching::Nearest);
    assert!(matches!(j.press(Press { time: 1000.0, zone: Zone::LeftDon }), Outcome::Note(0, _)));
    assert_eq!(j.press(Press { time: 1012.0, zone: Zone::RightDon }), Outcome::StrongBonus(0));
    assert!(matches!(j.press(Press { time: 1200.0, zone: Zone::RightDon }), Outcome::Note(1, _)));
    assert!(j.strays.is_empty() && j.results[0].unwrap().strong);
}

#[test]
fn bindings_map_the_drum_to_zones() {
    use taikowanko::settings::{Bind, Settings};
    let mut s = Settings::default();
    let z = |s: &Settings, k| s.zone_of(Bind::Key(k));
    assert_eq!([7, 9, 13, 14].map(|k| z(&s, k).unwrap()), Zone::ALL);
    assert_eq!(z(&s, 4), None);
    s.zones[2] = vec![Bind::Joy(3)];
    assert_eq!((s.zone_of(Bind::Joy(3)), z(&s, 13)), (Some(Zone::RightDon), None));
    let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back, s);
    // Settings from an older version fill in new fields.
    let old: Settings = serde_json::from_str("{\"audio_offset\": 61.0}").unwrap();
    assert_eq!((old.audio_offset, old.buffer), (61.0, 256));
}

// ---- sections and coaching -------------------------------------------------------------------

#[test]
fn sections_are_cut_on_barlines_without_moving_notes() {
    let c = busy();
    let s = c.section(4000.0, 8000.0);
    assert!(s.notes.iter().all(|n| n.time >= 4000.0 && n.time < 8000.0));
    assert_eq!(s.notes.len(), c.notes.iter().filter(|n| n.time >= 4000.0 && n.time < 8000.0).count());
    assert_eq!(s.notes[0].time, 4000.0);
    let spots = hard_spots(&c, &Level::default(), 3);
    assert!(!spots.is_empty() && spots.iter().all(|h| (h.start / 2000.0).fract() == 0.0 && !h.reasons.is_empty()));
    for w in spots.windows(2) {
        assert!(w[0].end <= w[1].start + 1.0, "spots must not overlap");
    }
}

/// Run a scripted player over a chart and collect hits.
fn perform(c: &Chart, f: impl Fn(usize, &Note, &str, usize) -> Option<(f64, bool)>) -> (Vec<Hit>, Judge) {
    let mut j = Judge::new(c.notes.clone(), Windows::from_od(3.0), Matching::Nearest);
    for g in groups(c) {
        let col = g.colors(&c.notes);
        for p in 0..g.len {
            let (i, n) = (g.start + p, &c.notes[g.start + p]);
            if let Some((d, right)) = f(g.start + p, n, &col, p) {
                let k = if right { n.kind } else { n.kind.flip() };
                j.press(Press { time: n.time + d, zone: match (k, i % 2) { (Kind::Don, 0) => Zone::RightDon, (Kind::Don, _) => Zone::LeftDon, (_, 0) => Zone::RightKa, _ => Zone::LeftKa } });
            }
        }
    }
    j.finish();
    (coach::hits(c, &j, 1.0), j)
}

fn mixed_bursts() -> Chart {
    let b = ["DDK-----KDK-----", "DKD-----KKD-----", "KDK-----DDK-----", "KDD-----DKK-----"];
    let t: Vec<&str> = b.iter().copied().cycle().take(48).collect();
    drill_chart("mix", 100.0, bars_to_notes(&t, 100.0, 0.0))
}

fn wobble(i: usize) -> f64 {
    [3.0, -5.0, 1.0, 6.0, -2.0, -4.0, 2.0][i % 7]
}

#[test]
fn coach_finds_a_rushed_third_note() {
    let (h, _) = perform(&mixed_bursts(), |i, _, _, p| Some((wobble(i) - if p == 2 { 24.0 } else { 0.0 }, true)));
    let t = coach::insights(&h);
    assert!(t.iter().any(|i| i.text == "You rush the third note of three-note bursts."), "{t:#?}");
}

#[test]
fn coach_singles_out_a_weak_pattern_and_offers_a_drill() {
    let (h, _) = perform(&mixed_bursts(), |i, _, c, p| Some((wobble(i), !(c == "KDK" && p > 0 && i % 3 != 0))));
    let t = coach::insights(&h);
    let k = t.iter().find(|i| i.drill.is_some()).expect("a pattern insight");
    assert!(k.text.contains("KDK") && !k.text.contains("Early sign"), "{k:?}");
    assert_eq!(k.drill.as_ref().unwrap().0, "KDK");
}

#[test]
fn coach_stays_silent_without_evidence() {
    let (h, _) = perform(&mixed_bursts(), |i, _, _, _| Some((wobble(i), true)));
    assert!(coach::insights(&h).iter().all(|i| i.tone != coach::Tone::Work));
    let few = &h[..15];
    assert!(coach::insights(few).is_empty(), "15 notes prove nothing");
    // Three failed groups out of three must not become a verdict on the pattern.
    let c = drill_chart("s", 100.0, bars_to_notes(&["KDK-----DDK-----", "KDK-----DDD-----", "KDK-----KKK-----", "D---D---D---D---"], 100.0, 0.0));
    let (h, _) = perform(&c, |i, _, c, _| Some((wobble(i), c != "KDK")));
    assert!(coach::insights(&h).iter().all(|i| i.drill.is_none()));
}

#[test]
fn coach_separates_reading_loss_from_wrong_colours() {
    let (lost, _) = perform(&busy(), |i, _, _, _| (i % 5 != 0).then_some((wobble(i), true)));
    assert!(coach::insights(&lost).iter().any(|i| i.text.contains("never swung")));
    let (wrong, _) = perform(&busy(), |i, _, _, _| Some((wobble(i), i % 5 != 0)));
    assert!(coach::insights(&wrong).iter().any(|i| i.text.contains("wrong zone")));
}

#[test]
fn sessions_are_stored_and_simulated_ones_kept_apart() {
    let mut db = Db::memory().unwrap();
    let c = busy();
    let (h, j) = perform(&c, |i, _, _, _| (i % 9 != 0).then_some((wobble(i), true)));
    let s = coach::summarize(&h, &j);
    assert_eq!(s.notes, c.notes.len());
    assert_eq!(s.great + s.ok + s.wrong + s.bad + s.missed, s.notes);
    for simulated in [false, true] {
        coach::save(&mut db, &NewSession { chart_key: "k", title: "t", activity: "Song", speed: 1.0, config: Default::default(), summary: s.clone(), stars: 2.0, started: 5, hits: &h, simulated }).unwrap();
    }
    let v = coach::sessions(&db, 10).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(coach::session_hits(&db, v[0].id).unwrap(), h);
    let l = coach::estimate_level(&db);
    assert!(l.stars > 1.5 && l.stars < 2.1, "{l:?}");
}

#[test]
fn easy_wins_and_hard_losses_do_not_move_the_level_the_wrong_way() {
    let play = |stars: f64, accuracy: f64| coach::Session {
        id: 0, started: 0, chart_key: "k".into(), title: "t".into(), activity: "Song".into(), speed: 1.0, config: Default::default(),
        summary: coach::Summary { notes: 200, great: (accuracy * 200.0) as usize, accuracy, ..Default::default() }, stars,
    };
    let level = |v: &[coach::Session]| coach::level_history(v).last().unwrap().1;
    let base = vec![play(2.0, 0.9), play(2.0, 0.9), play(2.0, 0.9)];
    let l = level(&base);
    let with = |s| level(&[vec![s], base.clone()].concat());
    assert_eq!(with(play(1.1, 0.97)), l, "passing an easy exercise is not a step back");
    assert_eq!(with(play(4.0, 0.4)), l, "failing a hard chart is not progress");
    assert!(with(play(2.3, 0.92)) > l && with(play(1.6, 0.7)) < l);
}

#[test]
fn assessment_results_place_the_practice_set() {
    use taikowanko::training::placement;
    let (c, _) = assessment(92.0, Hand::R);
    let run = |f: &dyn Fn(usize, &str) -> bool| perform(&c, |i, _, g, _| f(i, g).then_some((wobble(i), true))).0;
    let mono = |g: &str| g.chars().all(|x| Some(x) == g.chars().next());
    let new_to_bursts = placement(&run(&|i, g| g.len() < 3 || i % 2 == 0));
    let colour_trouble = placement(&run(&|i, g| mono(g) || g.len() != 3 || i % 3 == 0));
    let strong = placement(&run(&|_, _| true));
    assert!(new_to_bursts.shift < 0.0 && new_to_bursts.min_gap > colour_trouble.min_gap);
    assert!(colour_trouble.note.contains("mixed ones slipped"), "{colour_trouble:?}");
    assert!(strong.shift > 0.0);
    assert_eq!(placement(&[]), Default::default());
}

#[test]
fn assessment_is_short_and_covers_everything() {
    let (c, parts) = assessment(92.0, Hand::R);
    assert!(c.last_time() < 170_000.0);
    assert_eq!(parts.len(), 12);
    assert!(parts.iter().all(|p| !c.note_range(p.start, p.end).is_empty()));
    assert_eq!(parts.iter().filter(|p| p.lead.is_some()).count(), 2);
    let g = groups(&c);
    let five = g.iter().filter(|g| g.len == 5 && g.is_burst()).count();
    assert_eq!(five, 3);
}

// ---- library ---------------------------------------------------------------------------------

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new(n: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("taikowanko-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_set(dir: &std::path::Path, name: &str, c: &Chart) {
    let d = dir.join(name.replace([':', '?'], "_"));
    std::fs::create_dir_all(&d).unwrap();
    let mut c = c.clone();
    c.meta.audio = "Audio.MP3".into();
    c.meta.title = name.into();
    std::fs::write(d.join("x.osu"), c.to_osu()).unwrap();
    std::fs::write(d.join("audio.mp3"), b"ID3 not really audio").unwrap();
}

#[test]
fn indexing_is_incremental_and_survives_missing_storage() {
    let t = Tmp::new("index");
    let songs = t.0.join("Songs");
    write_set(&songs, "one", &busy());
    write_set(&songs, "二", &mixed_bursts());
    std::fs::create_dir_all(songs.join("broken")).unwrap();
    std::fs::write(songs.join("broken/b.osu"), b"osu file format v14\n[HitObjects]\n\0\0garbage").unwrap();
    let mut db = Db::memory().unwrap();
    let src = vec![Source { kind: SourceKind::Stable, path: songs.clone(), enabled: true }];
    let r = library::index(&mut db, &src, &Progress::default()).unwrap();
    assert_eq!((r.added, r.unsupported), (2, 1), "{r:?}");
    let e = library::entries(&db, "ORDER BY key").unwrap();
    assert!(e.iter().all(|e| e.audio.as_ref().is_some_and(Ref::exists)), "audio names match regardless of case");
    let r = library::index(&mut db, &src, &Progress::default()).unwrap();
    assert_eq!((r.added, r.unchanged), (0, 2));
    // Unplugged drive: report it, keep what is known.
    std::fs::rename(&songs, t.0.join("away")).unwrap();
    let r = library::index(&mut db, &src, &Progress::default()).unwrap();
    assert!(r.errors[0].contains("not available") && r.removed == 0);
    assert_eq!(library::entries(&db, "").unwrap().len(), 2);
    std::fs::rename(t.0.join("away"), &songs).unwrap();
    std::fs::remove_dir_all(songs.join("one")).unwrap();
    assert_eq!(library::index(&mut db, &src, &Progress::default()).unwrap().removed, 1);
}

#[test]
fn exported_osz_is_complete_and_readable() {
    let t = Tmp::new("export");
    write_set(&t.0, "a: song?", &busy());
    let mut db = Db::memory().unwrap();
    let src = vec![Source { kind: SourceKind::Folder, path: t.0.clone(), enabled: true }];
    library::index(&mut db, &src, &Progress::default()).unwrap();
    let e = library::entries(&db, "").unwrap().pop().unwrap();
    let out = taikowanko::export::osz(&e, &t.0.join("out")).unwrap();
    // The archive can be indexed again like any other source.
    let mut db2 = Db::memory().unwrap();
    library::index(&mut db2, &[Source { kind: SourceKind::Folder, path: out, enabled: true }], &Progress::default()).unwrap();
    let b = library::entries(&db2, "").unwrap().pop().unwrap();
    assert_eq!(b.load().unwrap().notes, e.load().unwrap().notes);
    assert_eq!(b.audio.unwrap().read().unwrap(), b"ID3 not really audio");
    assert!((b.stars - e.stars).abs() < 1e-9);
}

#[test]
fn unreadable_realm_and_replay_files_are_refused() {
    assert!(taikowanko::realm::Realm::from_bytes(vec![0; 64]).is_err());
    let mut fake = vec![0u8; 4096];
    fake[16..20].copy_from_slice(b"T-DB");
    (fake[20], fake[21]) = (24, 24);
    fake[0] = 40;
    assert!(taikowanko::realm::Realm::from_bytes(fake).and_then(|r| taikowanko::realm::read_lazer(&r)).is_err());
    assert!(taikowanko::osr::parse(&[1, 2, 3]).is_err());
}

// ---- regressions found in review -------------------------------------------------------------

#[test]
fn roll_mashing_does_not_eat_the_next_note() {
    let mut j = Judge::new(line(&[(200.0, Kind::Don), (1060.0, Kind::Ka)]), W, Matching::Nearest);
    j.spans = vec![(250.0, 1000.0)];
    // Still allowed: the note before the roll, struck a little late.
    assert!(matches!(j.press(Press { time: 260.0, zone: Zone::LeftDon }), Outcome::Note(0, _)));
    assert_eq!(j.press(Press { time: 990.0, zone: Zone::LeftDon }), Outcome::Roll);
    assert!(matches!(j.press(Press { time: 1062.0, zone: Zone::RightKa }), Outcome::Note(1, r) if r.verdict == Verdict::Great));
    assert!(j.strays.is_empty());
}

#[test]
fn a_later_strike_settles_the_notes_before_it() {
    let w = Windows { great: 47.0, ok: 112.0, miss: 127.0 };
    let mut j = Judge::new(line(&[(0.0, Kind::Don), (50.0, Kind::Don), (100.0, Kind::Don)]), w, Matching::Nearest);
    for t in [50.0, 100.0] {
        j.press(Press { time: t, zone: Zone::LeftDon });
    }
    j.finish();
    let v: Vec<Verdict> = j.results.iter().map(|r| r.unwrap().verdict).collect();
    assert_eq!(v, [Verdict::Missed, Verdict::Great, Verdict::Great]);
    assert_eq!(j.take_missed(), [0]);
}

#[test]
fn hardware_limits_are_in_real_time_when_slowed_down() {
    let mut n = line(&[(1000.0, Kind::Don)]);
    n[0].big = true;
    let mut j = Judge::new(n, W, Matching::Nearest);
    j.speed = 0.5;
    j.press(Press { time: 1000.0, zone: Zone::LeftDon });
    // 25 chart ms at half speed are 50 real ms: two strokes, not one large hit.
    assert_eq!(j.press(Press { time: 1025.0, zone: Zone::RightDon }), Outcome::Stray);
    let c = drill_chart("x", 120.0, j.notes().to_vec());
    assert_eq!(coach::summarize(&coach::hits(&c, &j, 0.5), &j).suspect_double, 0);
}

#[test]
fn uncorrected_sound_delay_is_not_called_not_swinging() {
    let c = drill_chart("late", 90.0, bars_to_notes(&["DDKK"; 12], 90.0, 0.0));
    let mut j = Judge::new(c.notes.clone(), Windows::from_od(5.0), Matching::Nearest);
    for n in &c.notes {
        j.press(Press { time: n.time + 120.0, zone: if n.kind == Kind::Don { Zone::LeftDon } else { Zone::LeftKa } });
    }
    j.finish();
    let t = coach::insights(&coach::hits(&c, &j, 1.0));
    assert!(t[0].text.contains("calibration") && t.iter().all(|i| !i.text.contains("never swung")), "{t:#?}");
}

#[test]
fn rounds_of_a_loop_are_not_mistaken_for_drift() {
    let c = drill_chart("ddd", 100.0, bars_to_notes(&["DDD-----DDD-----"; 6], 100.0, 0.0));
    let round = |d: f64| perform(&c, |i, _, _, _| Some((d + wobble(i), true))).0;
    let all = [round(-25.0), round(25.0)].concat();
    assert!(coach::insights(&all).iter().all(|i| !i.text.contains("rush") && !i.text.contains("drag")));
}

#[test]
fn only_whole_plays_as_written_can_pass_an_exercise() {
    let s = |speed, looped, colors: &str| coach::Session {
        id: 0, started: 0, chart_key: "k".into(), title: String::new(), activity: "Exercise".into(), speed,
        config: coach::Config { looped, colors: colors.into(), ..Default::default() }, summary: Default::default(), stars: 1.5,
    };
    assert!(s(1.0, false, "").counts());
    assert!(!s(0.6, false, "").counts() && !s(1.0, true, "").counts() && !s(1.0, false, "Don only").counts());
}

#[test]
fn a_failed_rebuild_keeps_the_current_set() {
    use taikowanko::training::{Info, build_batch, list, store};
    let t = Tmp::new("rebuild");
    // Safety: tests that read this variable run in this process only and use the same folder.
    unsafe { std::env::set_var("TAIKOWANKO_DATA", t.0.join("data")) };
    write_set(&t.0.join("songs"), "tiny", &pattern_drill("DDD", Subdiv::Sixteenth, 100.0, 90));
    let mut db = Db::memory().unwrap();
    library::index(&mut db, &[Source { kind: SourceKind::Folder, path: t.0.join("songs"), enabled: true }], &Progress::default()).unwrap();
    let src = library::entries(&db, "").unwrap().pop().unwrap();
    let key = store(&db, 1, &busy(), &src, &Info::default(), "tw01-test").unwrap();
    // A source far above every slot leaves nothing to choose from.
    db.conn.execute("UPDATE charts SET stars=9.0 WHERE kind='native'", []).unwrap();
    assert!(build_batch(&db, &Level::default(), &Default::default()).is_err());
    assert_eq!(list(&db).unwrap().len(), 1);
    assert!(library::entry(&db, &key).unwrap().load().is_ok());
}

#[test]
fn damaged_timing_cannot_exhaust_memory() {
    let c = Chart::parse(osu("60000000,480,4,1,0,70,1,0", "256,192,500,1,0\n256,192,900,1,0").as_bytes()).unwrap();
    assert!(c.measures(1000.0).len() < 3000);
    assert!(Chart::parse(osu("1e300,480,4", "256,192,500,1,0").as_bytes()).is_err());
}

#[test]
fn the_last_note_belongs_to_the_last_section() {
    let c = busy();
    let n = c.section(c.last_time() - 1000.0, c.end()).notes;
    assert_eq!(n.last(), c.notes.last());
}

#[test]
fn a_different_export_never_replaces_an_earlier_one() {
    let t = Tmp::new("twice");
    write_set(&t.0.join("in"), "s", &busy());
    let mut db = Db::memory().unwrap();
    library::index(&mut db, &[Source { kind: SourceKind::Folder, path: t.0.join("in"), enabled: true }], &Progress::default()).unwrap();
    let e = library::entries(&db, "").unwrap().pop().unwrap();
    let out = t.0.join("out");
    let a = taikowanko::export::osz(&e, &out).unwrap();
    assert_eq!(taikowanko::export::osz(&e, &out).unwrap(), a, "same content, same file");
    write_set(&t.0.join("in"), "s", &mixed_bursts());
    let b = taikowanko::export::osz(&e, &out).unwrap();
    assert!(a != b && a.exists() && b.exists());
}

#[test]
fn early_exercises_pass_on_reading_and_late_ones_on_timing() {
    use taikowanko::training::{pass_mark, score};
    // A real first run: nearly everything hit in the right colour, loosely timed.
    let s = coach::Summary { notes: 116, great: 88, ok: 22, bad: 4, missed: 2, accuracy: 0.853, ..Default::default() };
    assert!(score(1, &s) >= pass_mark(1));
    assert_eq!(score(6, &s), 0.853);
    // Hitting the wrong zone is never a pass on a reading exercise.
    let w = coach::Summary { notes: 100, great: 85, wrong: 15, accuracy: 0.85, ..Default::default() };
    assert!((1..=4).all(|i| score(i, &w) < pass_mark(i)));
}

#[test]
fn coach_notices_an_idle_side_and_weak_long_runs() {
    let c = drill_chart("runs", 90.0, bars_to_notes(&["DDK-----", "DDKKDDK-", "KKD-----", "KKDDKKD-"].repeat(12), 90.0, 0.0));
    let (even, _) = perform(&c, |i, _, g, _| Some((wobble(i), g.len() < 5 || i % 2 == 0)));
    let mut h = even.clone();
    h.iter_mut().for_each(|x| x.zone = Some(if x.zone.unwrap().kind() == Kind::Don { Zone::RightDon } else { Zone::RightKa }));
    let t = coach::insights(&h);
    assert!(t.iter().any(|i| i.text.contains("Longer runs")), "{t:#?}");
    assert!(t.iter().any(|i| i.text.contains("right half of the drum")), "{t:#?}");
    assert!(coach::insights(&even).iter().all(|i| !i.text.contains("half of the drum")));
}

// ---- players ---------------------------------------------------------------------------------

fn play_something(db: &mut Db, activity: &str) {
    let c = busy();
    let (h, j) = perform(&c, |i, _, _, _| (i % 9 != 0).then_some((wobble(i), true)));
    let summary = coach::summarize(&h, &j);
    coach::save(db, &NewSession { chart_key: "k", title: "t", activity, speed: 1.0, config: Default::default(), summary, stars: 2.0, started: 5, hits: &h, simulated: false }).unwrap();
}

#[test]
fn a_friend_starts_fresh_and_cannot_touch_my_results() {
    use taikowanko::profiles::{MAIN, Profiles};
    use taikowanko::settings::Settings;
    let t = Tmp::new("players");
    let all = Profiles::at(t.0.join("data"));
    write_set(&t.0.join("songs"), "one", &busy());
    let mut me = all.open(MAIN).unwrap();
    library::index(&mut me, &[Source { kind: SourceKind::Folder, path: t.0.join("songs"), enabled: true }], &Progress::default()).unwrap();
    let set = library::entries(&me, "").unwrap()[0].set_key.clone();
    library::set_excluded(&me, &set, true).unwrap();
    play_something(&mut me, "Song");
    play_something(&mut me, "osu! play");
    me.set("assessment_done", &true).unwrap();
    let st = Settings { audio_offset: 61.0, calibrated: true, dominant: Hand::L, ..Default::default() };
    me.set("settings", &st).unwrap();
    let before = (coach::sessions(&me, 99).unwrap().len(), coach::estimate_level(&me).stars, coach::advise(&me));

    let id = all.create("  Sam ", &me, &st).unwrap();
    all.set_active(&id).unwrap();
    let mut sam = all.open(&id).unwrap();
    assert!(coach::sessions(&sam, 99).unwrap().is_empty());
    assert_eq!(all.list()[1].stars, None, "a starting guess is not shown as a level");
    assert_eq!(coach::advise(&sam).action, coach::Action::Assessment);
    let s: Settings = sam.get("settings").unwrap();
    assert_eq!((s.audio_offset, s.calibrated, s.dominant), (61.0, true, Hand::R), "the drum's setup carries over, tastes do not");
    let e = library::entries(&sam, "").unwrap();
    assert!(e.len() == 1 && !e[0].excluded && e[0].load().is_ok(), "songs are there without another scan");
    // Somebody else's osu! account: not even looked at.
    assert_eq!(coach::import_replays(&mut sam, &t.0.join("nowhere")).unwrap(), 0);

    for _ in 0..5 {
        play_something(&mut sam, "Song");
    }
    assert_eq!(coach::sessions(&sam, 99).unwrap().len(), 5);
    assert_eq!((coach::sessions(&me, 99).unwrap().len(), coach::estimate_level(&me).stars, coach::advise(&me)), before);

    let l = all.list();
    assert_eq!(l.iter().map(|p| (p.name.as_str(), p.sessions)).skip(1).collect::<Vec<_>>(), [("Sam", 5)]);
    assert!(l[1].stars.is_some() && all.list()[0].stars.is_some());
    assert_eq!((l[0].id.as_str(), l[0].sessions, all.active()), (MAIN, 1, id.clone()));

    // Removing: never the first player, never whoever is playing.
    assert!(all.remove(MAIN).is_err() && all.remove(&id).is_err() && all.remove("../data").is_err());
    all.set_active(MAIN).unwrap();
    // Windows does not delete open files. Then it has to be all or nothing.
    if all.remove(&id).is_err() {
        assert_eq!(coach::sessions(&all.open(&id).unwrap(), 99).unwrap().len(), 5);
        drop(sam);
        all.remove(&id).unwrap();
    } else {
        drop(sam);
    }
    all.list();
    assert_eq!(std::fs::read_dir(t.0.join("data/profiles")).unwrap().count(), 0, "nothing of theirs is left behind");
    assert_eq!(all.ids(), [MAIN]);
    assert!(all.open(&id).is_err(), "a removed player is not quietly recreated");
    assert_eq!(coach::sessions(&me, 99).unwrap().len(), before.0);
}

#[test]
fn player_names_are_kept_distinct() {
    use taikowanko::profiles::{MAIN, Profiles};
    let t = Tmp::new("names");
    let all = Profiles::at(t.0.clone());
    let me = all.open(MAIN).unwrap();
    all.rename(MAIN, "Me").unwrap();
    let a = all.create("", &me, &Default::default()).unwrap();
    let b = all.create(" ", &me, &Default::default()).unwrap();
    assert_eq!(all.list().iter().map(|p| p.name.clone()).collect::<Vec<_>>(), ["Me", "Guest", "Guest 2"]);
    assert!(all.create("me", &me, &Default::default()).is_err() && all.rename(&a, "guest 2").is_err());
    assert!(all.create(&"x".repeat(25), &me, &Default::default()).is_err());
    assert_eq!(all.ids().len(), 3, "a refused name leaves nothing behind");
    all.rename(&a, "GUEST").unwrap(); // only the letter case changes
    assert_eq!((all.find("guest").unwrap(), all.find("Guest 2").unwrap()), (a, b));
    assert!(all.find("nobody").is_err());
    all.set_active("p9").unwrap();
    assert_eq!(all.active(), MAIN, "a vanished player falls back to the first");
}

#[test]
fn osu_plays_can_be_disowned_and_taken_back() {
    let mut db = Db::memory().unwrap();
    play_something(&mut db, "osu! play");
    play_something(&mut db, "Song");
    let n = |db: &Db| coach::sessions(db, 9).unwrap().len();
    assert_eq!(n(&db), 2);
    db.set(coach::OSU_PLAYS, &false).unwrap();
    assert_eq!(n(&db), 1);
    db.set(coach::OSU_PLAYS, &true).unwrap();
    assert_eq!(n(&db), 2);
}

// ---- colour runs, recall and sides -----------------------------------------------------------

use taikowanko::plan;
use taikowanko::runs::{self, Ladder, Round};

fn block(l: &Ladder, right: usize, whole: usize) -> Round {
    Round { bpm: l.bpm, right, notes: runs::NOTES, whole, runs: 4, unseen: l.unseen }
}

#[test]
fn the_ladder_needs_two_clean_blocks_to_speed_up() {
    let mut l = Ladder::new(5, 76.0, 6);
    for (right, whole, bpm) in [(28, 4, 76.0), (26, 3, 80.0), (27, 3, 80.0), (26, 2, 80.0), (28, 4, 80.0)] {
        l.record(block(&l, right, whole));
        assert_eq!(l.bpm, bpm, "after {right} notes and {whole} whole runs");
    }
    // Six blocks and no more; then two undrilled runs at the tempo last held.
    l.record(block(&l, 28, 4));
    assert!(l.unseen && !l.done && l.bpm == 80.0, "{l:?}");
    l.record(Round { notes: 14, runs: 2, ..block(&l, 11, 0) });
    assert!(l.done && l.rounds.len() == 7);
    assert!(l.verdict().contains("80 BPM") && l.verdict().contains("11 of 14"), "{}", l.verdict());
}

#[test]
fn the_ladder_slows_down_and_gives_up_in_time() {
    let mut l = Ladder::new(5, 76.0, 6);
    l.record(block(&l, 21, 1));
    assert_eq!(l.bpm, 72.0);
    l.record(block(&l, 23, 1)); // rough, but holding: stay
    assert_eq!((l.bpm, l.done), (72.0, false));
    l.record(block(&l, 20, 0));
    l.record(block(&l, 12, 0));
    assert!(l.done && !l.unseen && l.rounds.len() == 4, "nothing was held, so nothing is checked: {l:?}");
    let mut low = Ladder::new(5, 10.0, 6);
    low.record(block(&low, 3, 0));
    assert_eq!(low.bpm, 60.0);
    let mut high = Ladder::new(5, 500.0, 6);
    high.record(block(&high, 28, 4));
    high.record(block(&high, 28, 4));
    assert_eq!(high.bpm, 112.0);
}

#[test]
fn every_block_is_four_whole_runs_of_seven() {
    let mut l = Ladder::new(99, 76.0, 6);
    let mut orders = std::collections::HashSet::new();
    while !l.done {
        let c = l.chart();
        let g = groups(&c);
        let want = if l.unseen { 2 } else { 4 };
        assert!(g.len() == want && g.iter().all(|g| g.len == 7 && g.subdiv == Subdiv::Eighth), "{:?}", l.bars());
        if !l.rounds.is_empty() && !l.unseen {
            let mut b = l.bars();
            orders.insert(b.concat());
            b.sort();
            b.dedup();
            assert_eq!(b.len(), 4, "all four routes, each once");
        }
        // One slip in the second run: 27 notes and three whole runs.
        let (h, _) = perform(&c, |i, _, _, _| (i != 9).then_some((wobble(i), true)));
        let r = Round::of(l.bpm, &h, l.unseen);
        assert_eq!((r.right, r.whole, r.runs), if l.unseen { (13, 1, 2) } else { (27, 3, 4) });
        l.record(r);
    }
    assert!(orders.len() > 1, "the order must change or it is memorised instead of read");
}

#[test]
fn recall_waits_a_night_and_then_longer() {
    const H: i64 = 3600;
    let (me, sam) = (Db::memory().unwrap(), Db::memory().unwrap());
    let mut l = Ladder::new(5, 76.0, 3);
    [(28, 4), (28, 4), (27, 3), (10, 1)].iter().for_each(|r| l.record(block(&l, r.0, r.1)));
    runs::after_ladder(&me, &l, 1000).unwrap();
    let m = runs::memory(&me);
    assert_eq!(m.start, Some(80.0));
    assert!(runs::due(&m, 1000 + 17 * H).is_none(), "the same evening proves nothing");
    let p = runs::due(&m, 1000 + 19 * H).unwrap();
    assert_eq!((p.bpm, p.right), (80.0, Some(27)));
    assert_eq!(runs::memory(&sam), Default::default());
    // The same tempo is played, so the two numbers can be compared.
    let s = runs::recall_spec(&p);
    assert!((s.chart.main_bpm() - 80.0).abs() < 1e-6 && s.chart.notes.len() == runs::NOTES && s.ladder.is_none());
    // Left alone it stays due.
    assert!(runs::due(&runs::memory(&me), 1000 + 400 * H).is_some());

    let t = 1000 + 19 * H;
    assert!(runs::recall_text(&p, 25, t).ends_with("It stayed.") && runs::recall_text(&p, 25, t).starts_with("Yesterday 27 of 28 at 80 BPM"));
    assert!(runs::recall_text(&p, 25, t + 90 * H).starts_with("Last time"));
    runs::after_recall(&me, &p, 25, t).unwrap();
    let m = runs::memory(&me);
    assert!(runs::due(&m, t + 70 * H).is_none() && runs::due(&m, t + 73 * H).is_some());
    let p = m.probe.unwrap();
    runs::after_recall(&me, &p, 15, t).unwrap();
    let m = runs::memory(&me);
    assert_eq!((m.start, m.probe.unwrap().wait), (Some(72.0), 18), "forgotten: slower, and asked again soon");

    // A ladder that went nowhere lowers the start but does not invent a probe.
    let mut l = Ladder::new(5, 72.0, 6);
    [18, 18].iter().for_each(|r| l.record(block(&l, *r, 0)));
    runs::after_ladder(&sam, &l, 0).unwrap();
    assert_eq!(runs::memory(&sam), runs::Memory { start: Some(64.0), probe: None });
}

#[test]
fn a_recall_block_from_the_first_round_is_not_compared() {
    // The opening block repeats two routes, so its count says little about all four.
    let db = Db::memory().unwrap();
    let mut l = Ladder::new(5, 76.0, 2);
    [(28, 4), (24, 1), (9, 0)].iter().for_each(|r| l.record(block(&l, r.0, r.1)));
    runs::after_ladder(&db, &l, 0).unwrap();
    let p = runs::memory(&db).probe.unwrap();
    assert_eq!(p.right, None);
    assert!(runs::recall_text(&p, 20, 0).starts_with("20 of 28"));
}

fn weak_runs(db: &mut Db) {
    let c = drill_chart("runs", 80.0, bars_to_notes(&["DDKKDDK-", "KKDDKKD-", "DDK-----", "D-K-D-K-"].repeat(8), 80.0, 0.0));
    let (h, j) = perform(&c, |i, _, g, _| Some((wobble(i), g.len() < 5 || i % 3 != 0)));
    let summary = coach::summarize(&h, &j);
    coach::save(db, &NewSession { chart_key: "k", title: "t", activity: "Song", speed: 1.0, config: Default::default(), summary, stars: 1.0, started: 5, hits: &h, simulated: false }).unwrap();
}

#[test]
fn sessions_spend_their_time_on_what_is_weak() {
    let titles = |db: &Db, len, now| plan::build(db, len, now).unwrap().steps.into_iter().map(|s| s.title).collect::<Vec<_>>();
    let mut db = Db::memory().unwrap();
    let fresh = titles(&db, plan::Length::Standard, 86_400);
    assert!(fresh.iter().any(|t| t.starts_with("One pattern")) && !fresh.contains(&"Colour runs".to_string()));
    weak_runs(&mut db);
    for len in [plan::Length::Quick, plan::Length::Standard] {
        let t = titles(&db, len, 86_400);
        assert!(t.contains(&"Colour runs".to_string()) && !t.iter().any(|t| t.starts_with("One pattern") || t.starts_with("The same shape")), "{t:?}");
    }
    // What is remembered is asked before the warm-up, or it would measure the warm-up.
    let mut l = Ladder::new(5, 76.0, 1);
    [(28, 4), (12, 1)].iter().for_each(|r| l.record(block(&l, r.0, r.1)));
    runs::after_ladder(&db, &l, 0).unwrap();
    assert_eq!(titles(&db, plan::Length::Quick, 86_400)[0], "What stayed");
    assert_eq!(titles(&db, plan::Length::Quick, 3600)[0], "Warm-up");
}

#[test]
fn the_sides_drill_takes_turns_and_only_speeds_up_when_shared() {
    use taikowanko::settings::Settings;
    use taikowanko::ui::play::{Aids, hands_for};
    let s = plan::sides_spec(72.0);
    let g = groups(&s.chart);
    for dominant in [Hand::R, Hand::L] {
        let h = hands_for(&s.chart, &g, &s.parts, &Settings { dominant, ..Default::default() });
        let text: String = h.iter().map(|h| h.letter()).collect();
        assert_eq!(text, "LRLRLRLRLRLRLRLRLRLRLR"[..11].to_string() + "RLRLRLRLRLR" + "LRLRLRLRLRL" + "RLRLRLRLRLR", "whichever hand is stronger");
    }
    assert_eq!((s.chart.notes.len(), s.aids), (44, Aids::Hands));
    let db = Db::memory().unwrap();
    plan::after_sides(&db, 72.0, 0.97, 0.4).unwrap();
    plan::after_sides(&db, 72.0, 0.6, 1.0).unwrap();
    assert_eq!(plan::sides_bpm(&db), 72.0);
    (0..9).for_each(|_| plan::after_sides(&db, 72.0, 0.95, 0.9).unwrap());
    assert_eq!(plan::sides_bpm(&db), 76.0, "playing 72 nine times is still 72");
    (0..9).for_each(|_| plan::after_sides(&db, plan::sides_bpm(&db), 0.95, 0.9).unwrap());
    assert_eq!(plan::sides_bpm(&db), 92.0);
}

#[test]
fn the_assessment_still_restarts_the_lead_after_each_pause() {
    use taikowanko::ui::play::hands_for;
    let (c, parts) = assessment(92.0, Hand::R);
    let h = hands_for(&c, &groups(&c), &parts, &Default::default());
    let of = |label: &str| -> String {
        let p = parts.iter().find(|p| p.label == label).unwrap();
        c.note_range(p.start, p.end).map(|i| h[i].letter()).collect()
    };
    assert_eq!((of("Your leading hand").as_str(), of("Your other hand").as_str()), ("RLRRLRRLRRLR", "LRLLRLLRLLRL"));
}

#[test]
fn the_large_note_lesson_has_large_notes_everywhere() {
    use taikowanko::encyclopedia::LESSONS;
    let l = LESSONS.iter().find(|l| l.title == "Large notes").unwrap();
    for secs in [None, Some(60.0)] {
        assert!(plan::lesson_spec(l, secs).unwrap().chart.notes.iter().all(|n| n.big));
    }
}

#[test]
fn a_changed_habit_shows_within_one_long_song() {
    let c = drill_chart("long", 120.0, bars_to_notes(&["D-K-D-K-"; 250], 120.0, 0.0));
    let (mut h, _) = perform(&c, |i, _, _, _| Some((wobble(i), true)));
    assert!(h.len() == 1000);
    // Only the right half at first, then properly shared for the last 600.
    h.iter_mut().take(400).for_each(|x| x.zone = Some(if x.kind == Kind::Don { Zone::RightDon } else { Zone::RightKa }));
    h.iter_mut().enumerate().skip(400).for_each(|(i, x)| x.zone = Some([Zone::LeftDon, Zone::RightKa, Zone::RightDon, Zone::LeftKa][i % 4]));
    assert!(coach::insights(&h).iter().all(|i| !i.text.contains("half of the drum")));
    h.iter_mut().skip(400).for_each(|x| x.zone = Some(Zone::RightDon));
    assert!(coach::insights(&h).iter().any(|i| i.text.contains("right half of the drum")));
}

#[test]
fn nobody_recovers_in_yesterdays_song() {
    let mut db = Db::memory().unwrap();
    let c = drill_chart("s", 100.0, bars_to_notes(&["D-K-D-K-"; 6], 100.0, 0.0));
    // Seven short songs that each end on a missed note.
    for started in 0..7 {
        let (h, j) = perform(&c, |i, _, _, _| (i != 23).then_some((wobble(i), true)));
        let summary = coach::summarize(&h, &j);
        coach::save(&mut db, &NewSession { chart_key: "k", title: "t", activity: "Song", speed: 1.0, config: Default::default(), summary, stars: 1.0, started, hits: &h, simulated: false }).unwrap();
    }
    let t = coach::insights(&coach::recent_hits(&db, 9).unwrap());
    assert!(t.iter().all(|i| !i.text.contains("recover")), "{t:#?}");
}

#[test]
fn wanko_only_reacts_to_things_that_happened() {
    use taikowanko::ui::mascot::{Reaction, reaction};
    let c = drill_chart("runs", 90.0, bars_to_notes(&["DDKKDDK-", "KKDDKKD-", "DKDDKDD-", "KDKKDKK-"], 90.0, 0.0));
    let play = |f: &dyn Fn(usize) -> bool| perform(&c, |i, _, _, _| f(i).then_some((wobble(i), true))).0;
    // The last whole run is the one on the fan.
    assert_eq!(reaction(false, &play(&|i| i != 25), 0.9), Reaction::Fan("DKDDKDD".into()));
    // Every run broken, but seven clean notes after a slip.
    assert_eq!(reaction(false, &play(&|i| i != 3 && i != 11 && i != 19 && i != 27), 0.8), Reaction::Nod);
    assert_eq!(reaction(false, &play(&|i| i % 4 != 0), 0.7), Reaction::Plain("neutral"));
    assert_eq!(reaction(true, &play(&|_| true), 1.0), Reaction::Stamp);
    // Three runs are too few to make something of.
    let short: Vec<Hit> = play(&|_| true).into_iter().take(21).collect();
    assert_eq!(reaction(false, &short, 1.0), Reaction::Plain("proud"));
}

#[test]
fn an_open_loop_always_ends() {
    use taikowanko::ui::play::loop_over;
    for ramp in [true, false] {
        assert_eq!((loop_over(ramp, false, 7), loop_over(ramp, false, 8)), (None, Some(true)));
    }
    assert_eq!((loop_over(true, true, 0), loop_over(false, true, 0)), (None, Some(false)));
}

#[test]
fn recall_is_only_offered_to_cold_hands() {
    const H: i64 = 3600;
    let db = Db::memory().unwrap();
    let mut l = Ladder::new(5, 76.0, 2);
    [(28, 4), (27, 3), (9, 0)].iter().for_each(|r| l.record(block(&l, r.0, r.1)));
    runs::after_ladder(&db, &l, 0).unwrap();
    let m = runs::memory(&db);
    let played = |started| coach::Session {
        id: 0, started, chart_key: "k".into(), title: String::new(), activity: "Song".into(), speed: 1.0,
        config: Default::default(), summary: Default::default(), stars: 1.0,
    };
    assert!(runs::offered(&m, &[], 20 * H).is_some() && runs::offered(&m, &[played(18 * H)], 20 * H).is_some());
    assert!(runs::offered(&m, &[played(20 * H - 600)], 20 * H).is_none());
    // A second try keeps the old number and waits for another night.
    runs::postpone(&db, &m.probe.unwrap(), 20 * H).unwrap();
    let after = runs::memory(&db);
    assert_eq!((after.start, after.probe.unwrap().right), (m.start, Some(27)));
    assert!(runs::due(&after, 37 * H).is_none() && runs::due(&after, 39 * H).is_some());
}

#[test]
fn an_old_pass_is_never_forgotten() {
    use taikowanko::training::{Exercise, best};
    let mut db = Db::memory().unwrap();
    let t = Exercise { slot: 1, key: "k".into(), info: Default::default() };
    assert_eq!(best(&db, &t), 0.0);
    play_something(&mut db, "Exercise");
    let was = best(&db, &t);
    assert!(was > 0.8);
    let (h, j) = perform(&busy(), |_, _, _, _| None);
    let summary = coach::summarize(&h, &j);
    for started in 100..400 {
        coach::save(&mut db, &NewSession { chart_key: "other", title: "t", activity: "Song", speed: 1.0, config: Default::default(), summary: summary.clone(), stars: 2.0, started, hits: &h[..1], simulated: false }).unwrap();
    }
    assert!(coach::sessions(&db, 200).unwrap().iter().all(|s| s.chart_key != "k"));
    assert_eq!(best(&db, &t), was);
}

// ---- the long view ---------------------------------------------------------------------------

mod long_view {
    use super::*;
    use std::collections::HashMap;
    use taikowanko::history::{self, Against, Digest, Trend, View, periods};

    const DAY: i64 = 86_400;
    /// Noon in the middle of a month, so that no time zone moves a session to another month.
    const START: i64 = 1_768_478_400; // 15 January 2026

    /// One song on a given day: every `slip`th note missed, timing spread scaled by `loose`.
    fn song(db: &mut Db, day: i64, c: &Chart, key: &str, stars: f64, slip: usize, loose: f64) {
        let (h, j) = perform(c, |i, _, _, _| (i % slip != 0).then_some((wobble(i) * loose, true)));
        let summary = coach::summarize(&h, &j);
        coach::save(db, &NewSession { chart_key: key, title: key, activity: "Song", speed: 1.0, config: Default::default(), summary, stars, started: START + day * DAY, hits: &h, simulated: false }).unwrap();
    }

    fn view(db: &Db, a: Against) -> View {
        let s = coach::sessions(db, usize::MAX).unwrap();
        let d: HashMap<i64, Digest> = s.iter().map(|s| (s.id, Digest::of(s, &coach::session_hits(db, s.id).unwrap()))).collect();
        View::new(&s, &history::days(db).unwrap(), &d, a)
    }

    fn trend(v: &View, what: &str) -> Trend {
        v.changes.iter().find(|c| c.what == what).unwrap_or_else(|| panic!("{what} in {:?}", v.changes)).trend
    }

    #[test]
    fn then_and_now_never_overlap() {
        assert_eq!(periods(0, 6 * DAY, Against::Start), None);
        for days in [7, 20, 60, 400] {
            for a in [Against::Start, Against::MonthBefore] {
                let (then, now) = periods(0, days * DAY, a).unwrap();
                assert!(then.0 < then.1 && then.1 <= now.0 && now.1 == days * DAY + 1, "{days} {then:?} {now:?}");
                assert!(then.0 >= 0 || a == Against::MonthBefore);
                assert!(then.1 - then.0 <= 30 * DAY && then.1 - then.0 == now.1 - now.0);
            }
        }
    }

    #[test]
    fn nothing_is_too_old_to_be_seen() {
        let mut db = Db::memory().unwrap();
        let c = busy();
        (0..260).for_each(|d| song(&mut db, d, &c, "k", 2.0, 9, 1.0));
        let v = view(&db, Against::Start);
        assert_eq!((v.line.len(), v.days, v.notes), (260, 260, 260 * c.notes.len()));
        assert_eq!((v.months.len(), v.months[0].name.as_str(), v.months[9].name.as_str()), (10, "October 2026", "January 2026"));
        assert_eq!((v.again[0].plays, v.again[0].first.0.as_str()), (260, "15 January"));
        assert!(v.two_views && v.changes.iter().all(|c| c.trend == Trend::Same), "{:?}", v.changes);
        assert!((v.months[0].level.unwrap() - coach::estimate_level(&db).stars).abs() < 1e-6, "one level everywhere");
    }

    #[test]
    fn progress_is_found_and_so_is_rust() {
        let run = |a: (usize, f64), b: (usize, f64)| {
            let mut db = Db::memory().unwrap();
            (0..8).for_each(|d| song(&mut db, d, &busy(), "k", 2.0, a.0, a.1));
            (50..58).for_each(|d| song(&mut db, d, &busy(), "k", 2.0, b.0, b.1));
            view(&db, Against::Start)
        };
        let v = run((4, 6.0), (30, 1.0));
        assert_eq!((trend(&v, "Notes hit"), trend(&v, "Timing spread"), trend(&v, "Working level")), (Trend::Better, Trend::Better, Trend::Better), "{:?}", v.changes);
        // Three quarters of the notes were hit then, so no speed held; now it does.
        assert_eq!(trend(&v, "Fastest groups of 3 or 4"), Trend::Better, "{:?}", v.changes);
        assert_eq!(v.remark().0, "proud");
        let v = run((30, 1.0), (4, 6.0));
        assert_eq!((trend(&v, "Notes hit"), trend(&v, "Timing spread"), trend(&v, "Fastest groups of 3 or 4")), (Trend::Worse, Trend::Worse, Trend::Worse), "{:?}", v.changes);
        assert_eq!(v.remark().0, "encouraging");
    }

    #[test]
    fn harder_songs_do_not_look_like_a_step_back() {
        // The same hands: slow notes all hit, fast ones missed now and then. Later songs have more fast ones.
        let bars = |b: &str| drill_chart("c", 120.0, bars_to_notes(&vec![b; 40], 120.0, 0.0));
        let (easy, hard) = (bars("D---D---DDD-K---"), bars("DDD-DDD-DDD-K---"));
        let mut db = Db::memory().unwrap();
        for d in (0..6).chain(50..56) {
            let c = if d < 6 { &easy } else { &hard };
            let (h, j) = perform(c, |i, _, g, _| (g.len() == 1 || i % 3 != 0).then_some((wobble(i), true)));
            let summary = coach::summarize(&h, &j);
            coach::save(&mut db, &NewSession { chart_key: "k", title: "k", activity: "Song", speed: 1.0, config: Default::default(), summary, stars: 2.0, started: START + d * DAY, hits: &h, simulated: false }).unwrap();
        }
        let raw: Vec<f64> = coach::sessions(&db, 99).unwrap().iter().map(|s| s.summary.accuracy).collect();
        assert!(raw[0] < raw[11] - 0.05, "the raw numbers did fall: {raw:?}");
        assert_ne!(trend(&view(&db, Against::Start), "Notes hit"), Trend::Worse);
    }

    #[test]
    fn a_single_evening_proves_nothing() {
        let mut db = Db::memory().unwrap();
        song(&mut db, 0, &busy(), "k", 2.0, 4, 6.0);
        assert!(view(&db, Against::Start).changes.is_empty());
        song(&mut db, 30, &busy(), "k", 2.0, 40, 1.0);
        let v = view(&db, Against::Start);
        assert!(["Notes hit", "Timing spread", "Working level"].iter().all(|w| trend(&v, w) == Trend::Open), "{:?}", v.changes);
        // Two months off: no month before, but the start is still there.
        song(&mut db, 100, &busy(), "k", 2.0, 40, 1.0);
        let v = view(&db, Against::MonthBefore);
        assert!(v.changes.is_empty() && !v.now.is_empty() && v.then.is_empty());
        assert_eq!(view(&Db::memory().unwrap(), Against::Start), View::default());
    }

    #[test]
    fn a_new_sound_offset_is_not_steadier_timing() {
        let mut db = Db::memory().unwrap();
        for d in (0..6).chain(50..56) {
            let late = if d < 6 { 35.0 } else { 0.0 };
            let (h, j) = perform(&busy(), |i, _, _, _| Some((wobble(i) + late, true)));
            let summary = coach::summarize(&h, &j);
            coach::save(&mut db, &NewSession { chart_key: "k", title: "k", activity: "Song", speed: 1.0, config: Default::default(), summary, stars: 2.0, started: START + d * DAY, hits: &h, simulated: false }).unwrap();
        }
        assert_eq!(trend(&view(&db, Against::Start), "Timing spread"), Trend::Same);
    }

    #[test]
    fn a_long_stretch_of_drills_does_not_reset_the_level() {
        let mut db = Db::memory().unwrap();
        (0..10).for_each(|d| song(&mut db, d, &busy(), "k", 3.0, 30, 1.0));
        let before = coach::estimate_level(&db).stars;
        assert!(before > 2.5);
        (10..90).for_each(|d| song(&mut db, d, &busy(), "drill:x", 0.0, 9, 1.0));
        assert_eq!(coach::estimate_level(&db).stars, before);
        let (h, _) = perform(&busy(), |i, _, _, _| Some((wobble(i), true)));
        coach::save(&mut db, &NewSession { chart_key: "a", title: "a", activity: "Assessment", speed: 1.0, config: Default::default(), summary: Default::default(), stars: 0.0, started: START - DAY, hits: &h, simulated: false }).unwrap();
        assert_eq!(coach::last_assessment(&db).unwrap().map(|s| s.started), Some(START - DAY));
    }
}

// ---- finding songs ---------------------------------------------------------------------------

#[test]
fn installations_are_found_even_when_their_songs_were_moved() {
    let t = Tmp::new("places");
    let at = |p: &str| t.0.join(p);
    let dir = |p: &str| std::fs::create_dir_all(at(p)).unwrap();
    for d in ["roaming/osu", "big drive/lazer 楽/files", "stable/Songs", "moved/Songs", "elsewhere/maps", "odd/Songs", "empty"] {
        dir(d);
    }
    // lazer: only a pointer in the usual place, the library itself on another drive.
    std::fs::write(at("big drive/lazer 楽/client.realm"), "x").unwrap();
    std::fs::write(at("roaming/osu/storage.ini"), format!("FullPath = {}\r\n", at("big drive/lazer 楽").display())).unwrap();
    // stable: one as installed, one with its own songs folder, one whose setting points nowhere.
    std::fs::write(at("stable/osu!.me.cfg"), "# osu!\r\nBeatmapDirectory = Songs\r\n").unwrap();
    std::fs::write(at("moved/osu!.me.cfg"), format!("Volume = 3\r\nBeatmapDirectory = {}\r\n", at("elsewhere/maps").display())).unwrap();
    std::fs::write(at("odd/osu!.me.cfg"), "BeatmapDirectory = Q:\\gone\r\n").unwrap();
    let v = library::found(vec![at("roaming/osu"), at("none")], ["stable", "moved", "odd", "empty", "none", "stable"].map(at).to_vec());
    let want = [(SourceKind::Lazer, "big drive/lazer 楽"), (SourceKind::Stable, "stable/Songs"), (SourceKind::Stable, "elsewhere/maps"), (SourceKind::Stable, "odd/Songs")];
    assert_eq!(v.iter().map(|s| (s.kind, s.path.clone())).collect::<Vec<_>>(), want.map(|(k, p)| (k, library::real(at(p)))));
    assert!(v.iter().all(|s| !s.path.to_string_lossy().starts_with(r"\\?")), "FFmpeg cannot open those");
}

#[test]
fn a_downloaded_osz_is_enough_to_play() {
    use std::io::Write;
    let t = Tmp::new("osz");
    let file = t.0.join("123 Someone - 夜 (1).osz");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
    let mut c = busy();
    c.meta.audio = "Audio.MP3".into();
    for (n, b) in [("Someone - Test (Mapper) [Oni].osu", c.to_osu().into_bytes()), ("audio.mp3", b"sound".to_vec())] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&b).unwrap();
    }
    z.finish().unwrap();
    let mut db = Db::memory().unwrap();
    // The file by itself, as when it is dropped on the window.
    let s = Source { kind: SourceKind::Folder, path: library::real(file.clone()), enabled: true };
    let r = library::index(&mut db, std::slice::from_ref(&s), &Progress::default()).unwrap();
    assert_eq!((r.added, r.errors.len()), (1, 0));
    let e = &library::entries(&db, "").unwrap()[0];
    assert_eq!(e.load().unwrap().notes.len(), c.notes.len());
    assert_eq!(e.audio.as_ref().unwrap().read().unwrap(), b"sound");
}
