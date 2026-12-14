//! Tuş rehberi: ekranın ortasında, Xbox renklerinde tuş etiketleriyle iki sütunluk kart.
//! Kontrolcüde Back basılı tutunca veya tepsi menüsünden açılır.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::draw::{self, rect, Canvas, Font};
use crate::{icon, HELP_OPEN};

pub const TOGGLE: usize = 0;
pub const HIDE: usize = 1;
pub const SHOW: usize = 2;

enum Item {
    H(&'static str),
    R(&'static [&'static str], &'static str, &'static str),
}
use Item::*;

const LEFT: &[Item] = &[
    H("AÇ / KAPA"),
    R(&["X", "Menü"], "+", "Fare modunu aç / kapat"),
    R(&["L3", "R3"], "+", "Yedek aç / kapat"),
    R(&["Back"], "basılı tut", "Bu rehberi aç / kapat"),
    R(&["Menü"], "basılı tut", "Ayarları aç / kapat"),
    R(&["Back", "Menü"], "+", "1.5 sn basılı: programı kapat"),
    H("FARE"),
    R(&["Sol çubuk"], "", "İmleç"),
    R(&["Sağ çubuk"], "", "Kaydırma"),
    R(&["A"], "", "Sol tık · basılı tut: sürükle"),
    R(&["B"], "", "Sağ tık"),
    R(&["Y"], "", "Orta tık"),
    R(&["RB"], "", "Hızlı imleç (basılı tut)"),
    R(&["LB"], "", "Hassas imleç (basılı tut)"),
];

const RIGHT: &[Item] = &[
    H("SES VE MEDYA"),
    R(&["RT"], "", "Sesi aç (bastıkça hızlanır)"),
    R(&["LT"], "", "Sesi kıs"),
    R(&["Back"], "", "Sesi kapat / aç"),
    R(&["Menü"], "", "Oynat / duraklat"),
    R(&["D-pad"], "", "Yön tuşları"),
    H("EKRAN KLAVYESİ · X İLE AÇ"),
    R(&["D-pad"], "", "Tuş seç"),
    R(&["A"], "", "Yaz"),
    R(&["B"], "", "Sil"),
    R(&["Y"], "", "Boşluk"),
    R(&["Menü"], "", "Enter"),
    R(&["LB", "RB"], "/", "Büyük harf / semboller"),
    R(&["X"], "", "Klavyeyi kapat"),
];

// Kart ölçüleri (mantıksal piksel, 4'ün katları)
const W: f32 = 976.0;
const TOP: f32 = 120.0;
const ROW: f32 = 40.0;
const HEAD: f32 = 48.0;
const FOOT: f32 = 72.0;
const COL1: f32 = 40.0;
const COL2: f32 = 512.0;
const DESC: f32 = 196.0;

static HWND_HELP: AtomicIsize = AtomicIsize::new(0);
static S: AtomicU32 = AtomicU32::new(0x3F80_0000);

fn hwnd() -> HWND {
    HWND_HELP.load(Relaxed) as HWND
}

/// Rehbere özel ölçek: ayardaki boyut, ama ekrana sığmıyorsa küçültülmüş hali.
fn sc() -> f32 {
    f32::from_bits(S.load(Relaxed))
}
fn p(v: f32) -> f32 {
    v * sc()
}
fn pi(v: f32) -> i32 {
    p(v).round() as i32
}

fn column_height(items: &[Item]) -> f32 {
    items.iter().map(|i| if matches!(i, H(_)) { HEAD } else { ROW }).sum()
}

fn card_h() -> f32 {
    TOP + column_height(LEFT).max(column_height(RIGHT)) + FOOT
}

pub unsafe fn init(hinst: HINSTANCE) {
    HWND_HELP.store(draw::create_popup(hinst, "PadMouseHelp", proc_, false) as isize, Relaxed);
}

pub unsafe fn command(cmd: usize) {
    let open = HELP_OPEN.load(Relaxed);
    let want = match cmd {
        TOGGLE => !open,
        SHOW => true,
        _ => false,
    };
    if want && !open {
        render();
    } else if !want && open {
        draw::exit(hwnd(), p(6.0), 150.0);
    }
    HELP_OPEN.store(want, Relaxed);
}

unsafe fn column(c: &mut Canvas, t: &draw::Theme, items: &[Item], x0: f32, top: f32) {
    let head = Font::new(pi(draw::T_CAPTION), 600);
    let chip = Font::new(pi(draw::T_CAPTION), 600);
    let desc = Font::new(pi(draw::T_BODY), 400);
    let mut y = top;
    for item in items {
        match item {
            H(title) => {
                // Bölüm başlığı: gri, büyük harf, küçük punto
                let base = y + p(HEAD) - p(12.0);
                c.text(title, rect(x0 as i32, (base - p(16.0)) as i32, (x0 + p(440.0)) as i32, base as i32), head.0, t.muted, 1.0, DT_LEFT);
                y += p(HEAD);
            }
            R(keys, between, d) => {
                let cy = (y + p(ROW) / 2.0) as i32;
                let mut cx = x0 as i32;
                for (n, k) in keys.iter().enumerate() {
                    if n > 0 {
                        let sw = draw::measure(between, desc.0);
                        c.text(between, rect(cx + pi(8.0), cy - pi(12.0), cx + pi(8.0) + sw + 2, cy + pi(12.0)), desc.0, t.muted, 1.0, DT_LEFT);
                        cx += sw + pi(16.0);
                    }
                    cx += draw::chip(c, cx, cy, k, pi(28.0), chip.0);
                }
                if keys.len() == 1 && !between.is_empty() {
                    let sw = draw::measure(between, desc.0);
                    c.text(between, rect(cx + pi(8.0), cy - pi(12.0), cx + pi(8.0) + sw + 2, cy + pi(12.0)), desc.0, t.muted, 1.0, DT_LEFT);
                }
                c.text(d, rect((x0 + p(DESC)) as i32, cy - pi(12.0), (x0 + p(448.0)) as i32, cy + pi(12.0)), desc.0, t.text, 1.0, DT_LEFT);
                y += p(ROW);
            }
        }
    }
}

unsafe fn render() {
    let h = hwnd();
    let t = draw::theme();
    let wa = draw::work_area();
    let (aw, ah) = ((wa.right - wa.left) as f32, (wa.bottom - wa.top) as f32);
    let sh = draw::SHADOW;
    let fit = (ah * 0.96 / (card_h() + 2.0 * sh)).min(aw * 0.96 / (W + 2.0 * sh));
    S.store(draw::scale().min(fit).to_bits(), Relaxed);
    let s = sc();

    let m = pi(sh);
    let (cw, ch) = (pi(W), pi(card_h()));
    let (w, ht) = (cw + 2 * m, ch + 2 * m);
    let mut c = Canvas::new(w, ht);
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + cw) as f32, (m + ch) as f32);
    draw::card(&mut c, x0, y0, x1, y1, p(draw::R_CARD), s);

    // Başlık: nötr dairede kontrolcü + ad
    let (bx, by, br) = (x0 + p(COL1) + p(24.0), y0 + p(56.0), p(24.0));
    c.circle(bx, by, br, t.raised, 1.0);
    icon::draw(&mut c, bx - p(15.0), by - p(15.0), p(30.0), t.text, 1.0);
    let title = Font::new(pi(draw::T_TITLE), 600);
    let sub = Font::new(pi(draw::T_BODY), 400);
    let tx = (bx + br + p(16.0)) as i32;
    c.text("PadMouse", rect(tx, (by - p(32.0)) as i32, x1 as i32, (by + p(4.0)) as i32), title.0, t.text, 1.0, DT_LEFT);
    c.text("Tuş rehberi", rect(tx, (by + p(4.0)) as i32, x1 as i32, (by + p(28.0)) as i32), sub.0, t.muted, 1.0, DT_LEFT);

    // Sağ üstte kontrolcü pili
    draw::battery_badge(&mut c, (x1 - p(COL1)) as i32, by as i32, p(12.0), sub.0, &t);

    // Başlık altı 1 px çizgi
    c.rrect(x0 + p(COL1), y0 + p(100.0), x1 - p(COL1), y0 + p(100.0) + s.max(1.0), 0.0, t.line.0, t.line.1);

    column(&mut c, &t, LEFT, x0 + p(COL1), y0 + p(TOP) - p(16.0));
    column(&mut c, &t, RIGHT, x0 + p(COL2), y0 + p(TOP) - p(16.0));

    // Alt bilgi: "Kapatmak için [B] ya da [Back] · veya pencereye tıkla" ortada
    let chipf = Font::new(pi(draw::T_CAPTION), 600);
    let parts = ["Kapatmak için", "B", "ya da", "Back", "· veya pencereye tıkla"];
    let gap = pi(8.0);
    let chip_h = pi(24.0);
    let widths: Vec<i32> = parts
        .iter()
        .map(|x| match *x {
            "B" => chip_h,
            "Back" => (draw::measure(x, chipf.0) as f32 + chip_h as f32 * 0.8).round() as i32,
            _ => draw::measure(x, sub.0),
        })
        .collect();
    let total: i32 = widths.iter().sum::<i32>() + gap * (parts.len() as i32 - 1);
    let mut fx = (x0 as i32 + x1 as i32 - total) / 2;
    let fy = (y1 - p(FOOT) / 2.0) as i32;
    for (x, w) in parts.iter().zip(widths) {
        if *x == "B" || *x == "Back" {
            draw::chip(&mut c, fx, fy, x, chip_h, chipf.0);
        } else {
            c.text(x, rect(fx, fy - pi(12.0), fx + w + 2, fy + pi(12.0)), sub.0, t.muted, 1.0, DT_CENTER);
        }
        fx += w + gap;
    }

    let x = wa.left + (wa.right - wa.left - w) / 2;
    let y = wa.top + (wa.bottom - wa.top - ht) / 2;
    c.present(h, x, y + pi(8.0), 0);
    draw::enter(h, x, y, p(8.0), 200.0);
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            command(HIDE);
            0
        }
        WM_TIMER => {
            if wp == draw::T_ANIM {
                draw::tick(h);
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}