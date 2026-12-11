use crate::sim::WindowRect;
use std::ffi::c_void;
use std::fmt::Write;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetCursorPos, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, IsZoomed, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, PCWSTR, w};

const DESKTOP_CLASSES: &[&str] = &["Progman", "WorkerW"];
const TASKBAR_CLASSES: &[&str] = &["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
const TASKBAR_SLIVER: i32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    pub fullscreen: bool,
    pub reserved_bottom: f32,
    pub windows: Vec<WindowRect>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desktop {
    pub monitors: Vec<Monitor>,
    pub alive: Vec<u64>,
}

struct Seen {
    id: u64,
    rect: RECT,
    topmost: bool,
    borderless: bool,
    taskbar: bool,
}

struct Scan {
    own: u32,
    alive: Vec<u64>,
    seen: Vec<Seen>,
}

unsafe extern "system" fn on_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let known = unsafe {
        GetMonitorInfoW(
            monitor,
            &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
        )
    };
    if known.as_bool() {
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let scale = dpi_x.max(48) as f32 / 96.0;
        let area = info.monitorInfo.rcMonitor;
        let work = info.monitorInfo.rcWork;
        let length = info
            .szDevice
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(info.szDevice.len());
        let device = String::from_utf16_lossy(&info.szDevice[..length]);
        monitors.push(Monitor {
            name: device.trim_start_matches(r"\\.\").to_string(),
            left: area.left,
            top: area.top,
            width: area.right - area.left,
            height: area.bottom - area.top,
            scale,
            fullscreen: false,
            reserved_bottom: (area.bottom - work.bottom).max(0) as f32 / scale,
            windows: Vec::new(),
        });
    }
    true.into()
}

unsafe fn inspect(hwnd: HWND, id: u64) -> Option<Seen> {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        if DESKTOP_CLASSES.contains(&class.as_str()) {
            return None;
        }
        let taskbar = TASKBAR_CLASSES.contains(&class.as_str());
        let extended = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let helper = WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
        if !taskbar && extended & helper != 0 {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return None;
        }
        let mut rect = RECT::default();
        let framed = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        );
        if framed.is_err() && GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        if rect.right - rect.left < 48 || rect.bottom - rect.top < 24 {
            return None;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        Some(Seen {
            id,
            rect,
            taskbar,
            topmost: extended & WS_EX_TOPMOST.0 != 0,
            borderless: !taskbar
                && style & WS_CAPTION.0 != WS_CAPTION.0
                && !IsZoomed(hwnd).as_bool(),
        })
    }
}

unsafe extern "system" fn on_window(hwnd: HWND, data: LPARAM) -> BOOL {
    let scan = unsafe { &mut *(data.0 as *mut Scan) };
    let mut process = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    if process != scan.own {
        let id = hwnd.0 as usize as u64;
        scan.alive.push(id);
        if let Some(seen) = unsafe { inspect(hwnd, id) } {
            scan.seen.push(seen);
        }
    }
    true.into()
}

pub fn snapshot() -> Desktop {
    let mut monitors: Vec<Monitor> = Vec::new();
    let mut scan = Scan {
        own: unsafe { GetCurrentProcessId() },
        alive: Vec::new(),
        seen: Vec::new(),
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(on_monitor),
            LPARAM(&mut monitors as *mut Vec<Monitor> as isize),
        );
        let _ = EnumWindows(Some(on_window), LPARAM(&mut scan as *mut Scan as isize));
    }
    monitors.sort_by_key(|monitor| (monitor.left, monitor.top));

    for monitor in &mut monitors {
        let (right, bottom) = (monitor.left + monitor.width, monitor.top + monitor.height);
        for (order, seen) in scan.seen.iter().enumerate() {
            let rect = seen.rect;
            if rect.right <= monitor.left
                || rect.left >= right
                || rect.bottom <= monitor.top
                || rect.top >= bottom
            {
                continue;
            }
            if seen.taskbar && rect.top >= bottom - TASKBAR_SLIVER {
                continue;
            }
            let covers = rect.left <= monitor.left
                && rect.top <= monitor.top
                && rect.right >= right
                && rect.bottom >= bottom;
            if covers && seen.borderless {
                monitor.fullscreen = true;
            }
            monitor.windows.push(WindowRect {
                id: seen.id,
                x: (rect.left - monitor.left) as f32 / monitor.scale,
                y: (rect.top - monitor.top) as f32 / monitor.scale,
                w: (rect.right - rect.left) as f32 / monitor.scale,
                h: (rect.bottom - rect.top) as f32 / monitor.scale,
                rank: seen.topmost as i32,
                floating: true,
                focus: order as i32,
            });
        }
    }

    scan.alive.sort_unstable();
    scan.alive.dedup();
    Desktop {
        monitors,
        alive: scan.alive,
    }
}

pub fn taskbar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()
}

fn ours(window: HWND) -> bool {
    let mut process = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == unsafe { GetCurrentProcessId() }
}

fn icons_host() -> Option<HWND> {
    unsafe {
        let has_icons = |window: HWND| {
            FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok()
        };
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok();
        if progman.is_some_and(has_icons) {
            return progman;
        }
        let mut worker = None;
        loop {
            worker = FindWindowExW(None, worker, w!("WorkerW"), PCWSTR::null()).ok();
            match worker {
                Some(window) if has_icons(window) => return worker,
                Some(_) => {}
                None => return progman,
            }
        }
    }
}

pub fn above_desktop(window: HWND) -> Option<HWND> {
    let host = icons_host()?;
    let above = unsafe { GetWindow(host, GW_HWNDPREV) }.ok();
    let mut cursor = above;
    while let Some(next) = cursor {
        if next == window {
            return None;
        }
        if !ours(next) {
            break;
        }
        cursor = unsafe { GetWindow(next, GW_HWNDPREV) }.ok();
    }
    above
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

pub fn corner_rounding() -> f32 {
    let mut buffer = [0u16; 16];
    let mut size = size_of_val(&buffer) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    let build = String::from_utf16_lossy(&buffer)
        .trim_end_matches('\0')
        .parse::<u32>()
        .unwrap_or(0);
    if read.is_ok() && build >= 22000 {
        8.0
    } else {
        0.0
    }
}

pub fn describe(desktop: &Desktop) -> String {
    let mut text = String::new();
    for monitor in &desktop.monitors {
        let _ = writeln!(
            text,
            "{} at {},{} {}x{} scale {} fullscreen {} reserved_bottom {}",
            monitor.name,
            monitor.left,
            monitor.top,
            monitor.width,
            monitor.height,
            monitor.scale,
            monitor.fullscreen,
            monitor.reserved_bottom
        );
        for window in &monitor.windows {
            let _ = writeln!(
                text,
                "  {:#x} {},{} {}x{} rank {} order {}",
                window.id, window.x, window.y, window.w, window.h, window.rank, window.focus
            );
        }
    }
    let _ = writeln!(text, "{} top-level windows alive", desktop.alive.len());
    text
}
