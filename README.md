# Taikowanko (太鼓わんこ)

A Taiko practice app for someone with good rhythm and new sticks. It reads your installed osu!
charts, works out what is in them, makes small steps between "easy" and "bursts everywhere", shows
how to play each pattern with your hands, and tells you what your playing actually shows.

![Home](docs/images/home.png)

## Start it

```fish
cd ~/.t3/projects/osumap/taikowanko
./install.sh          # builds, adds a launcher to the KDE menu and ~/.local/bin/taikowanko
taikowanko            # or pick "Taikowanko" from the menu
```

Without installing: `cargo run --release`.

Needs Rust, SDL3, Rubber Band, SQLite and FFmpeg. On Arch/CachyOS:

```fish
sudo pacman -S --needed rust sdl3 rubberband sqlite ffmpeg pkgconf
```

`./install.sh --remove` takes the launcher out again and keeps your practice data.

## First fifteen minutes

1. **Controller**: hit all four zones, then run *Sound* calibration. Do this first. Your default
   output is HDMI, which can add a lot of delay.
2. **Home → Start**: the short assessment. Two and a half minutes, no score, repeatable, skippable.
3. **Build my practice set**: six charts from songs you own, about 1.0★ to 2.2★.
4. Play one. If a bar breaks, use *Loop … slowly* on the result page.

## What is where

| Page | What it does |
|---|---|
| Home | The next sensible thing to do, 5/15/30-minute sessions, current focus |
| Practice | Your six exercises, drills, single-note streams |
| My Charts | Every installed chart: contents, hard spots with reasons, easier versions, *Why these notes?*, local songs, chart generation |
| Pattern Library | 36 patterns with counting, hands, animation, common mistakes and examples from your charts |
| Technique | 12 short lessons: setup, grip, rebound, zones, sticking |
| Progress | Level over time, what your playing shows, weakest groups, timing |
| Controller | Drum test, double and crossed triggers, calibration, bindings |
| Settings | Lane, 11 separate visual aids, judging, sound, Wanko |

| | |
|---|---|
| ![Practice lane](docs/images/lane.png) | ![Pattern library](docs/images/pattern.png) |

**Single-note practice.** Any chart can be played as *Don only*, *Ka only* or *Don / Ka runs*
(choose under *Notes* on the Practice page or in the pause menu). Notes keep their red or blue.
Practice → *Single-note streams* has drills made for it.

**Keys.** Drum: `D F J K`. Pause: `Esc`. Restart: the key left of `1`. Full screen: `F11`.
Outside of play the drum works the menus: rims step through buttons, centre presses them.

## Your files

- osu! is only ever read. The lazer database is copied into memory and parsed there.
- Music files are only read. Nothing is uploaded anywhere.
- Practice data, charts and exports live in `~/.local/share/taikowanko`.
- *Export for osu!* writes an `.osz` to `exports/` there. Import it yourself when you want it.

## More

[Progress and known limits](PROGRESS.md) · [Research](docs/RESEARCH.md) ·
[Training method](docs/TRAINING.md) · [The TDC10](docs/CONTROLLER.md) ·
[Architecture](docs/ARCHITECTURE.md) · [Development](docs/DEVELOPMENT.md)

Code: MIT. Fonts: SIL OFL (see `assets/fonts/LICENSES.md`). Wanko and all illustrations and sounds
are original to this project.
