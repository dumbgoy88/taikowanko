//! Silent check of the audio clock on the real output device.
use taikowanko::audio::{Engine, sdl3_ticks_ns};
fn main() {
    let sdl = sdl3::init().unwrap();
    let audio = sdl.audio().unwrap();
    println!("driver {} device {:?}", audio.current_audio_driver(), audio.default_playback_device().format());
    let mut e = Engine::new(Some(&audio), 256);
    println!("error {:?}", e.error);
    e.play(None, 1.0, -500.0, &[], 1.0);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    // Position against the monotonic clock: slope should be 1, residuals small.
    let mut v = Vec::new();
    for _ in 0..2500 {
        let t = sdl3_ticks_ns();
        v.push((t as f64 / 1e6, e.position_at(t)));
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    let n = v.len() as f64;
    let (mx, my) = (v.iter().map(|p| p.0).sum::<f64>() / n, v.iter().map(|p| p.1).sum::<f64>() / n);
    let k = v.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / v.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
    let mut r: Vec<f64> = v.iter().map(|p| (p.1 - my - k * (p.0 - mx)).abs()).collect();
    r.sort_by(f64::total_cmp);
    let back = v.windows(2).filter(|w| w[1].1 < w[0].1).count();
    println!("rate {k:.6}  residual median {:.3} ms, 99% {:.3} ms, max {:.3} ms, backwards steps {back}", r[r.len() / 2], r[r.len() * 99 / 100], r[r.len() - 1]);
}
