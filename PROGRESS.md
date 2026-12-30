# Progress

State on 30 December 2026: version 0.5.0, with players, runs that follow the player, next-day recall, a view of everything since the start, and a Windows beta. All five phases are in place.

## Works, and how it was checked

| Area | Check |
|---|---|
| Reading osu!lazer | 110 sets, 1468 files, identical to the official Realm library |
| Judging | osu!'s own counts reproduced exactly on 5 of 6 local replays, one hit off on the sixth |
| Star ratings | within 0.012★ of lazer below 2.6★ (80 charts) |
| Audio clock | 0.15 ms worst deviation on the real PipeWire/HDMI output |
| Slow playback | drum attacks stay within about 1 ms at 50–90% |
| Frame pacing | real Wayland window, 4K at scale 2: 8.33 ms median, 8.38 ms at the 99th percentile |
| Idle cost | about 1.4% of one core on Home |
| Practice set | six charts from the installed library, each inside its target range |
| Generator | two 90 s charts from a local FLAC through the installed Mapperatorinator, plus a cancelled run |
| Whole flow | assessment, song, loop and results played by a scripted player through the real input path |
| Players | real screens driven by a script on a copy of real data: add a friend, play, switch back with the drum; the first player's level, sessions and advice were unchanged |
| Colour runs, recall | tempo rules, next-day clock and stopping tested with scripted results; played through by a scripted player. Not yet played on the drum |
| Then and now | made-up histories with known progress, rust, harder songs and a new audio offset; 1,005 made-up sessions on screen. Real data is still too young to compare |
| Windows beta | the packaged program under Wine: all tests, osu!lazer and plain .osz libraries, file dialog, OpenGL, playing and loops by a scripted player, key presses. Never on real Windows |
| Tests | 86 automated tests on synthetic data |
| Independent review | Codex reviewed timing, judging, statistics and file handling; all 20 findings were confirmed and fixed |

## Not verified

- The real drum works: 551 hits over three sessions on 23 December, all four zones, no suspected
  double triggers. Hard hits and fast rolls on the Controller page are still worth a look.
- Calibration has not been run with real taps. Average timing was within 13 ms without it.
- osu!stable, Flatpak and Wine locations follow known layouts, but only lazer exists on this machine.
- Game-pad modes of the drum (Switch, Xbox) are supported in code and untested.
- Windows: no real Windows computer or drum yet. Sound delay, key timing and the drum's name there are
  untested, as is an osu!stable installation.
- Whether the lessons and exercises actually help. That is what the next weeks are for.

## Known limits

- Ratings above about 3★ differ slightly from the newest lazer algorithm. Original charts show
  lazer's own value; simplified ones are calculated here.
- "What it might mean" in *Why these notes?* is guesswork from loudness in three bands. It cannot
  tell a voice from a guitar, and says so.
- Tempo detection for songs without charts assumes one steady tempo. Corrections are saved.
- Replays played with mods are skipped.
- Scroll changes in charts are always flattened during practice.
- TJA is not supported.

## Ideas for later

- Follow a chart's own scroll speed as an option, to prepare for osu!.
- A second practice set at the next level, once this one is passed (the app already offers it).
- TJA import.

## Decisions worth remembering

- The project lives in `taikowanko/` inside the existing `osumap` repository. The loose scripts, logs
  and songs next to it were left alone and are not committed.
- Practice credits the note you aimed at, not the oldest one as osu! does (docs/TRAINING.md).
- 16th notes must not overlap on the lane at the default zoom. Reading bursts is the whole point.
