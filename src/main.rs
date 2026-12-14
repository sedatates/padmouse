// PadMouse: Xbox kontrolcüsünü fare + ses kumandasına çevirir.
// Görev çubuğunda simgesi olur, konsol penceresi açmaz.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod battery;
mod config;
mod draw;
mod help;
mod keyboard;
mod icon;
mod input;
mod osd;
mod settings;
mod volume;
mod worker;
mod xinput;

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub static ACTIVE: AtomicBool = AtomicBool::new(false);
pub static CONNECTED: AtomicBool = AtomicBool::new(false);
pub static QUIT: AtomicBool = AtomicBool::new(false);
pub static TOGGLE_REQ: AtomicBool = AtomicBool::new(false);
pub static KB_OPEN: AtomicBool = AtomicBool::new(false);
pub static HELP_OPEN: AtomicBool = AtomicBool::new(false);
pub static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);

const WM_TRAY: u32 = WM_APP + 1;
pub const WM_APP_STATE: u32 = WM_APP + 2;
pub const WM_APP_OSD: u32 = WM_APP + 3;
pub const WM_APP_KB: u32 = WM_APP + 4;
pub const WM_APP_QUIT: u32 = WM_APP + 5;
pub const WM_APP_HELP: u32 = WM_APP + 6;
pub const WM_APP_VOL: u32 = WM_APP + 7;
pub const WM_APP_SETTINGS: u32 = WM_APP + 8;

const ID_TOGGLE: usize = 1;
const ID_GUIDE: usize = 2;
const ID_SETTINGS: usize = 3;
const ID_AUTOSTART: usize = 4;
const ID_EXIT: usize = 5;
const ID_PREFS: usize = 6;

static ICONS: [AtomicIsize; 3] = [AtomicIsize::new(0), AtomicIsize::new(0), AtomicIsize::new(0)];
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";


#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attr: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_into(dst: &mut [u16], s: &str) {
    let max = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(max)) {
        *d = c;
    }
}

unsafe fn tray(hwnd: HWND, msg: u32) {
    let (idx, tip) = if !CONNECTED.load(Relaxed) {
        (2, "PadMouse — kontrolcü bağlı değil")
    } else if ACTIVE.load(Relaxed) {
        (0, "PadMouse — fare modu açık")
    } else {
        (1, "PadMouse — beklemede (X + Menü ile aç)")
    };
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = ICONS[idx].load(Relaxed) as HICON;
    let tip = match draw::battery_text() {
        Some(b) if CONNECTED.load(Relaxed) => format!("{} · pil: {}", tip, b.to_lowercase()),
        _ => tip.to_string(),
    };
    copy_into(&mut nid.szTip, &tip);
    Shell_NotifyIconW(msg, &nid);
}

unsafe fn tray_remove(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

pub unsafe fn autostart_enabled() -> bool {
    let mut size = 0u32;
    RegGetValueW(
        HKEY_CURRENT_USER,
        wide(RUN_KEY).as_ptr(),
        wide("PadMouse").as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        &mut size,
    ) == ERROR_SUCCESS
}

pub unsafe fn set_autostart(on: bool) {
    if on {
        let data = wide(&format!("\"{}\"", exe_path()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide("PadMouse").as_ptr(),
            REG_SZ,
            data.as_ptr() as *const c_void,
            (data.len() * 2) as u32,
        );
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide("PadMouse").as_ptr());
    }
}

unsafe fn open_settings(hwnd: HWND) {
    let p = config::path();
    config::ensure(&p);
    let file = wide(&p.display().to_string());
    let r = ShellExecuteW(hwnd, wide("open").as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL);
    if (r as isize) <= 32 {
        ShellExecuteW(hwnd, null(), wide("notepad.exe").as_ptr(), file.as_ptr(), null(), SW_SHOWNORMAL);
    }
}

unsafe fn menu(hwnd: HWND) {
    let m = CreatePopupMenu();
    let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    AppendMenuW(m, MF_STRING | check(ACTIVE.load(Relaxed)), ID_TOGGLE, wide("Fare modu\tX + Menü").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, ID_PREFS, wide("Ayarlar\tMenü basılı tut").as_ptr());
    AppendMenuW(m, MF_STRING, ID_GUIDE, wide("Tuş rehberi\tBack basılı tut").as_ptr());
    AppendMenuW(m, MF_STRING, ID_SETTINGS, wide("Ayar dosyasını aç").as_ptr());
    AppendMenuW(m, MF_STRING | check(autostart_enabled()), ID_AUTOSTART, wide("Windows açılınca başlat").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, ID_EXIT, wide("Çıkış").as_ptr());
    SetMenuDefaultItem(m, ID_TOGGLE as u32, 0);

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(m);

    match cmd as usize {
        ID_TOGGLE => TOGGLE_REQ.store(true, Relaxed),
        ID_GUIDE => help::command(help::SHOW),
        ID_PREFS => settings::command(settings::SHOW),
        ID_SETTINGS => open_settings(hwnd),
        ID_AUTOSTART => set_autostart(!autostart_enabled()),
        ID_EXIT => {
            QUIT.store(true, Relaxed);
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lp as u32 {
                WM_LBUTTONUP => TOGGLE_REQ.store(true, Relaxed),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                _ => {}
            }
            0
        }
        WM_APP_STATE => {
            tray(hwnd, NIM_MODIFY);
            0
        }
        WM_APP_OSD => {
            osd::show(wp as u32);
            0
        }
        WM_APP_KB => {
            keyboard::command(wp);
            0
        }
        WM_APP_VOL => {
            volume::show(wp as u32, lp != 0);
            0
        }
        WM_APP_SETTINGS => {
            settings::command(wp);
            0
        }
        WM_APP_HELP => {
            help::command(wp);
            0
        }
        WM_APP_QUIT => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            tray_remove(hwnd);
            PostQuitMessage(0);
            0
        }
        m if m == TASKBAR_CREATED.load(Relaxed) && m != 0 => {
            // Explorer yeniden başladıysa simgeyi geri koy.
            tray(hwnd, NIM_ADD);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    // Derleme yardımcısı: uygulama simgesini .ico olarak yaz (kurulum dosyası için).
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--ikon-yaz" {
        let _ = icon::write_ico(&args[2]);
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide("PadMouseMain");

        // Tek kopya: ikinci kez açılırsa çalışan kopyaya "buradayım" dedirt.
        CreateMutexW(null_mut(), 0, wide("Local\\PadMouseSingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let w = FindWindowW(class.as_ptr(), null());
            if !w.is_null() {
                PostMessageW(w, WM_APP_OSD, osd::ALREADY as usize, 0);
            }
            return;
        }

        let Some(xi) = xinput::XInput::load() else {
            MessageBoxW(
                null_mut(),
                wide("Bu bilgisayarda XInput bulunamadı.").as_ptr(),
                wide("PadMouse").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
            return;
        };

        let hinst = GetModuleHandleW(null());
        let small = GetSystemMetrics(SM_CXSMICON).max(16);
        ICONS[0].store(icon::make(small, osd::GREEN, 1.0) as isize, Relaxed);
        ICONS[1].store(icon::make(small, osd::GRAY, 1.0) as isize, Relaxed);
        ICONS[2].store(icon::make(small, osd::GRAY, 0.4) as isize, Relaxed);

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(main_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon::make(GetSystemMetrics(SM_CXICON).max(32), osd::GREEN, 1.0),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("PadMouse").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        osd::init(hinst);
        keyboard::init(hinst);
        help::init(hinst);
        volume::init(hinst);
        settings::init(hinst);
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
        tray(hwnd, NIM_ADD);

        let h = hwnd as isize;
        let worker = std::thread::spawn(move || worker::Worker::new(xi, h).run());

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        QUIT.store(true, Relaxed);
        let _ = worker.join();
    }
}
