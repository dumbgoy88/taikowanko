# Development

```fish
cargo test                                   # unit and behaviour tests, synthetic data only
cargo run --release
set -x TAIKOWANKO_DATA /tmp/tw; cargo run    # separate folder, leaves your history alone
env TAIKOWANKO_DEBUG=1 taikowanko            # driver, scale and frame timing on exit
taikowanko scan                              # index the library, print a summary
taikowanko coach                             # feedback as text
taikowanko --player Sam coach                # the same for somebody else
```

## Looking at screens without a window

```fish
env TAIKOWANKO_DATA=/tmp/tw taikowanko shot home out.png 1280x820
env TAIKOWANKO_DATA=/tmp/tw taikowanko shot play out.png 1280x820 22   # after 22 seconds
```

Scenes: `home practice charts why patterns pattern:DDK pattern:DDD:t technique "lesson:Let it bounce"
progress progress-all controller settings interlude assessment play clean notation don runs loop pause results
assessment-results reading simplify nav plans players manage handover ladder
ladder-results sides recall recall-results rest nap pass-results sources`.
`handover` adds a friend, plays as them, switches back and fails if any result changed hands; it writes,
so give it a scratch folder and `SHOT_RECORD=1`. `SHOT_SCALE=2` checks high DPI. A scripted player
strikes the notes through the normal input path. Its runs are marked as simulated.

## Windows

```fish
rustup target add x86_64-pc-windows-gnu      # once; also needs the MinGW-w64 compiler
tools/windows.sh                             # target/windows/taikowanko-…-windows-x86_64.zip
env TEST=1 WINEPREFIX=/somewhere/new tools/windows.sh   # the tests as a Windows program, under Wine
```

`examples/keys.rs` prints how precisely key presses are stamped; worth running on a real Windows
computer. `TAIKOWANKO_DEBUG=1` works there too, from a terminal.

## Wanko

`python3 tools/make_wanko.py --sheet sheet.png` draws every sprite; `src/ui/mascot.rs` decides when
they appear. He reacts to things that happened, in this order: an exercise passed for the first time
(paw stamp), a long colour run without a slip (a fan with that run on it), seven clean notes right
after a mistake (a nod). Otherwise he stands there, blinks, and wags three times every seven seconds.
During play he only keeps time. *Show Wanko*, *Let Wanko comment* and *Reduce motion* apply to all of
it; with reduced motion a scene shows its last frame.

## Checks against real data

These read your library and print; they write nothing.

```fish
cp ~/.local/share/osu/client.realm /tmp/snap.realm
cargo run --release --example stars   -- /tmp/snap.realm ~/.local/share/osu   # ratings against lazer
cargo run --release --example replays -- /tmp/snap.realm ~/.local/share/osu   # judging against osu!
cargo run --release --example align   -- /tmp/snap.realm ~/.local/share/osu   # chart and audio timing
cargo run --release --example clock                                           # audio clock, silent
cargo run --release --example generate -- song.flac 1.8                       # Mapperatorinator
cargo test --lib stretch_report -- --ignored --nocapture                      # slow playback accuracy
```

## Notes

- `STATS_VERSION` in `analyze.rs`: raise it when a statistic changes meaning; charts are re-analysed.
- Database changes: add a migration to `db.rs`, never edit an old one.
- Mascot: `python3 tools/make_wanko.py --sheet /tmp/sheet.png` redraws `assets/wanko`.
- Never commit music, charts, replays or databases. `.gitignore` covers the usual ones, and tests use
  only generated data.
