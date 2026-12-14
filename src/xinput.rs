//! XInput, sistemdeki DLL'den çalışma anında yüklenir.

use std::ffi::c_void;

pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const START: u16 = 0x0010; // Menü (☰)
pub const BACK: u16 = 0x0020; // View (iki kare)
pub const LTHUMB: u16 = 0x0040;
pub const RTHUMB: u16 = 0x0080;
pub const LB: u16 = 0x0100;
pub const RB: u16 = 0x0200;
pub const BTN_A: u16 = 0x1000;
pub const BTN_B: u16 = 0x2000;
pub const BTN_X: u16 = 0x4000;
pub const BTN_Y: u16 = 0x8000;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Gamepad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

#[repr(C)]
#[derive(Default)]
struct XState {
    packet: u32,
    pad: Gamepad,
}

#[repr(C)]
struct Vibration {
    left: u16,
    right: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

type GetStateFn = unsafe extern "system" fn(u32, *mut XState) -> u32;
type SetStateFn = unsafe extern "system" fn(u32, *mut Vibration) -> u32;
type BatteryFn = unsafe extern "system" fn(u32, u8, *mut BatteryInfo) -> u32;

#[repr(C)]
#[derive(Default)]
struct BatteryInfo {
    kind: u8,
    level: u8,
}

/// Pil türü: 0 bağlı değil, 1 kablolu, 2 alkalin, 3 şarjlı, 255 bilinmiyor.
pub const BATTERY_WIRED: u8 = 1;
pub const BATTERY_UNKNOWN: u8 = 255;

pub struct XInput {
    get: GetStateFn,
    set: Option<SetStateFn>,
    battery: Option<BatteryFn>,
}

impl XInput {
    pub fn load() -> Option<XInput> {
        unsafe {
            for dll in [&b"xinput1_4.dll\0"[..], b"xinput1_3.dll\0", b"xinput9_1_0.dll\0"] {
                let m = LoadLibraryA(dll.as_ptr());
                if m.is_null() {
                    continue;
                }
                let p = GetProcAddress(m, b"XInputGetState\0".as_ptr());
                if p.is_null() {
                    continue;
                }
                let s = GetProcAddress(m, b"XInputSetState\0".as_ptr());
                let bt = GetProcAddress(m, b"XInputGetBatteryInformation\0".as_ptr());
                return Some(XInput {
                    get: std::mem::transmute::<*mut c_void, GetStateFn>(p),
                    set: (!s.is_null()).then(|| std::mem::transmute::<*mut c_void, SetStateFn>(s)),
                    battery: (!bt.is_null()).then(|| std::mem::transmute::<*mut c_void, BatteryFn>(bt)),
                });
            }
        }
        None
    }

    pub fn state(&self, slot: u32) -> Option<Gamepad> {
        let mut s = XState::default();
        (unsafe { (self.get)(slot, &mut s) } == 0).then_some(s.pad)
    }

    pub fn rumble(&self, slot: u32, left: u16, right: u16) {
        if let Some(set) = self.set {
            let mut v = Vibration { left, right };
            unsafe { set(slot, &mut v) };
        }
    }

    /// Kontrolcü pili: (tür, seviye 0 boş .. 3 dolu). Okunamazsa None.
    pub fn battery(&self, slot: u32) -> Option<(u8, u8)> {
        let f = self.battery?;
        let mut b = BatteryInfo::default();
        // 0 = BATTERY_DEVTYPE_GAMEPAD
        (unsafe { f(slot, 0, &mut b) } == 0 && b.kind != 0).then_some((b.kind, b.level.min(3)))
    }
}