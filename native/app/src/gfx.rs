//! Direct2D / DirectWrite drawing. Everything is in DIPs; the render target carries the DPI.

use crate::theme::Rgba;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Right-to-left layout: the window width in DIPs when the UI is mirrored, else 0. Drawing is
/// mirrored with a transform; text and images are drawn un-mirrored at the mirrored position so
/// they read correctly. Input coordinates are mirrored back with `unmirror_x`.
static MIRROR_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_mirror(w: Option<f32>) {
    MIRROR_W.store(w.map(f32::to_bits).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    rivet_win::menu::RTL.store(w.is_some(), std::sync::atomic::Ordering::Relaxed);
}

pub fn mirror_w() -> Option<f32> {
    match MIRROR_W.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        b => Some(f32::from_bits(b)),
    }
}

/// Window x (DIPs) -> layout x.
pub fn unmirror_x(x: f32) -> f32 {
    match mirror_w() {
        Some(w) => w - x,
        None => x,
    }
}

/// Layout rectangle -> window rectangle.
pub fn mirror_rect(r: Rect) -> Rect {
    match mirror_w() {
        Some(w) => Rect::new(w - r.x - r.w, r.y, r.w, r.h),
        None => r,
    }
}

const IDENTITY: Matrix3x2 = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };

fn base_transform() -> Matrix3x2 {
    match mirror_w() {
        Some(w) => Matrix3x2 { M11: -1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: w, M32: 0.0 },
        None => IDENTITY,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.r() && y >= self.y && y < self.b()
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.r() && o.x < self.r() && self.y < o.b() && o.y < self.b()
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.r(), bottom: self.b() }
    }
    pub fn split_left(&self, w: f32) -> (Rect, Rect) {
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, (self.w - w).max(0.0), self.h))
    }
    pub fn split_right(&self, w: f32) -> (Rect, Rect) {
        (Rect::new(self.x, self.y, (self.w - w).max(0.0), self.h), Rect::new(self.r() - w, self.y, w, self.h))
    }
    pub fn split_top(&self, h: f32) -> (Rect, Rect) {
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, (self.h - h).max(0.0)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Ui,
    UiWrap,
    UiBold,
    Small,
    SmallBold,
    Title,
    Heading,
    Mono,
    Icon,
    IconSmall,
    IconLarge,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dw: IDWriteFactory,
    pub rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    formats: HashMap<(Font, u8), IDWriteTextFormat>,
    pub family: String,
    pub icon_family: String,
    widths: RefCell<HashMap<(Font, String), f32>>,
    pub dpi: f32,
    hwnd: HWND,
    pub epoch: u64,
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

fn has_family(dw: &IDWriteFactory, name: &str) -> bool {
    unsafe {
        let mut coll = None;
        if dw.GetSystemFontCollection(&mut coll, false).is_err() {
            return false;
        }
        let Some(coll) = coll else { return false };
        let w = rivet_win::wide(name);
        let mut idx = 0u32;
        let mut exists = windows::core::BOOL(0);
        coll.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists).is_ok() && exists.as_bool()
    }
}

impl Gfx {
    pub fn new(hwnd: HWND, dpi: f32) -> windows::core::Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // DESIGN: Satoshi when installed, then Segoe UI Variable, then Segoe UI.
            let family = ["Satoshi Variable", "Satoshi", "Segoe UI Variable Text", "Segoe UI"].iter().find(|f| has_family(&dw, f)).unwrap_or(&"Segoe UI").to_string();
            let icon_family = if has_family(&dw, "Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }.to_string();
            Ok(Gfx { d2d, dw, rt: None, brush: None, formats: HashMap::new(), family, icon_family, widths: RefCell::new(HashMap::new()), dpi, hwnd, epoch: 0 })
        }
    }

    pub fn ensure_target(&mut self, w: u32, h: u32) -> windows::core::Result<()> {
        if self.rt.is_some() {
            return Ok(());
        }
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: w.max(1), height: h.max(1) }, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
            let rt = self.d2d.CreateHwndRenderTarget(&props, &hp)?;
            rt.SetDpi(self.dpi, self.dpi);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.brush = Some(rt.CreateSolidColorBrush(&color(Rgba(0.0, 0.0, 0.0, 1.0)), None)?);
            self.rt = Some(rt);
            self.epoch += 1; // bitmaps from the old target are invalid now
        }
        Ok(())
    }

    pub fn discard(&mut self) {
        self.rt = None;
        self.brush = None;
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if let Some(rt) = &self.rt {
            unsafe {
                if rt.Resize(&D2D_SIZE_U { width: w.max(1), height: h.max(1) }).is_err() {
                    self.discard();
                }
            }
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        if let Some(rt) = &self.rt {
            unsafe { rt.SetDpi(dpi, dpi) };
        }
        self.formats.clear();
        self.widths.borrow_mut().clear();
    }

    /// GDI font family for the native edit controls (GDI can't address variable-font names).
    pub fn edit_family(&self) -> String {
        if self.family.starts_with("Satoshi") { "Satoshi".into() } else { "Segoe UI".into() }
    }

    pub fn rt(&self) -> &ID2D1HwndRenderTarget {
        self.rt.as_ref().expect("render target")
    }

    fn brush(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        let b = self.brush.as_ref().expect("brush");
        unsafe { b.SetColor(&color(c)) };
        b
    }

    pub fn format(&mut self, f: Font, align: Align) -> IDWriteTextFormat {
        let rtl = mirror_w().is_some();
        let key = (f, align as u8 | if rtl { 0x80 } else { 0 });
        if let Some(x) = self.formats.get(&key) {
            return x.clone();
        }
        let (fam, size, weight) = match f {
            Font::Ui | Font::UiWrap => (self.family.clone(), 13.3, DWRITE_FONT_WEIGHT_NORMAL),
            Font::UiBold => (self.family.clone(), 13.3, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Font::Small => (self.family.clone(), 12.0, DWRITE_FONT_WEIGHT_NORMAL),
            Font::SmallBold => (self.family.clone(), 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Font::Title => (self.family.clone(), 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Font::Heading => (self.family.clone(), 26.0, DWRITE_FONT_WEIGHT_BOLD),
            Font::Mono => ("Consolas".to_string(), 12.5, DWRITE_FONT_WEIGHT_NORMAL),
            Font::Icon => (self.icon_family.clone(), 15.0, DWRITE_FONT_WEIGHT_NORMAL),
            Font::IconSmall => (self.icon_family.clone(), 11.0, DWRITE_FONT_WEIGHT_NORMAL),
            Font::IconLarge => (self.icon_family.clone(), 22.0, DWRITE_FONT_WEIGHT_NORMAL),
        };
        unsafe {
            let w = rivet_win::wide(&fam);
            let loc = rivet_win::wide("");
            let tf = self.dw.CreateTextFormat(PCWSTR(w.as_ptr()), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, PCWSTR(loc.as_ptr())).expect("text format");
            if f == Font::UiWrap {
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
                let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            } else {
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            }
            let _ = tf.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&tf) {
                let t = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                let _ = tf.SetTrimming(&t, &sign);
            }
            if rtl {
                let _ = tf.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
            }
            self.formats.insert(key, tf.clone());
            tf
        }
    }

    pub fn clear(&self, c: Rgba) {
        unsafe { self.rt().Clear(Some(&color(c))) };
    }

    pub fn fill(&self, r: Rect, c: Rgba) {
        if c.3 <= 0.0 {
            return;
        }
        unsafe { self.rt().FillRectangle(&r.d2d(), self.brush(c)) };
    }

    pub fn round(&self, r: Rect, radius: f32, c: Rgba) {
        if c.3 <= 0.0 {
            return;
        }
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.rt().FillRoundedRectangle(&rr, self.brush(c)) };
    }

    pub fn round_stroke(&self, r: Rect, radius: f32, c: Rgba, width: f32) {
        let r = r.inset(width / 2.0, width / 2.0);
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.rt().DrawRoundedRectangle(&rr, self.brush(c), width, None) };
    }

    pub fn stroke(&self, r: Rect, c: Rgba, width: f32) {
        let r = r.inset(width / 2.0, width / 2.0);
        unsafe { self.rt().DrawRectangle(&r.d2d(), self.brush(c), width, None) };
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba, width: f32) {
        unsafe { self.rt().DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, self.brush(c), width, None) };
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, c: Rgba) {
        let e = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r };
        unsafe { self.rt().FillEllipse(&e, self.brush(c)) };
    }

    pub fn text(&mut self, s: &str, r: Rect, f: Font, c: Rgba, align: Align) {
        if s.is_empty() || r.w <= 0.0 {
            return;
        }
        let w: Vec<u16> = s.encode_utf16().collect();
        if mirror_w().is_some() {
            // Readable text at the mirrored spot; leading/trailing flip with the reading direction.
            let tf = self.format(f, align);
            unsafe {
                self.rt().SetTransform(&IDENTITY);
                self.rt().DrawText(&w, &tf, &mirror_rect(r).d2d(), self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                self.rt().SetTransform(&base_transform());
            }
            return;
        }
        let tf = self.format(f, align);
        unsafe {
            self.rt().DrawText(&w, &tf, &r.d2d(), self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    /// Text width in DIPs (cached).
    pub fn measure(&mut self, s: &str, f: Font) -> f32 {
        if let Some(w) = self.widths.borrow().get(&(f, s.to_string())) {
            return *w;
        }
        let tf = self.format(f, Align::Left);
        let w: Vec<u16> = s.encode_utf16().collect();
        let width = unsafe {
            match self.dw.CreateTextLayout(&w, &tf, 10_000.0, 100.0) {
                Ok(l) => {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = l.GetMetrics(&mut m);
                    m.widthIncludingTrailingWhitespace
                }
                Err(_) => s.len() as f32 * 7.0,
            }
        };
        let mut c = self.widths.borrow_mut();
        if c.len() > 50_000 {
            c.clear();
        }
        c.insert((f, s.to_string()), width);
        width
    }

    /// Height of `s` wrapped to `width` in a wrapping font.
    pub fn measure_wrapped(&mut self, s: &str, f: Font, width: f32) -> f32 {
        let tf = self.format(f, Align::Left);
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            match self.dw.CreateTextLayout(&w, &tf, width.max(1.0), 10_000.0) {
                Ok(l) => {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = l.GetMetrics(&mut m);
                    m.height.ceil()
                }
                Err(_) => 20.0,
            }
        }
    }

    /// Wrapped text, top-aligned (a `Font::UiWrap`-style font).
    pub fn text_wrapped(&mut self, s: &str, r: Rect, f: Font, c: Rgba) {
        self.text(s, r, f, c, Align::Left);
    }

    /// Draw what follows at `opacity` until `pop_opacity` (fades whole panels).
    pub fn push_opacity(&self, opacity: f32) {
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: D2D_RECT_F { left: -1e9, top: -1e9, right: 1e9, bottom: 1e9 },
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.clamp(0.0, 1.0),
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe { self.rt().PushLayer(&params, None) };
    }

    pub fn pop_opacity(&self) {
        unsafe { self.rt().PopLayer() };
    }

    /// A Segoe Fluent Icons glyph by code point.
    /// Icons stay mirrored in right-to-left layouts, so arrows point the reading way.
    pub fn glyph(&mut self, code: u32, r: Rect, f: Font, c: Rgba) {
        let s = char::from_u32(code).map(|c| c.to_string()).unwrap_or_default();
        if mirror_w().is_none() {
            return self.text(&s, r, f, c, Align::Center);
        }
        let tf = self.format(f, Align::Center);
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let _ = tf.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
            self.rt().DrawText(&w, &tf, &r.d2d(), self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            let _ = tf.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
        }
    }

    pub fn clip(&self, r: Rect) {
        unsafe { self.rt().PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        unsafe { self.rt().PopAxisAlignedClip() };
    }

    pub fn bitmap(&self, b: &ID2D1Bitmap, r: Rect, opacity: f32) {
        unsafe {
            if mirror_w().is_some() {
                self.rt().SetTransform(&IDENTITY);
                self.rt().DrawBitmap(b, Some(&mirror_rect(r).d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                self.rt().SetTransform(&base_transform());
            } else {
                self.rt().DrawBitmap(b, Some(&r.d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
        }
    }

    pub fn upload(&self, p: &rivet_win::icons::Pixels) -> Option<ID2D1Bitmap> {
        let rt = self.rt.as_ref()?;
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        unsafe { rt.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.bgra.as_ptr() as *const _), p.w * 4, &props).ok() }
    }

    /// A folder drawn as a tactile object (back sheet, paper, front flap), DESIGN "Folder object".
    pub fn folder(&self, r: Rect, front: Rgba, back: Rgba, paper: Rgba, lift: f32) {
        let s = r.w.min(r.h);
        let x = r.x + (r.w - s) / 2.0;
        let y = r.y + (r.h - s) / 2.0;
        let rad = (s * 0.08).max(1.5);
        // back with tab
        self.round(Rect::new(x, y + s * 0.14, s * 0.42, s * 0.2), rad, back);
        self.round(Rect::new(x, y + s * 0.22, s, s * 0.66), rad, back);
        // paper
        if s >= 24.0 {
            self.round(Rect::new(x + s * 0.1, y + s * 0.28 - lift, s * 0.8, s * 0.4), rad * 0.6, paper);
        }
        // front
        self.round(Rect::new(x, y + s * 0.36, s, s * 0.52), rad, front);
    }

    pub fn begin(&self) {
        unsafe {
            self.rt().BeginDraw();
            self.rt().SetTransform(&base_transform());
        }
    }

    /// Returns false when the target must be recreated.
    pub fn end(&mut self) -> bool {
        let r = unsafe { self.rt().EndDraw(None, None) };
        match r {
            Ok(()) => true,
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.discard();
                false
            }
            Err(_) => true,
        }
    }
}

#[allow(dead_code)]
fn _iface(_: &ID2D1Bitmap) -> Option<ID2D1Image> {
    None::<ID2D1Image>.and_then(|i| i.cast().ok())
}
