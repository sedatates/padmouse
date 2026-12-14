//! Kendi küçük çizim motorumuz ve PadMouse'un tasarım sistemi.
//!
//! Her pencere 32 bitlik, saydamlığı olan bir tuvale çizilir (kenarları
//! yumuşatılmış şekiller, kart gölgesi) ve UpdateLayeredWindow ile basılır.
//!
//! Tasarım kuralları (Appllama araştırmasından, bkz. README):
//! - Tek vurgu rengi: Xbox yeşili. Yalnızca "açık" durumu, seçili tuş, ses dolgusu.
//! - Tek gri ailesi: soğuk lacivert-gri; Windows temasına göre koyu ya da açık.
//! - Şekil: kartlar 20, tuşlar ve etiketler 10, durum göstergeleri hap, Xbox tuşları daire.
//! - Yazı ölçeği: 12 / 14 / 16 / 20 / 28. Boşluklar 4'ün katı.
//! - Renk geçişi ve parlama yok; gölge yalnızca kartın yüksekliği için.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering::Relaxed};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::wide;

pub type Rgb = (u8, u8, u8);

// ---------------------------------------------------------------- tasarım belirteçleri

/// Tek vurgu rengi.
pub const ACCENT: Rgb = (16, 168, 74);
/// Vurgu rengindeki tuşa basılırken.
pub const ACCENT_PRESSED: Rgb = (10, 120, 52);
/// Vurgu üstündeki yazı.
pub const ON_ACCENT: Rgb = (255, 255, 255);

pub const R_CARD: f32 = 20.0;
pub const R_KEY: f32 = 10.0;

pub const T_CAPTION: f32 = 12.0;
pub const T_BODY: f32 = 14.0;
pub const T_STRONG: f32 = 16.0;
pub const T_SUBTITLE: f32 = 20.0;
pub const T_TITLE: f32 = 28.0;

/// Kartın etrafında gölge için bırakılan boşluk (mantıksal piksel).
pub const SHADOW: f32 = 36.0;

#[derive(Clone, Copy)]
pub struct Theme {
    /// Kart zemini
    pub surface: Rgb,
    /// Kart üstündeki tuş
    pub raised: Rgb,
    /// Daha belirgin tuş / etiket
    pub raised2: Rgb,
    /// İnce kenarlık rengi ve saydamlığı
    pub line: (Rgb, f32),
    pub text: Rgb,
    pub muted: Rgb,
    pub shadow: f32,
}

const DARK: Theme = Theme {
    surface: (19, 22, 29),
    raised: (32, 36, 46),
    raised2: (44, 49, 61),
    line: ((255, 255, 255), 0.08),
    text: (241, 243, 247),
    muted: (139, 147, 163),
    shadow: 0.55,
};

const LIGHT: Theme = Theme {
    surface: (249, 250, 252),
    raised: (234, 237, 242),
    raised2: (220, 224, 231),
    line: ((15, 23, 42), 0.10),
    text: (17, 21, 30),
    muted: (92, 101, 117),
    shadow: 0.20,
};

static THEME_MODE: AtomicU8 = AtomicU8::new(0); // 0 otomatik, 1 koyu, 2 açık

pub fn set_theme_mode(m: u8) {
    THEME_MODE.store(m, Relaxed);
}

/// Ayardaki tema; otomatikse Windows'un sistem temasına (görev çubuğu) uyar.
pub fn theme() -> Theme {
    match THEME_MODE.load(Relaxed) {
        1 => return DARK,
        2 => return LIGHT,
        _ => {}
    }
    let mut v: u32 = 0;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut v as *mut u32 as _,
            &mut size,
        )
    } == ERROR_SUCCESS;
    if ok && v == 1 {
        LIGHT
    } else {
        DARK
    }
}

// ---------------------------------------------------------------- ölçek

static UI_SCALE: AtomicU32 = AtomicU32::new(0x3FC0_0000); // 1.5

pub fn set_ui_scale(f: f32) {
    UI_SCALE.store(f.to_bits(), Relaxed);
}

pub fn dpi() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

/// Ekran DPI'ı x arayüz boyutu.
pub fn scale() -> f32 {
    dpi() * f32::from_bits(UI_SCALE.load(Relaxed))
}

pub fn px(v: f32) -> i32 {
    (v * scale()).round() as i32
}

pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

// ---------------------------------------------------------------- yazı tipleri

static VARIABLE: AtomicU8 = AtomicU8::new(0); // 0 bilinmiyor, 1 var, 2 yok

/// Windows 11'in "Segoe UI Variable" yazı tipi var mı?
fn has_variable() -> bool {
    match VARIABLE.load(Relaxed) {
        1 => true,
        2 => false,
        _ => unsafe {
            let want = "Segoe UI Variable Display";
            let f = CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, wide(want).as_ptr());
            let dc = CreateCompatibleDC(null_mut());
            let of = SelectObject(dc, f);
            let mut buf = [0u16; 64];
            GetTextFaceW(dc, 64, buf.as_mut_ptr());
            SelectObject(dc, of);
            DeleteDC(dc);
            DeleteObject(f);
            let got = String::from_utf16_lossy(&buf);
            let ok = got.trim_end_matches('\0') == want;
            VARIABLE.store(if ok { 1 } else { 2 }, Relaxed);
            ok
        },
    }
}

/// Piksel boyutunda yazı tipi. 20 ve üstü "Display", altı "Text" optik boyutu.
pub unsafe fn font_px(h: i32, weight: i32) -> HFONT {
    let face = if !has_variable() {
        "Segoe UI"
    } else if h as f32 / scale() >= 20.0 {
        "Segoe UI Variable Display"
    } else {
        "Segoe UI Variable Text"
    };
    // 4 = ANTIALIASED_QUALITY: gri tonlu yumuşatma (saydam tuvalde ClearType renk saçar)
    CreateFontW(-h, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, wide(face).as_ptr())
}

/// Windows'un simge yazı tipi (hoparlör vb.).
pub unsafe fn font_icons_px(h: i32) -> HFONT {
    CreateFontW(-h, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, wide("Segoe MDL2 Assets").as_ptr())
}

pub fn measure(s: &str, f: HFONT) -> i32 {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let of = SelectObject(dc, f);
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut sz);
        SelectObject(dc, of);
        DeleteDC(dc);
        sz.cx
    }
}

/// Kapsam bitince kendini silen yazı tipi.
pub struct Font(pub HFONT);
impl Font {
    pub fn new(size_px: i32, weight: i32) -> Font {
        Font(unsafe { font_px(size_px, weight) })
    }
    pub fn icons(size_px: i32) -> Font {
        Font(unsafe { font_icons_px(size_px) })
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

// ---------------------------------------------------------------- tuval

fn bmi(w: i32, h: i32) -> BITMAPINFO {
    let mut b: BITMAPINFO = unsafe { std::mem::zeroed() };
    b.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    b.bmiHeader.biWidth = w;
    b.bmiHeader.biHeight = -h;
    b.bmiHeader.biPlanes = 1;
    b.bmiHeader.biBitCount = 32;
    b.bmiHeader.biCompression = BI_RGB as _;
    b
}

fn rbox(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let r = r.min(hx).min(hy).max(0.0);
    let qx = (x - (x0 + x1) / 2.0).abs() - (hx - r);
    let qy = (y - (y0 + y1) / 2.0).abs() - (hy - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Önceden çarpılmış (premultiplied) BGRA pikselin üstüne renk karıştır.
#[inline]
fn blend(p: &mut u32, c: Rgb, a: f32) {
    if a <= 0.001 {
        return;
    }
    let a = a.min(1.0);
    let ia = 1.0 - a;
    let d = *p;
    let ch = |shift: u32, src: u8| ((src as f32 * a + ((d >> shift) & 255) as f32 * ia) + 0.5) as u32;
    let na = ((255.0 * a + ((d >> 24) & 255) as f32 * ia) + 0.5) as u32;
    *p = na.min(255) << 24 | ch(16, c.0).min(255) << 16 | ch(8, c.1).min(255) << 8 | ch(0, c.2).min(255);
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let info = bmi(w, h);
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bmp);
            std::ptr::write_bytes(bits as *mut u32, 0, (w * h) as usize);
            Canvas { w, h, dc, bmp, old, bits: bits as *mut u32 }
        }
    }

    fn px(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    /// Genel tarayıcı: kutu içindeki her piksel için kaplama (0..1) hesaplar.
    pub fn raster(&mut self, bb: (f32, f32, f32, f32), cov: impl Fn(f32, f32) -> f32, c: Rgb, a: f32) {
        let (w, h) = (self.w, self.h);
        let x0 = (bb.0.floor() as i32).max(0);
        let y0 = (bb.1.floor() as i32).max(0);
        let x1 = (bb.2.ceil() as i32).min(w);
        let y1 = (bb.3.ceil() as i32).min(h);
        let px = self.px();
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let row = (y * w) as usize;
            for x in x0..x1 {
                let k = cov(x as f32 + 0.5, fy);
                if k > 0.002 {
                    blend(&mut px[row + x as usize], c, a * k);
                }
            }
        }
    }

    pub fn rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c: Rgb, a: f32) {
        self.raster((x0, y0, x1, y1), |x, y| (0.5 - rbox(x, y, x0, y0, x1, y1, r)).clamp(0.0, 1.0), c, a);
    }

    /// İçten çizgi (kenarlık).
    pub fn stroke(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, c: Rgb, a: f32) {
        self.raster(
            (x0, y0, x1, y1),
            |x, y| {
                let d = rbox(x, y, x0, y0, x1, y1, r);
                (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + width)).clamp(0.0, 1.0)
            },
            c,
            a,
        );
    }

    /// Yumuşak gölge.
    pub fn shadow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, blur: f32, c: Rgb, a: f32) {
        self.raster(
            (x0 - blur, y0 - blur, x1 + blur, y1 + blur),
            |x, y| 1.0 - smoothstep(-blur, blur, rbox(x, y, x0, y0, x1, y1, r)),
            c,
            a,
        );
    }

    pub fn circle(&mut self, cx: f32, cy: f32, rad: f32, c: Rgb, a: f32) {
        self.rrect(cx - rad, cy - rad, cx + rad, cy + rad, rad, c, a);
    }

    /// Yazıyı gri tonlu maske olarak çizip istenen renk ve saydamlıkla karıştırır.
    pub fn text(&mut self, s: &str, r: RECT, f: HFONT, c: Rgb, a: f32, align: u32) {
        let (tw, th) = (r.right - r.left, r.bottom - r.top);
        if tw <= 0 || th <= 0 || s.is_empty() {
            return;
        }
        unsafe {
            let mdc = CreateCompatibleDC(null_mut());
            let info = bmi(tw, th);
            let mut bits = null_mut();
            let bmp = CreateDIBSection(mdc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(mdc);
                return;
            }
            let ob = SelectObject(mdc, bmp);
            std::ptr::write_bytes(bits as *mut u32, 0, (tw * th) as usize);
            let of = SelectObject(mdc, f);
            SetTextColor(mdc, 0x00FF_FFFF);
            SetBkMode(mdc, TRANSPARENT as _);
            let w = wide(s);
            let mut rc = rect(0, 0, tw, th);
            DrawTextW(mdc, w.as_ptr(), -1, &mut rc, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align);
            GdiFlush();
            let src = std::slice::from_raw_parts(bits as *const u32, (tw * th) as usize);
            let (cw, chh) = (self.w, self.h);
            let dst = self.px();
            for y in 0..th {
                let cy = r.top + y;
                if cy < 0 || cy >= chh {
                    continue;
                }
                for x in 0..tw {
                    let cx = r.left + x;
                    if cx < 0 || cx >= cw {
                        continue;
                    }
                    let v = src[(y * tw + x) as usize];
                    let k = ((v >> 16) & 255).max((v >> 8) & 255).max(v & 255);
                    if k > 0 {
                        blend(&mut dst[(cy * cw + cx) as usize], c, a * k as f32 / 255.0);
                    }
                }
            }
            SelectObject(mdc, of);
            SelectObject(mdc, ob);
            DeleteObject(bmp);
            DeleteDC(mdc);
        }
    }

    /// Tuvali pencereye bas: (x, y) sol üst köşe, `alpha` saydamlık.
    pub fn present(&self, h: HWND, x: i32, y: i32, alpha: u8) {
        unsafe {
            let pos = POINT { x, y };
            let size = SIZE { cx: self.w, cy: self.h };
            let src = POINT { x: 0, y: 0 };
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
            let sdc = GetDC(null_mut());
            UpdateLayeredWindow(h, sdc, &pos, &size, self.dc, &src, 0, &bf, ULW_ALPHA);
            ReleaseDC(null_mut(), sdc);
            ALPHA.with(|m| m.borrow_mut().insert(h as isize, alpha));
        }
    }

    /// Pencere açıkken içeriği yenile: yerini ve o anki saydamlığını koru.
    pub fn present_in_place(&self, h: HWND) {
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            self.present(h, r.left, r.top, alpha_of(h));
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

// ---------------------------------------------------------------- ortak parçalar

/// Kart: düz zemin, ince kenarlık, yükseklik için yumuşak gölge.
pub fn card(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, s: f32) {
    let t = theme();
    c.shadow(x0, y0 + 8.0 * s, x1, y1 + 8.0 * s, r, 24.0 * s, (0, 0, 0), t.shadow);
    c.rrect(x0, y0, x1, y1, r, t.surface, 1.0);
    c.stroke(x0, y0, x1, y1, r, s.max(1.0), t.line.0, t.line.1);
}

/// Xbox tuşlarının kendi renkleri (zemin, yazı). Donanımı yansıttıkları için
/// vurgu sayılmaz; kumanda uygulamalarındaki renkli fonksiyon tuşları gibi.
fn xbox_colors(label: &str) -> Option<(Rgb, Rgb)> {
    match label {
        "A" => Some(((22, 163, 74), (255, 255, 255))),
        "B" => Some(((220, 38, 38), (255, 255, 255))),
        "X" => Some(((37, 99, 235), (255, 255, 255))),
        "Y" => Some(((234, 179, 8), (31, 26, 0))),
        _ => None,
    }
}

/// Tuş etiketi: A/B/X/Y kendi renginde daire, diğerleri köşesi 10 olan tuş kapağı.
/// (x, cy) sol kenar ve dikey merkez; dönüş genişlik.
pub fn chip(c: &mut Canvas, x: i32, cy: i32, label: &str, h: i32, f: HFONT) -> i32 {
    let t = theme();
    let (xf, top, hf) = (x as f32, (cy - h / 2) as f32, h as f32);
    if let Some((bg, fg)) = xbox_colors(label) {
        c.rrect(xf, top, xf + hf, top + hf, hf / 2.0, bg, 1.0);
        c.text(label, rect(x, cy - h / 2, x + h, cy + h / 2), f, fg, 1.0, DT_CENTER);
        return h;
    }
    let w = (measure(label, f) as f32 + hf * 0.8).max(hf).round() as i32;
    let (wf, r) = (w as f32, hf / 3.0);
    c.rrect(xf, top, xf + wf, top + hf, r, t.raised2, 1.0);
    c.stroke(xf, top, xf + wf, top + hf, r, 1.0, t.line.0, t.line.1);
    c.text(label, rect(x, cy - h / 2, x + w, cy + h / 2), f, t.text, 1.0, DT_CENTER);
    w
}

// ---------------------------------------------------------------- pil

/// Uyarı kırmızısı: yalnızca kontrolcü pili azken.
pub const WARN: Rgb = (239, 68, 68);
/// Bu yüzdenin altı "az" sayılır.
pub const BATTERY_LOW: u8 = 20;

/// Ortak pil durumu: worker yazar, pencereler okur. 0 = bilinmiyor.
static BATTERY: AtomicU32 = AtomicU32::new(0);

/// Değiştiyse true döner.
pub fn set_battery(v: Option<crate::battery::Battery>) -> bool {
    use crate::battery::Battery::*;
    let n = match v {
        None => 0,
        Some(Wired) => 0x1_0000 | 0x200,
        Some(Percent(p, exact)) => 0x1_0000 | (exact as u32) << 8 | p as u32,
    };
    BATTERY.swap(n, Relaxed) != n
}

pub fn battery() -> Option<crate::battery::Battery> {
    use crate::battery::Battery::*;
    let n = BATTERY.load(Relaxed);
    if n & 0x1_0000 == 0 {
        None
    } else if n & 0x200 != 0 {
        Some(Wired)
    } else {
        Some(Percent((n & 0xFF) as u8, n & 0x100 != 0))
    }
}

/// "%76", tahminse "Orta", kabloluysa "Kablolu".
pub fn battery_text() -> Option<String> {
    use crate::battery::Battery::*;
    Some(match battery()? {
        Wired => "Kablolu".into(),
        Percent(p, true) => format!("%{}", p),
        Percent(p, false) => match p {
            0..=10 => "Boş",
            11..=20 => "Az",
            21..=60 => "Orta",
            _ => "Dolu",
        }
        .into(),
    })
}

/// Pil simgesi: (x, cy) sol kenar ve dikey merkez, h yükseklik; yüzdeyle orantılı dolar.
/// Dönüş genişlik. Az ise kırmızı.
pub fn battery_icon(c: &mut Canvas, x: f32, cy: f32, h: f32, pct: u8, t: &Theme) -> f32 {
    let w = h * 1.9;
    let line = (h / 9.0).max(1.0);
    let col = if pct <= BATTERY_LOW { WARN } else { t.text };
    let (top, bot) = (cy - h / 2.0, cy + h / 2.0);
    c.stroke(x, top, x + w, bot, h * 0.22, line, col, 1.0);
    c.rrect(x + w + line * 0.6, cy - h * 0.2, x + w + line * 2.2, cy + h * 0.2, line * 0.6, col, 1.0);
    let pad = line * 2.0;
    let inner = w - pad * 2.0;
    let fill = (inner * pct.min(100) as f32 / 100.0).max(if pct > 0 { line * 1.5 } else { 0.0 });
    if fill > 0.0 {
        c.rrect(x + pad, top + pad, x + pad + fill, bot - pad, line * 0.5, col, 1.0);
    }
    w + line * 2.2
}

/// Başlıklarda: [pil simgesi] %76 — sağ kenarı 'right' olacak şekilde. Bilinmiyorsa çizmez.
pub fn battery_badge(c: &mut Canvas, right: i32, cy: i32, h: f32, f: HFONT, t: &Theme) {
    use crate::battery::Battery::*;
    let (Some(text), Some(b)) = (battery_text(), battery()) else { return };
    let tw = measure(&text, f);
    let tx = right - tw;
    let low = matches!(b, Percent(p, _) if p <= BATTERY_LOW);
    c.text(&text, rect(tx, cy - h as i32, right + 2, cy + h as i32), f, if low { WARN } else { t.muted }, 1.0, DT_LEFT);
    if let Percent(p, _) = b {
        let iw = h * 1.9 + (h / 9.0).max(1.0) * 2.2;
        battery_icon(c, tx as f32 - h * 0.5 - iw, cy as f32, h, p, t);
    }
}
// ---------------------------------------------------------------- hareket

/// Hareket zamanlayıcısının kimliği; her pencere WM_TIMER'da `tick` çağırır.
pub const T_ANIM: usize = 0xA1;

#[derive(Clone, Copy)]
struct Motion {
    start: Instant,
    dur: f32,
    a0: f32,
    a1: f32,
    dy0: f32,
    dy1: f32,
    x: i32,
    y: i32,
    hide: bool,
}

thread_local! {
    static MOTION: RefCell<HashMap<isize, Motion>> = RefCell::new(HashMap::new());
    static ALPHA: RefCell<HashMap<isize, u8>> = RefCell::new(HashMap::new());
}

/// Güçlü yavaşlayan eğri: cubic-bezier(0.23, 1, 0.32, 1).
fn ease_out(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.23f32, 1.0f32, 0.32f32, 1.0f32);
    let bx = |u: f32| 3.0 * (1.0 - u).powi(2) * u * x1 + 3.0 * (1.0 - u) * u * u * x2 + u * u * u;
    let by = |u: f32| 3.0 * (1.0 - u).powi(2) * u * y1 + 3.0 * (1.0 - u) * u * u * y2 + u * u * u;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let m = (lo + hi) / 2.0;
        if bx(m) < t {
            lo = m;
        } else {
            hi = m;
        }
    }
    by((lo + hi) / 2.0)
}

/// Windows'ta "Animasyonları göster" kapalıysa hareket yerine yalnızca solma.
pub fn reduce_motion() -> bool {
    let mut on: BOOL = 1;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut BOOL as _, 0) };
    on == 0
}

pub fn alpha_of(h: HWND) -> u8 {
    ALPHA.with(|m| m.borrow().get(&(h as isize)).copied().unwrap_or(0))
}

unsafe fn apply(h: HWND, x: i32, y: i32, alpha: u8) {
    SetWindowPos(h, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(h, null_mut(), null(), null(), null_mut(), null(), 0, &bf, ULW_ALPHA);
    ALPHA.with(|m| m.borrow_mut().insert(h as isize, alpha));
}

unsafe fn start(h: HWND, m: Motion) {
    MOTION.with(|map| map.borrow_mut().insert(h as isize, m));
    tick(h);
    SetTimer(h, T_ANIM, 10, None);
}

/// Pencere zaten görünüyor ve kapanmıyor mu?
pub fn is_shown(h: HWND) -> bool {
    let exiting = MOTION.with(|m| m.borrow().get(&(h as isize)).map(|m| m.hide).unwrap_or(false));
    unsafe { IsWindowVisible(h) != 0 && !exiting }
}

/// Belir: (x, y) hedef konuma `rise` piksel aşağıdan yükselip solarak gelir.
/// İçerik önceden `present` ile basılmış olmalı.
pub unsafe fn enter(h: HWND, x: i32, y: i32, rise: f32, dur_ms: f32) {
    let from = if IsWindowVisible(h) != 0 { alpha_of(h) as f32 } else { 0.0 };
    let rise = if reduce_motion() { 0.0 } else { rise };
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    start(h, Motion { start: Instant::now(), dur: dur_ms, a0: from, a1: 255.0, dy0: rise, dy1: 0.0, x, y, hide: false });
}

/// Çık: geldiği yöne `drop` piksel inip solarak kaybolur.
pub unsafe fn exit(h: HWND, drop: f32, dur_ms: f32) {
    if IsWindowVisible(h) == 0 {
        return;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let drop = if reduce_motion() { 0.0 } else { drop };
    let m = Motion { start: Instant::now(), dur: dur_ms, a0: alpha_of(h) as f32, a1: 0.0, dy0: 0.0, dy1: drop, x: r.left, y: r.top, hide: true };
    start(h, m);
}

/// Hemen gizle (animasyonsuz).
pub unsafe fn hide_now(h: HWND) {
    KillTimer(h, T_ANIM);
    MOTION.with(|m| m.borrow_mut().remove(&(h as isize)));
    ShowWindow(h, SW_HIDE);
    ALPHA.with(|m| m.borrow_mut().insert(h as isize, 0));
}

/// Bir hareket karesi. Pencereler T_ANIM zamanlayıcısında çağırır.
pub unsafe fn tick(h: HWND) {
    let Some(m) = MOTION.with(|map| map.borrow().get(&(h as isize)).copied()) else {
        KillTimer(h, T_ANIM);
        return;
    };
    let t = if m.dur <= 0.0 { 1.0 } else { (m.start.elapsed().as_secs_f32() * 1000.0 / m.dur).min(1.0) };
    let e = ease_out(t);
    let a = (m.a0 + (m.a1 - m.a0) * e).round().clamp(0.0, 255.0) as u8;
    let dy = (m.dy0 + (m.dy1 - m.dy0) * e).round() as i32;
    apply(h, m.x, m.y + dy, a);
    if t >= 1.0 {
        KillTimer(h, T_ANIM);
        MOTION.with(|map| map.borrow_mut().remove(&(h as isize)));
        if m.hide {
            ShowWindow(h, SW_HIDE);
        }
    }
}

// ---------------------------------------------------------------- pencere

pub unsafe fn create_popup(
    hinst: HINSTANCE,
    class: &str,
    proc_: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    click_through: bool,
) -> HWND {
    let cls = wide(class);
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(proc_),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);
    let mut ex = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if click_through {
        ex |= WS_EX_TRANSPARENT;
    }
    CreateWindowExW(ex, cls.as_ptr(), wide("PadMouse").as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hinst, null())
}

pub unsafe fn work_area() -> RECT {
    let mut wa: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as _, 0);
    wa
}
