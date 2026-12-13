//! Kontrolcü simgesi: dosya gerekmez, istenen boyut ve renkte kenarları
//! yumuşatılmış olarak çalışma anında çizilir.

use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

fn circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r
}

fn rbox(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hx - r);
    let qy = (y - cy).abs() - (hy - r);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    out + qx.max(qy).min(0.0) - r
}

/// 32x32 birimlik kontrolcü silueti (negatif = içeride).
fn shape(x: f32, y: f32) -> f32 {
    let body = rbox(x, y, 16.0, 13.5, 12.5, 6.5, 6.5);
    let grips = circle(x, y, 8.5, 19.5, 5.5).min(circle(x, y, 23.5, 19.5, 5.5));
    let solid = body.min(grips);
    let dpad = rbox(x, y, 9.5, 14.0, 3.4, 1.2, 0.4).min(rbox(x, y, 9.5, 14.0, 1.2, 3.4, 0.4));
    let buttons = circle(x, y, 21.8, 12.0, 1.7).min(circle(x, y, 25.0, 15.2, 1.7));
    solid.max(-dpad.min(buttons))
}

/// Kontrolcü siluetini tuvale (x, y) köşesinden `size` boyutunda çiz.
pub fn draw(c: &mut crate::draw::Canvas, x: f32, y: f32, size: f32, color: (u8, u8, u8), a: f32) {
    let k = 32.0 / size;
    c.raster(
        (x, y, x + size, y + size),
        |px, py| (0.5 - shape((px - x) * k, (py - y) * k) / k).clamp(0.0, 1.0),
        color,
        a,
    );
}

pub fn make(size: i32, (r, g, b): (u8, u8, u8), opacity: f32) -> HICON {
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size; // yukarıdan aşağı
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB as _;
        let mut bits = null_mut();
        let dc = GetDC(null_mut());
        let color = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), dc);
        if color.is_null() || bits.is_null() {
            return null_mut();
        }
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        let k = 32.0 / size as f32; // piksel başına birim
        for y in 0..size {
            for x in 0..size {
                let d = shape((x as f32 + 0.5) * k, (y as f32 + 0.5) * k) / k;
                let a = ((0.5 - d).clamp(0.0, 1.0) * opacity * 255.0).round() as u32;
                px[(y * size + x) as usize] = (a << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
            }
        }
        let stride = ((size + 15) / 16 * 2) as usize;
        let mask_bits = vec![0u8; stride * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as _);
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

/// Uygulama simgesinin pikselleri: yeşil yuvarlatılmış kare içinde beyaz kontrolcü.
/// BGRA, önceden çarpılmamış, yukarıdan aşağı.
fn app_pixels(size: i32) -> Vec<u32> {
    let k = 32.0 / size as f32;
    let (g, w) = ((16.0f32, 168.0f32, 74.0f32), 255.0f32);
    let mut out = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) * k, (y as f32 + 0.5) * k);
            let bg = (0.5 - rbox(u, v, 16.0, 16.0, 14.5, 14.5, 7.5) / k).clamp(0.0, 1.0);
            let z = 1.3;
            let sh = (0.5 - shape((u - 16.0) * z + 16.0, (v - 16.0) * z + 16.5) / z / k).clamp(0.0, 1.0);
            let ch = |c: f32| (c + (w - c) * sh).round() as u32;
            let a = (bg * 255.0).round() as u32;
            out.push(a << 24 | ch(g.0) << 16 | ch(g.1) << 8 | ch(g.2));
        }
    }
    out
}

/// Çok boyutlu .ico dosyası yaz (kurulum dosyası ve kısayollar için).
pub fn write_ico(path: &str) -> std::io::Result<()> {
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut head = Vec::new();
    let mut body = Vec::new();
    head.extend_from_slice(&[0, 0, 1, 0]);
    head.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for &s in &sizes {
        let px = app_pixels(s);
        let mask_stride = ((s + 31) / 32 * 4) as usize;
        let mut img = Vec::new();
        for v in [40u32, s as u32, (s * 2) as u32] {
            img.extend_from_slice(&v.to_le_bytes());
        }
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.extend_from_slice(&[0u8; 24]);
        for row in (0..s).rev() {
            for col in 0..s {
                img.extend_from_slice(&px[(row * s + col) as usize].to_le_bytes());
            }
        }
        img.extend(std::iter::repeat(0u8).take(mask_stride * s as usize));
        let b = if s >= 256 { 0u8 } else { s as u8 };
        head.extend_from_slice(&[b, b, 0, 0]);
        head.extend_from_slice(&1u16.to_le_bytes());
        head.extend_from_slice(&32u16.to_le_bytes());
        head.extend_from_slice(&(img.len() as u32).to_le_bytes());
        head.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
        body.extend(img);
    }
    head.extend(body);
    std::fs::write(path, head)
}