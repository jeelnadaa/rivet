//! Colour roles from DESIGN.md (Graphite, Daylight, OLED, High contrast).

use rivet_core::settings::Theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

pub const fn hex(v: u32) -> Rgba {
    Rgba(((v >> 16) & 0xFF) as f32 / 255.0, ((v >> 8) & 0xFF) as f32 / 255.0, (v & 0xFF) as f32 / 255.0, 1.0)
}

impl Rgba {
    pub fn alpha(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, self.3 * a)
    }
    pub fn mix(self, o: Rgba, t: f32) -> Rgba {
        Rgba(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t, self.3 + (o.3 - self.3) * t)
    }
    pub fn colorref(self) -> u32 {
        ((self.2 * 255.0) as u32) << 16 | ((self.1 * 255.0) as u32) << 8 | (self.0 * 255.0) as u32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub workspace: Rgba,
    pub sidebar: Rgba,
    pub panel: Rgba,
    pub raised: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub text2: Rgba,
    pub muted: Rgba,
    pub action: Rgba,
    pub on_action: Rgba,
    pub selection: Rgba,
    pub lavender: Rgba,
    pub hover: Rgba,
    pub danger: Rgba,
    pub warn: Rgba,
    pub focus_ring: Rgba,
    /// Folder object colour (pastel, decorative only).
    pub folder: Rgba,
    pub folder_back: Rgba,
}

pub fn graphite() -> Palette {
    Palette {
        dark: true,
        workspace: hex(0x1D1F1D),
        sidebar: hex(0x191B19),
        panel: hex(0x242624),
        raised: hex(0x2C2E2B),
        border: hex(0x3A3D37),
        text: hex(0xF2F3ED),
        text2: hex(0xAFB3A8),
        muted: hex(0x92998B),
        action: hex(0xD5F28A),
        on_action: hex(0x23291A),
        selection: hex(0x343E29),
        lavender: hex(0xC6B9EC),
        hover: hex(0xF2F3ED).alpha(0.06),
        danger: hex(0xFF8A80),
        warn: hex(0xF2C66D),
        focus_ring: hex(0xD5F28A),
        folder: hex(0xE8C872),
        folder_back: hex(0xC9A54E),
    }
}

pub fn daylight() -> Palette {
    Palette {
        dark: false,
        workspace: hex(0xF5F5EF),
        sidebar: hex(0xEAECE3),
        panel: hex(0xFFFEF8),
        raised: hex(0xE9ECDF),
        border: hex(0xC7CCBD),
        text: hex(0x252B21),
        text2: hex(0x525E48),
        muted: hex(0x5E6956),
        action: hex(0x465E20),
        on_action: hex(0xFFFFFF),
        selection: hex(0xDCE7C6),
        lavender: hex(0x604B8A),
        hover: hex(0x252B21).alpha(0.06),
        danger: hex(0xB3261E),
        warn: hex(0x8A5A00),
        focus_ring: hex(0x465E20),
        folder: hex(0xE8B949),
        folder_back: hex(0xC99A2E),
    }
}

pub fn oled() -> Palette {
    let mut p = graphite();
    p.workspace = hex(0x000000);
    p.sidebar = hex(0x050505);
    p.panel = hex(0x0B0B0B);
    p.raised = hex(0x151615);
    p.border = hex(0x2A2C28);
    p
}

pub fn high_contrast() -> Palette {
    Palette {
        dark: true,
        workspace: hex(0x000000),
        sidebar: hex(0x000000),
        panel: hex(0x000000),
        raised: hex(0x000000),
        border: hex(0xFFFFFF),
        text: hex(0xFFFFFF),
        text2: hex(0xFFFFFF),
        muted: hex(0xFFFFFF),
        action: hex(0xFFFF00),
        on_action: hex(0x000000),
        selection: hex(0x1AEBFF).alpha(0.35),
        lavender: hex(0x1AEBFF),
        hover: hex(0xFFFFFF).alpha(0.15),
        danger: hex(0xFF5050),
        warn: hex(0xFFFF00),
        focus_ring: hex(0xFFFF00),
        folder: hex(0xFFFF00),
        folder_back: hex(0xC0C000),
    }
}

/// Whether Windows apps are set to dark mode.
pub fn system_dark() -> bool {
    use windows::Win32::System::Registry::*;
    let key = rivet_win::wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = rivet_win::wide("AppsUseLightTheme");
    let mut v = 1u32;
    let mut sz = 4u32;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, rivet_win::pcwstr(&key), rivet_win::pcwstr(&name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut sz));
    }
    v == 0
}

pub fn system_high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    hc.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
}

pub fn palette(t: Theme) -> Palette {
    if system_high_contrast() {
        return high_contrast();
    }
    match t {
        Theme::System => {
            if system_dark() {
                graphite()
            } else {
                daylight()
            }
        }
        Theme::Graphite => graphite(),
        Theme::Daylight => daylight(),
        Theme::Oled => oled(),
        Theme::HighContrast => high_contrast(),
    }
}
