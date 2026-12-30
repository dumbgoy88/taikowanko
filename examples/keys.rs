//! How precisely key presses are stamped: `cargo run --release --example keys`, then press keys.
//! Prints how long after its own timestamp each press was handled. Steps of 10 to 16 ms in the
//! last column mean that the system hands out coarse times.

use sdl3::event::Event;

fn main() {
    sdl3::hint::set("SDL_WINDOWS_RAW_KEYBOARD", &std::env::var("RAW").unwrap_or("1".into()));
    let sdl = sdl3::init().unwrap();
    let video = sdl.video().unwrap();
    let _w = video.window("Press keys, close to stop", 500, 200).build().unwrap();
    let mut pump = sdl.event_pump().unwrap();
    let mut last = 0u64;
    loop {
        match pump.wait_event_timeout(std::time::Duration::from_secs(20)) {
            Some(Event::KeyDown { timestamp, scancode, repeat, .. }) => {
                let now = taikowanko::audio::sdl3_ticks_ns();
                println!("{:<12} repeat {repeat:<5} handled after {:6.2} ms, {:8.2} ms since the last", format!("{scancode:?}"), now.saturating_sub(timestamp) as f64 / 1e6, timestamp.saturating_sub(last) as f64 / 1e6);
                last = timestamp;
            }
            Some(Event::Quit { .. }) | None => break,
            _ => {}
        }
    }
}
