//! Varsayılan hoparlörün sesini Windows Core Audio (IAudioEndpointVolume)
//! üzerinden doğrudan ayarlar. Böylece Windows'un kendi ses göstergesi çıkmaz,
//! bizimki gösterilir.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IID_IAUDIO_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);

/// COM nesnesinin sanal fonksiyon tablosundaki `i`. fonksiyon.
unsafe fn vfn(obj: *mut c_void, i: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(i)
}

unsafe fn release(obj: *mut c_void) {
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(vfn(obj, 2));
    f(obj);
}

pub struct Audio {
    enumerator: *mut c_void,
}

/// Ses seviyesi (0..1) ve sessiz durumu.
pub type Level = (f32, bool);

impl Audio {
    pub fn new() -> Option<Audio> {
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as _);
            let mut e = null_mut();
            let hr = CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut e);
            (hr >= 0 && !e.is_null()).then_some(Audio { enumerator: e })
        }
    }

    /// Varsayılan çıkış cihazının ses kontrolü. Kulaklık takılınca vs. değişebildiği
    /// için her işlemde yeniden alınır.
    unsafe fn endpoint(&self) -> Option<*mut c_void> {
        // IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender, eConsole, &device)
        let get_default: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 =
            std::mem::transmute(vfn(self.enumerator, 4));
        let mut dev = null_mut();
        if get_default(self.enumerator, 0, 0, &mut dev) < 0 || dev.is_null() {
            return None;
        }
        // IMMDevice::Activate(iid, clsctx, params, &iface)
        let activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(vfn(dev, 3));
        let mut vol = null_mut();
        let hr = activate(dev, &IID_IAUDIO_ENDPOINT_VOLUME, CLSCTX_ALL, null(), &mut vol);
        release(dev);
        (hr >= 0 && !vol.is_null()).then_some(vol)
    }

    unsafe fn read(vol: *mut c_void) -> Level {
        let get_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 = std::mem::transmute(vfn(vol, 9));
        let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = std::mem::transmute(vfn(vol, 15));
        let (mut level, mut mute) = (0f32, 0i32);
        get_scalar(vol, &mut level);
        get_mute(vol, &mut mute);
        (level, mute != 0)
    }

    unsafe fn set_mute(vol: *mut c_void, on: bool) {
        let f: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32 = std::mem::transmute(vfn(vol, 14));
        f(vol, on as i32, null());
    }

    /// Sesi `step_pct` yüzde kadar değiştir (eksi = kıs). Sessizdeyse sesi açar.
    pub fn change(&self, step_pct: f32) -> Option<Level> {
        unsafe {
            let vol = self.endpoint()?;
            let (level, muted) = Self::read(vol);
            let pct = ((level * 100.0).round() + step_pct).clamp(0.0, 100.0);
            let set_scalar: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32 =
                std::mem::transmute(vfn(vol, 7));
            set_scalar(vol, pct / 100.0, null());
            if muted {
                Self::set_mute(vol, false);
            }
            let r = Self::read(vol);
            release(vol);
            Some(r)
        }
    }

    pub fn toggle_mute(&self) -> Option<Level> {
        unsafe {
            let vol = self.endpoint()?;
            let (_, muted) = Self::read(vol);
            Self::set_mute(vol, !muted);
            let r = Self::read(vol);
            release(vol);
            Some(r)
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        unsafe { release(self.enumerator) };
    }
}
