//! Ayarlar penceresi: iki sütun, kontrolcüyle (D-pad + A + B) ve fareyle kullanılır.
//! Her değişiklik anında padmouse.ini'ye yazılır; arka plan döngüsü onu en geç
//! bir saniyede uygular. Tema ve boyut bu pencerede hemen değişir.

use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT, DT_RIGHT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{self, Config};
use crate::draw::{self, rect, Canvas, Font};
use crate::{icon, SETTINGS_OPEN};

pub const TOGGLE: usize = 0;
pub const HIDE: usize = 1;
pub const SHOW: usize = 2;
pub const UP: usize = 3;
pub const DOWN: usize = 4;
pub const LEFT: usize = 5;
pub const RIGHT: usize = 6;
pub const ACTIVATE: usize = 7;

#[derive(Clone, Copy, PartialEq)]
enum F {
    Speed,
    Curve,
    Deadzone,
    Scroll,
    Smooth,
    Rumble,
    StartActive,
    Autostart,
    VolStep,
    OwnOsd,
    VolTick,
    Theme,
    UiScale,
    Notif,
}

#[derive(Clone, Copy)]
enum Kind {
    Slider(f32, f32, f32), // en az, en çok, adım
    Toggle,
    Segment(&'static [&'static str]),
}

enum Item {
    H(&'static str),
    R(F, &'static str, Kind),
}
use Item::*;

const THEMES: &[&str] = &["Otomatik", "Koyu", "Açık"];

const COL_A: &[Item] = &[
    H("İMLEÇ"),
    R(F::Speed, "İmleç hızı", Kind::Slider(200.0, 4000.0, 100.0)),
    R(F::Curve, "İvme", Kind::Slider(1.0, 3.5, 0.1)),
    R(F::Deadzone, "Ölü bölge", Kind::Slider(0.05, 0.40, 0.01)),
    H("KAYDIRMA"),
    R(F::Scroll, "Kaydırma hızı", Kind::Slider(200.0, 4000.0, 100.0)),
    R(F::Smooth, "Pürüzsüz kaydırma", Kind::Toggle),
    H("GENEL"),
    R(F::Rumble, "Titreşim", Kind::Toggle),
    R(F::StartActive, "Açılışta fare modu açık", Kind::Toggle),
    R(F::Autostart, "Windows açılınca başlat", Kind::Toggle),
];

const COL_B: &[Item] = &[
    H("SES"),
    R(F::VolStep, "Ses adımı", Kind::Slider(1.0, 10.0, 1.0)),
    R(F::OwnOsd, "PadMouse ses göstergesi", Kind::Toggle),
    R(F::VolTick, "Ses titreşimi", Kind::Toggle),
    H("GÖRÜNÜM"),
    R(F::Theme, "Tema", Kind::Segment(THEMES)),
    R(F::UiScale, "Arayüz boyutu", Kind::Slider(1.0, 2.5, 0.25)),
    R(F::Notif, "Bildirimler", Kind::Toggle),
];

// Ölçüler (mantıksal piksel, 4'ün katları)
const W: f32 = 1000.0;
const TOP: f32 = 112.0;
const ROW: f32 = 52.0;
const HEAD: f32 = 44.0;
const FOOT: f32 = 72.0;
const COL_X: [f32; 2] = [44.0, 524.0];
const COL_W: f32 = 432.0;

fn column_height(items: &[Item]) -> f32 {
    items.iter().map(|i| if matches!(i, H(_)) { HEAD } else { ROW }).sum()
}
fn card_h() -> f32 {
    TOP + column_height(COL_A).max(column_height(COL_B)) + FOOT
}

#[derive(Clone, Copy)]
struct St {
    sel: usize,
    cfg: Config,
    drag: Option<usize>,
}

thread_local! {
    static ST: Cell<St> = const { Cell::new(St { sel: 0, cfg: Config::DEFAULT, drag: None }) };
}
static HWND_SET: AtomicIsize = AtomicIsize::new(0);
static S: AtomicU32 = AtomicU32::new(0x3F80_0000);

fn st() -> St {
    ST.with(|s| s.get())
}
fn set_st(s: St) {
    ST.with(|c| c.set(s));
}
fn hwnd() -> HWND {
    HWND_SET.load(Relaxed) as HWND
}
fn sc() -> f32 {
    f32::from_bits(S.load(Relaxed))
}
fn p(v: f32) -> f32 {
    v * sc()
}
fn pi(v: f32) -> i32 {
    p(v).round() as i32
}

/// Gezinme sırası: önce sol sütun, sonra sağ sütun. (sütun, alan, ad, tür, satırın y'si)
fn rows() -> Vec<(usize, F, &'static str, Kind, f32)> {
    let mut out = Vec::new();
    for (ci, col) in [COL_A, COL_B].iter().enumerate() {
        let mut y = TOP;
        for item in col.iter() {
            match item {
                H(_) => y += HEAD,
                R(f, label, kind) => {
                    out.push((ci, *f, *label, *kind, y));
                    y += ROW;
                }
            }
        }
    }
    out
}

fn b(v: bool) -> f32 {
    if v {
        1.0
    } else {
        0.0
    }
}

fn get(c: &Config, f: F) -> f32 {
    match f {
        F::Speed => c.cursor_speed,
        F::Curve => c.curve,
        F::Deadzone => c.deadzone,
        F::Scroll => c.scroll_speed,
        F::Smooth => b(c.smooth_scroll),
        F::Rumble => b(c.rumble),
        F::StartActive => b(c.start_active),
        F::Autostart => b(unsafe { crate::autostart_enabled() }),
        F::VolStep => c.volume_step,
        F::OwnOsd => b(c.own_volume_osd),
        F::VolTick => b(c.volume_tick),
        F::Theme => c.theme as f32,
        F::UiScale => c.ui_scale,
        F::Notif => b(c.notifications),
    }
}

fn put(c: &mut Config, f: F, v: f32) {
    let on = v > 0.5;
    match f {
        F::Speed => c.cursor_speed = v,
        F::Curve => c.curve = v,
        F::Deadzone => c.deadzone = v,
        F::Scroll => c.scroll_speed = v,
        F::Smooth => c.smooth_scroll = on,
        F::Rumble => c.rumble = on,
        F::StartActive => c.start_active = on,
        F::Autostart => unsafe { crate::set_autostart(on) },
        F::VolStep => c.volume_step = v,
        F::OwnOsd => c.own_volume_osd = on,
        F::VolTick => c.volume_tick = on,
        F::Theme => c.theme = v as u8,
        F::UiScale => c.ui_scale = v,
        F::Notif => c.notifications = on,
    }
}

/// Değeri ürün gibi yaz: ondalıkta virgül, yüzde işareti önde.
fn fmt(f: F, v: f32) -> String {
    match f {
        F::Speed | F::Scroll => format!("{}", v.round() as i32),
        F::Curve => format!("{:.1}", v).replace('.', ","),
        F::Deadzone => format!("%{}", (v * 100.0).round() as i32),
        F::VolStep => format!("%{}", v.round() as i32),
        F::UiScale => format!("{}x", format!("{:.2}", v).trim_end_matches('0').trim_end_matches('.').replace('.', ",")),
        _ => String::new(),
    }
}

/// Değişikliği uygula: dosyaya yaz, görünümle ilgiliyse hemen yansıt.
fn change(f: F, v: f32) {
    let mut s = st();
    let old = s.cfg;
    put(&mut s.cfg, f, v);
    set_st(s);
    if f != F::Autostart && s.cfg != old {
        config::save(&config::path(), &s.cfg);
    }
    draw::set_theme_mode(s.cfg.theme);
    draw::set_ui_scale(s.cfg.ui_scale);
}

fn step(f: F, kind: Kind, dir: i32) {
    let c = st().cfg;
    let v = get(&c, f);
    match kind {
        Kind::Slider(lo, hi, st_) => {
            let n = ((v - lo) / st_).round() + dir as f32;
            change(f, (lo + n * st_).clamp(lo, hi));
        }
        Kind::Toggle => change(f, if dir > 0 { 1.0 } else if dir < 0 { 0.0 } else { 1.0 - v }),
        Kind::Segment(opts) => {
            let n = opts.len() as i32;
            let i = if dir == 0 { (v as i32 + 1) % n } else { (v as i32 + dir).clamp(0, n - 1) };
            change(f, i as f32);
        }
    }
}

pub unsafe fn init(hinst: HINSTANCE) {
    HWND_SET.store(draw::create_popup(hinst, "PadMouseSettings", proc_, false) as isize, Relaxed);
}

pub unsafe fn command(cmd: usize) {
    let open = SETTINGS_OPEN.load(Relaxed);
    match cmd {
        TOGGLE | SHOW | HIDE => {
            let want = match cmd {
                TOGGLE => !open,
                SHOW => true,
                _ => false,
            };
            if want && !open {
                let mut s = st();
                s.cfg = config::load(&config::path());
                set_st(s);
                SETTINGS_OPEN.store(true, Relaxed);
                show();
            } else if !want && open {
                SETTINGS_OPEN.store(false, Relaxed);
                draw::exit(hwnd(), p(6.0), 150.0);
            }
            return;
        }
        _ if !open => return,
        _ => {}
    }
    let rs = rows();
    let mut s = st();
    let n = rs.len();
    let (_, f, _, kind, _) = rs[s.sel];
    match cmd {
        UP => s.sel = (s.sel + n - 1) % n,
        DOWN => s.sel = (s.sel + 1) % n,
        LEFT => {
            step(f, kind, -1);
            return refresh();
        }
        RIGHT => {
            step(f, kind, 1);
            return refresh();
        }
        ACTIVATE => {
            if !matches!(kind, Kind::Slider(..)) {
                step(f, kind, 0);
            }
            return refresh();
        }
        _ => {}
    }
    set_st(s);
    refresh();
}

/// Boyut değişmiş olabilir: ortalayıp yeniden bas.
unsafe fn refresh() {
    if !SETTINGS_OPEN.load(Relaxed) {
        return;
    }
    let (c, x, y) = render();
    if draw::is_shown(hwnd()) {
        c.present(hwnd(), x, y, draw::alpha_of(hwnd()));
    }
}

unsafe fn show() {
    let (c, x, y) = render();
    c.present(hwnd(), x, y + pi(8.0), 0);
    draw::enter(hwnd(), x, y, p(8.0), 200.0);
}

/// Kontrollerin pencere içindeki yerleri (sütun x'i, satır y'si → dikdörtgenler).
struct Geo {
    row: RECT,
    track: (f32, f32, f32), // slider: sol, sağ, merkez y
    toggle: RECT,
    seg: RECT,
}

fn geo(col: usize, kind: Kind, y: f32) -> Geo {
    let m = draw::SHADOW;
    let x = m + COL_X[col];
    let top = m + y;
    let cy = top + ROW / 2.0;
    let right = x + COL_W;
    let row = rect(pi(x - 12.0), pi(top + 4.0), pi(right + 12.0), pi(top + ROW - 4.0));
    let _ = kind;
    Geo {
        row,
        track: (p(x + 196.0), p(right - 72.0), p(cy)),
        toggle: rect(pi(right - 44.0), pi(cy - 12.0), pi(right), pi(cy + 12.0)),
        seg: rect(pi(right - 240.0), pi(cy - 16.0), pi(right), pi(cy + 16.0)),
    }
}

/// (tuval, pencere x, pencere y)
unsafe fn render() -> (Canvas, i32, i32) {
    let t = draw::theme();
    let wa = draw::work_area();
    let (aw, ah) = ((wa.right - wa.left) as f32, (wa.bottom - wa.top) as f32);
    let sh = draw::SHADOW;
    let fit = (ah * 0.96 / (card_h() + 2.0 * sh)).min(aw * 0.96 / (W + 2.0 * sh));
    S.store(draw::scale().min(fit).to_bits(), Relaxed);
    let s = sc();
    let state = st();

    let m = pi(sh);
    let (cw, ch) = (pi(W), pi(card_h()));
    let (w, ht) = (cw + 2 * m, ch + 2 * m);
    let mut c = Canvas::new(w, ht);
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + cw) as f32, (m + ch) as f32);
    draw::card(&mut c, x0, y0, x1, y1, p(draw::R_CARD), s);

    // Başlık
    let (bx, by, br) = (x0 + p(COL_X[0]) + p(24.0), y0 + p(52.0), p(24.0));
    c.circle(bx, by, br, t.raised, 1.0);
    icon::draw(&mut c, bx - p(15.0), by - p(15.0), p(30.0), t.text, 1.0);
    let title = Font::new(pi(draw::T_TITLE), 600);
    let body = Font::new(pi(draw::T_BODY), 400);
    let tx = (bx + br + p(16.0)) as i32;
    c.text("Ayarlar", rect(tx, (by - p(32.0)) as i32, x1 as i32, (by + p(4.0)) as i32), title.0, t.text, 1.0, DT_LEFT);
    c.text("PadMouse", rect(tx, (by + p(4.0)) as i32, x1 as i32, (by + p(28.0)) as i32), body.0, t.muted, 1.0, DT_LEFT);
    // Kapat düğmesi (sağ üst)
    let (kx, ky, kr) = close_button();
    c.circle(kx, ky, kr, t.raised, 1.0);
    let icons = Font::icons(pi(draw::T_CAPTION));
    c.text("\u{E711}", rect((kx - kr) as i32, (ky - kr) as i32, (kx + kr) as i32, (ky + kr) as i32), icons.0, t.text, 1.0, DT_CENTER);
    draw::battery_badge(&mut c, (kx - kr - p(20.0)) as i32, ky as i32, p(12.0), body.0, &t);
    c.rrect(x0 + p(COL_X[0]), y0 + p(96.0), x1 - p(COL_X[0]), y0 + p(96.0) + s.max(1.0), 0.0, t.line.0, t.line.1);

    // Bölüm başlıkları
    let head = Font::new(pi(draw::T_CAPTION), 600);
    for (ci, col) in [COL_A, COL_B].iter().enumerate() {
        let mut y = TOP;
        for item in col.iter() {
            match item {
                H(h) => {
                    let base = y0 + p(y + HEAD - 10.0);
                    c.text(h, rect((x0 + p(COL_X[ci])) as i32, (base - p(16.0)) as i32, (x0 + p(COL_X[ci] + COL_W)) as i32, base as i32), head.0, t.muted, 1.0, DT_LEFT);
                    y += HEAD;
                }
                R(..) => y += ROW,
            }
        }
    }

    // Satırlar
    let seg_font = Font::new(pi(draw::T_BODY), 600);
    let line = s.max(1.0);
    for (i, (ci, f, label, kind, y)) in rows().into_iter().enumerate() {
        let g = geo(ci, kind, y);
        let sel = i == state.sel;
        let r = g.row;
        if sel {
            let rr = p(draw::R_KEY);
            c.rrect(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, rr, t.raised, 1.0);
            c.stroke(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, rr, 2.0 * line, draw::ACCENT, 1.0);
        }
        let lx = (x0 + p(COL_X[ci])) as i32;
        c.text(label, rect(lx, r.top, lx + pi(200.0), r.bottom), body.0, t.text, 1.0, DT_LEFT);
        let v = get(&state.cfg, f);
        match kind {
            Kind::Slider(lo, hi, _) => {
                let (l, rt, cy) = g.track;
                let k = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                let th = p(4.0);
                c.rrect(l, cy - th / 2.0, rt, cy + th / 2.0, th / 2.0, t.raised2, 1.0);
                let fx = l + (rt - l) * k;
                c.rrect(l, cy - th / 2.0, fx.max(l + th), cy + th / 2.0, th / 2.0, draw::ACCENT, 1.0);
                let kr = p(9.0);
                c.shadow(fx - kr, cy - kr + s, fx + kr, cy + kr + s, kr, p(3.0), (0, 0, 0), 0.30);
                c.circle(fx, cy, kr, (255, 255, 255), 1.0);
                c.stroke(fx - kr, cy - kr, fx + kr, cy + kr, kr, line, t.line.0, t.line.1);
                let vr = (x0 + p(COL_X[ci] + COL_W)) as i32;
                c.text(&fmt(f, v), rect(vr - pi(60.0), r.top, vr, r.bottom), body.0, t.muted, 1.0, DT_RIGHT);
            }
            Kind::Toggle => {
                let tg = g.toggle;
                let (l, tp, rt, bt) = (tg.left as f32, tg.top as f32, tg.right as f32, tg.bottom as f32);
                let on = v > 0.5;
                let rad = (bt - tp) / 2.0;
                if on {
                    c.rrect(l, tp, rt, bt, rad, draw::ACCENT, 1.0);
                } else {
                    c.rrect(l, tp, rt, bt, rad, t.raised2, 1.0);
                    c.stroke(l, tp, rt, bt, rad, line, t.line.0, t.line.1);
                }
                let kr = rad - p(3.0);
                let kx = if on { rt - rad } else { l + rad };
                c.circle(kx, (tp + bt) / 2.0, kr, (255, 255, 255), 1.0);
            }
            Kind::Segment(opts) => {
                let sg = g.seg;
                let (l, tp, rt, bt) = (sg.left as f32, sg.top as f32, sg.right as f32, sg.bottom as f32);
                let rad = p(draw::R_KEY);
                c.rrect(l, tp, rt, bt, rad, t.raised2, 1.0);
                let n = opts.len() as f32;
                let sw = (rt - l) / n;
                for (oi, o) in opts.iter().enumerate() {
                    let (sl, sr) = (l + sw * oi as f32, l + sw * (oi as f32 + 1.0));
                    let chosen = v as usize == oi;
                    if chosen {
                        c.rrect(sl + p(2.0), tp + p(2.0), sr - p(2.0), bt - p(2.0), rad - p(2.0), draw::ACCENT, 1.0);
                    }
                    c.text(o, rect(sl as i32, tp as i32, sr as i32, bt as i32), seg_font.0, if chosen { draw::ON_ACCENT } else { t.text }, 1.0, DT_CENTER);
                }
            }
        }
    }

    // Alt bilgi: ipuçları ortada
    let chipf = Font::new(pi(draw::T_CAPTION), 600);
    let items = [("D-pad", "seç ve değiştir"), ("A", "aç / kapat"), ("B", "kapat"), ("Menü", "basılı tut: aç / kapat")];
    let chip_h = pi(24.0);
    let (gap_in, gap_out) = (pi(8.0), pi(20.0));
    let widths: Vec<(i32, i32)> = items
        .iter()
        .map(|(k, x)| {
            let kw = if k.chars().count() == 1 { chip_h } else { (draw::measure(k, chipf.0) as f32 + chip_h as f32 * 0.8).round() as i32 };
            (kw, draw::measure(x, body.0))
        })
        .collect();
    let total: i32 = widths.iter().map(|(a, b)| a + b + gap_in).sum::<i32>() + gap_out * (items.len() as i32 - 1);
    let mut hx = (x0 as i32 + x1 as i32 - total) / 2;
    let hy = (y1 - p(FOOT) / 2.0) as i32;
    for ((k, x), (kw, tw)) in items.iter().zip(widths) {
        draw::chip(&mut c, hx, hy, k, chip_h, chipf.0);
        hx += kw + gap_in;
        c.text(x, rect(hx, hy - pi(12.0), hx + tw + 2, hy + pi(12.0)), body.0, t.muted, 1.0, DT_LEFT);
        hx += tw + gap_out;
    }

    let x = wa.left + (wa.right - wa.left - w) / 2;
    let y = wa.top + (wa.bottom - wa.top - ht) / 2;
    (c, x, y)
}

/// Kapat düğmesinin merkezi ve yarıçapı (pencere koordinatı).
fn close_button() -> (f32, f32, f32) {
    let m = draw::SHADOW;
    (p(m + W - COL_X[0] - 18.0), p(m + 52.0), p(18.0))
}

/// Fareyle kaydırıcı: imlecin x'ine göre değer.
fn slider_at(i: usize, x: i32) {
    let rs = rows();
    let (ci, f, _, kind, y) = rs[i];
    if let Kind::Slider(lo, hi, step_) = kind {
        let (l, r, _) = geo(ci, kind, y).track;
        let k = ((x as f32 - l) / (r - l)).clamp(0.0, 1.0);
        let v = lo + ((hi - lo) * k / step_).round() * step_;
        change(f, v.clamp(lo, hi));
    }
}

unsafe fn click(x: i32, y: i32) {
    let (kx, ky, kr) = close_button();
    if ((x as f32 - kx).powi(2) + (y as f32 - ky).powi(2)).sqrt() <= kr {
        command(HIDE);
        return;
    }
    for (i, (ci, f, _, kind, ry)) in rows().into_iter().enumerate() {
        let g = geo(ci, kind, ry);
        let r = g.row;
        if x < r.left || x >= r.right || y < r.top || y >= r.bottom {
            continue;
        }
        let mut s = st();
        s.sel = i;
        set_st(s);
        match kind {
            Kind::Slider(..) => {
                let (l, rt, _) = g.track;
                if x as f32 >= l - p(12.0) && x as f32 <= rt + p(12.0) {
                    slider_at(i, x);
                    let mut s = st();
                    s.drag = Some(i);
                    set_st(s);
                    SetCapture(hwnd());
                }
            }
            Kind::Toggle => step(f, kind, 0),
            Kind::Segment(opts) => {
                let sg = g.seg;
                if x >= sg.left && x < sg.right {
                    let idx = ((x - sg.left) as f32 / ((sg.right - sg.left) as f32 / opts.len() as f32)) as usize;
                    change(f, idx.min(opts.len() - 1) as f32);
                }
            }
        }
        break;
    }
    refresh();
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            click(x, y);
            0
        }
        WM_MOUSEMOVE => {
            if let Some(i) = st().drag {
                slider_at(i, x);
                refresh();
            }
            0
        }
        WM_LBUTTONUP => {
            let mut s = st();
            if s.drag.take().is_some() {
                set_st(s);
                ReleaseCapture();
            }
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
