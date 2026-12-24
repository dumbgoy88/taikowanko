//! The pattern library: what each group looks like, how to count it and how to play it.
//! Hand-by-hand advice is derived from the sticking so text, diagram and animation always agree.

use crate::chart::Kind;
use crate::pattern::{Hand, Subdiv, alternate_from, parse_colors};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Three,
    Triplets,
    Four,
    Five,
    Seven,
    Streams,
    Offbeat,
    Compound,
}

impl Category {
    pub const ALL: [(Category, &'static str); 8] = [
        (Category::Three, "Three-note bursts"),
        (Category::Triplets, "Real triplets"),
        (Category::Four, "Four notes"),
        (Category::Five, "Five-note bursts"),
        (Category::Seven, "Seven-note bursts"),
        (Category::Offbeat, "Off-beat entrances"),
        (Category::Streams, "Streams and pairs"),
        (Category::Compound, "Longer phrases"),
    ];
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|c| c.0 == self).unwrap().1
    }
}

#[derive(Clone, Debug)]
pub struct Pattern {
    /// Bar text, one character per grid cell: D, K or '-'.
    pub bar: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub subdiv: Subdiv,
    pub tip: &'static str,
    pub mistake: &'static str,
    /// Sensible first practice tempo.
    pub bpm: f64,
}

impl Pattern {
    /// The notes without rests.
    pub fn colors(&self) -> String {
        self.bar.chars().filter(|c| *c == 'D' || *c == 'K').collect()
    }
    /// Notes of the first unbroken group only: what to look for in real charts.
    pub fn core(&self) -> String {
        self.bar.trim_start_matches('-').split('-').next().unwrap_or("").to_string()
    }
    pub fn cells_per_beat(&self) -> usize {
        match self.subdiv {
            Subdiv::Triplet => 3,
            Subdiv::Eighth => 2,
            _ => 4,
        }
    }
    /// Hands with the lead restarting after each rest, or alternating straight through.
    pub fn hands(&self, lead: Hand, reset: bool) -> Vec<Hand> {
        let mut out = Vec::new();
        let (mut h, mut gap) = (lead, 0);
        for c in self.bar.chars() {
            if c == '-' {
                gap += 1;
                continue;
            }
            if reset && gap > 0 {
                h = lead;
            }
            gap = 0;
            out.push(h);
            h = h.flip();
        }
        out
    }
}

const fn p(bar: &'static str, name: &'static str, category: Category, subdiv: Subdiv, bpm: f64, tip: &'static str, mistake: &'static str) -> Pattern {
    Pattern { bar, name, category, subdiv, tip, mistake, bpm }
}

use Category::*;
use Subdiv::*;

pub const PATTERNS: &[Pattern] = &[
    p("DDD-", "All centre", Three, Sixteenth, 80.0, "Three small bounces in one place. The third lands on the \"and\" and wants a touch more weight. Start here: only the rhythm is new.", "Hitting all three hard. The middle note belongs to your weaker hand and only needs to be there, not to be loud."),
    p("DDK-", "Centre, centre, rim", Three, Sixteenth, 72.0, "Say \"don-don-ka\". The lead hand opens on the centre and closes on the rim, so it starts travelling outward as soon as its first note bounces.", "Rushing the rim. The lead hand feels late because it has further to go, so it jumps early. Let the other hand's Don set the pace."),
    p("DKD-", "Rim in the middle", Three, Sixteenth, 72.0, "The easiest mixed burst for the hands: each stick stays in its own zone. Lead hand centre, other hand parked over the rim before the burst begins.", "Looking for the rim after the first Don. Park the second stick early."),
    p("DKK-", "Centre, then two rims", Three, Sixteenth, 72.0, "The lead hand goes centre to rim while the other hand covers the first rim note. Think of one Don with a two-note answer: \"don, ka-ka\".", "Playing the second rim note with the same hand as the first. That is a double on one arm, and it falls behind as soon as the tempo rises."),
    p("KDD-", "Rim opens", Three, Sixteenth, 72.0, "Lead stick waits over the rim, then falls inward. Coming back to the centre is the shorter, easier direction: let gravity do it.", "Starting on the centre out of habit. Ready the lead stick over the rim as soon as you see blue first."),
    p("KDK-", "Centre in the middle", Three, Sixteenth, 72.0, "Mirror image of DKD. Lead hand stays on the rim for both strokes, other hand drops one Don between them.", "Letting the lead hand drift inward so its second Ka catches the centre instead."),
    p("KKD-", "Two rims, then centre", Three, Sixteenth, 72.0, "Both sticks out, then the lead hand comes home. The landing Don is on the \"and\": aim the whole burst at it.", "Leaving the second Ka weak or missing. The off hand needs to be over its rim before the burst starts, not on the way there."),
    p("KKK-", "All rim", Three, Sixteenth, 76.0, "The same three bounces as DDD, further out. Turn both wrists outward slightly and keep the arms where they were.", "Reaching with the elbows. If your shoulders move, the sticks are travelling too far."),
    p("DDD", "Triplet, one colour", Triplets, Triplet, 84.0, "Three even notes that fill a whole beat, with no rest after them. Count \"1 trip let 2 trip let\". The next beat starts with your other hand if you keep alternating.", "Squeezing them into a burst. A triplet has no gap at the end: note four arrives as evenly as notes two and three."),
    p("DKK", "Triplet, accent on the beat", Triplets, Triplet, 80.0, "Don marks the beat, two lighter Ka fill it. This is the shuffle feel of many festival songs.", "Speeding up through the two Ka. Keep the space before the next Don the same size as the others."),
    p("DDK", "Triplet with a lift", Triplets, Triplet, 80.0, "The last third of each beat goes to the rim and leads into the next one.", "Hearing it as \"16ths plus a rest\". Compare it side by side with the DDK burst at the same tempo."),
    p("DKDK----", "Alternating four", Four, Sixteenth, 72.0, "Each hand owns one zone. Park the sticks and just alternate: hands do not travel at all.", "Swapping zones between hands halfway when the count slips."),
    p("DDKK----", "Two and two", Four, Sixteenth, 70.0, "Two on the centre, two on the rim. Both hands move outward together, one after the other, like a door opening.", "Moving both sticks at once. The second hand still has a Don to play when the first leaves."),
    p("KKDD----", "Two rims, two centres", Four, Sixteenth, 70.0, "The door closing: both sticks fall inward in turn.", "Hurrying the change. The two halves are the same length."),
    p("DDDD----", "Straight four", Four, Sixteenth, 74.0, "An even group ends on your weaker hand, so the next group would start on the same hand that led this one. That makes fours easier to chain than threes.", "Adding a fifth note. Stop the motion by letting both sticks bounce up."),
    p("DDK-DDK-", "DDK twice", Four, Sixteenth, 72.0, "Two bursts with a small breath. With a restarting lead both are played the same way. If you alternate straight through, the second starts on the other hand.", "Losing track of which hand is next. Choose restarting or alternating before you begin, and stay with it."),
    p("DDDDD---", "Straight five", Five, Sixteenth, 70.0, "Starts and ends on the same hand. Feel two beats: the first and last notes are your posts, the three between are a ripple.", "Tensing the forearm to get through it. Slow down until the sticks bounce by themselves."),
    p("DDKDD---", "Rim in the middle", Five, Sixteenth, 66.0, "The lead hand plays centre, rim, centre. The other hand just repeats Don. Practise the lead hand's path alone at half speed first.", "Letting the other hand follow out to the rim."),
    p("DKDKD---", "Alternating five", Five, Sixteenth, 68.0, "One hand per zone, no travel. Reads harder than it plays.", "Trying to read every note. Look for \"alternating, starts red, five\"."),
    p("KDDDK---", "Rim posts", Five, Sixteenth, 66.0, "Rim, three centres, rim. The lead hand plays out, in, out.", "Losing the last Ka. Begin moving out right after the lead hand's Don."),
    p("DDDKK---", "Three and two", Five, Sixteenth, 66.0, "Split it: a DDD burst whose landing note runs into two rims.", "Playing the two halves with a gap between them."),
    p("DDDDDDD-", "Straight seven", Seven, Sixteenth, 66.0, "Think 4 + 3: landing on the beat halfway gives you a checkpoint.", "Slowing down in the middle. Aim for the fifth note, which falls on the beat."),
    p("DDKDDKD-", "Two DDKs and out", Seven, Sixteenth, 60.0, "Three plus three plus one. Because the threes flip your hands, the first Ka is on the lead hand and the second on the other.", "Expecting both rims on the same hand. Walk through it slowly once and watch the hands cross over."),
    p("KDKDKDK-", "Alternating seven", Seven, Sixteenth, 64.0, "One zone per hand, starting and ending outside.", "Speeding up. Alternating patterns feel effortless and tend to run away."),
    p("-DDD", "Off the beat, landing on it", Offbeat, Sixteenth, 68.0, "The three notes are \"e & a\", and the next beat is silent or starts something new. Tap the empty beat with your foot, then play.", "Starting on the beat instead of after it. Say \"(one) e and a\"."),
    p("--DDD---", "Pickup across the beat", Offbeat, Sixteenth, 68.0, "Begins on the \"and\" and lands exactly on the next beat. The landing note is the strong one. Many songs use this to enter a chorus.", "Hearing the first note as the beat. The accent is at the end: da-da-DUM."),
    p("--DDK---", "Pickup into a rim", Offbeat, Sixteenth, 66.0, "Same crossing, but the note on the beat is a Ka. Lead hand: Don on the \"and\", Ka on the beat.", "Being early on the Ka because it feels like the end of a phrase."),
    p("-D-D-D-D", "Every off-beat", Offbeat, Eighth, 90.0, "Only the \"and\" of each beat. Breathe or tap on the beats themselves, so your body still plays every one.", "Sliding onto the beat after a bar or two. Restart instead of chasing it."),
    p("DDDDDDDDDDDDDDDD", "Straight stream", Streams, Sixteenth, 58.0, "Even alternation for a whole bar. The goal is that both hands sound the same.", "Pushing for speed. A stream is a relaxation exercise: stop as soon as your grip hardens."),
    p("DDKKDDKKDDKKDDKK", "Repeating pairs", Streams, Sixteenth, 56.0, "Both hands go out, both hands come in. Each hand plays Don, Ka, Don, Ka.", "Thinking in single notes. Think \"in, out, in, out\" in half-beats."),
    p("DKDKDKDKDKDKDKDK", "Alternating stream", Streams, Sixteenth, 60.0, "One hand per zone for the whole bar. Good for hearing whether your hands are equally strong.", "The rim hand lagging. Give it a little less height, not more force."),
    p("DDKDDKDDKDDKD---", "Threes inside fours", Streams, Sixteenth, 54.0, "DDK repeated without rests. The colours come in threes but the beat is in fours, so the rim lands somewhere new each time.", "Losing the beat to the pattern. Keep a foot on the beat and let the colours float over it."),
    p("D-D-DDK-", "Two steps and a burst", Compound, Sixteenth, 72.0, "Two 8ths, then DDK on beat two. This shape is everywhere in 2.5-star charts.", "Rushing into the burst. The space before it is the same as between the first two notes."),
    p("DDK-D-K-", "Burst and two steps", Compound, Sixteenth, 72.0, "The burst comes first, then walk out of it. The Don after the burst is where people fall behind.", "Celebrating the burst and missing the next note."),
    p("D-DDK-D-KKD-D---", "One full phrase", Compound, Sixteenth, 66.0, "Say it: don, don-don-ka, don, ka-ka-don, don. Two bursts tied together by single notes.", "Reading it as twelve notes. It is five things."),
    p("D-K-D-K-DDK-K---", "Question and answer", Compound, Sixteenth, 70.0, "Four calm 8ths, then the reply. Use the calm half to look at what is coming.", "Watching the notes you are already playing."),
];

/// "Right hand: Don, then Ka. Left hand: Don."
pub fn hand_breakdown(colors: &str, hands: &[Hand], lead: Hand) -> String {
    let ks = parse_colors(colors);
    let list = |h: Hand| {
        let v: Vec<&str> = ks.iter().zip(hands).filter(|(_, x)| **x == h).map(|(k, _)| if *k == Kind::Don { "Don" } else { "Ka" }).collect();
        match v.len() {
            0 => "rests".to_string(),
            n if n > 1 && v.iter().all(|x| *x == v[0]) => format!("{} ×{n}, never leaves that zone", v[0]),
            _ => v.join(", then "),
        }
    };
    let nm = |h: Hand| if h == Hand::R { "Right hand" } else { "Left hand" };
    format!("{}: {}.  {}: {}.", nm(lead), list(lead), nm(lead.flip()), list(lead.flip()))
}

/// Three-note patterns by colour, for quick lookup from charts and advice.
pub fn find(colors: &str, subdiv: Subdiv) -> Option<&'static Pattern> {
    let trip = subdiv == Subdiv::Triplet;
    PATTERNS.iter().find(|p| p.core() == colors && (p.subdiv == Subdiv::Triplet) == trip)
}

pub fn default_hands(colors: &str, lead: Hand) -> Vec<Hand> {
    alternate_from(colors.len(), lead)
}

pub struct Lesson {
    pub title: &'static str,
    pub chapter: &'static str,
    pub intro: &'static str,
    pub points: &'static [(&'static str, &'static str)],
    pub figure: Figure,
    pub practice: Option<Practice>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Figure {
    Posture,
    Heights,
    Grip,
    Rebound,
    Zones,
    Travel,
    LeadReset,
    Alternate,
    Doubles,
    Big,
    Stream,
    CrossZone,
}

/// An exercise attached to a lesson: bar text, BPM, repeats.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Practice {
    pub label: &'static str,
    pub bars: &'static [&'static str],
    pub bpm: f64,
    pub repeat: usize,
}

pub const LESSONS: &[Lesson] = &[
    Lesson {
        chapter: "Setting up",
        title: "Where to put the drum",
        intro: "Good placement removes most of the effort before you play a note. The test is simple: let your arms hang, bend your elbows, and the stick tips should already be over the drum.",
        points: &[
            ("Sitting or standing", "Both work. Standing makes it easier to keep your shoulders loose and is how the arcade game is played. Sitting is steadier for long sessions, as on a drum stool. If you sit, sit on the front half of the seat with your feet flat."),
            ("Height", "The playing surface sits a little below your elbows, so your forearms slope gently down. If you have to lift your shoulders it is too high. If you stoop, it is too low."),
            ("Distance", "Close enough that your elbows stay near your ribs, slightly in front of them. If your arms are nearly straight when you hit the far rim, move closer."),
            ("Angle", "The TDC10's own stand tilts it about 40 degrees. The arcade drum is steeper, around 55. Shallower is fine at home. If your sticks strike with the tip only, or scrape, change the tilt and not your wrists."),
            ("Keep it still", "A drum that creeps away makes you reach without noticing. Put it on something grippy."),
        ],
        figure: Figure::Posture,
        practice: None,
    },
    Lesson {
        chapter: "Setting up",
        title: "Common placement mistakes",
        intro: "The three figures play the same note. Only the first can do it for half an hour.",
        points: &[
            ("Too high", "Shoulders rise and the arms do the work the wrists should do. Neck and upper back tire first."),
            ("Too far", "Elbows straighten, you lean in, and every rim hit becomes a lunge."),
            ("A quick reset", "Before each song: breathe out, drop your shoulders, shake your hands once, and check that the tips hover over the drum without effort."),
            ("If something hurts", "Stop. Tired is normal, pain is not. Do not play through wrist, elbow or shoulder pain. Rest, and get it looked at if it returns."),
        ],
        figure: Figure::Heights,
        practice: None,
    },
    Lesson {
        chapter: "Holding the bachi",
        title: "A loose grip",
        intro: "Hold the stick the way you would hold a small bird: it cannot fly off, and it is not being squeezed.",
        points: &[
            ("The hinge", "Pinch with your thumb and the side of your index finger, roughly a third of the way up from the end. The stick pivots there."),
            ("The cushion", "The other three fingers rest against the stick without clamping. They catch the bounce and send it back."),
            ("How tight?", "Tight enough that it does not slip. If your knuckles are pale or the stick makes a dull thud, loosen up."),
            ("Coming from a drum kit", "Matched grip carries over directly. Bachi are thicker and heavier at the tip and the surface is less springy than a snare, so you give a little more wrist and expect a little less bounce."),
            ("Another way", "Some players hold more with the little-finger side and leave the front loose. It reaches the rim easily but is less precise in fast bursts. Try both for a few days."),
        ],
        figure: Figure::Grip,
        practice: Some(Practice { label: "Slow, loose strokes", bars: &["D-D-D-D-", "K-K-K-K-"], bpm: 80.0, repeat: 4 }),
    },
    Lesson {
        chapter: "Striking",
        title: "Let it bounce",
        intro: "Think of dropping the stick, not hitting with it. It falls, touches, and comes back up on its own. That return is the start of your next stroke, for free.",
        points: &[
            ("Throw, then release", "A small flick of the wrist starts it. Relax your fingers at the moment of contact."),
            ("What pressing does", "If you push into the drum, the stick stays down, your arm has to lift it, and the next note is late. Fast bursts become impossible at any strength."),
            ("Height is volume", "Lower strokes are quieter and faster. For bursts, keep the tips within a hand's width of the surface."),
            ("On a home drum", "A 10-inch controller returns less than a real skin. Help it with a little finger, not with more force."),
            ("Light is enough", "The sensors need surprisingly little. If soft hits do not register, raise the sensitivity in the drum's own app before you hit harder."),
        ],
        figure: Figure::Rebound,
        practice: Some(Practice { label: "Bounce and listen", bars: &["D---D---", "D-D-D---"], bpm: 84.0, repeat: 4 }),
    },
    Lesson {
        chapter: "Striking",
        title: "Centre and rim",
        intro: "Red notes are Don: the middle of the drum. Blue notes are Ka: the outer edge. Each side of the drum has its own sensor, so there are four zones.",
        points: &[
            ("Don", "Aim for the middle of each half, not the exact centre line. That leaves room for error on every side."),
            ("Ka", "Strike the raised edge with the side of the stick, a little behind the tip, so you catch the rim even if your aim is slightly off."),
            ("Stay clear of the border", "On the TDC10 the rim sensor reaches inward. A Don that lands near the edge can register as Ka. If you see blue flashes on red notes, aim further in."),
            ("Left and right", "The game accepts either side for any note. Using both sides is about giving your hands time, not about rules."),
        ],
        figure: Figure::Zones,
        practice: Some(Practice { label: "Find all four zones", bars: &["DDKK", "KKDD", "DKDK"], bpm: 80.0, repeat: 3 }),
    },
    Lesson {
        chapter: "Striking",
        title: "Moving between zones",
        intro: "The rim should be a turn of the wrist away, not a trip. If your feedback says that switching colours costs you accuracy, start here.",
        points: &[
            ("Hover in between", "Between notes, keep the tips above the border of the two zones. Both are then equally close."),
            ("Turn, do not reach", "To play Ka, let the forearm roll outward, as if checking a watch from the other side. Your elbow stays where it is."),
            ("Lean, just slightly", "If the rim keeps slipping away from one hand, lean your upper body a finger's width toward it."),
            ("Move early", "The stick should leave for its next zone as it bounces off the last note. Waiting until the next note is near is what makes you late."),
        ],
        figure: Figure::Travel,
        practice: Some(Practice { label: "In and out", bars: &["D-K-D-K-", "DDKKDDKK", "D-K-DKDK"], bpm: 76.0, repeat: 4 }),
    },
    Lesson {
        chapter: "Striking",
        title: "Avoiding double and stray hits",
        intro: "Extra inputs usually come from one of three places, and each has a different fix.",
        points: &[
            ("The stick bounces twice", "A stiff wrist lets the tip chatter. Loosen your grip, or lift the stick away after contact."),
            ("The other hand rests", "A resting stick picks up vibration. Hover it, do not park it on the drum."),
            ("The other zone fires", "A hard Don can shake the rim sensor. Hit softer, further from the border, or lower that sensor's sensitivity in the drum's app."),
            ("Find out which", "The Controller page shows the gaps between hits and flags suspicious pairs, so you do not have to guess."),
        ],
        figure: Figure::CrossZone,
        practice: None,
    },
    Lesson {
        chapter: "Sticking",
        title: "Leading with one hand",
        intro: "Every group starts with your stronger hand, and you alternate inside it. Japanese players call this 利き手始動 (kikite shidō). It is the friendliest way into bursts.",
        points: &[
            ("Why it helps", "DDK always feels the same: strong, weak, strong. You learn one movement per pattern instead of two."),
            ("When to reset", "Whenever there is a gap of about half a beat or more. Your hand has time to come back."),
            ("The cost", "The leading hand plays more notes, so it tires in dense songs. When groups follow closely there is no time to reset."),
            ("Suggested use", "Learn new patterns this way. Start mixing in alternation when bursts come back to back."),
        ],
        figure: Figure::LeadReset,
        practice: Some(Practice { label: "Restart the lead", bars: &["DDD-DDD-DDD-----", "DDK-DDK-DDK-----"], bpm: 72.0, repeat: 3 }),
    },
    Lesson {
        chapter: "Sticking",
        title: "Alternating throughout",
        intro: "Right, left, right, left, whatever the notes do. This is 交互 (kōgo), the long-term foundation for anything fast.",
        points: &[
            ("Why it helps", "Work is shared equally and no hand ever plays twice in a row. Streams stop being a special case."),
            ("What changes", "After an odd group the next one begins on the other hand. DDK DDK becomes right-left-right, then left-right-left."),
            ("How to learn it", "Begin with 8th notes on easy songs, where you have time to think. Then practise three-note bursts starting on each hand separately."),
            ("Which is right?", "Neither. Many strong players alternate in dense parts and restart after rests. Use whichever leaves you relaxed."),
        ],
        figure: Figure::Alternate,
        practice: Some(Practice { label: "Both hands lead", bars: &["DDD-DDD-DDD-DDD-", "DDK-DDK-KKD-KKD-"], bpm: 68.0, repeat: 3 }),
    },
    Lesson {
        chapter: "Sticking",
        title: "When one hand plays twice",
        intro: "Two notes with the same hand can be the relaxed choice when there is time for it, and a trap when there is not.",
        points: &[
            ("Fine", "Slow 8ths and quarter notes. One arm can keep a steady pulse while the other rests."),
            ("Risky", "Inside 16th-note bursts. A double there needs a controlled second bounce, which small controllers do not give reliably."),
            ("A useful split", "Beginners on むずかしい charts sometimes keep one hand for red and one for blue. It clears songs quickly but breaks on DDK and KKD, so treat it as temporary."),
        ],
        figure: Figure::Doubles,
        practice: None,
    },
    Lesson {
        chapter: "Sticking",
        title: "Large notes",
        intro: "Large notes want both hands in the same zone at the same moment. One hand still counts as a hit, so they are never a reason to panic.",
        points: &[
            ("Both together", "Raise both sticks to the same height and let them fall together. Matching height matters more than force."),
            ("Within 30 ms", "That is the window osu! allows between the two hands for the bonus."),
            ("In a busy passage", "Take it with one hand and keep your place. Being ready for the next note is worth more."),
            ("Afterwards", "Both hands are free, so restart with your lead hand."),
        ],
        figure: Figure::Big,
        practice: Some(Practice { label: "Both hands together", bars: &["D---D---", "K---K---"], bpm: 80.0, repeat: 3 }),
    },
    Lesson {
        chapter: "Sticking",
        title: "Long runs without tensing up",
        intro: "A long run is a relaxation test. Speed comes from smaller movements, never from more muscle.",
        points: &[
            ("Shrink it", "Halve the height of your strokes as the tempo rises."),
            ("Divide it", "Feel groups of four, with the first of each on a beat. Only those need attention."),
            ("Watch for the squeeze", "When your forearm starts to burn you have been gripping for a while. Slow down 10% and shake out."),
            ("Short and often", "Ten seconds clean, ten seconds rest. That builds more than one long struggle."),
        ],
        figure: Figure::Stream,
        practice: Some(Practice { label: "Four bars even, one bar rest", bars: &["DDDDDDDDDDDDDDDD", "D---------------"], bpm: 64.0, repeat: 4 }),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_three_note_combinations_are_present_once() {
        let mut v: Vec<String> = PATTERNS.iter().filter(|p| p.category == Three).map(|p| p.colors()).collect();
        v.sort();
        assert_eq!(v, ["DDD", "DDK", "DKD", "DKK", "KDD", "KDK", "KKD", "KKK"]);
        assert!(PATTERNS.iter().filter(|p| p.category == Three).all(|p| p.subdiv == Sixteenth));
        assert!(PATTERNS.iter().filter(|p| p.category == Triplets).all(|p| p.subdiv == Triplet));
    }

    #[test]
    fn hand_advice_matches_the_sticking() {
        let h = alternate_from(3, Hand::R);
        assert_eq!(hand_breakdown("DDK", &h, Hand::R), "Right hand: Don, then Ka.  Left hand: Don.");
        assert_eq!(hand_breakdown("DKD", &h, Hand::R), "Right hand: Don ×2, never leaves that zone.  Left hand: Ka.");
        let two = PATTERNS.iter().find(|p| p.bar == "DDK-DDK-").unwrap();
        assert_eq!(two.hands(Hand::R, true), [Hand::R, Hand::L, Hand::R, Hand::R, Hand::L, Hand::R]);
        assert_eq!(two.hands(Hand::R, false), [Hand::R, Hand::L, Hand::R, Hand::L, Hand::R, Hand::L]);
    }
}
