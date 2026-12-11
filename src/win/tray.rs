use super::{ASLEEP, LOCKED, PAUSED, QUIT, REFRESH};
use crate::config;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
    DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, HICON, LR_DEFAULTCOLOR, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MSG, PBT_POWERSETTINGCHANGE, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SM_CXSMICON, SW_SHOWNORMAL, SetForegroundWindow, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONUP, WM_NULL, WM_POWERBROADCAST,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, WM_CLOSE};
use windows::core::{HSTRING, PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const CLASS: PCWSTR = w!("RentecSnowControl");
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("RentecSnow");

const ITEM_PAUSE: usize = 1;
const ITEM_AUTOSTART: usize = 2;
const ITEM_SETTINGS: usize = 3;
const ITEM_QUIT: usize = 4;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static ICON: AtomicIsize = AtomicIsize::new(0);
static CONTROL: AtomicIsize = AtomicIsize::new(0);

const TEMPLATE: &str = r##"-- RentecSnow settings.
-- Save this file and the snow changes right away. Delete a line to get its default back.

return {
    intensity = 3,             -- how much snow, 1 (a few flakes) to 10 (blizzard)
    size_min = 2.0,            -- smallest flake, in pixels
    size_max = 5.0,            -- largest flake, in pixels
    speed_min = 30.0,          -- slowest fall speed, pixels per second
    speed_max = 80.0,          -- fastest fall speed, pixels per second
    drift = 20.0,              -- side to side flutter of each flake (0 = none, 30 = strong)
    wind = 0.0,                -- steady wind in pixels per second, negative blows left
    gusts = 1.0,               -- strength of wind gusts (0 = none)
    turbulence = 1.0,          -- strength of the small eddies in the air (0 = none)
    depth = 1.0,               -- far flakes small and dim, near ones big and blurred (0 to 1)
    crystals = true,           -- draw larger flakes as six-armed crystals
    color = "#ffffff",         -- snow color
    max_opacity = 1.0,         -- overall opacity, 0 to 1
    pile_height = 12.0,        -- how high snow piles up on windows, in pixels (0 = never)
    melt_time = 300.0,         -- seconds for lying snow to melt away
    window_collision = true,   -- let snow land on top of windows
    cursor = true,             -- let the mouse pointer push snow around
    cursor_radius = 80.0,      -- how far the pointer reaches, in pixels
    fps = 60,                  -- frames per second (0 = follow the monitor)
    layer = "overlay",         -- "overlay" snows in front of windows, "background" behind them
    show_on_fullscreen = false, -- keep snowing over fullscreen apps and videos
    monitors = {},             -- only these monitors, for example { "DISPLAY1" } (empty = all)
    -- image_paths = { "C:/Users/me/Pictures/flake.png" }, -- your own flake pictures
}
"##;

fn make_icon(size: u32) -> Option<HICON> {
    let bits = crate::sprites::icon_image(size);
    unsafe {
        CreateIconFromResourceEx(
            &bits,
            true,
            0x0003_0000,
            size as i32,
            size as i32,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}

fn fill(slot: &mut [u16], text: &str) {
    let room = slot.len() - 1;
    for (unit, value) in slot.iter_mut().zip(text.encode_utf16().take(room)) {
        *unit = value;
    }
}

fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: HICON(ICON.load(Ordering::Relaxed) as *mut c_void),
        ..Default::default()
    };
    fill(&mut data.szTip, "RentecSnow");
    data
}

pub fn warn(problem: &str) {
    let control = CONTROL.load(Ordering::Relaxed);
    if control == 0 {
        return;
    }
    let mut data = notify_data(HWND(control as *mut c_void));
    data.uFlags |= NIF_INFO;
    data.dwInfoFlags = NIIF_WARNING;
    fill(&mut data.szInfoTitle, "RentecSnow settings");
    fill(&mut data.szInfo, problem);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn add_icon(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &notify_data(hwnd));
    }
}

fn remove_icon(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &notify_data(hwnd));
    }
}

fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

pub fn set_autostart(enabled: bool) {
    unsafe {
        if enabled {
            let Ok(program) = std::env::current_exe() else {
                return;
            };
            let command: Vec<u16> = format!("\"{}\"", program.display())
                .encode_utf16()
                .chain([0])
                .collect();
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ.0,
                Some(command.as_ptr() as *const c_void),
                (command.len() * 2) as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE);
        }
    }
}

fn edit_settings() {
    let path = config::config_path();
    if !path.exists() {
        if let Some(directory) = path.parent() {
            let _ = std::fs::create_dir_all(directory);
        }
        let _ = std::fs::write(&path, TEMPLATE);
    }
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("notepad.exe"),
            &HSTRING::from(format!("\"{}\"", path.display())),
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn show_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let paused = PAUSED.load(Ordering::Relaxed);
        let starts = autostart();
        let pause_label = if paused {
            w!("Resume snow")
        } else {
            w!("Pause snow")
        };
        let checked = if starts { MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, MF_STRING, ITEM_PAUSE, pause_label);
        let _ = AppendMenuW(
            menu,
            MF_STRING | checked,
            ITEM_AUTOSTART,
            w!("Start with Windows"),
        );
        let _ = AppendMenuW(menu, MF_STRING, ITEM_SETTINGS, w!("Settings..."));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ITEM_QUIT, w!("Quit RentecSnow"));

        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        match chosen.0 as usize {
            ITEM_PAUSE => PAUSED.store(!paused, Ordering::Relaxed),
            ITEM_AUTOSTART => set_autostart(!starts),
            ITEM_SETTINGS => edit_settings(),
            ITEM_QUIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn control_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAY => {
            let event = lparam.0 as u32 & 0xffff;
            if matches!(event, WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU) {
                show_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            REFRESH.store(true, Ordering::Relaxed);
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => LOCKED.store(true, Ordering::Relaxed),
                WTS_SESSION_UNLOCK => {
                    LOCKED.store(false, Ordering::Relaxed);
                    REFRESH.store(true, Ordering::Relaxed);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 as u32 == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
                let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    ASLEEP.store(setting.Data[0] == 0, Ordering::Relaxed);
                    REFRESH.store(true, Ordering::Relaxed);
                }
            }
            LRESULT(1)
        }
        WM_DESTROY => {
            CONTROL.store(0, Ordering::Relaxed);
            remove_icon(hwnd);
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ if message != 0 && message == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            add_icon(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn create() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(control_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("RentecSnow"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as u32;
        if let Some(icon) = make_icon(size) {
            ICON.store(icon.0 as isize, Ordering::Relaxed);
        }
        add_icon(hwnd);
        CONTROL.store(hwnd.0 as isize, Ordering::Relaxed);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        Ok(hwnd)
    }
}

pub fn spawn() {
    std::thread::spawn(|| {
        if create().is_ok() {
            let mut message = MSG::default();
            unsafe {
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
            }
        }
        QUIT.store(true, Ordering::Relaxed);
    });
}

pub fn quit_running() -> bool {
    unsafe {
        FindWindowW(CLASS, w!("RentecSnow"))
            .and_then(|control| PostMessageW(Some(control), WM_CLOSE, WPARAM(0), LPARAM(0)))
            .is_ok()
    }
}
