//! PadMouse'un kendi ses göstergesi: ekranın sağ kenarında dikey hap.
//! Üstte yüzde, ortada ince ray + vurgu rengi dolgu + beyaz tutamaç, altta hoparlör.
//! Günde onlarca kez görüldüğü için hareketi en az: yalnızca hızlı solma.

use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::draw::{self, px, rect, Canvas, Font};

static HWND_VOL: AtomicIsize = AtomicIsize::new(0);
const T_HOLD: usize = 1;

const CW: f32 = 80.0;
const CH: f32 = 320.0;

fn hwnd() -> HWND {
    HWND_VOL.load(Relaxed) as HWND
}

pub unsafe fn init(hinst: HINSTANCE) {
    HWND_VOL.store(draw::create_popup(hinst, "PadMouseVolume", proc_, true) as isize, Relaxed);
}

pub unsafe fn hide() {
    KillTimer(hwnd(), T_HOLD);
    draw::hide_now(hwnd());
}

pub unsafe fn show(pct: u32, muted: bool) {
    let h = hwnd();
    let pct = pct.min(100);
    crate::osd::hide();
    let t = draw::theme();
    let s = draw::scale();
    let m = px(draw::SHADOW);
    let (cw, ch) = (px(CW), px(CH));
    let (w, ht) = (cw + 2 * m, ch + 2 * m);
    let mut c = Canvas::new(w, ht);
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + cw) as f32, (m + ch) as f32);
    draw::card(&mut c, x0, y0, x1, y1, cw as f32 / 2.0, s);

    let cx = (x0 + x1) / 2.0;
    let color = if muted { t.muted } else { t.text };

    // Üstte yüzde (ekrandaki tek büyük yazı)
    let big = Font::new(px(draw::T_TITLE), 600);
    c.text(&pct.to_string(), rect(x0 as i32, y0 as i32 + px(16.0), x1 as i32, y0 as i32 + px(60.0)), big.0, color, 1.0, DT_CENTER);

    // Ortada ray: 6 genişlik, aşağıdan dolar; tutamaç dolgunun ucunda
    let (top, bottom) = (y0 + 76.0 * s, y1 - 76.0 * s);
    let bw = 6.0 * s;
    let (l, r) = (cx - bw / 2.0, cx + bw / 2.0);
    c.rrect(l, top, r, bottom, bw / 2.0, t.raised2, 1.0);
    let fill_t = bottom - (bottom - top) * pct as f32 / 100.0;
    if pct > 0 {
        c.rrect(l, fill_t, r, bottom, bw / 2.0, if muted { t.muted } else { draw::ACCENT }, 1.0);
    }
    let kr = 10.0 * s;
    c.shadow(cx - kr, fill_t - kr + s, cx + kr, fill_t + kr + s, kr, 3.0 * s, (0, 0, 0), 0.30);
    c.circle(cx, fill_t, kr, (255, 255, 255), 1.0);
    c.stroke(cx - kr, fill_t - kr, cx + kr, fill_t + kr, kr, s.max(1.0), t.line.0, t.line.1);

    // Altta hoparlör (Windows simge yazı tipi)
    let glyph = if muted || pct == 0 {
        "\u{E74F}"
    } else if pct < 34 {
        "\u{E993}"
    } else if pct < 67 {
        "\u{E994}"
    } else {
        "\u{E995}"
    };
    let icons = Font::icons(px(draw::T_SUBTITLE));
    c.text(glyph, rect(x0 as i32, y1 as i32 - px(60.0), x1 as i32, y1 as i32 - px(20.0)), icons.0, color, 1.0, DT_CENTER);

    if draw::is_shown(h) {
        // Açıkken değer anında değişir; okunan veri kıpırdamaz.
        c.present_in_place(h);
    } else {
        let wa = draw::work_area();
        let x = wa.right - px(24.0) - cw - m;
        let y = wa.top + (wa.bottom - wa.top - ht) / 2;
        // Solarak kapanırken tekrar çağrılırsa o anki saydamlıktan geri gelir.
        let a0 = if IsWindowVisible(h) != 0 { draw::alpha_of(h) } else { 0 };
        c.present(h, x, y, a0);
        draw::enter(h, x, y, 0.0, 100.0);
    }
    SetTimer(h, T_HOLD, 1300, None);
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
                draw::exit(h, 0.0, 150.0);
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
