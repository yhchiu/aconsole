//! Built-in color schemes for `ui.theme` and `terminal.theme`. The palettes are original to aconsole
//! and carry the same license as the rest of the project.
use crate::config::Colors;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Scheme {
    pub id: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
    pub colors: Colors,
}
impl Scheme {
    /// Whether the scheme has a dark background.
    pub fn dark(&self) -> bool {
        is_dark(&self.colors)
    }
}
pub fn is_dark(c: &Colors) -> bool {
    let [r, g, b] = c.background.map(f32::from);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255. < 0.5
}
pub const DEFAULT_UI: &str = "aconsole-light";
pub const DEFAULT_TERMINAL: &str = "aconsole-dark";
pub const FOLLOW_UI: &str = "follow-ui";
/// Only the interface can follow the desktop. The terminal can follow the interface.
pub const SYSTEM: &str = "system";
pub const UI_IDS: &[&str] = &[
    SYSTEM,
    "aconsole-dark",
    "graphite",
    "high-contrast-dark",
    "aconsole-light",
    "paper",
    "high-contrast-light",
];
/// The preference last reported by the desktop. Light until it is known.
static SYSTEM_DARK: AtomicBool = AtomicBool::new(false);
pub fn system_dark() -> bool {
    SYSTEM_DARK.load(Ordering::Acquire)
}
/// Returns whether the preference changed.
pub fn set_system_dark(dark: bool) -> bool {
    SYSTEM_DARK.swap(dark, Ordering::AcqRel) != dark
}
/// Only the terminal can follow another scheme.
pub const TERMINAL_IDS: &[&str] = &[
    FOLLOW_UI,
    "aconsole-dark",
    "graphite",
    "high-contrast-dark",
    "aconsole-light",
    "paper",
    "high-contrast-light",
];
pub const IDS: &[&str] = TERMINAL_IDS.split_at(1).1;
pub const SCHEMES: &[Scheme] = &[
    Scheme {
        id: "aconsole-dark",
        en: "Aconsole",
        zh: "Aconsole",
        colors: Colors {
            foreground: [222, 230, 239],
            background: [19, 24, 32],
            selection: [47, 91, 133],
            ansi: [
                [25, 31, 39],
                [231, 93, 103],
                [99, 198, 143],
                [228, 184, 90],
                [92, 159, 226],
                [189, 136, 230],
                [84, 196, 204],
                [196, 205, 216],
                [110, 124, 143],
                [255, 134, 139],
                [144, 231, 167],
                [255, 214, 125],
                [144, 197, 255],
                [217, 175, 255],
                [130, 230, 235],
                [255, 255, 255],
            ],
        },
    },
    Scheme {
        id: "graphite",
        en: "Graphite",
        zh: "石墨",
        colors: Colors {
            foreground: [214, 214, 210],
            background: [32, 32, 34],
            selection: [78, 82, 92],
            ansi: [
                [44, 44, 46],
                [226, 112, 104],
                [150, 196, 112],
                [222, 186, 104],
                [120, 164, 222],
                [196, 140, 206],
                [110, 190, 186],
                [190, 190, 186],
                [112, 112, 116],
                [244, 140, 130],
                [176, 218, 140],
                [240, 208, 132],
                [150, 188, 240],
                [216, 170, 226],
                [140, 214, 208],
                [240, 240, 236],
            ],
        },
    },
    Scheme {
        id: "high-contrast-dark",
        en: "High contrast",
        zh: "高對比",
        colors: Colors {
            foreground: [255, 255, 255],
            background: [0, 0, 0],
            selection: [0, 72, 160],
            ansi: [
                [0, 0, 0],
                [255, 96, 96],
                [80, 230, 110],
                [255, 226, 64],
                [96, 170, 255],
                [230, 130, 255],
                [64, 232, 232],
                [230, 230, 230],
                [150, 150, 150],
                [255, 140, 140],
                [140, 255, 160],
                [255, 240, 140],
                [150, 200, 255],
                [240, 170, 255],
                [140, 255, 255],
                [255, 255, 255],
            ],
        },
    },
    Scheme {
        id: "aconsole-light",
        en: "Aconsole",
        zh: "Aconsole",
        colors: Colors {
            foreground: [38, 44, 52],
            background: [250, 250, 248],
            selection: [198, 218, 242],
            ansi: [
                [38, 44, 52],
                [192, 38, 52],
                [28, 124, 62],
                [148, 98, 0],
                [24, 98, 196],
                [126, 70, 196],
                [18, 118, 128],
                [108, 116, 126],
                [88, 96, 106],
                [214, 58, 68],
                [36, 150, 76],
                [176, 120, 0],
                [48, 124, 222],
                [154, 104, 222],
                [30, 140, 154],
                [148, 154, 162],
            ],
        },
    },
    Scheme {
        id: "paper",
        en: "Paper",
        zh: "紙張",
        colors: Colors {
            foreground: [62, 54, 44],
            background: [246, 241, 228],
            selection: [226, 212, 178],
            ansi: [
                [62, 54, 44],
                [176, 52, 42],
                [74, 118, 36],
                [150, 104, 10],
                [44, 96, 160],
                [134, 70, 150],
                [32, 118, 112],
                [120, 110, 96],
                [104, 94, 80],
                [200, 72, 58],
                [92, 138, 48],
                [176, 126, 20],
                [64, 118, 184],
                [156, 92, 172],
                [48, 140, 132],
                [170, 160, 144],
            ],
        },
    },
    Scheme {
        id: "high-contrast-light",
        en: "High contrast",
        zh: "高對比",
        colors: Colors {
            foreground: [0, 0, 0],
            background: [255, 255, 255],
            selection: [166, 206, 255],
            ansi: [
                [0, 0, 0],
                [176, 0, 16],
                [0, 110, 30],
                [120, 80, 0],
                [0, 70, 180],
                [120, 30, 170],
                [0, 100, 110],
                [90, 90, 90],
                [60, 60, 60],
                [200, 20, 30],
                [0, 130, 40],
                [140, 96, 0],
                [20, 90, 210],
                [140, 50, 190],
                [0, 120, 130],
                [120, 120, 120],
            ],
        },
    },
];
pub fn get(id: &str) -> Option<&'static Scheme> {
    SCHEMES.iter().find(|s| s.id == id)
}

/// Drafts can reference an invalid scheme until the user fixes it.
/// Configuration validation still rejects unknown IDs on load and save.
pub fn interface(id: &str) -> &'static Scheme {
    let id = match id {
        SYSTEM if system_dark() => "aconsole-dark",
        SYSTEM => "aconsole-light",
        id => id,
    };
    get(id).unwrap_or_else(|| get(DEFAULT_UI).expect("built-in interface scheme"))
}

pub fn terminal(id: &str, ui: &str) -> &'static Scheme {
    if id == FOLLOW_UI {
        interface(ui)
    } else {
        get(id).unwrap_or_else(|| get(DEFAULT_TERMINAL).expect("built-in terminal scheme"))
    }
}

#[test]
fn schemes() {
    assert_eq!(IDS.len(), SCHEMES.len());
    assert_eq!(UI_IDS.split_first(), Some((&SYSTEM, IDS)));
    for (id, s) in IDS.iter().zip(SCHEMES) {
        assert_eq!(*id, s.id);
    }
    assert!(!get(DEFAULT_UI).unwrap().dark());
    assert!(get(DEFAULT_TERMINAL).unwrap().dark());
    let dark = SCHEMES.iter().filter(|s| s.dark()).count();
    assert!(dark >= 2 && SCHEMES.len() - dark >= 2);
    // Dark schemes come first in the menu.
    assert!(SCHEMES.windows(2).all(|w| w[0].dark() || !w[1].dark()));
}
