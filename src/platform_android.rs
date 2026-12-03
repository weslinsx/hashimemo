//! Stubs de plataforma para Android: sem Win32, Wayland, bandeja ou atalho global.

use std::sync::Mutex;

pub struct TrayHandle;

pub struct ClipImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub title: String,
}

#[derive(Clone, Copy)]
pub enum ShellCmd {
    Show,
    Hide,
    Level,
    Bubble { x: i32, y: i32 },
    BubbleRect { x: i32, y: i32, w: i32, h: i32 },
    Quit,
}

static CTX: Mutex<Option<egui::Context>> = Mutex::new(None);
static CONTENT: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

pub fn set_content_rect(left: i32, top: i32, right: i32, bottom: i32) {
    if right > left && bottom > top {
        if let Ok(mut slot) = CONTENT.lock() {
            *slot = Some((left, top, right, bottom));
        }
    }
}

/// Converte o content_rect do Android (pixels) em uma área segura em pontos.
pub fn safe_rect(screen: egui::Rect, ppp: f32) -> egui::Rect {
    let Some((left, top, right, bottom)) = CONTENT.lock().ok().and_then(|slot| *slot) else {
        let top = crate::theme::fs(24.0);
        let bottom = crate::theme::fs(24.0);
        return egui::Rect::from_min_max(
            screen.min + egui::vec2(0.0, top),
            screen.max - egui::vec2(0.0, bottom),
        );
    };
    if ppp <= 0.0 {
        return screen;
    }
    let full_w = screen.width() * ppp;
    let full_h = screen.height() * ppp;
    let l = (left as f32 / ppp).max(0.0);
    let t = (top as f32 / ppp).max(0.0);
    let r = ((full_w - right as f32) / ppp).max(0.0);
    let b = ((full_h - bottom as f32) / ppp).max(0.0);
    egui::Rect::from_min_max(
        screen.min + egui::vec2(l, t),
        screen.max - egui::vec2(r, b),
    )
}

pub fn set_context(ctx: egui::Context) {
    if let Ok(mut slot) = CTX.lock() {
        *slot = Some(ctx);
    }
}

pub fn place_window(_center: bool) {}
pub fn dock_window() {}
pub fn apply_level(_level: &str, _monitor: usize) {}
pub fn focus_size(_monitor: usize) -> (u32, u32) {
    (720, 1280)
}
pub fn toggle_focus_height() {}
pub fn set_taskbar(_show: bool) {}
pub fn set_floating(_floating: bool) {}
pub fn move_floating(_monitor: usize) {}
pub fn window_rect() -> Option<(i32, i32, i32, i32)> {
    None
}
pub fn set_rect(_x: i32, _y: i32, _w: i32, _h: i32) {}
pub fn clip_top() {}
pub fn enter_bubble(_x: Option<i32>, _y: Option<i32>, _size: i32) {}
pub fn clip_bubble(_size: i32) {}
pub fn leave_bubble() {}
pub fn borderless() {}
pub fn capture_pointer(_on: bool) {}
pub fn ctrl_v_down() -> bool {
    false
}
pub fn clipboard_text() -> Option<String> {
    None
}
pub fn clipboard_image() -> Option<ClipImage> {
    None
}
pub fn capture_active() -> Result<Capture, String> {
    Err("captura indisponível no Android".into())
}
pub fn reserve_appbar() {}
pub fn release_appbar() {}
pub fn build_tray(_checked: bool) -> Option<TrayHandle> {
    None
}
pub fn window_visible() -> bool {
    true
}
pub fn set_wake_fd(_fd: i32) {}
pub fn set_shell_tx(_tx: std::sync::mpsc::Sender<ShellCmd>) {}
pub fn set_layer_fallback(_value: bool) {}
pub fn layer_fallback() -> bool {
    false
}
pub fn request_toggle() {}
pub fn request_show() {}
pub fn request_quit() {}
pub fn take_request() -> u8 {
    0
}
pub fn set_alpha(_alpha: u8) {}
pub fn hide_window() {}
pub fn show_window() {}
pub fn parse_hotkey(_spec: &str) -> (u32, u32) {
    (0, 0)
}
pub fn set_hotkey(_spec: &str) {}
pub fn set_autostart(_enable: bool) {}
pub fn reset_menu_poll() {}
pub fn menu_close_requested() -> bool {
    false
}
pub fn start_control() {}
pub fn second_instance() -> bool {
    false
}
pub fn monitors() -> Vec<(i32, i32, i32, i32)> {
    vec![(0, 0, 1080, 2400)]
}
pub fn set_outputs(_list: Vec<(i32, i32, i32, i32)>) {}
