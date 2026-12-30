# Architecture

One Rust binary. SDL3 for window, input and audio; egui on OpenGL for drawing; SQLite for storage;
FFmpeg as a subprocess for decoding; Rubber Band for slow playback; rosu-pp for star ratings.

```
realm, chart, osr      read osu! files          (no writing, no UI)
pattern, analyze       groups, statistics, hard spots
simplify, training     easier versions, the practice set
judge, coach, plan     judging, feedback, sessions
history                everything since the start, then against now
audio, music           transport and clock, onsets and tempo
library, db, profiles  index, storage, players
mapgen, export         generator subprocess, .osz
ui/                    screens; ui/play.rs is the lane
```

## Decisions

**SDL3 instead of winit.** SDL stamps key events with the time Wayland reports, so a hit is judged by
when it happened and not by when a frame got round to it. Buffer swaps never block; the loop draws on
its own schedule and handles drum hits, including their sound, between frames.

**The sound card is the clock.** The audio callback records how many frames the device has taken and
when. A smoothed line through those points gives the song position. Nothing is added up per frame, so
dropped frames cannot cause drift. On this machine: 0.15 ms worst deviation over ten seconds.

**Slow playback is rendered beforehand.** A stretched copy of the needed passage is made on another
thread, so its length is exact and the transport stays simple. Loops only stretch their own few
seconds.

**A small Realm reader.** The official libraries need .NET or Node and take locks. `realm.rs` parses
an in-memory copy (formats 20–24) and refuses anything it does not recognise. It was checked against
the official JavaScript library on this database: 110 sets, 1468 file entries, identical.

**One judge.** Live play, replay analysis and tests use the same code.

**Generator as a child process.** Mapperatorinator keeps its own Python environment. It is started
offline, can be cancelled, and its results are cached by song, target and variation.

**A database per player.** Keeping players apart by a column would need every query, now and later, to
remember it. Separate files cannot leak. The cost is a copy of the chart index, about 1.5 MB, made
when a player is added. Background work opens the database it was started from, so switching players
in the middle never files a result under the wrong name.

**Windows from Linux.** `tools/windows.sh` cross-compiles with MinGW. SDL3 hides most differences. Those
that remain: raw keyboard input, because ordinary key messages are stamped in steps of about 16 ms; Rubber
Band built into the program and a small FFmpeg next to it; paths without the `\\?\` prefix. The
generator stays out, since it is only started and stopped with Linux means.

## Threads

Main: input, judging, drawing. Audio callback: mixing only. Workers: indexing, decoding and
stretching, song analysis, generation. Workers open their own database connection.

## Storage

`~/.local/share/taikowanko/taikowanko.sqlite` (Windows: `%LOCALAPPDATA%\Taikowanko`), versioned with `PRAGMA user_version`. `charts` is a
cache and can be rebuilt; `sessions` and `hits` are the history. Scripted runs are stored with
`simulated = 1` and never counted. Nothing deletes from `sessions` or `hits`. The long view keeps a small
summary of each session in memory, made a few milliseconds per frame when it is first opened.

That file belongs to the first player. Others have the same thing in `profiles/p2/`, `profiles/p3/` and
so on, with their name inside the database. Chart files in `charts/` are named by content and shared.
