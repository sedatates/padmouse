//! padmouse.ini: kaydedildiği anda yeniden yüklenir. Ayarlar penceresi de
//! değişiklikleri buraya yazar.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq)]
pub struct Config {
    pub cursor_speed: f32,
    pub curve: f32,
    pub deadzone: f32,
    pub turbo: f32,
    pub precision: f32,
    pub scroll_speed: f32,
    pub scroll_deadzone: f32,
    pub smooth_scroll: bool,
    pub trigger_threshold: u8,
    pub vol_slow_ms: f32,
    pub vol_fast_ms: f32,
    pub volume_tick: bool,
    pub volume_step: f32,
    pub own_volume_osd: bool,
    pub rumble: bool,
    pub notifications: bool,
    pub start_active: bool,
    pub ui_scale: f32,
    /// 0 otomatik, 1 koyu, 2 açık
    pub theme: u8,
}

impl Config {
    pub const DEFAULT: Config = Config {
        cursor_speed: 1600.0,
        curve: 2.0,
        deadzone: 0.15,
        turbo: 2.2,
        precision: 0.30,
        scroll_speed: 1200.0,
        scroll_deadzone: 0.20,
        smooth_scroll: true,
        trigger_threshold: 30,
        vol_slow_ms: 220.0,
        vol_fast_ms: 40.0,
        volume_tick: true,
        volume_step: 2.0,
        own_volume_osd: true,
        rumble: true,
        notifications: true,
        start_active: false,
        ui_scale: 1.5,
        theme: 1,
    };
}

fn b(v: bool) -> u8 {
    v as u8
}

/// Ayar dosyasının tamamı, verilen değerlerle.
pub fn render(c: &Config) -> String {
    let theme = match c.theme {
        1 => "koyu",
        2 => "acik",
        _ => "otomatik",
    };
    format!(
        "\
# ============================================================
#  PadMouse ayarları
#  Kaydettiğin anda uygulanır, programı yeniden başlatmana gerek yok.
#  Çoğunu görev çubuğu simgesi → Ayarlar penceresinden de değiştirebilirsin.
#  Bu dosyayı silersen varsayılan ayarlarla yeniden oluşturulur.
# ============================================================

[imlec]
# Çubuk sonuna kadar itilince saniyede kaç piksel gitsin.
# 1080p ekrana göredir; ekranın daha büyükse otomatik ölçeklenir.
hiz = {}
# İvme eğrisi: 1 = doğrusal, 2-3 = küçük hareketler daha hassas
ivme = {}
# Ölü bölge (0.05 - 0.40). İmleç kendi kendine kayıyorsa büyüt.
olu_bolge = {}
# RB basılıyken hız çarpanı (hızlı imleç)
turbo = {}
# LB basılıyken hız çarpanı (hassas imleç)
hassas = {}

[kaydirma]
# Saniyede kaydırma miktarı (120 = fare tekerleğinin bir çentiği)
hiz = {}
olu_bolge = {}
# 1 = pürüzsüz kaydırma, 0 = klasik çentik çentik kaydırma
puruzsuz = {}

[ses]
# RT sesi açar, LT kısar. Ne kadar bastırırsan o kadar hızlı değişir.
# Tetik bu değerin üstüne basılınca devreye girer (0 - 255)
tetik_esigi = {}
# Tetiğe hafif basınca iki ses adımı arası (milisaniye)
yavas_ms = {}
# Tetiğe sonuna kadar basınca iki ses adımı arası (milisaniye)
hizli_ms = {}
# %10 eşiklerinde minik titreşim (1 = açık, 0 = kapalı)
adim_titresimi = {}
# Her adımda ses kaç yüzde değişsin
adim = {}
# 1 = PadMouse'un kendi ses göstergesi, 0 = Windows'un göstergesi
gosterge = {}

[genel]
# Fare modu açılıp kapanınca titreşim
titresim = {}
# Ekranın altında bildirim göster
bildirim = {}
# Program açılınca fare modu açık başlasın
acik_basla = {}
# Rehber, ekran klavyesi, ayarlar ve bildirimlerin boyutu
# 1 = normal, 1.5 = uzaktan okunur, 2 = TV'den okunur
arayuz_boyutu = {}
# Renkler: otomatik (Windows temasına uyar), koyu ya da acik
tema = {}
",
        c.cursor_speed,
        c.curve,
        c.deadzone,
        c.turbo,
        c.precision,
        c.scroll_speed,
        c.scroll_deadzone,
        b(c.smooth_scroll),
        c.trigger_threshold,
        c.vol_slow_ms,
        c.vol_fast_ms,
        b(c.volume_tick),
        c.volume_step,
        b(c.own_volume_osd),
        b(c.rumble),
        b(c.notifications),
        b(c.start_active),
        c.ui_scale,
        theme,
    )
}

/// Ayar dosyası exe'nin yanında; oraya yazılamıyorsa (ör. Program Files)
/// %APPDATA%\PadMouse içinde.
pub fn path() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("padmouse.ini")))
        .unwrap_or_else(|| PathBuf::from("padmouse.ini"));
    let writable = std::fs::OpenOptions::new().create(true).append(true).open(&beside).is_ok();
    if writable {
        return beside;
    }
    match std::env::var_os("APPDATA") {
        Some(a) => {
            let dir = PathBuf::from(a).join("PadMouse");
            let _ = std::fs::create_dir_all(&dir);
            dir.join("padmouse.ini")
        }
        None => beside,
    }
}

pub fn save(p: &Path, c: &Config) {
    let _ = std::fs::write(p, render(c));
}

/// Dosya yoksa oluştur; eski sürümden kalmışsa (yeni ayarlar eksikse) değerleri
/// koruyarak yeni biçimde yeniden yaz.
pub fn ensure(p: &Path) {
    match std::fs::read_to_string(p) {
        Err(_) => save(p, &Config::DEFAULT),
        Ok(t) => {
            if ["arayuz_boyutu", "tema", "gosterge", "adim"].iter().any(|k| !t.contains(k)) {
                save(p, &load(p));
            }
        }
    }
}

pub fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn load(p: &Path) -> Config {
    let mut c = Config::DEFAULT;
    let Ok(text) = std::fs::read_to_string(p) else {
        return c;
    };
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim_start_matches('\u{feff}');
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = format!("{}.{}", section, k.trim().to_lowercase());
        if key == "genel.tema" {
            c.theme = match v.trim().to_lowercase().as_str() {
                "otomatik" => 0,
                "acik" | "açık" => 2,
                _ => 1,
            };
            continue;
        }
        let Ok(f) = v.trim().replace(',', ".").parse::<f32>() else {
            continue;
        };
        let on = f != 0.0;
        match key.as_str() {
            "imlec.hiz" => c.cursor_speed = f.clamp(50.0, 20000.0),
            "imlec.ivme" => c.curve = f.clamp(0.5, 5.0),
            "imlec.olu_bolge" => c.deadzone = f.clamp(0.0, 0.9),
            "imlec.turbo" => c.turbo = f.clamp(0.1, 10.0),
            "imlec.hassas" => c.precision = f.clamp(0.05, 1.0),
            "kaydirma.hiz" => c.scroll_speed = f.clamp(10.0, 20000.0),
            "kaydirma.olu_bolge" => c.scroll_deadzone = f.clamp(0.0, 0.9),
            "kaydirma.puruzsuz" => c.smooth_scroll = on,
            "ses.tetik_esigi" => c.trigger_threshold = f.clamp(1.0, 250.0) as u8,
            "ses.yavas_ms" => c.vol_slow_ms = f.clamp(10.0, 2000.0),
            "ses.hizli_ms" => c.vol_fast_ms = f.clamp(10.0, 2000.0),
            "ses.adim_titresimi" => c.volume_tick = on,
            "ses.adim" => c.volume_step = f.clamp(1.0, 20.0),
            "ses.gosterge" => c.own_volume_osd = on,
            "genel.titresim" => c.rumble = on,
            "genel.bildirim" => c.notifications = on,
            "genel.acik_basla" => c.start_active = on,
            "genel.arayuz_boyutu" => c.ui_scale = f.clamp(0.75, 3.0),
            _ => {}
        }
    }
    c
}
