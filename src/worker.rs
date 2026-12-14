//! Kontrolcüyü okuyan arka plan döngüsü. Arayüzle yalnızca atomik bayraklar ve
//! PostMessage üzerinden konuşur, böylece ana pencere hiç beklemez.

use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, PostMessageW, SM_CYSCREEN};

use crate::audio::Audio;
use crate::config::{self, Config};
use crate::input::*;
use crate::xinput::*;
use crate::{help, keyboard as kb, osd, settings as st};
use crate::{ACTIVE, CONNECTED, HELP_OPEN, KB_OPEN, QUIT, SETTINGS_OPEN, TOGGLE_REQ};
use crate::{WM_APP_HELP, WM_APP_KB, WM_APP_OSD, WM_APP_QUIT, WM_APP_SETTINGS, WM_APP_STATE, WM_APP_VOL};

const ACTIVE_POLL: Duration = Duration::from_millis(4); // fare modunda ~250 Hz
const IDLE_POLL: Duration = Duration::from_millis(20);
const REPEAT_DELAY: Duration = Duration::from_millis(350);
const REPEAT_RATE: Duration = Duration::from_millis(70);
const EXIT_HOLD: Duration = Duration::from_millis(1500);
const HELP_HOLD: Duration = Duration::from_millis(600);

/// Bu tuşlar başka bir tuşla birlikte basılırsa "kombinasyon" sayılır ve
/// bırakılınca kendi tek başına işlevini yapmaz.
const CHORD: u16 = BTN_X | START | BACK | LTHUMB | RTHUMB;

const CLICKS: [(u16, u32, u32); 3] = [
    (BTN_A, LEFT_DOWN, LEFT_UP),
    (BTN_B, RIGHT_DOWN, RIGHT_UP),
    (BTN_Y, MIDDLE_DOWN, MIDDLE_UP),
];

/// Basılı tutunca tekrar eden tuş: klavye kapalıyken `vk`, açıkken `cmd`.
struct Rep {
    mask: u16,
    vk: u16,
    cmd: usize,
    next: Option<Instant>,
}

impl Rep {
    fn new(mask: u16, vk: u16, cmd: usize) -> Rep {
        Rep { mask, vk, cmd, next: None }
    }

    /// Bu karede tetiklenmeli mi?
    fn fire(&mut self, held: bool, now: Instant) -> bool {
        if !held {
            self.next = None;
            return false;
        }
        match self.next {
            None => {
                self.next = Some(now + REPEAT_DELAY);
                true
            }
            Some(t) if now >= t => {
                self.next = Some(t + REPEAT_RATE);
                true
            }
            _ => false,
        }
    }
}

pub struct Worker {
    xi: XInput,
    audio: Option<Audio>,
    last_pct: Option<i32>,
    last_battery: Instant,
    battery_level: Option<u8>,
    key_steps: u32,
    hwnd: isize,
    cfg: Config,
    cfg_path: PathBuf,
    cfg_mtime: Option<SystemTime>,
    screen_scale: f32,
    active: bool,
    connected: [bool; 4],
    slot: u32,
    last_scan: Instant,
    prev: u16,
    chorded: bool,
    swallow: u16,    // bırakılınca işlem yapmayacak tuşlar
    mouse_held: u16, // basılı gönderilmiş fare tuşları
    exit_since: Option<Instant>,
    back_since: Option<Instant>,
    menu_since: Option<Instant>,
    menu_long: bool,
    back_long: bool,
    acc: [f32; 4],
    rumble_off: Option<Instant>,
    dpad: [Rep; 4],
    bs: Rep,
    vol: [Option<Instant>; 2],
}

/// Radyal ölü bölge + eğri. Dönüş: yön * şiddet, her eksen -1..1.
fn stick(x: i16, y: i16, dz: f32, curve: f32) -> (f32, f32) {
    let fx = x as f32 / 32767.0;
    let fy = y as f32 / 32767.0;
    let mag = (fx * fx + fy * fy).sqrt();
    if mag <= dz {
        return (0.0, 0.0);
    }
    let m = ((mag - dz) / (1.0 - dz)).min(1.0).powf(curve);
    (fx / mag * m, fy / mag * m)
}

impl Worker {
    pub fn new(xi: XInput, hwnd: isize) -> Worker {
        let cfg_path = config::path();
        config::ensure(&cfg_path);
        let cfg = config::load(&cfg_path);
        crate::draw::set_ui_scale(cfg.ui_scale);
        crate::draw::set_theme_mode(cfg.theme);
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(480) as f32;
        let now = Instant::now();
        Worker {
            xi,
            audio: Audio::new(),
            last_pct: None,
            last_battery: now - Duration::from_secs(60),
            battery_level: None,
            key_steps: 0,
            hwnd,
            cfg_mtime: config::mtime(&cfg_path),
            cfg_path,
            screen_scale: screen_h / 1080.0,
            active: false,
            connected: [false; 4],
            slot: 0,
            last_scan: now - Duration::from_secs(10),
            prev: 0,
            chorded: false,
            swallow: 0,
            mouse_held: 0,
            exit_since: None,
            back_since: None,
            menu_since: None,
            menu_long: false,
            back_long: false,
            acc: [0.0; 4],
            rumble_off: None,
            dpad: [
                Rep::new(DPAD_UP, VK_UP, kb::UP),
                Rep::new(DPAD_DOWN, VK_DOWN, kb::DOWN),
                Rep::new(DPAD_LEFT, VK_LEFT, kb::LEFT),
                Rep::new(DPAD_RIGHT, VK_RIGHT, kb::RIGHT),
            ],
            bs: Rep::new(BTN_B, 0, kb::BACKSPACE),
            vol: [None, None],
            cfg,
        }
    }

    fn post(&self, msg: u32, wp: usize) {
        unsafe { PostMessageW(self.hwnd as _, msg, wp, 0) };
    }

    fn kb(&self, cmd: usize) {
        self.post(WM_APP_KB, cmd);
    }

    fn osd(&self, kind: u32) {
        if self.cfg.notifications {
            self.post(WM_APP_OSD, kind as usize);
        }
    }

    fn rumble(&mut self, left: u16, right: u16, ms: u64, now: Instant) {
        self.xi.rumble(self.slot, left, right);
        self.rumble_off = Some(now + Duration::from_millis(ms));
    }

    /// Basılı kalmış fare tuşlarını bırak, tekrarlayıcıları sıfırla.
    fn release_held(&mut self) {
        let ups: Vec<Input> = CLICKS
            .iter()
            .filter(|(m, _, _)| self.mouse_held & m != 0)
            .map(|&(_, _, up)| mouse(up, 0))
            .collect();
        send(&ups);
        self.mouse_held = 0;
        for r in self.dpad.iter_mut() {
            r.next = None;
        }
        self.bs.next = None;
        self.vol = [None, None];
        self.acc = [0.0; 4];
    }

    fn set_active(&mut self, on: bool, now: Instant) {
        if self.active == on {
            return;
        }
        if !on {
            self.release_held();
            self.kb(kb::HIDE);
            self.post(WM_APP_HELP, help::HIDE);
            self.post(WM_APP_SETTINGS, st::HIDE);
        }
        self.active = on;
        ACTIVE.store(on, Relaxed);
        self.acc = [0.0; 4];
        if self.cfg.rumble && CONNECTED.load(Relaxed) {
            if on {
                self.rumble(30000, 30000, 170, now);
            } else {
                self.rumble(0, 20000, 80, now);
            }
        }
        self.post(WM_APP_STATE, 0);
        self.osd(if on { osd::ON } else { osd::OFF });
    }

    /// Pili oku; değiştiyse tepsiyi güncelle, azaldıysa her eşikte bir kez uyar.
    fn check_battery(&mut self) {
        use crate::battery::{bluetooth_percent, Battery};
        let b = match self.xi.battery(self.slot) {
            Some((BATTERY_WIRED, _)) => Some(Battery::Wired),
            // XInput yalnızca 4 kaba seviye verir: boş, az, orta, dolu
            Some((kind, level)) if kind != BATTERY_UNKNOWN => Some(Battery::Percent([5, 20, 60, 100][level.min(3) as usize], false)),
            // Bluetooth'ta XInput pil bilmez; Windows'un tuttuğu yüzdeyi oku
            _ => bluetooth_percent().map(|p| Battery::Percent(p, true)),
        };
        if crate::draw::set_battery(b) {
            self.post(WM_APP_STATE, 0);
        }
        let pct = match b {
            Some(Battery::Percent(p, _)) => Some(p),
            _ => None,
        };
        if let Some(p) = pct {
            let was = self.battery_level;
            if p <= 7 && was.map_or(true, |w| w > 7) {
                self.osd(osd::BATTERY_EMPTY);
            } else if p <= crate::draw::BATTERY_LOW && was.map_or(true, |w| w > crate::draw::BATTERY_LOW) {
                self.osd(osd::BATTERY_LOW);
            }
        }
        self.battery_level = pct;
    }

    fn check_config(&mut self) {
        let m = config::mtime(&self.cfg_path);
        if m == self.cfg_mtime {
            return;
        }
        if m.is_none() {
            config::ensure(&self.cfg_path);
        }
        self.cfg_mtime = config::mtime(&self.cfg_path);
        self.cfg = config::load(&self.cfg_path);
        crate::draw::set_ui_scale(self.cfg.ui_scale);
        crate::draw::set_theme_mode(self.cfg.theme);
        // Ayarlar penceresi yazdıysa bildirim gösterme; değişiklik zaten gözünün önünde.
        if !SETTINGS_OPEN.load(Relaxed) {
            self.osd(osd::RELOADED);
        }
    }

    /// İlk bağlı kontrolcüyü oku; bağlantı değişirse arayüze haber ver.
    fn read(&mut self, now: Instant) -> Option<Gamepad> {
        if now - self.last_scan >= Duration::from_secs(1) {
            // Boş yuvaları sorgulamak yavaştır, saniyede bir yeter.
            for i in 0..4 {
                if !self.connected[i] {
                    self.connected[i] = self.xi.state(i as u32).is_some();
                }
            }
            self.last_scan = now;
            self.check_config();
        }
        let mut pad = None;
        for i in 0..4 {
            if self.connected[i] {
                match self.xi.state(i as u32) {
                    Some(p) => {
                        self.slot = i as u32;
                        pad = Some(p);
                        break;
                    }
                    None => self.connected[i] = false,
                }
            }
        }
        let any = pad.is_some();
        if any && now - self.last_battery >= Duration::from_secs(5) {
            self.last_battery = now;
            self.check_battery();
        }
        if any != CONNECTED.load(Relaxed) {
            CONNECTED.store(any, Relaxed);
            self.post(WM_APP_STATE, 0);
            if !any {
                crate::draw::set_battery(None);
                self.battery_level = None;
                if self.active {
                    self.osd(osd::DISCONNECTED);
                }
            }
        }
        pad
    }

    pub fn run(mut self) {
        if self.cfg.start_active {
            self.active = true;
            ACTIVE.store(true, Relaxed);
        }
        self.osd(osd::READY);
        let mut last = Instant::now();
        loop {
            if QUIT.load(Relaxed) {
                self.release_held();
                self.xi.rumble(self.slot, 0, 0);
                return;
            }
            let now = Instant::now();
            let dt = (now - last).as_secs_f32().min(0.05);
            last = now;

            if TOGGLE_REQ.swap(false, Relaxed) {
                let on = !self.active;
                self.set_active(on, now);
            }
            if let Some(t) = self.rumble_off {
                if now >= t {
                    self.xi.rumble(self.slot, 0, 0);
                    self.rumble_off = None;
                }
            }

            match self.read(now) {
                Some(pad) => {
                    if self.frame(pad, now, dt) {
                        return;
                    }
                }
                None => {
                    if self.prev != 0 {
                        self.release_held();
                        self.prev = 0;
                    }
                    sleep(IDLE_POLL);
                    continue;
                }
            }
            sleep(if self.active { ACTIVE_POLL } else { IDLE_POLL });
        }
    }

    /// Bir okuma karesini işle. true dönerse program kapanıyor.
    fn frame(&mut self, pad: Gamepad, now: Instant, dt: f32) -> bool {
        let b = pad.buttons;
        let prev = self.prev;
        let down = |m: u16| b & m == m;
        let was = |m: u16| prev & m == m;
        let pressed = |m: u16| down(m) && !was(m);

        let held = b & CHORD;
        if held.count_ones() >= 2 {
            self.chorded = true;
        }

        // ---- Çıkış: Back + Menü 1.5 sn ----
        if down(START | BACK) {
            let since = *self.exit_since.get_or_insert(now);
            if now - since >= EXIT_HOLD {
                self.release_held();
                if self.cfg.rumble {
                    for _ in 0..2 {
                        self.xi.rumble(self.slot, 20000, 20000);
                        sleep(Duration::from_millis(110));
                        self.xi.rumble(self.slot, 0, 0);
                        sleep(Duration::from_millis(90));
                    }
                }
                self.post(WM_APP_QUIT, 0);
                return true;
            }
        } else {
            self.exit_since = None;
        }

        // ---- Aç / kapa: X + Menü  veya  L3 + R3 ----
        let combo = |m: u16| m & (START | BTN_X) == (START | BTN_X) || m & (LTHUMB | RTHUMB) == (LTHUMB | RTHUMB);
        if combo(b) && !combo(prev) {
            let on = !self.active;
            self.set_active(on, now);
        }

        if self.active {
            let kb_open = KB_OPEN.load(Relaxed);

            // Rehber açıkken B veya Back yalnızca rehberi kapatır.
            if HELP_OPEN.load(Relaxed) && (pressed(BTN_B) || pressed(BACK)) {
                self.post(WM_APP_HELP, help::HIDE);
                self.swallow |= b & (BTN_B | BACK);
            }
            // Ayarlar açıkken B yalnızca ayarları kapatır.
            let set_open = SETTINGS_OPEN.load(Relaxed);
            if set_open && pressed(BTN_B) && self.swallow & BTN_B == 0 {
                self.post(WM_APP_SETTINGS, st::HIDE);
                self.swallow |= BTN_B;
            }
            // A/B/Y fare yerine pencereyi yönetir mi?
            let ui_owns = kb_open || set_open;
            let sw = self.swallow;
            let fresh = |m: u16| pressed(m) && sw & m == 0;
            let chorded = self.chorded;
            let tapped = |m: u16| !down(m) && was(m) && !chorded && sw & m == 0;

            self.cursor(&pad, dt, !kb_open);
            self.scroll(&pad, dt);

            // Fare tuşları (klavye açıkken A/B/Y klavyeyi yönetir).
            let mut out = Vec::with_capacity(4);
            for &(m, dn, up) in CLICKS.iter() {
                if fresh(m) && !ui_owns {
                    out.push(mouse(dn, 0));
                    self.mouse_held |= m;
                } else if !down(m) && self.mouse_held & m != 0 {
                    out.push(mouse(up, 0));
                    self.mouse_held &= !m;
                }
            }
            send(&out);

            if set_open {
                if fresh(BTN_A) {
                    self.post(WM_APP_SETTINGS, st::ACTIVATE);
                }
            } else if kb_open {
                if fresh(BTN_A) {
                    self.kb(kb::PRESS);
                }
                if fresh(BTN_Y) {
                    self.kb(kb::SPACE);
                }
                if fresh(LB) {
                    self.kb(kb::SHIFT);
                }
                if fresh(RB) {
                    self.kb(kb::SYM);
                }
            }
            if self.bs.fire(kb_open && !set_open && down(BTN_B) && sw & BTN_B == 0, now) {
                self.kb(kb::BACKSPACE);
            }

            // ---- Back basılı tut: tuş rehberi ----
            if down(BACK) && !chorded && sw & BACK == 0 {
                let since = *self.back_since.get_or_insert(now);
                if !self.back_long && now - since >= HELP_HOLD {
                    self.back_long = true;
                    self.post(WM_APP_HELP, help::TOGGLE);
                }
            }

            // ---- Menü basılı tut: ayarlar ----
            if down(START) && !chorded && sw & START == 0 {
                let since = *self.menu_since.get_or_insert(now);
                if !self.menu_long && now - since >= HELP_HOLD {
                    self.menu_long = true;
                    self.post(WM_APP_SETTINGS, st::TOGGLE);
                }
            }

            // ---- Tek başına basılıp bırakılan tuşlar ----
            if tapped(BACK) && !self.back_long {
                self.toggle_mute();
            }
            if tapped(START) && !self.menu_long {
                if kb_open {
                    self.kb(kb::ENTER);
                } else {
                    tap(VK_MEDIA_PLAY_PAUSE);
                }
            }
            if tapped(BTN_X) {
                self.kb(kb::TOGGLE);
            }

            self.volume(pad.rt, 0, VK_VOLUME_UP, now);
            self.volume(pad.lt, 1, VK_VOLUME_DOWN, now);

            // D-pad: klavye açıkken tuş seçer, kapalıyken yön tuşları.
            for i in 0..4 {
                let r = &mut self.dpad[i];
                if r.fire(down(r.mask), now) {
                    let (cmd, vk) = (r.cmd, r.vk);
                    if set_open {
                        self.post(WM_APP_SETTINGS, st::UP + i);
                    } else if kb_open {
                        self.kb(cmd);
                    } else {
                        tap(vk);
                    }
                }
            }
        }

        if !down(BACK) {
            self.back_since = None;
            self.back_long = false;
        }
        if !down(START) {
            self.menu_since = None;
            self.menu_long = false;
        }
        if held == 0 {
            self.chorded = false;
        }
        self.swallow &= b;
        self.prev = b;
        false
    }

    fn cursor(&mut self, pad: &Gamepad, dt: f32, modifiers: bool) {
        let c = &self.cfg;
        let mut speed = c.cursor_speed * self.screen_scale;
        if modifiers && pad.buttons & RB != 0 {
            speed *= c.turbo;
        }
        if modifiers && pad.buttons & LB != 0 {
            speed *= c.precision;
        }
        let (mx, my) = stick(pad.lx, pad.ly, c.deadzone, c.curve);
        self.acc[0] += mx * speed * dt;
        self.acc[1] -= my * speed * dt; // çubuk yukarı = ekran yukarı
        let (dx, dy) = (self.acc[0].trunc(), self.acc[1].trunc());
        if dx != 0.0 || dy != 0.0 {
            self.acc[0] -= dx;
            self.acc[1] -= dy;
            move_cursor(dx as i32, dy as i32);
        } else if mx == 0.0 && my == 0.0 {
            self.acc[0] = 0.0;
            self.acc[1] = 0.0;
        }
    }

    fn scroll(&mut self, pad: &Gamepad, dt: f32) {
        let c = &self.cfg;
        let (sx, sy) = stick(pad.rx, pad.ry, c.scroll_deadzone, 2.0);
        if sx == 0.0 && sy == 0.0 {
            self.acc[2] = 0.0;
            self.acc[3] = 0.0;
            return;
        }
        let step = if c.smooth_scroll { 1.0 } else { 120.0 };
        self.acc[2] += sy * c.scroll_speed * dt;
        self.acc[3] += sx * c.scroll_speed * dt;
        let mut out = Vec::with_capacity(2);
        let v = (self.acc[2] / step).trunc() * step;
        if v != 0.0 {
            self.acc[2] -= v;
            out.push(mouse(WHEEL, v as i32));
        }
        let h = (self.acc[3] / step).trunc() * step;
        if h != 0.0 {
            self.acc[3] -= h;
            out.push(mouse(HWHEEL, h as i32));
        }
        send(&out);
    }

    fn show_level(&self, level: Option<(f32, bool)>) {
        if let Some((l, muted)) = level {
            unsafe { PostMessageW(self.hwnd as _, WM_APP_VOL, (l * 100.0).round() as usize, muted as isize) };
        }
    }

    /// Ses adımı: kendi göstergemiz açıksa sesi doğrudan ayarla, değilse Windows tuşu.
    /// Dönüş: titreşimle "tık" verilmeli mi? Yalnızca %10 eşiği geçilince ya da
    /// 0 / 100'e ilk varışta; tetik basılı tutulunca sürekli titremesin.
    fn step_volume(&mut self, vk: u16) -> bool {
        match (&self.audio, self.cfg.own_volume_osd) {
            (Some(a), true) => {
                let step = if vk == VK_VOLUME_UP { self.cfg.volume_step } else { -self.cfg.volume_step };
                let level = a.change(step);
                self.show_level(level);
                let Some((l, _)) = level else { return false };
                let new = (l * 100.0).round() as i32;
                let old = self.last_pct.replace(new).unwrap_or(new);
                new != old && (old / 10 != new / 10 || new == 0 || new == 100)
            }
            _ => {
                tap(vk);
                self.key_steps = self.key_steps.wrapping_add(1);
                self.key_steps % 5 == 0
            }
        }
    }

    fn toggle_mute(&mut self) {
        match (&self.audio, self.cfg.own_volume_osd) {
            (Some(a), true) => {
                let level = a.toggle_mute();
                self.show_level(level);
                self.last_pct = level.map(|(l, _)| (l * 100.0).round() as i32);
            }
            _ => tap(VK_VOLUME_MUTE),
        }
    }

    /// Tetikle ses: ne kadar bastırırsan adımlar o kadar sıklaşır.
    fn volume(&mut self, value: u8, idx: usize, vk: u16, now: Instant) {
        let th = self.cfg.trigger_threshold;
        let engaged = self.vol[idx].is_some();
        // Küçük histerezis: eşiğin tam üstünde titreyen tetik tek tek adım atmasın.
        let on = if engaged { value > th.saturating_sub(12) } else { value > th };
        if !on {
            self.vol[idx] = None;
            return;
        }
        let p = (value.saturating_sub(th)) as f32 / (255 - th).max(1) as f32;
        let (slow, fast) = (self.cfg.vol_slow_ms, self.cfg.vol_fast_ms);
        let interval = Duration::from_secs_f32((slow + (fast - slow) * p.clamp(0.0, 1.0)) / 1000.0);
        let fire = match self.vol[idx] {
            None => {
                self.vol[idx] = Some(now + interval.max(Duration::from_millis(200)));
                true
            }
            Some(t) if now >= t => {
                self.vol[idx] = Some(now + interval);
                true
            }
            _ => false,
        };
        if fire {
            let tick = self.step_volume(vk);
            if tick && self.cfg.volume_tick {
                self.rumble(0, 14000, 22, now);
            }
        }
    }
}
