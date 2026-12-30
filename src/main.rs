//! Window, OpenGL context and event loop.

// Started from Explorer there should be no console next to the window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod shot;

use anyhow::{Context as _, Result, anyhow};
use egui::{Event as E, Key, Modifiers, Pos2, Vec2};
use glow::HasContext as _;
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, Mod};
use std::sync::Arc;
use std::time::Duration;
use taikowanko::audio::{Engine, sdl3_ticks_ns};
use taikowanko::profiles::Profiles;
use taikowanko::settings::{Bind, Settings};
use taikowanko::ui::App;
use taikowanko::{coach, library};

const HELP: &str = "Taikowanko - Taiko practice for people with good rhythm

usage: taikowanko            open the app
       taikowanko scan       index the library and print a summary
       taikowanko coach      print what recent playing suggests
       taikowanko --help

Add --player NAME in front of any of these to choose whose results to use.
Without it, commands use whoever played last and the app asks if there are several.

Data lives in ~/.local/share/taikowanko, on Windows in %LOCALAPPDATA%\\Taikowanko
(set TAIKOWANKO_DATA to use another folder).";

/// With no console to read, an error needs a window.
fn show_error(text: &str) {
    let _ = sdl3::messagebox::show_simple_message_box(sdl3::messagebox::MessageBoxFlag::ERROR, "Taikowanko", text, None);
}

/// Windows only: print to the console this was started from, and leave a trace of crashes.
#[cfg(windows)]
fn prepare() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    // Safety: takes no pointers; fails harmlessly when there is no parent console.
    unsafe { AttachConsole(u32::MAX) };
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        before(i);
        let file = taikowanko::db::data_dir().join("crash.txt");
        let _ = std::fs::write(&file, format!("Taikowanko {}\n{i}\n", env!("CARGO_PKG_VERSION")));
        // A broken beatmap may fail on a worker thread. That is handled and nobody needs to know.
        if std::thread::current().name() == Some("main") {
            show_error(&format!("Something went wrong and Taikowanko has to close.\n\n{i}\n\nThis is also in {}", file.display()));
        }
    }));
}

fn main() -> Result<()> {
    #[cfg(windows)]
    prepare();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut named = None;
    if args.first().is_some_and(|a| a == "--player") {
        anyhow::ensure!(args.len() > 1, "--player needs a name");
        named = Some(Profiles::default().find(&args[1])?);
        args.drain(..2);
    }
    let player = || named.clone().unwrap_or_else(|| Profiles::default().active());
    match args.first().map(|s| s.as_str()) {
        Some("-h" | "--help") => println!("{HELP}"),
        Some("scan") => scan(&player())?,
        Some("coach") => coach_cli(&player())?,
        // Development aid: render a screen off-screen and save it. See docs/DEVELOPMENT.md.
        Some("shot") => shot::run(&args[1..], &player())?,
        Some(x) => return Err(anyhow!("unknown option {x}\n\n{HELP}")),
        None => {
            if let Err(e) = gui(&player(), named.is_some()) {
                show_error(&format!("Taikowanko could not start.\n\n{e:#}"));
                return Err(e);
            }
        }
    }
    Ok(())
}

fn scan(player: &str) -> Result<()> {
    let mut db = Profiles::default().open(player)?;
    let sources = library::discover();
    for s in &sources {
        println!("{:<12} {}", s.label(), s.path.display());
    }
    let t = std::time::Instant::now();
    let r = library::index(&mut db, &sources, &Default::default())?;
    println!("{} new, {} unchanged, {} removed, {} unusable ({:.0?})", r.added, r.unchanged, r.removed, r.unsupported, t.elapsed());
    r.errors.iter().for_each(|e| println!("! {e}"));
    let all = library::entries(&db, "")?;
    println!("{} taiko charts, {} converted", all.iter().filter(|e| e.kind == "native").count(), all.iter().filter(|e| e.kind == "converted").count());
    Ok(())
}

fn coach_cli(player: &str) -> Result<()> {
    let all = Profiles::default();
    let db = all.open(player)?;
    println!("{}", all.name(player, &db));
    let l = coach::estimate_level(&db);
    println!("Working level about {:.2} stars", l.stars);
    for i in coach::insights(&coach::recent_hits(&db, 12)?) {
        println!("- {}\n    {}", i.text, i.evidence);
    }
    let a = coach::advise(&db);
    println!("Next: {}. {}", a.title, a.why);
    Ok(())
}

pub struct Gfx {
    pub window: sdl3::video::Window,
    _gl_context: sdl3::video::GLContext,
    pub painter: egui_glow::Painter,
    pub ctx: egui::Context,
    mods: Modifiers,
}

impl Gfx {
    pub fn new(video: &sdl3::VideoSubsystem, size: (u32, u32)) -> Result<Gfx> {
        // Laptops from around 2010 stop short of 3.3, and 2.1 is enough to draw everything here.
        use sdl3::video::GLProfile::{Compatibility, Core};
        Self::with(video, size, Core, (3, 3)).or_else(|e| Self::with(video, size, Compatibility, (2, 1)).map_err(|_| e))
    }

    fn with(video: &sdl3::VideoSubsystem, size: (u32, u32), profile: sdl3::video::GLProfile, version: (u8, u8)) -> Result<Gfx> {
        let attr = video.gl_attr();
        attr.set_context_profile(profile);
        attr.set_context_version(version.0, version.1);
        attr.set_double_buffer(true);
        let mut window = video.window("Taikowanko", size.0, size.1).opengl().resizable().high_pixel_density().build()?;
        let _ = window.set_minimum_size(960, 640);
        if let Ok(i) = image::load_from_memory(include_bytes!("../assets/icon.png")) {
            let mut i = i.to_rgba8();
            let (w, h) = i.dimensions();
            if let Ok(s) = sdl3::surface::Surface::from_data(&mut i, w, h, w * 4, sdl3::pixels::PixelFormat::ABGR8888) {
                window.set_icon(s);
            }
        }
        let gl_context = window.gl_create_context()?;
        window.gl_make_current(&gl_context)?;
        // Swaps never block: pacing is ours, so drum hits are handled between frames.
        let _ = video.gl_set_swap_interval(sdl3::video::SwapInterval::Immediate);
        // Safety: the context created above is current on this thread for the painter's lifetime.
        let gl = unsafe {
            glow::Context::from_loader_function(|s| video.gl_get_proc_address(s).map(|p| p as *const std::ffi::c_void).unwrap_or(std::ptr::null()))
        };
        let painter = egui_glow::Painter::new(Arc::new(gl), "", None, false).map_err(|e| anyhow!("OpenGL: {e}"))?;
        Ok(Gfx { window, _gl_context: gl_context, painter, ctx: egui::Context::default(), mods: Modifiers::NONE })
    }

    /// Pixels per layout point: display scale times the player's size setting, reduced when the
    /// window is too small to hold the layout (which needs about 1040x660 points).
    fn scale(&self, app: &App) -> f32 {
        let (w, h) = self.window.size_in_pixels();
        let want = self.window.display_scale().max(0.5) * app.st.ui_scale;
        want.min(w as f32 / 1040.0).min(h as f32 / 660.0).max(0.4)
    }

    /// One UI pass and draw. Returns how long egui is happy to wait before the next one.
    pub fn frame(&mut self, app: &mut App, mut events: Vec<E>, modifiers: Modifiers, capture: Option<&std::path::Path>) -> Duration {
        let (pw, ph) = self.window.size_in_pixels();
        let ppp = self.scale(app);
        events.append(&mut app.nav_events);
        if modifiers != self.mods {
            // Only on change: egui repaints at once whenever a frame carried any event.
            self.mods = modifiers;
            events.insert(0, E::ModifiersChanged(modifiers));
        }
        let now = sdl3_ticks_ns();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(pw as f32, ph as f32) / ppp)),
            max_texture_side: Some(self.painter.max_texture_side()),
            time: Some(now as f64 / 1e9),
            events,
            focused: true,
            viewports: std::iter::once((egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(ppp), ..Default::default() })).collect(),
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(raw, |ui| app.frame(ui, now));
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        self.painter.clear([pw, ph], [0.97, 0.93, 0.85, 1.0]);
        self.painter.paint_and_update_textures([pw, ph], out.pixels_per_point, &prims, &mut out.textures_delta);
        if let Some(p) = capture {
            let i = self.painter.read_screen_rgba([pw, ph]);
            let bytes: Vec<u8> = i.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
            if let Err(e) = image::save_buffer(p, &bytes, pw, ph, image::ColorType::Rgb8) {
                eprintln!("screenshot: {e}");
            }
        }
        self.window.gl_swap_window();
        for c in &out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                let _ = self.window.subsystem().clipboard().set_clipboard_text(t);
            }
        }
        out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay).unwrap_or(Duration::MAX)
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        self.painter.destroy();
    }
}

fn gui(player: &str, chosen: bool) -> Result<()> {
    // KDE matches the window to its launcher by this id.
    sdl3::hint::set("SDL_APP_ID", "taikowanko");
    sdl3::hint::set("SDL_APP_NAME", "Taikowanko");
    // Ordinary key messages on Windows are stamped by a clock that moves in steps of about 16 ms.
    // Raw input is read by a thread of its own and stamped as it arrives.
    sdl3::hint::set("SDL_WINDOWS_RAW_KEYBOARD", "1");
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let audio = sdl.audio().ok();
    let joy = sdl.joystick().ok();
    let mut pads = Vec::new();
    let buffer = Profiles::default().open(player).context("opening the practice database")?.get::<Settings>("settings").unwrap_or_default().buffer;
    let engine = Engine::new(audio.as_ref(), buffer);
    let mut g = Gfx::new(&video, (1280, 820))?;
    let mut app = App::new(&g.ctx, player, engine)?;
    if std::env::var("TAIKOWANKO_DEBUG").is_ok_and(|v| v == "demo") {
        // Silent autoplay, used to measure frame pacing on a real display.
        (app.simulated, app.st.hit_volume, app.st.tick_volume) = (true, 0.0, 0.0);
        let mut s = taikowanko::plan::reading_spec(3, 90.0, 12);
        s.demo = true;
        app.start(s, taikowanko::ui::Purpose::Free);
    } else if !chosen && Profiles::default().ids().len() > 1 {
        // The likeliest way to spoil somebody's results is to forget to switch.
        app.ask_player(true);
    }
    let mut pump = sdl.event_pump()?;
    let (mut events, mut mods) = (Vec::<E>::new(), Modifiers::NONE);
    let (mut text_on, mut fullscreen) = (false, false);
    let mut next = 0u64;
    let refresh = g.window.get_display().and_then(|d| d.get_mode()).map(|m| m.refresh_rate as f64).unwrap_or(60.0).clamp(30.0, 500.0);
    // Drawing at twice the refresh rate keeps motion even without blocking on vsync.
    let play_ns = (1e9 / (refresh * if refresh < 100.0 { 2.0 } else { 1.0 })) as u64;

    let debug = std::env::var_os("TAIKOWANKO_DEBUG").is_some();
    if debug {
        eprintln!("OpenGL {:?}", g.painter.gl().version());
        eprintln!("video {} at {:?} px, scale {}, {refresh:.0} Hz, audio {:?}", video.current_video_driver(), g.window.size_in_pixels(), g.window.display_scale(), audio.as_ref().map(|a| a.current_audio_driver()));
    }
    let mut gaps: Vec<f32> = Vec::new();
    let mut last_frame = 0u64;
    let (mut menu_frames, started) = (0u64, sdl3_ticks_ns());

    'main: loop {
        let now = sdl3_ticks_ns();
        let wait = next.saturating_sub(now).min(1_000_000_000);
        // Rounded down, so frames are never late by a scheduler tick.
        let mut first = if wait >= 1_000_000 { pump.wait_event_timeout(Duration::from_millis(wait / 1_000_000)) } else { pump.poll_event() };
        while let Some(ev) = first.take().or_else(|| pump.poll_event()) {
            let ppp = g.scale(&app);
            let to_ui = |x: f32, y: f32, g: &Gfx| Pos2::new(x, y) * (g.window.pixel_density().max(0.1) / ppp);
            let mut redraw = true;
            match ev {
                Event::Quit { .. } => break 'main,
                Event::Window { win_event, .. } => match win_event {
                    WindowEvent::CloseRequested => break 'main,
                    WindowEvent::FocusLost => {
                        if let Some(p) = app.play.as_mut().filter(|p| p.running() && !p.spec.demo) {
                            p.pause_toggle(&mut app.engine);
                        }
                    }
                    WindowEvent::MouseLeave => events.push(E::PointerGone),
                    _ => {}
                },
                Event::KeyDown { timestamp, keycode, scancode, keymod, repeat, .. } => {
                    mods = modifiers(keymod);
                    if keycode == Some(Keycode::F11) && !repeat {
                        fullscreen = !fullscreen;
                        let _ = g.window.set_fullscreen(fullscreen);
                    }
                    let used = !repeat && scancode.is_some_and(|s| app.press(Bind::Key(s as i32), timestamp));
                    if !used {
                        let cmd = mods.command;
                        match keycode {
                            Some(Keycode::C) if cmd => events.push(E::Copy),
                            Some(Keycode::X) if cmd => events.push(E::Cut),
                            Some(Keycode::V) if cmd => events.extend(video.clipboard().clipboard_text().ok().map(E::Paste)),
                            k => events.extend(k.and_then(key).map(|key| E::Key { key, physical_key: None, pressed: true, repeat, modifiers: mods })),
                        }
                    }
                }
                Event::KeyUp { keycode, keymod, .. } => {
                    mods = modifiers(keymod);
                    events.extend(keycode.and_then(key).map(|key| E::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: mods }));
                }
                Event::JoyButtonDown { timestamp, button_idx, .. } => {
                    app.press(Bind::Joy(button_idx), timestamp);
                }
                Event::JoyDeviceAdded { which, .. } => pads.extend(joy.as_ref().and_then(|j| j.open(which).ok())),
                Event::TextInput { text, .. } => events.push(E::Text(text)),
                Event::MouseMotion { x, y, .. } => events.push(E::PointerMoved(to_ui(x, y, &g))),
                Event::MouseButtonDown { mouse_btn, x, y, .. } | Event::MouseButtonUp { mouse_btn, x, y, .. } => {
                    let button = match mouse_btn {
                        sdl3::mouse::MouseButton::Left => egui::PointerButton::Primary,
                        sdl3::mouse::MouseButton::Right => egui::PointerButton::Secondary,
                        sdl3::mouse::MouseButton::Middle => egui::PointerButton::Middle,
                        _ => continue,
                    };
                    events.push(E::PointerButton { pos: to_ui(x, y, &g), button, pressed: matches!(ev, Event::MouseButtonDown { .. }), modifiers: mods });
                }
                Event::MouseWheel { x, y, .. } => events.push(E::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(x, y) * 1.6,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: mods,
                }),
                Event::DropFile { filename, .. } => app.add_source(filename.into()),
                _ => redraw = false,
            }
            // During play the frame clock decides; input has already been judged and sounded.
            if redraw && !app.realtime() {
                next = 0;
            }
        }
        let now = sdl3_ticks_ns();
        if now < next {
            continue;
        }
        if app.typing != text_on {
            text_on = app.typing;
            let t = video.text_input();
            if text_on { t.start(&g.window) } else { t.stop(&g.window) }
        }
        if debug && app.realtime() {
            if last_frame > 0 {
                gaps.push((now - last_frame) as f32 / 1e6);
            }
            last_frame = now;
        }
        menu_frames += !app.realtime() as u64;
        let delay = g.frame(&mut app, std::mem::take(&mut events), mods, None);
        next = if app.realtime() {
            // Advance on a fixed grid so the interval does not stretch by the draw time.
            if next == 0 || now > next + play_ns * 3 { now + play_ns } else { next + play_ns }
        } else {
            now + (delay.as_nanos().min(1_000_000_000) as u64).max((1e9 / refresh) as u64)
        };
    }
    if let Some(j) = &app.gen_job {
        // Do not leave a GPU job running behind a closed window.
        j.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = j.rx.recv_timeout(Duration::from_secs(3));
    }
    if debug {
        eprintln!("menu frames per second {:.1}", menu_frames as f64 / ((sdl3_ticks_ns() - started) as f64 / 1e9));
    }
    if gaps.len() > 10 {
        gaps.sort_by(f32::total_cmp);
        let q = |p: usize| gaps[(gaps.len() * p / 1000).min(gaps.len() - 1)];
        eprintln!("play frames {}: median {:.2} ms, 99% {:.2} ms, 99.9% {:.2} ms", gaps.len(), q(500), q(990), q(999));
    }
    app.save_settings();
    Ok(())
}

fn modifiers(m: Mod) -> Modifiers {
    let ctrl = m.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
    Modifiers { alt: m.intersects(Mod::LALTMOD), ctrl, shift: m.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD), mac_cmd: false, command: ctrl }
}

fn key(k: Keycode) -> Option<Key> {
    Some(match k {
        Keycode::Return | Keycode::KpEnter => Key::Enter,
        Keycode::Escape => Key::Escape,
        Keycode::Tab => Key::Tab,
        Keycode::Space => Key::Space,
        Keycode::Backspace => Key::Backspace,
        Keycode::Delete => Key::Delete,
        Keycode::Left => Key::ArrowLeft,
        Keycode::Right => Key::ArrowRight,
        Keycode::Up => Key::ArrowUp,
        Keycode::Down => Key::ArrowDown,
        Keycode::Home => Key::Home,
        Keycode::End => Key::End,
        Keycode::PageUp => Key::PageUp,
        Keycode::PageDown => Key::PageDown,
        Keycode::A => Key::A,
        Keycode::Z => Key::Z,
        _ => return None,
    })
}
