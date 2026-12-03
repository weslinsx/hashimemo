//! Índice da plataforma: janela Win32 (dock/foco/topmost), bandeja e thread de controle
//! (hotkey global + menu do tray), que funciona mesmo com a janela oculta.
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

static TASKBAR_GEN: AtomicU64 = AtomicU64::new(0);
static HOTKEY_MODS: AtomicU32 = AtomicU32::new(0x0003);
static HOTKEY_VK: AtomicU32 = AtomicU32::new('N' as u32);
static HOTKEY_DIRTY: AtomicBool = AtomicBool::new(false);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static LAST_FOREIGN: std::sync::Mutex<Option<i64>> = std::sync::Mutex::new(None);
#[cfg(windows)]
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem};
#[cfg(windows)]
use tray_icon::{TrayIcon, TrayIconBuilder};

#[cfg(windows)]
pub type TrayHandle = TrayIcon;
#[cfg(not(windows))]
pub type TrayHandle = crate::linux_tray::Tray;

// ---------------------------------------------------------------- janela

#[cfg(windows)]
pub fn place_window(center: bool) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    unsafe {
        let Some(hwnd) = window_handle() else {
            return;
        };
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let keep = style & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, keep | WS_EX_TOOLWINDOW.0 as isize);

        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);

        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let (width, height) = if center {
            (rect.right - rect.left, rect.bottom - rect.top)
        } else {
            (360, work.bottom - work.top)
        };
        let (x, y) = if center {
            (
                work.left + ((work.right - work.left - width) / 2).max(0),
                work.top + ((work.bottom - work.top - height) / 2).max(0),
            )
        } else if let Some((left, top, right, bottom)) =
            BAND.lock().ok().and_then(|slot| *slot)
        {
            // com a borda reservada, a work area já está encolhida: usa a faixa
            let _ = (height, work);
            let band_width = right - left;
            let band_height = bottom - top;
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                left,
                top,
                band_width,
                band_height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            return;
        } else {
            (work.right - width, work.top)
        };
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
pub fn place_window(_center: bool) {}

#[cfg(windows)]
pub fn dock_window() {
    std::thread::spawn(|| {
        for delay in [900u64, 2200] {
            std::thread::sleep(Duration::from_millis(delay));
            place_window(false);
            reserve_appbar();
        }
    });
}

#[cfg(not(windows))]
pub fn dock_window() {}

// ---------------------------------------------------------------- níveis/monitores

#[cfg(windows)]
pub fn monitors() -> Vec<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };

    let mut list: Vec<(i32, i32, i32, i32, bool)> = Vec::new();
    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<(i32, i32, i32, i32, bool)>) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
            let work = info.rcWork;
            let full = info.rcMonitor;
            let right = if work.right < full.right { full.right } else { work.right };
            let primary =
                info.dwFlags & 1 != 0;
            list.push((
                work.left,
                work.top,
                right - work.left,
                work.bottom - work.top,
                primary,
            ));
        }
        windows::core::BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(callback), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|item| (!item.4, item.0));
    list.into_iter()
        .map(|(left, top, width, height, _)| (left, top, width, height))
        .collect()
}

#[cfg(not(windows))]
static OUTPUTS: std::sync::Mutex<Vec<(i32, i32, i32, i32)>> = std::sync::Mutex::new(Vec::new());

#[cfg(not(windows))]
pub fn set_outputs(list: Vec<(i32, i32, i32, i32)>) {
    if let Ok(mut slot) = OUTPUTS.lock() {
        *slot = list;
    }
}

#[cfg(not(windows))]
pub fn monitors() -> Vec<(i32, i32, i32, i32)> {
    let list = OUTPUTS.lock().map(|list| list.clone()).unwrap_or_default();
    if list.is_empty() {
        vec![(0, 0, 1920, 1080)]
    } else {
        list
    }
}

#[cfg(windows)]
fn round_corners(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    let round = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(windows)]
pub fn apply_level(level: &str, monitor: usize) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_SHOWWINDOW, SetWindowPos,
    };

    let Some(hwnd) = window_handle() else { return };
    release_appbar();
    let list = monitors();
    let (left, top, width, height) = list
        .get(monitor)
        .copied()
        .or_else(|| list.first().copied())
        .unwrap_or((0, 0, 1920, 1080));
    let (x, y, w, h) = match level {
        "focus" => {
            let fw = (width as f32 * 0.7) as i32;
            let fh = (height as f32 * 0.7) as i32;
            (left + (width - fw) / 2, top + (height - fh) / 2, fw, fh)
        }
        "max" => (left, top, width, height),
        _ => (left + width - 360, top, 360, height),
    };
    unsafe {
        let insert = if level == "docked" {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(hwnd, Some(insert), x, y, w, h, SWP_SHOWWINDOW);
    }
    round_corners(hwnd);
    set_floating(false);
    set_taskbar(level != "docked");
    let show = level != "docked";
    let generation = TASKBAR_GEN.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        if TASKBAR_GEN.load(Ordering::SeqCst) == generation {
            set_taskbar(show);
        }
    });
    if level == "docked" {
        reserve_appbar();
        if let Some((left, top, right, bottom)) = BAND.lock().ok().and_then(|slot| *slot) {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    left,
                    top,
                    right - left,
                    bottom - top,
                    SWP_SHOWWINDOW,
                );
            }
        }
    }
}

#[cfg(not(windows))]
pub fn apply_level(level: &str, _monitor: usize) {
    shell_cmd(ShellCmd::Level(level.to_string()));
}

#[cfg(windows)]
pub fn focus_size(monitor: usize) -> (u32, u32) {
    let list = monitors();
    let (_, _, width, height) = list
        .get(monitor)
        .copied()
        .or_else(|| list.first().copied())
        .unwrap_or((0, 0, 1920, 1080));
    ((width as f32 * 0.7) as u32, (height as f32 * 0.7) as u32)
}

#[cfg(not(windows))]
pub fn focus_size(monitor: usize) -> (u32, u32) {
    let list = monitors();
    let (_, _, width, height) = list
        .get(monitor)
        .copied()
        .or_else(|| list.first().copied())
        .unwrap_or((0, 0, 1920, 1080));
    ((width as f32 * 0.7) as u32, (height as f32 * 0.7) as u32)
}

#[cfg(windows)]
pub fn toggle_focus_height() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, HWND_TOPMOST, SWP_SHOWWINDOW, SetWindowPos,
    };

    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let work_height = work.bottom - work.top;
        let full = height as f32 > work_height as f32 * 0.85;
        let target = if full {
            (work_height as f32 * 0.7) as i32
        } else {
            work_height
        };
        let y = work.top + ((work_height - target) / 2).max(0);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            rect.left,
            y,
            width,
            target,
            SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
pub fn toggle_focus_height() {}

#[cfg(windows)]
pub fn set_taskbar(show: bool) {
    TASKBAR_GEN.fetch_add(1, Ordering::SeqCst);
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if show {
            (style & !(WS_EX_TOOLWINDOW.0 as isize)) | WS_EX_APPWINDOW.0 as isize
        } else {
            (style & !(WS_EX_APPWINDOW.0 as isize)) | WS_EX_TOOLWINDOW.0 as isize
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
        // o shell mantém o botão antigo até o ITaskbarList confirmar
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        if let Ok(list) =
            windows::Win32::System::Com::CoCreateInstance::<_, windows::Win32::UI::Shell::ITaskbarList>(
                &windows::Win32::UI::Shell::TaskbarList,
                None,
                windows::Win32::System::Com::CLSCTX_ALL,
            )
        {
            let _ = list.HrInit();
            if show {
                let _ = list.AddTab(hwnd);
            } else {
                let _ = list.DeleteTab(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_taskbar(_show: bool) {}

#[cfg(windows)]
pub fn set_floating(floating: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowLongPtrW, SetWindowPos, WS_THICKFRAME,
    };

    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next = if floating {
            style | WS_THICKFRAME.0 as isize
        } else {
            style & !(WS_THICKFRAME.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_STYLE, next);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

#[cfg(not(windows))]
pub fn set_floating(_floating: bool) {}

#[cfg(windows)]
pub fn move_floating(monitor: usize) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos};

    let Some(hwnd) = window_handle() else { return };
    let list = monitors();
    let (left, top, width, height) = list
        .get(monitor)
        .copied()
        .or_else(|| list.first().copied())
        .unwrap_or((0, 0, 1920, 1080));
    unsafe {
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let x = left + (width - w) / 2;
        let y = top + (height - h) / 2;
        let _ = SetWindowPos(hwnd, None, x, y, w, h, Default::default());
    }
}

#[cfg(not(windows))]
pub fn move_floating(_monitor: usize) {}

#[cfg(windows)]
pub fn window_rect() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = window_handle()?;
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).ok()?;
    }
    Some((rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top))
}

#[cfg(not(windows))]
pub fn window_rect() -> Option<(i32, i32, i32, i32)> {
    None
}

#[cfg(windows)]
pub fn set_rect(x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    };
    if let Some(hwnd) = window_handle() {
        unsafe {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

#[cfg(not(windows))]
pub fn set_rect(x: i32, y: i32, w: i32, h: i32) {
    // no Wayland só a bolha se move/redimensiona (margens e tamanho do layer surface)
    shell_cmd(ShellCmd::BubbleRect { x, y, w, h });
}

/// Recorta a primeira linha da janela, onde o DWM desenha a borda de 1 px.
#[cfg(windows)]
pub fn clip_top() {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    let Some(hwnd) = window_handle() else { return };
    let Some((_, _, w, h)) = window_rect() else { return };
    if w <= 1 || h <= 1 {
        return;
    }
    unsafe {
        let region = CreateRectRgn(0, 1, w, h);
        if !region.is_invalid() {
            let _ = SetWindowRgn(hwnd, Some(region), true);
        }
    }
}

#[cfg(not(windows))]
pub fn clip_top() {}

// ---------------------------------------------------------------- bolinha

#[cfg(windows)]
pub fn enter_bubble(_x: Option<i32>, _y: Option<i32>, size: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos,
    };
    use windows::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };
    let Some(hwnd) = window_handle() else { return };
    release_appbar();
    set_taskbar(false);
    borderless();
    unsafe {
        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<windows::Win32::Graphics::Dwm::DWMNCRENDERINGPOLICY>() as u32,
        );
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<windows::Win32::Graphics::Dwm::DWM_WINDOW_CORNER_PREFERENCE>()
                as u32,
        );
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
        );
        let no_border: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
    clip_bubble(size);
}

#[cfg(not(windows))]
pub fn enter_bubble(x: Option<i32>, y: Option<i32>, _size: i32) {
    let (x, y) = (x.unwrap_or(0), y.unwrap_or(0));
    shell_cmd(ShellCmd::Bubble { x, y });
}

#[cfg(windows)]
pub fn clip_bubble(size: i32) {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    let Some(hwnd) = window_handle() else { return };
    unsafe {
        if size <= 1 {
            let _ = SetWindowRgn(hwnd, None, true);
        } else {
            let region = CreateRectRgn(0, 1, size, size);
            if !region.is_invalid() {
                let _ = SetWindowRgn(hwnd, Some(region), true);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn clip_bubble(_size: i32) {}

#[cfg(windows)]
pub fn leave_bubble() {
    set_taskbar(true);
    borderless();
    clip_bubble(0);
}

#[cfg(not(windows))]
pub fn leave_bubble() {
    // a superfície da bolha já é destruída em hide_window
}

#[cfg(windows)]
pub fn borderless() {
    use windows::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_MAXIMIZEBOX,
        WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
    };
    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let remove = WS_CAPTION.0 as isize
            | WS_THICKFRAME.0 as isize
            | WS_SYSMENU.0 as isize
            | WS_MINIMIZEBOX.0 as isize
            | WS_MAXIMIZEBOX.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !remove);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let no_border: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<windows::Win32::Graphics::Dwm::DWMNCRENDERINGPOLICY>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn borderless() {}

#[cfg(windows)]
pub fn capture_pointer(on: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    if let Some(hwnd) = window_handle() {
        unsafe {
            if on {
                let _ = SetCapture(hwnd);
            } else {
                let _ = ReleaseCapture();
            }
        }
    }
}

#[cfg(not(windows))]
pub fn capture_pointer(_on: bool) {}

// ---------------------------------------------------------------- teclado

#[cfg(windows)]
pub fn ctrl_v_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe {
        let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
        let v = (GetAsyncKeyState(0x56) as u16 & 0x8000) != 0;
        ctrl && v
    }
}

#[cfg(not(windows))]
pub fn ctrl_v_down() -> bool {
    false
}

// ---------------------------------------------------------------- área de transferência

pub struct ClipImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn arboard_image() -> Option<ClipImage> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let image = clipboard.get_image().ok()?;
    Some(ClipImage {
        width: image.width as u32,
        height: image.height as u32,
        rgba: image.bytes.into_owned(),
    })
}

#[cfg(windows)]
fn dib_image() -> Option<ClipImage> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        if IsClipboardFormatAvailable(8).is_err() || OpenClipboard(None).is_err() {
            return None;
        }
        let handle = GetClipboardData(8).ok();
        let data = handle.and_then(|handle| {
            let global = HGLOBAL(handle.0);
            let size = GlobalSize(global);
            if size < 40 {
                return None;
            }
            let pointer = GlobalLock(global) as *const u8;
            if pointer.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(pointer, size).to_vec();
            let _ = GlobalUnlock(global);
            Some(bytes)
        });
        let _ = CloseClipboard();
        let dib = data?;

        let header = u32::from_le_bytes(dib.get(0..4)?.try_into().ok()?) as usize;
        let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
        let compression = u32::from_le_bytes(dib.get(16..20)?.try_into().ok()?);
        let colors = u32::from_le_bytes(dib.get(32..36)?.try_into().ok()?) as usize;
        let entries = if colors > 0 {
            colors
        } else if bits <= 8 {
            1usize << bits
        } else {
            0
        };
        let mut extra = entries * 4;
        if header == 40 && compression == 3 {
            extra += 12;
        }
        let offset = 14 + header + extra;
        let mut bmp = Vec::with_capacity(14 + dib.len());
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&(offset as u32).to_le_bytes());
        bmp.extend_from_slice(&dib);
        let image = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp)
            .ok()?
            .to_rgba8();
        let (width, height) = image.dimensions();
        Some(ClipImage {
            width,
            height,
            rgba: image.into_raw(),
        })
    }
}

#[cfg(windows)]
fn bitmap_image() -> Option<ClipImage> {
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
        DeleteDC, GetDC, GetDIBits, GetObjectW, HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };

    unsafe {
        if IsClipboardFormatAvailable(2).is_err() || OpenClipboard(None).is_err() {
            return None;
        }
        let handle = GetClipboardData(2).ok();
        let result = handle.and_then(|handle| {
            let bitmap = windows::Win32::Graphics::Gdi::HBITMAP(handle.0);
            let mut info = BITMAP::default();
            let read = GetObjectW(
                HGDIOBJ(bitmap.0),
                size_of::<BITMAP>() as i32,
                Some(&mut info as *mut _ as *mut _),
            );
            if read == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
                return None;
            }
            let width = info.bmWidth as u32;
            let height = info.bmHeight.unsigned_abs();
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut buffer = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                height,
                Some(buffer.as_mut_ptr() as *mut _),
                &mut header,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            if lines == 0 {
                return None;
            }
            for pixel in buffer.chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            Some(ClipImage {
                width,
                height,
                rgba: buffer,
            })
        });
        let _ = CloseClipboard();
        result
    }
}

pub fn clipboard_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

#[cfg(windows)]
pub fn clipboard_image() -> Option<ClipImage> {    arboard_image().or_else(dib_image).or_else(bitmap_image)
}

#[cfg(not(windows))]
pub fn clipboard_image() -> Option<ClipImage> {
    arboard_image()
}

// ---------------------------------------------------------------- captura

pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub title: String,
}

#[cfg(windows)]
pub fn capture_active() -> Result<Capture, String> {
    use std::mem::size_of;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetWindowDC, HGDIOBJ,
        ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetTopWindow, GetWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, GW_HWNDNEXT, IsWindow, IsWindowVisible, SW_HIDE, SW_SHOW,
        SetForegroundWindow, ShowWindow,
    };

    fn title_of(hwnd: HWND) -> String {
        let mut buffer = [0u16; 512];
        let len = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
            .trim()
            .to_string()
    }

    unsafe fn frame_of(hwnd: HWND) -> Option<(i32, i32, u32, u32)> {
        let mut frame = RECT::default();
        if unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut frame as *mut RECT as *mut _,
                size_of::<RECT>() as u32,
            )
        }
        .is_err()
        {
            if unsafe { GetWindowRect(hwnd, &mut frame) }.is_err() {
                return None;
            }
        }
        let width = frame.right - frame.left;
        let height = frame.bottom - frame.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some((frame.left, frame.top, width as u32, height as u32))
    }

    unsafe fn grab(
        from: windows::Win32::Graphics::Gdi::HDC,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        let screen_dc = unsafe { GetDC(None) };
        let memory_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
        let bitmap = unsafe { CreateCompatibleBitmap(screen_dc, width as i32, height as i32) };
        let previous = unsafe { SelectObject(memory_dc, HGDIOBJ(bitmap.0)) };
        let copied = unsafe {
            BitBlt(
                memory_dc,
                0,
                0,
                width as i32,
                height as i32,
                Some(from),
                x,
                y,
                SRCCOPY,
            )
        }
        .is_ok();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buffer = vec![0u8; (width * height * 4) as usize];
        let lines = unsafe {
            GetDIBits(
                memory_dc,
                bitmap,
                0,
                height,
                Some(buffer.as_mut_ptr() as *mut _),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        unsafe {
            SelectObject(memory_dc, previous);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(memory_dc);
            ReleaseDC(None, screen_dc);
        }
        if !copied || lines == 0 {
            return None;
        }
        for pixel in buffer.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Some(buffer)
    }

    fn blank(pixels: &[u8]) -> bool {
        let Some(first) = pixels.get(0..4) else {
            return true;
        };
        pixels.chunks_exact(4).all(|pixel| pixel == first)
    }

    let own = window_handle();
    let own_pid = unsafe { GetCurrentProcessId() };
    let mut target = HWND::default();

    if let Some(stored) = LAST_FOREIGN.lock().ok().and_then(|slot| *slot) {
        let hwnd = HWND(stored as *mut _);
        unsafe {
            if IsWindow(Some(hwnd)).as_bool()
                && IsWindowVisible(hwnd).as_bool()
                && hwnd != own.unwrap_or_default()
            {
                target = hwnd;
            }
        }
    }

    if target.0.is_null() {
        unsafe {
            let foreground = GetForegroundWindow();
            if !foreground.0.is_null() && Some(foreground) != own {
                target = foreground;
            }
        }
    }

    if target.0.is_null() {
        unsafe {
            let mut current = GetTopWindow(None).ok();
            while let Some(hwnd) = current {
                if hwnd.0.is_null() {
                    break;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let title = title_of(hwnd);
                if IsWindowVisible(hwnd).as_bool()
                    && pid != own_pid
                    && !title.is_empty()
                    && title != "Program Manager"
                {
                    target = hwnd;
                    break;
                }
                current = GetWindow(hwnd, GW_HWNDNEXT).ok();
            }
        }
    }

    if target.0.is_null() {
        return Err("nenhuma janela disponível para capturar".into());
    }

    let Some((left, top, width, height)) = (unsafe { frame_of(target) }) else {
        return Err("janela sem área visível".into());
    };

    // Esconde o rail por um instante: o BitBlt da tela pega a janela ativa
    // como ela aparece de verdade (inclusive apps com composição por GPU,
    // que devolvem preto quando lidos pelo DC da própria janela).
    let hidden = own.map(|hwnd| {
        CAPTURING.store(true, Ordering::SeqCst);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        hwnd
    });
    std::thread::sleep(Duration::from_millis(150));
    let mut pixels = unsafe {
        let screen = GetDC(None);
        let shot = grab(screen, left, top, width, height);
        ReleaseDC(None, screen);
        shot
    };
    if let Some(hwnd) = hidden {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        CAPTURING.store(false, Ordering::SeqCst);
    }

    if pixels.as_deref().map(blank).unwrap_or(true) {
        // Segunda tentativa: traz a janela para a frente e captura de novo.
        unsafe {
            let _ = SetForegroundWindow(target);
        }
        std::thread::sleep(Duration::from_millis(120));
        pixels = unsafe {
            let screen = GetDC(None);
            let shot = grab(screen, left, top, width, height);
            ReleaseDC(None, screen);
            shot
        };
    }

    let Some(pixels) = pixels.filter(|buffer| !blank(buffer)) else {
        // Último recurso para janelas que não desenham na tela (minimizadas):
        // lê o DC da própria janela.
        let (window_dc, buffer) = unsafe {
            let window_dc = GetWindowDC(Some(target));
            (window_dc, grab(window_dc, 0, 0, width, height))
        };
        unsafe { ReleaseDC(Some(target), window_dc) };
        let Some(buffer) = buffer.filter(|buffer| !blank(buffer)) else {
            return Err("não consegui capturar esta janela (imagem preta)".into());
        };
        return Ok(Capture {
            width,
            height,
            pixels: buffer,
            title: title_of(target),
        });
    };

    Ok(Capture {
        width,
        height,
        pixels,
        title: title_of(target),
    })
}

#[cfg(not(windows))]
pub fn capture_active() -> Result<Capture, String> {
    // a janela ativa agora é o HashiMemo; a captura precisa ser da última
    // janela estrangeira, então ela é trazida ao foco e devolvida depois
    let own = crate::linux_focus::current_uuid();
    let target = crate::linux_focus::last_foreign();
    let mut restore = false;
    if let Some(info) = target.as_ref() {
        crate::linux_focus::activate(&info.uuid);
        restore = crate::linux_focus::wait_active(&info.uuid, 1200);
    }
    let shot = grab_active_window();
    if restore
        && let Some(uuid) = own
    {
        crate::linux_focus::activate(&uuid);
    }
    let title = target.map(|info| info.caption).unwrap_or_default();
    let (width, height, pixels) = shot?;
    Ok(Capture {
        width,
        height,
        pixels,
        title,
    })
}

#[cfg(not(windows))]
fn grab_active_window() -> Result<(u32, u32, Vec<u8>), String> {
    let path = std::env::temp_dir().join(format!("hashimemo-captura-{}.png", std::process::id()));
    let status = std::process::Command::new("spectacle")
        .args(["-b", "-n", "-a", "-o"])
        .arg(&path)
        .status()
        .map_err(|err| format!("spectacle não encontrado: {err}"))?;
    let bytes = std::fs::read(&path).map_err(|_| {
        if status.success() {
            "captura vazia".to_string()
        } else {
            "captura cancelada".to_string()
        }
    });
    let _ = std::fs::remove_file(&path);
    let image = image::load_from_memory(&bytes?)
        .map_err(|err| format!("captura ilegível: {err}"))?
        .to_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

// ---------------------------------------------------------------- appbar

#[cfg(windows)]
static BAND: std::sync::Mutex<Option<(i32, i32, i32, i32)>> = std::sync::Mutex::new(None);

#[cfg(windows)]
pub fn reserve_appbar() {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::Shell::{ABE_RIGHT, ABM_NEW, ABM_QUERYPOS, ABM_SETPOS, APPBARDATA, SHAppBarMessage};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETWORKAREA, SPIF_SENDCHANGE, SystemParametersInfoW,
    };

    let Some(hwnd) = window_handle() else { return };
    if BAND.lock().map(|slot| slot.is_some()).unwrap_or(false) {
        return;
    }
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let mut work = info.rcWork;
        // limpa reserva órfã de execução anterior: a work area tem que voltar à largura do monitor
        if work.right < info.rcMonitor.right {
            work.right = info.rcMonitor.right;
            let _ = SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                Some(&mut work as *mut RECT as *mut _),
                SPIF_SENDCHANGE,
            );
        }
        let (left, top, right, bottom) = (work.right - 360, work.top, work.right, work.bottom);

        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            ..Default::default()
        };
        let fresh = BAND.lock().map(|slot| slot.is_none()).unwrap_or(true);
        if fresh {
            SHAppBarMessage(ABM_NEW, &mut data);
        }
        let mut query = data;
        query.uEdge = ABE_RIGHT;
        query.rc = RECT { left, top, right, bottom };
        SHAppBarMessage(ABM_QUERYPOS, &mut query);
        query.rc.left = query.rc.right - 360;
        SHAppBarMessage(ABM_SETPOS, &mut query);
        if let Ok(mut slot) = BAND.lock() {
            *slot = Some((left, top, right, bottom));
        }
    }
}

#[cfg(not(windows))]
pub fn reserve_appbar() {}

#[cfg(windows)]
pub fn release_appbar() {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows::Win32::UI::Shell::{ABM_REMOVE, APPBARDATA, SHAppBarMessage};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETWORKAREA, SPIF_SENDCHANGE, SystemParametersInfoW,
    };

    let Some(band) = BAND.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut data);

        let (left, top, right, _) = band;
        let monitor = MonitorFromPoint(POINT { x: left + 1, y: top + 1 }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        if info.rcWork.right == left {
            let mut work = info.rcWork;
            work.right = right;
            let _ = SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                Some(&mut work as *mut _ as *mut _),
                SPIF_SENDCHANGE,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn release_appbar() {}

// ---------------------------------------------------------------- bandeja

#[cfg(windows)]
pub fn build_tray(checked: bool) -> Option<TrayHandle> {
    let image = image::load_from_memory(include_bytes!("../assets/tray.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let icon = tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()?;
    let menu = Menu::new();
    let toggle = MenuItem::with_id("toggle", "Mostrar/ocultar", true, None);
    let mode = CheckMenuItem::with_id("mode", "Minimizar em bolinha", true, checked, None);
    let reset = MenuItem::with_id("reset", "Resetar posição", true, None);
    let quit = MenuItem::with_id("quit", "Sair", true, None);
    menu.append_items(&[&toggle, &mode, &reset, &quit]).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("HashiMemo")
        .with_icon(icon)
        .build()
        .ok()
}

#[cfg(not(windows))]
pub fn build_tray(_checked: bool) -> Option<TrayHandle> {
    match crate::linux_tray::Tray::spawn() {
        Ok(tray) => Some(tray),
        Err(err) => {
            eprintln!("HashiMemo: bandeja indisponível: {err}");
            None
        }
    }
}

// ---------------------------------------------------------------- controle (hotkey + tray)

#[cfg(windows)]
fn window_handle() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };
    use windows::core::BOOL;

    static FOUND: std::sync::Mutex<Option<i64>> = std::sync::Mutex::new(None);

    unsafe extern "system" fn keep(hwnd: HWND, param: LPARAM) -> BOOL {
        let wanted = param.0 as u32;
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        if owner != wanted {
            return BOOL(1);
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return BOOL(1);
        }
        let mut buffer = [0u16; 256];
        let read = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        let title = String::from_utf16_lossy(&buffer[..read.max(0) as usize]);
        if title.starts_with("HashiMemo") {
            if let Ok(mut slot) = FOUND.lock() {
                *slot = Some(hwnd.0 as isize as i64);
            }
            return BOOL(0);
        }
        BOOL(1)
    }

    let pid = unsafe { GetCurrentProcessId() };
    if let Ok(mut slot) = FOUND.lock() {
        *slot = None;
    }
    unsafe {
        let _ = EnumWindows(Some(keep), LPARAM(pid as isize));
    }
    FOUND
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .map(|raw| HWND(raw as isize as *mut _))
}

static REQUEST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

static CTX: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

#[cfg(windows)]
#[cfg(windows)]
fn small_or_hidden() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};
    let Some(hwnd) = window_handle() else {
        return true;
    };
    let mut rect = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return true;
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return true;
        }
    }
    rect.right - rect.left < 200
}

#[cfg(not(windows))]
fn small_or_hidden() -> bool {
    false
}

#[cfg(windows)]
pub fn window_visible() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    window_handle()
        .map(|hwnd| unsafe { IsWindowVisible(hwnd).as_bool() })
        .unwrap_or(true)
}

#[cfg(not(windows))]
pub fn window_visible() -> bool {
    WINDOW_VISIBLE.load(Ordering::SeqCst)
}

pub fn set_context(ctx: egui::Context) {
    if let Ok(mut slot) = CTX.lock() {
        *slot = Some(ctx);
    }
}

fn wake() {
    if let Ok(slot) = CTX.lock() {
        if let Some(ctx) = slot.as_ref() {
            ctx.request_repaint();
        }
    }
    // acorda o loop de eventos: sem isso o eframe fica parado quando a janela
    // esta ociosa (bolha/hidden) e o pedido so seria lido no proximo frame.
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_NULL};
        if let Some(hwnd) = window_handle() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let fd = WAKE_FD.load(Ordering::SeqCst);
        if fd >= 0 {
            let byte = 1u8;
            unsafe {
                libc::write(fd, &byte as *const u8 as *const libc::c_void, 1);
            }
        }
    }
}

#[cfg(not(windows))]
static WAKE_FD: AtomicI32 = AtomicI32::new(-1);

#[cfg(not(windows))]
pub fn set_wake_fd(fd: i32) {
    WAKE_FD.store(fd, Ordering::SeqCst);
}

#[cfg(not(windows))]
#[derive(Debug)]
pub enum ShellCmd {
    Show,
    Hide,
    Level(String),
    Bubble { x: i32, y: i32 },
    BubbleRect { x: i32, y: i32, w: i32, h: i32 },
    Quit,
}

#[cfg(not(windows))]
static SHELL_TX: std::sync::Mutex<Option<std::sync::mpsc::Sender<ShellCmd>>> =
    std::sync::Mutex::new(None);

#[cfg(not(windows))]
pub fn set_shell_tx(tx: std::sync::mpsc::Sender<ShellCmd>) {
    if let Ok(mut slot) = SHELL_TX.lock() {
        *slot = Some(tx);
    }
}

#[cfg(not(windows))]
fn shell_cmd(cmd: ShellCmd) {
    if let Ok(slot) = SHELL_TX.lock()
        && let Some(tx) = slot.as_ref()
    {
        let _ = tx.send(cmd);
    }
    wake();
}

#[cfg(not(windows))]
static LAYER_FALLBACK: AtomicBool = AtomicBool::new(false);

#[cfg(not(windows))]
pub fn set_layer_fallback(value: bool) {
    LAYER_FALLBACK.store(value, Ordering::SeqCst);
}

#[cfg(not(windows))]
pub fn layer_fallback() -> bool {
    LAYER_FALLBACK.load(Ordering::SeqCst)
}

#[cfg(windows)]
pub fn set_layer_fallback(_value: bool) {}

#[cfg(windows)]
pub fn layer_fallback() -> bool {
    false
}

pub fn request_toggle() {
    REQUEST.store(1, Ordering::SeqCst);
    wake();
}

pub fn request_show() {
    REQUEST.store(3, Ordering::SeqCst);
    wake();
}

pub fn request_quit() {
    REQUEST.store(2, Ordering::SeqCst);
    wake();
}

pub fn take_request() -> u8 {
    REQUEST.swap(0, Ordering::SeqCst)
}

#[cfg(windows)]
pub fn set_alpha(alpha: u8) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes,
        SetWindowLongPtrW, WS_EX_LAYERED,
    };
    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    }
}

#[cfg(not(windows))]
pub fn set_alpha(_alpha: u8) {}

#[cfg(windows)]
pub fn hide_window() {    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    let Some(hwnd) = window_handle() else { return };
    release_appbar();
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(windows))]
static WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);

#[cfg(not(windows))]
pub fn hide_window() {
    WINDOW_VISIBLE.store(false, Ordering::SeqCst);
    shell_cmd(ShellCmd::Hide);
}

#[cfg(windows)]
pub fn show_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        place_window(false);
        reserve_appbar();
        let _ = SetForegroundWindow(hwnd);
    }
    set_alpha(255);
}

#[cfg(not(windows))]
pub fn show_window() {
    WINDOW_VISIBLE.store(true, Ordering::SeqCst);
    shell_cmd(ShellCmd::Show);
}

#[cfg(windows)]
fn reset_window() {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow, SW_SHOW,
    };

    let Some(hwnd) = window_handle() else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let width = 360;
        let height = work.bottom - work.top;
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            work.right - width,
            work.top,
            width,
            height,
            SWP_SHOWWINDOW,
        );
        reserve_appbar();
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(windows)]
fn toggle_mode() {
    let mut settings = crate::settings::load_settings();
    settings.minimize_mode = if settings.minimize_mode == "bubble" {
        "hide".into()
    } else {
        "bubble".into()
    };
    crate::settings::save_settings(&settings);
}


// ---------------------------------------------------------------- atalho/autostart

#[cfg(windows)]
pub fn parse_hotkey(spec: &str) -> (u32, u32) {
    let mut mods = 0u32;
    let mut key = 'N' as u32;
    for part in spec.split('+').map(|part| part.trim()) {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => mods |= 0x0002,
            "alt" => mods |= 0x0001,
            "shift" => mods |= 0x0004,
            "win" | "super" => mods |= 0x0008,
            other => {
                let upper = other.to_uppercase();
                let mut chars = upper.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    key = ch as u32;
                }
            }
        }
    }
    if mods == 0 {
        mods = 0x0003;
    }
    (mods, key)
}

#[cfg(windows)]
pub fn set_hotkey(spec: &str) {
    let (mods, key) = parse_hotkey(spec);
    HOTKEY_MODS.store(mods, Ordering::SeqCst);
    HOTKEY_VK.store(key, Ordering::SeqCst);
    HOTKEY_DIRTY.store(true, Ordering::SeqCst);
}

#[cfg(not(windows))]
pub fn set_hotkey(_spec: &str) {}

#[cfg(windows)]
pub fn set_autostart(enable: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.display().to_string();
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if enable {
        let _ = std::process::Command::new("reg")
            .args(["add", key, "/v", "HashiMemo", "/t", "REG_SZ", "/d", &exe, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", key, "/v", "HashiMemo", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

#[cfg(not(windows))]
pub fn set_autostart(enable: bool) {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            std::path::PathBuf::from(home).join(".config")
        });
    let path = base.join("autostart").join("hashimemo.desktop");
    if !enable {
        let _ = std::fs::remove_file(path);
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=HashiMemo\nComment=Notas em Markdown\nExec={}\nIcon=hashimemo\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );
    let _ = std::fs::write(path, entry);
}


// ---------------------------------------------------------------- menu da bolha
#[cfg(windows)]
static MENU_BUTTON_DOWN: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub fn reset_menu_poll() {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = (unsafe { GetAsyncKeyState(0x01) } as u16 & 0x8000) != 0;
    MENU_BUTTON_DOWN.store(down, Ordering::SeqCst);
}

#[cfg(not(windows))]
pub fn reset_menu_poll() {}

#[cfg(windows)]
pub fn menu_close_requested() -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let esc = (unsafe { GetAsyncKeyState(0x1B) } as u16 & 0x8000) != 0;
    let down = (unsafe { GetAsyncKeyState(0x01) } as u16 & 0x8000) != 0;
    let was = MENU_BUTTON_DOWN.swap(down, Ordering::SeqCst);
    let clicked = down && !was;
    let outside = if clicked {
        let mut point = POINT::default();
        let ok = unsafe { GetCursorPos(&mut point) }.is_ok();
        ok && window_rect()
            .map(|(x, y, w, h)| {
                point.x < x || point.y < y || point.x >= x + w || point.y >= y + h
            })
            .unwrap_or(true)
    } else {
        false
    };
    esc || outside
}

#[cfg(not(windows))]
pub fn menu_close_requested() -> bool {
    false
}

#[cfg(windows)]
pub fn start_control() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
        };
        use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};

        let settings = crate::settings::load_settings();
        let (mods, key) = parse_hotkey(&settings.hotkey);
        HOTKEY_MODS.store(mods, Ordering::SeqCst);
        HOTKEY_VK.store(key, Ordering::SeqCst);
        unsafe {
            let _ = RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(mods), key);
        }

        loop {
            if HOTKEY_DIRTY.swap(false, Ordering::SeqCst) {
                unsafe {
                    let _ = UnregisterHotKey(None, 1);
                    let _ = RegisterHotKey(
                        None,
                        1,
                        HOT_KEY_MODIFIERS(HOTKEY_MODS.load(Ordering::SeqCst)),
                        HOTKEY_VK.load(Ordering::SeqCst),
                    );
                }
            }
            unsafe {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_HOTKEY {
                        request_toggle();
                    }
                }
            }
            while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                match event.id.0.as_str() {
                    "toggle" => request_toggle(),
                    "reset" => reset_window(),
                    "mode" => toggle_mode(),
                    "quit" => {
                        if small_or_hidden() {
                            std::process::exit(0);
                        }
                        request_quit();
                        std::thread::spawn(|| {
                            std::thread::sleep(Duration::from_millis(2500));
                            std::process::exit(0);
                        });
                    }
                    _ => {}
                }
            }
            while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                if let tray_icon::TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } = event
                {
                    request_toggle();
                }
            }
            // lembra a última janela de outro app que esteve em foco: é ela que
            // o botão de print captura, mesmo depois de clicar no rail.
            if !CAPTURING.load(Ordering::Relaxed) {
                use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
                unsafe {
                    let foreground = GetForegroundWindow();
                    if !foreground.0.is_null() && Some(foreground) != window_handle() {
                        if let Ok(mut slot) = LAST_FOREIGN.lock() {
                            *slot = Some(foreground.0 as isize as i64);
                        }
                    }
                }
            }
            // garante a janela dentro da faixa reservada (dock)
            if !CAPTURING.load(Ordering::Relaxed)
                && let Some((left, top, right, bottom)) = BAND.lock().ok().and_then(|slot| *slot)
            {
                use windows::Win32::Foundation::RECT;
                use windows::Win32::UI::WindowsAndMessaging::{
                    GetWindowRect, HWND_TOPMOST, SWP_SHOWWINDOW, SetWindowPos,
                };
                if let Some(hwnd) = window_handle() {
                    unsafe {
                        let mut rect = RECT::default();
                        if GetWindowRect(hwnd, &mut rect).is_ok()
                            && (rect.left != left
                                || rect.top != top
                                || rect.right - rect.left != right - left
                                || rect.bottom - rect.top != bottom - top)
                        {
                            let _ = SetWindowPos(
                                hwnd,
                                Some(HWND_TOPMOST),
                                left,
                                top,
                                right - left,
                                bottom - top,
                                SWP_SHOWWINDOW,
                            );
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
}

#[cfg(not(windows))]
pub fn start_control() {
    crate::linux_hotkey::start(crate::settings::load_settings().hotkey);
}

// ---------------------------------------------------------------- instância única

#[cfg(windows)]
pub fn second_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    use windows::core::HSTRING;

    unsafe {
        let name = HSTRING::from("Local\\HashiMemoNative");
        match CreateMutexW(None, false, &name) {
            Ok(handle) => {
                let _keep = handle;
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    if let Some(hwnd) = window_handle() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = SetForegroundWindow(hwnd);
                    }
                    return true;
                }
                false
            }
            Err(_) => false,
        }
    }
}

#[cfg(not(windows))]
pub fn second_instance() -> bool {
    use std::fs::OpenOptions;
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let path = std::path::PathBuf::from(dir).join("hashimemo.lock");
    let Ok(file) = OpenOptions::new().create(true).write(true).open(path) else {
        return false;
    };
    match file.try_lock() {
        // mantém o descritor aberto pelo resto da vida do processo
        Ok(()) => {
            std::mem::forget(file);
            false
        }
        Err(_) => true,
    }
}
