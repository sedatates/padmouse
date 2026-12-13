//! Sahte fare / klavye girdisi (SendInput).

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_SPACE: u16 = 0x20;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_VOLUME_MUTE: u16 = 0xAD;
pub const VK_VOLUME_DOWN: u16 = 0xAE;
pub const VK_VOLUME_UP: u16 = 0xAF;
pub const VK_MEDIA_PLAY_PAUSE: u16 = 0xB3;

pub const MOUSE_MOVE: u32 = 0x0001;
pub const LEFT_DOWN: u32 = 0x0002;
pub const LEFT_UP: u32 = 0x0004;
pub const RIGHT_DOWN: u32 = 0x0008;
pub const RIGHT_UP: u32 = 0x0010;
pub const MIDDLE_DOWN: u32 = 0x0020;
pub const MIDDLE_UP: u32 = 0x0040;
pub const WHEEL: u32 = 0x0800;
pub const HWHEEL: u32 = 0x1000;

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    data: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
union InputU {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
pub struct Input {
    kind: u32,
    u: InputU,
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
}

pub fn send(inputs: &[Input]) {
    if !inputs.is_empty() {
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) };
    }
}

pub fn mouse(flags: u32, data: i32) -> Input {
    Input {
        kind: INPUT_MOUSE,
        u: InputU { mi: MouseInput { dx: 0, dy: 0, data: data as u32, flags, time: 0, extra: 0 } },
    }
}

fn key(vk: u16, up: bool) -> Input {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if matches!(vk, VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    Input { kind: INPUT_KEYBOARD, u: InputU { ki: KeybdInput { vk, scan: 0, flags, time: 0, extra: 0 } } }
}

pub fn tap(vk: u16) {
    send(&[key(vk, false), key(vk, true)]);
}

/// Metni harf harf yazar (Türkçe karakterler dahil, klavye düzeninden bağımsız).
pub fn type_str(s: &str) {
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    let mut out = Vec::new();
    for u in s.encode_utf16() {
        for up in [false, true] {
            let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 };
            out.push(Input { kind: INPUT_KEYBOARD, u: InputU { ki: KeybdInput { vk: 0, scan: u, flags, time: 0, extra: 0 } } });
        }
    }
    send(&out);
}

/// İmleci tam piksel kadar kaydırır. Windows'un fare ivmesinden etkilenmez,
/// ardından gelen boş hareket olayı sürükleme ve "kullanıcı aktif" sayacı için.
pub fn move_cursor(dx: i32, dy: i32) {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut p) != 0 {
            SetCursorPos(p.x + dx, p.y + dy);
            send(&[mouse(MOUSE_MOVE, 0)]);
        }
    }
}
