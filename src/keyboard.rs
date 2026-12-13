//! Kontrolcüyle kullanılan ekran klavyesi. Odağı çalmaz: yazılan harfler o an
//! açık olan pencereye gider. Fareyle tıklanarak da kullanılabilir.

use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::draw::{self, rect, Canvas, Font, SHADOW};
use crate::input;
use crate::KB_OPEN;

pub const TOGGLE: usize = 0;
pub const UP: usize = 1;
pub const DOWN: usize = 2;
pub const LEFT: usize = 3;
pub const RIGHT: usize = 4;
pub const PRESS: usize = 5;
pub const BACKSPACE: usize = 6;
pub const SPACE: usize = 7;
pub const ENTER: usize = 8;
pub const SHIFT: usize = 9;
pub const SYM: usize = 10;
pub const HIDE: usize = 11;

#[derive(Clone, Copy, PartialEq)]
enum K {
    Ch(&'static str),
    Back,
    Enter,
    Shift,
    Sym,
    Space,
    Left,
    Right,
    Close,
    Tab,
}

macro_rules! c {
    ($s:literal) => {
        (K::Ch($s), 1)
    };
}

type Row = &'static [(K, u8)];

const LETTERS: [Row; 5] = [
    &[c!("1"), c!("2"), c!("3"), c!("4"), c!("5"), c!("6"), c!("7"), c!("8"), c!("9"), c!("0"), (K::Back, 2)],
    &[c!("q"), c!("w"), c!("e"), c!("r"), c!("t"), c!("y"), c!("u"), c!("ı"), c!("o"), c!("p"), c!("ğ"), c!("ü")],
    &[c!("a"), c!("s"), c!("d"), c!("f"), c!("g"), c!("h"), c!("j"), c!("k"), c!("l"), c!("ş"), c!("i"), c!(",")],
    &[(K::Shift, 1), c!("z"), c!("x"), c!("c"), c!("v"), c!("b"), c!("n"), c!("m"), c!("ö"), c!("ç"), c!("."), (K::Enter, 1)],
    &[(K::Sym, 2), (K::Left, 1), (K::Space, 6), (K::Right, 1), (K::Close, 2)],
];

const SYMBOLS: [Row; 5] = [
    &[c!("1"), c!("2"), c!("3"), c!("4"), c!("5"), c!("6"), c!("7"), c!("8"), c!("9"), c!("0"), (K::Back, 2)],
    &[c!("!"), c!("@"), c!("#"), c!("$"), c!("%"), c!("&"), c!("*"), c!("("), c!(")"), c!("-"), c!("+"), c!("=")],
    &[c!("/"), c!("\\"), c!(":"), c!(";"), c!("\""), c!("'"), c!("?"), c!("_"), c!("<"), c!(">"), c!("["), c!("]")],
    &[(K::Tab, 1), c!("~"), c!("`"), c!("^"), c!("|"), c!("{"), c!("}"), c!("€"), c!("₺"), c!("."), c!(","), (K::Enter, 1)],
    &[(K::Sym, 2), (K::Left, 1), (K::Space, 6), (K::Right, 1), (K::Close, 2)],
];

const COLS: f32 = 12.0;
// Ölçüler 4'ün katı (mantıksal piksel)
const U: f32 = 60.0; // tuş birimi
const G: f32 = 8.0; // tuş arası boşluk
const KH: f32 = 56.0; // tuş yüksekliği
const P: f32 = 24.0; // kart iç boşluğu
const HINT: f32 = 48.0; // alttaki ipucu satırı

#[derive(Clone, Copy)]
struct St {
    row: usize,
    col: usize,
    shift: u8, // 0 kapalı, 1 tek harf, 2 hepsi büyük
    sym: bool,
    pressed: Option<(usize, usize)>,
}

thread_local! {
    static ST: Cell<St> = const { Cell::new(St { row: 1, col: 0, shift: 0, sym: false, pressed: None }) };
}
static HWND_KB: AtomicIsize = AtomicIsize::new(0);
static KS: AtomicU32 = AtomicU32::new(0x3F80_0000);

fn st() -> St {
    ST.with(|s| s.get())
}
fn set(s: St) {
    ST.with(|c| c.set(s));
}
fn rows(sym: bool) -> &'static [Row; 5] {
    if sym {
        &SYMBOLS
    } else {
        &LETTERS
    }
}
fn hwnd() -> HWND {
    HWND_KB.load(Relaxed) as HWND
}

/// Klavyeye özel ölçek: ayardaki boyut, ekrana sığmıyorsa küçültülmüş.
fn sc() -> f32 {
    f32::from_bits(KS.load(Relaxed))
}
fn p(v: f32) -> f32 {
    v * sc()
}
fn pi(v: f32) -> i32 {
    p(v).round() as i32
}

fn upper(s: &str) -> String {
    match s {
        "i" => "İ".into(),
        "ı" => "I".into(),
        _ => s.to_uppercase(),
    }
}

/// Kartın mantıksal boyutu.
const CARD_W: f32 = 2.0 * P + COLS * U + (COLS - 1.0) * G;
const CARD_H: f32 = 2.0 * P + 5.0 * KH + 4.0 * G + HINT;

/// Tuşun pencere içindeki dikdörtgeni (gölge payı dahil).
fn key_rect(row: usize, start: u8, w: u8) -> RECT {
    let l = SHADOW + P + start as f32 * (U + G);
    let t = SHADOW + P + row as f32 * (KH + G);
    rect(pi(l), pi(t), pi(l + w as f32 * U + (w as f32 - 1.0) * G), pi(t + KH))
}

/// Satırdaki tuşları (başlangıç birimi, genişlik) olarak verir.
fn spans(r: Row) -> impl Iterator<Item = (usize, K, u8, u8)> {
    let mut start = 0u8;
    r.iter().enumerate().map(move |(i, &(k, w))| {
        let s = start;
        start += w;
        (i, k, s, w)
    })
}

pub unsafe fn init(hinst: HINSTANCE) {
    HWND_KB.store(draw::create_popup(hinst, "PadMouseKeyboard", proc_, false) as isize, Relaxed);
}

unsafe fn show() {
    let wa = draw::work_area();
    let (aw, ah) = ((wa.right - wa.left) as f32, (wa.bottom - wa.top) as f32);
    let fit = (aw * 0.96 / (CARD_W + 2.0 * SHADOW)).min(ah * 0.6 / (CARD_H + 2.0 * SHADOW));
    KS.store(draw::scale().min(fit).to_bits(), Relaxed);
    KB_OPEN.store(true, Relaxed);
    let c = render();
    let x = wa.left + (wa.right - wa.left - c.w) / 2;
    let y = wa.bottom - c.h - pi(16.0) + pi(SHADOW);
    c.present(hwnd(), x, y + pi(16.0), 0);
    draw::enter(hwnd(), x, y, p(16.0), 220.0);
}

unsafe fn hide() {
    KB_OPEN.store(false, Relaxed);
    draw::exit(hwnd(), p(12.0), 160.0);
}

fn mv(dr: i32, dc: i32) {
    let mut s = st();
    let rs = rows(s.sym);
    if dc != 0 {
        let n = rs[s.row].len() as i32;
        s.col = ((s.col as i32 + dc).rem_euclid(n)) as usize;
    }
    if dr != 0 {
        let (_, _, start, w) = spans(rs[s.row]).nth(s.col).unwrap();
        let cx = start as f32 + w as f32 / 2.0;
        s.row = ((s.row as i32 + dr).rem_euclid(5)) as usize;
        s.col = spans(rs[s.row])
            .find(|&(_, _, st, w)| cx >= st as f32 && cx < (st + w) as f32)
            .map(|(i, ..)| i)
            .unwrap_or(rs[s.row].len() - 1);
    }
    set(s);
}

unsafe fn press() {
    let mut s = st();
    let k = rows(s.sym)[s.row][s.col].0;
    match k {
        K::Ch(c) => {
            input::type_str(&if s.shift > 0 { upper(c) } else { c.to_string() });
            if s.shift == 1 {
                s.shift = 0;
            }
        }
        K::Back => input::tap(input::VK_BACK),
        K::Enter => input::tap(input::VK_RETURN),
        K::Space => input::tap(input::VK_SPACE),
        K::Tab => input::tap(input::VK_TAB),
        K::Left => input::tap(input::VK_LEFT),
        K::Right => input::tap(input::VK_RIGHT),
        K::Shift => s.shift = (s.shift + 1) % 3,
        K::Sym => {
            s.sym = !s.sym;
            s.col = s.col.min(rows(s.sym)[s.row].len() - 1);
        }
        K::Close => {
            hide();
            return;
        }
    }
    // Basma geri bildirimi: 100 ms koyu vurgu
    s.pressed = Some((s.row, s.col));
    set(s);
    SetTimer(hwnd(), 1, 100, None);
}

pub unsafe fn command(cmd: usize) {
    let open = KB_OPEN.load(Relaxed);
    match cmd {
        TOGGLE => {
            if open {
                hide()
            } else {
                show()
            }
            return;
        }
        HIDE => {
            if open {
                hide();
            }
            return;
        }
        _ if !open => return,
        UP => mv(-1, 0),
        DOWN => mv(1, 0),
        LEFT => mv(0, -1),
        RIGHT => mv(0, 1),
        PRESS => press(),
        BACKSPACE => input::tap(input::VK_BACK),
        SPACE => input::tap(input::VK_SPACE),
        ENTER => input::tap(input::VK_RETURN),
        SHIFT => {
            let mut s = st();
            s.shift = (s.shift + 1) % 3;
            set(s);
        }
        SYM => {
            let mut s = st();
            s.sym = !s.sym;
            s.col = s.col.min(rows(s.sym)[s.row].len() - 1);
            set(s);
        }
        _ => {}
    }
    refresh();
}

unsafe fn refresh() {
    if KB_OPEN.load(Relaxed) {
        render().present_in_place(hwnd());
    }
}

unsafe fn render() -> Canvas {
    let s = st();
    let t = draw::theme();
    let sc = sc();
    let m = pi(SHADOW);
    let (cw, ch) = (pi(CARD_W), pi(CARD_H));
    let mut c = Canvas::new(cw + 2 * m, ch + 2 * m);
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + cw) as f32, (m + ch) as f32);
    draw::card(&mut c, x0, y0, x1, y1, p(draw::R_CARD), sc);

    let letter = Font::new(pi(draw::T_SUBTITLE), 400);
    let label = Font::new(pi(draw::T_BODY), 600);
    let r = p(draw::R_KEY);
    let line = sc.max(1.0);
    for (ri, row) in rows(s.sym).iter().enumerate() {
        for (i, k, start, kw) in spans(row) {
            let rc = key_rect(ri, start, kw);
            let (l, tp, rr, b) = (rc.left as f32, rc.top as f32, rc.right as f32, rc.bottom as f32);
            let sel = (ri, i) == (s.row, s.col);
            let pressed = s.pressed == Some((ri, i));
            let special = !matches!(k, K::Ch(_));
            let shift_on = k == K::Shift && s.shift > 0;
            let fg = if sel || pressed {
                draw::ON_ACCENT
            } else if shift_on {
                draw::ACCENT
            } else {
                t.text
            };
            if pressed {
                c.rrect(l, tp, rr, b, r, draw::ACCENT_PRESSED, 1.0);
            } else if sel {
                c.rrect(l, tp, rr, b, r, draw::ACCENT, 1.0);
            } else {
                c.rrect(l, tp, rr, b, r, if special { t.raised2 } else { t.raised }, 1.0);
                if shift_on {
                    c.stroke(l, tp, rr, b, r, 2.0 * line, draw::ACCENT, 1.0);
                } else {
                    c.stroke(l, tp, rr, b, r, line, t.line.0, t.line.1);
                }
            }
            let (text, f) = match k {
                K::Ch(ch) => (if s.shift > 0 { upper(ch) } else { ch.to_string() }, &letter),
                K::Back => ("Sil".into(), &label),
                K::Enter => ("Enter".into(), &label),
                K::Shift => ((if s.shift == 2 { "BÜYÜK" } else { "Shift" }).into(), &label),
                K::Sym => ((if s.sym { "abc" } else { "?123" }).into(), &label),
                K::Space => ("Boşluk".into(), &label),
                K::Left => ("←".into(), &letter),
                K::Right => ("→".into(), &letter),
                K::Close => ("Kapat".into(), &label),
                K::Tab => ("Tab".into(), &label),
            };
            c.text(&text, rc, f.0, fg, 1.0, DT_CENTER);
        }
    }

    // İpucu satırı: tuş etiketi + açıklama, ortalanmış
    let chipf = Font::new(pi(draw::T_CAPTION), 600);
    let hintf = Font::new(pi(draw::T_BODY), 400);
    let items = [("A", "yaz"), ("B", "sil"), ("Y", "boşluk"), ("Menü", "Enter"), ("LB", "büyük harf"), ("RB", "semboller"), ("X", "kapat")];
    let chip_h = pi(24.0);
    let (gap_in, gap_out) = (pi(8.0), pi(20.0));
    let widths: Vec<(i32, i32)> = items
        .iter()
        .map(|(k, x)| {
            let kw = if k.chars().count() == 1 { chip_h } else { (draw::measure(k, chipf.0) as f32 + chip_h as f32 * 0.8).round() as i32 };
            (kw, draw::measure(x, hintf.0))
        })
        .collect();
    let total: i32 = widths.iter().map(|(a, b)| a + b + gap_in).sum::<i32>() + gap_out * (items.len() as i32 - 1);
    let mut hx = (x0 as i32 + x1 as i32 - total) / 2;
    let hy = y1 as i32 - pi(P) - pi(HINT / 2.0) + pi(8.0);
    for ((k, x), (kw, tw)) in items.iter().zip(widths) {
        draw::chip(&mut c, hx, hy, k, chip_h, chipf.0);
        hx += kw + gap_in;
        c.text(x, rect(hx, hy - pi(12.0), hx + tw + 2, hy + pi(12.0)), hintf.0, t.muted, 1.0, DT_LEFT);
        hx += tw + gap_out;
    }
    c
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let mut s = st();
            for (r, row) in rows(s.sym).iter().enumerate() {
                for (i, _, start, kw) in spans(row) {
                    let rc = key_rect(r, start, kw);
                    if x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom {
                        s.row = r;
                        s.col = i;
                        set(s);
                        press();
                        refresh();
                        return 0;
                    }
                }
            }
            0
        }
        WM_TIMER => {
            if wp == draw::T_ANIM {
                draw::tick(h);
            } else {
                KillTimer(h, wp);
                let mut s = st();
                s.pressed = None;
                set(s);
                refresh();
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}