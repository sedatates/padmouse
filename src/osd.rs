//! Ekranın altında beliren, tıklamayı engellemeyen, kendiliğinden kaybolan bildirim.
//! Durum göstergesi olduğu için hap şeklinde. Vurgu rengi yalnızca "fare modu açık"ta.

use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::DT_LEFT;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::draw::{self, px, rect, Canvas, Font, Rgb};
use crate::icon;

pub const READY: u32 = 0;
pub const ON: u32 = 1;
pub const OFF: u32 = 2;
pub const RELOADED: u32 = 3;
pub const DISCONNECTED: u32 = 4;
pub const ALREADY: u32 = 5;
pub const BATTERY_LOW: u32 = 6;
pub const BATTERY_EMPTY: u32 = 7;

/// Tepsi simgesi renkleri.
pub const GREEN: Rgb = draw::ACCENT;
pub const GRAY: Rgb = (139, 147, 163);

static HWND_OSD: AtomicIsize = AtomicIsize::new(0);
const T_HOLD: usize = 1;

const CW: f32 = 384.0;
const CH: f32 = 80.0;

/// (başlık, açıklama, vurgulu mu)
fn content(kind: u32) -> (&'static str, &'static str, bool) {
    match kind {
        ON => ("Fare modu açık", "Sol çubuk imleç · RT / LT ses", true),
        OFF => ("Fare modu kapalı", "Kontrolcü oyunlar için serbest", false),
        RELOADED => ("Ayarlar uygulandı", "padmouse.ini", false),
        DISCONNECTED => ("Kontrolcü bağlantısı koptu", "Bağlanınca kaldığı yerden devam eder", false),
        ALREADY => ("PadMouse zaten çalışıyor", "Simgesi görev çubuğunun sağında", false),
        BATTERY_LOW => ("Kontrolcü pili azaldı", "Şarj et ya da pili değiştir", false),
        BATTERY_EMPTY => ("Kontrolcü pili bitmek üzere", "Kısa süre içinde kapanabilir", false),
        _ => ("PadMouse hazır", "X + Menü ile fare modunu aç", false),
    }
}

fn hwnd() -> HWND {
    HWND_OSD.load(Relaxed) as HWND
}

pub unsafe fn init(hinst: HINSTANCE) {
    HWND_OSD.store(draw::create_popup(hinst, "PadMouseOsd", proc_, true) as isize, Relaxed);
}

pub unsafe fn hide() {
    KillTimer(hwnd(), T_HOLD);
    draw::hide_now(hwnd());
}

pub unsafe fn show(kind: u32) {
    let h = hwnd();
    if h.is_null() {
        return;
    }
    crate::volume::hide();
    let t = draw::theme();
    let s = draw::scale();
    let m = px(draw::SHADOW);
    let (cw, ch) = (px(CW), px(CH));
    let (w, ht) = (cw + 2 * m, ch + 2 * m);
    let mut c = Canvas::new(w, ht);
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + cw) as f32, (m + ch) as f32);
    draw::card(&mut c, x0, y0, x1, y1, ch as f32 / 2.0, s);

    let (title, sub, active) = content(kind);
    // Simge dairesi: kart içinde 16 boşlukla, 48 çapında
    let r = 24.0 * s;
    let (bx, by) = (x0 + 16.0 * s + r, (y0 + y1) / 2.0);
    c.circle(bx, by, r, t.raised, 1.0);
    if kind == BATTERY_LOW || kind == BATTERY_EMPTY {
        let bh = 14.0 * s;
        let bw = bh * 1.9 + (bh / 9.0).max(1.0) * 2.2;
        draw::battery_icon(&mut c, bx - bw / 2.0, by, bh, if kind == BATTERY_EMPTY { 5 } else { 20 }, &t);
    } else {
        let isz = 28.0 * s;
        icon::draw(&mut c, bx - isz / 2.0, by - isz / 2.0, isz, if active { draw::ACCENT } else { t.muted }, 1.0);
    }

    let left = (bx + r + 16.0 * s) as i32;
    let right = (x1 - 28.0 * s) as i32;
    let mid = by as i32;
    let f1 = Font::new(px(draw::T_STRONG), 600);
    let f2 = Font::new(px(draw::T_BODY), 400);
    c.text(title, rect(left, mid - px(24.0), right, mid), f1.0, t.text, 1.0, DT_LEFT);
    c.text(sub, rect(left, mid, right, mid + px(22.0)), f2.0, t.muted, 1.0, DT_LEFT);
    // Mod değişince pil de görünsün (başlık satırının sağında)
    if matches!(kind, ON | OFF | READY) {
        draw::battery_badge(&mut c, right, mid - px(12.0), px(11.0) as f32, f2.0, &t);
    }

    let wa = draw::work_area();
    let x = wa.left + (wa.right - wa.left - w) / 2;
    let y = wa.bottom - ht - px(24.0) + m;
    if IsWindowVisible(h) != 0 {
        // Zaten görünüyorsa (ya da kapanırken) yalnızca içerik değişir, yeniden yükselmez.
        c.present_in_place(h);
        draw::enter(h, x, y, 0.0, 200.0);
    } else {
        c.present(h, x, y + px(8.0), 0);
        draw::enter(h, x, y, px(8.0) as f32, 200.0);
    }
    SetTimer(h, T_HOLD, 1600, None);
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_TIMER => {
            if wp == draw::T_ANIM {
                draw::tick(h);
            } else if wp == T_HOLD {
                KillTimer(h, T_HOLD);
                draw::exit(h, px(6.0) as f32, 150.0);
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
