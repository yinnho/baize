//! Minimal panel geometry & binary constants for `aginx-term`.

pub const BIN_SH: &str = "/bin/sh";
pub const BIN_AGINX_REBOOT: &str = "/usr/bin/aginx-reboot";

/// Scale for `AGINX_TERM_START` debug spawns: phone-native shell keeps 5x glyphs,
/// PC-designed TUIs (`claude`, `grok`, `codex`) get 3x.
pub fn scale_for(bin: &str) -> usize {
    if bin == BIN_SH || bin == BIN_AGINX_REBOOT {
        5
    } else {
        3
    }
}

pub struct Geom {
    pub m: usize,
    pub w: usize,
    pub h: usize,
}

impl Geom {
    pub fn new(w: usize, h: usize) -> Geom {
        Geom { m: 28, w, h }
    }

    /// Fullscreen eye viewfinder box `(0, 0, w, h)`.
    pub fn eye_box(&self) -> (usize, usize, usize, usize) {
        (0, 0, self.w, self.h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile_panel() -> (usize, usize) {
        let p = hwd::from_path(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../devices/redfin/device.toml" // D14-exempt: reads the real profile
        )))
        .unwrap();
        (p.panel.width as usize, p.panel.height as usize)
    }

    #[test]
    fn eye_box_is_the_whole_profile_panel() {
        let (w, h) = profile_panel();
        let g = Geom::new(w, h);
        let (x, y, ew, eh) = g.eye_box();
        assert_eq!((x, y), (0, 0));
        assert_eq!((ew, eh), (w, h));
    }
}
