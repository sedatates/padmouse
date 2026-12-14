//! Kontrolcü pili. USB / Xbox kablosuz adaptörde XInput'tan (kablolu ya da 4 seviye),
//! Bluetooth'ta Windows'un Bluetooth ayarlarında gösterdiği yüzde cihaz özelliğinden okunur.

use std::ptr::null_mut;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::*;

use crate::wide;

#[derive(Clone, Copy, PartialEq)]
pub enum Battery {
    Wired,
    /// (yüzde, gerçek yüzde mi; değilse XInput'un kaba seviyesinden tahmin)
    Percent(u8, bool),
}

/// Bluetooth cihazlarının pil yüzdesi (Ayarlar → Bluetooth'ta görünen değer).
const DEVPKEY_BT_BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
/// Cihazın görünen adı.
const DEVPKEY_NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xB725F130_47EF_101A_A5F1_02608C9EEBAC), pid: 10 };

unsafe fn prop_byte(inst: u32, key: &DEVPROPKEY) -> Option<u8> {
    let mut ty: DEVPROPTYPE = 0;
    let mut b = 0u8;
    let mut size = 1u32;
    (CM_Get_DevNode_PropertyW(inst, key, &mut ty, &mut b, &mut size, 0) == CR_SUCCESS && ty == DEVPROP_TYPE_BYTE).then_some(b)
}

unsafe fn prop_string(inst: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut ty: DEVPROPTYPE = 0;
    let mut size = 0u32;
    CM_Get_DevNode_PropertyW(inst, key, &mut ty, null_mut(), &mut size, 0);
    if size < 2 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if CM_Get_DevNode_PropertyW(inst, key, &mut ty, buf.as_mut_ptr(), &mut size, 0) != CR_SUCCESS || ty != DEVPROP_TYPE_STRING {
        return None;
    }
    let units: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

/// Bağlı Bluetooth kontrolcülerinden pil yüzdesi bildiren ilki.
pub fn bluetooth_percent() -> Option<u8> {
    unsafe {
        for enumerator in ["BTHLE", "BTHENUM"] {
            let filter = wide(enumerator);
            let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
            let mut len = 0u32;
            if CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), flags) != CR_SUCCESS || len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len as usize];
            if CM_Get_Device_ID_ListW(filter.as_ptr(), buf.as_mut_ptr(), len, flags) != CR_SUCCESS {
                continue;
            }
            for id in buf.split(|&c| c == 0).filter(|s| !s.is_empty()) {
                let mut idz = id.to_vec();
                idz.push(0);
                let mut inst = 0u32;
                if CM_Locate_DevNodeW(&mut inst, idz.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
                    continue;
                }
                let name = prop_string(inst, &DEVPKEY_NAME).unwrap_or_default().to_lowercase();
                if !(name.contains("xbox") || name.contains("controller") || name.contains("gamepad")) {
                    continue;
                }
                if let Some(p) = prop_byte(inst, &DEVPKEY_BT_BATTERY) {
                    return Some(p.min(100));
                }
            }
        }
    }
    None
}
