//! Finding the physical drum by the name it gives over USB. Nothing here needs permissions or touches
//! device configuration.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrumDevice {
    pub name: String,
    pub vendor: String,
    pub product: String,
    pub handlers: String,
    pub model: &'static str,
}

/// USB names of drums this app knows about.
const KNOWN: [(&str, &str); 6] = [
    ("tdc10", "Rythmagica TDC10 (10-inch)"),
    ("tdc17", "Rythmagica TDC17 (arcade size)"),
    ("rythmagica", "Rythmagica drum"),
    ("rhythmagica", "Rythmagica drum"),
    ("taiko", "Taiko controller"),
    ("tatacon", "Taiko controller"),
];

fn model(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    KNOWN.iter().find(|(k, _)| low.contains(k)).map(|k| k.1)
}

/// Kernel list of input devices, as in `/proc/bus/input/devices`.
pub fn parse_devices(text: &str) -> Vec<DrumDevice> {
    text.split("\n\n")
        .filter_map(|b| {
            let field = |k: &str| b.lines().find_map(|l| l.strip_prefix(k));
            let name = field("N: Name=")?.trim().trim_matches('"').to_string();
            let model = model(&name)?;
            let id = |k: &str| field("I: ")?.split_whitespace().find_map(|w| w.strip_prefix(k)).map(String::from);
            Some(DrumDevice {
                vendor: id("Vendor=").unwrap_or_default(),
                product: id("Product=").unwrap_or_default(),
                handlers: field("H: Handlers=").unwrap_or_default().trim().to_string(),
                name,
                model,
            })
        })
        .collect()
}

/// Windows has no such list, but SDL knows the names of the keyboards.
#[cfg(windows)]
pub fn find_drum() -> Option<DrumDevice> {
    use sdl3::sys::{keyboard, stdinc::SDL_free};
    let mut n = 0;
    // Safety: SDL returns null or an array of `n` ids that is ours to free. Names are null or valid
    // until the device goes away, and are copied at once.
    let names: Vec<String> = unsafe {
        let ids = keyboard::SDL_GetKeyboards(&mut n);
        if ids.is_null() {
            return None;
        }
        let v = (0..n as usize).filter_map(|i| {
            let s = keyboard::SDL_GetKeyboardNameForID(*ids.add(i));
            (!s.is_null()).then(|| std::ffi::CStr::from_ptr(s).to_string_lossy().into_owned())
        });
        let v = v.collect();
        SDL_free(ids.cast());
        v
    };
    names.into_iter().find_map(|name| Some(DrumDevice { model: model(&name)?, name, vendor: String::new(), product: String::new(), handlers: String::new() }))
}

#[cfg(not(windows))]
pub fn find_drum() -> Option<DrumDevice> {
    parse_devices(&std::fs::read_to_string("/proc/bus/input/devices").ok()?).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_drum_among_other_keyboards() {
        let t = "I: Bus=0003 Vendor=25a7 Product=fa64 Version=0110\nN: Name=\"Compx 2.4G Receiver\"\nH: Handlers=sysrq kbd event15 \n\n\
                 I: Bus=0003 Vendor=1a86 Product=1004 Version=0111\nN: Name=\"Rythmagica TDC10 Keyboard\"\nH: Handlers=sysrq kbd leds event13 \n";
        let d = parse_devices(t);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].vendor.as_str(), d[0].product.as_str(), d[0].model), ("1a86", "1004", "Rythmagica TDC10 (10-inch)"));
    }
}
