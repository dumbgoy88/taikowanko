# Taikowanko (太鼓わんこ)

A Taiko practice app for Linux, with a Windows beta, for people with good rhythm and new sticks. It was made for playing
osu!taiko on a physical drum, and works on a keyboard too. It reads your installed osu!
charts, works out what is in them, makes small steps between "easy" and "bursts everywhere", shows
how to play each pattern with your hands, and tells you what your playing actually shows.

![Home](docs/images/home.png)

## Start it

```fish
git clone https://github.com/dumbgoy88/taikowanko
cd taikowanko
./install.sh          # builds, adds a launcher to the KDE menu and ~/.local/bin/taikowanko
taikowanko            # or pick "Taikowanko" from the menu
```

Without installing: `cargo run --release`.

Needs Rust, SDL3, Rubber Band, SQLite and FFmpeg. On Arch/CachyOS:

```fish
sudo pacman -S --needed rust sdl3 rubberband sqlite ffmpeg pkgconf
```

`./install.sh --remove` takes the launcher out again and keeps your practice data.

### Windows (beta)

Download the `windows` zip from [Releases](https://github.com/dumbgoy88/taikowanko/releases), unpack the
whole folder and start `Taikowanko.exe`. Nothing needs installing. Windows 10 or later, 64-bit. It is not
signed, so Windows asks first: *More info*, then *Run anyway*.

osu!lazer and osu!stable are found by themselves; `.osz` files and song folders work without osu!. Chart
generation is not included. It has only been tested under Wine so far, so reports are very welcome.

## First fifteen minutes

1. **Controller**: hit all four zones, then run *Sound* calibration, above all if your sound goes
   through HDMI or Bluetooth.
2. **Home → Start**: the short assessment. Two and a half minutes, no score, repeatable, skippable.
3. **Build my practice set**: six charts from songs you own, about 1.0★ to 2.2★.
4. Play one. If a bar breaks, use *Loop … slowly* on the result page.

## What is where

| Page | What it does |
|---|---|
| Home | The next sensible thing to do, 5/15/30-minute sessions, current focus |
| Practice | Your six exercises, runs that follow your tempo, drills, single-note streams |
| My Charts | Every installed chart: contents, hard spots with reasons, easier versions, *Why these notes?*, local songs, chart generation |
| Pattern Library | 36 patterns with counting, hands, animation, common mistakes and examples from your charts |
| Technique | 12 short lessons: setup, grip, rebound, zones, sticking |
| Progress | *Lately*: level, what your playing shows, weakest groups, timing. *Since the start*: every month, then against now, the same song first and latest |
| Controller | Drum test, double and crossed triggers, calibration, bindings |
| Settings | Lane, 11 separate visual aids, judging, sound, Wanko |

| | |
|---|---|
| ![Practice lane](docs/images/lane.png) | ![Practice set](docs/images/practice.png) |
| ![Pattern library](docs/images/pattern.png) | ![Technique lesson](docs/images/technique.png) |
| ![Chart analysis](docs/images/charts.png) | ![Why these notes?](docs/images/why.png) |
| ![Progress](docs/images/progress.png) | ![Controller test](docs/images/controller.png) |

**Single-note practice.** Any chart can be played as *Don only*, *Ka only* or *Don / Ka runs*
(choose under *Notes* on the Practice page or in the pause menu). Notes keep their red or blue.
Practice → *Single-note streams* has drills made for it.

**Keys.** Drum: `D F J K`. Pause: `Esc`. Restart: the key left of `1`. Full screen: `F11`.
Outside of play the drum works the menus: rims step through buttons, centre presses them.

**Coming back the next day.** After a colour-run drill Wanko keeps the pattern. A night later he
holds it up on Home: play it once from memory, and the app sees what stayed.

**Letting a friend play.** Home → *Switch player* → *Add a player*. Everyone has their own level,
results, exercises and settings, and nothing one person plays counts for another. A new player gets
the songs, drum bindings and calibration that are already there, and starts from the assessment. With
more than one player the app asks who is playing each time it starts. Your osu! plays stay yours; a
new player can claim them in Settings.

![Who's playing?](docs/images/players.png)

## Your files

- osu! is only ever read. The lazer database is copied into memory and parsed there.
- Music files are only read. Nothing is uploaded anywhere.
- Practice data, charts and exports live in `~/.local/share/taikowanko`, on Windows in `%LOCALAPPDATA%\Taikowanko`.
- *Export for osu!* writes an `.osz` to `exports/` there. Import it yourself when you want it.

## More

[Progress and known limits](PROGRESS.md) · [Research](docs/RESEARCH.md) ·
[Training method](docs/TRAINING.md) · [The TDC10](docs/CONTROLLER.md) ·
[Architecture](docs/ARCHITECTURE.md) · [Development](docs/DEVELOPMENT.md)

## Good to know

- Developed and tested on CachyOS with KDE Plasma (Wayland), osu!lazer and a Rythmagica TDC10. Other
  setups should work but are less tested. The Windows version has not met a real Windows computer yet.
- The numbers in [Research](docs/RESEARCH.md) and [Progress](PROGRESS.md) come from the person it was
  made for. Yours are worked out from your own plays.
- Most of the code was written with [Claude Code](https://claude.com/claude-code).
- Not affiliated with osu!, Taiko no Tatsujin or Rythmagica. No game assets are included.

![Wanko](docs/images/wanko.png)

[Extras](extras/README.md) holds a few older osu! helper scripts.

Code: [MIT](LICENSE). The Windows download contains the Rubber Band library and is therefore GPL as a whole. Fonts: SIL OFL (see `assets/fonts/LICENSES.md`). Wanko and all illustrations and sounds
are original to this project.
