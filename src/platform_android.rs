//! Stubs de plataforma para Android: sem Win32, Wayland, bandeja ou atalho global.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
static VM: AtomicUsize = AtomicUsize::new(0);
static IME: AtomicUsize = AtomicUsize::new(0);
static ACTIVITY: Mutex<Option<Arc<jni::refs::Global<jni::objects::JObject<'static>>>>> =
    Mutex::new(None);
static BACK: AtomicBool = AtomicBool::new(false);

pub fn set_android_app(app: &winit::platform::android::activity::AndroidApp) {
    let vm_ptr = app.vm_as_ptr() as usize;
    VM.store(vm_ptr, Ordering::Relaxed);
    let activity_ptr = app.activity_as_ptr();
    let vm = unsafe { jni::vm::JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        use jni::objects::JObject;
        let local = unsafe { JObject::from_raw(env, activity_ptr as jni::sys::jobject) };
        let global = env.new_global_ref(local)?;
        if let Ok(mut slot) = ACTIVITY.lock() {
            *slot = Some(Arc::new(global));
        }
        Ok(())
    });
    if let Err(err) = result {
        log::warn!("JNI global ref: {err}");
    }
}

/// Back nativo vindo do MainActivity (onBackPressed). O egui trata a flag
/// no próximo frame, preservando a navegação por camadas.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wlx_hashimemo_MainActivity_nativeBack(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jobject,
) {
    BACK.store(true, Ordering::Relaxed);
    if let Ok(slot) = CTX.lock() {
        if let Some(ctx) = slot.as_ref() {
            ctx.request_repaint();
        }
    }
}

pub fn take_back() -> bool {
    BACK.swap(false, Ordering::Relaxed)
}

pub fn ime_inset() -> i32 {
    IME.load(Ordering::Relaxed) as i32
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wlx_hashimemo_MainActivity_nativeIme(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jobject,
    bottom: i32,
) {
    IME.store(bottom.max(0) as usize, Ordering::Relaxed);
    if let Ok(slot) = CTX.lock() {
        if let Some(ctx) = slot.as_ref() {
            ctx.request_repaint();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wlx_hashimemo_MainActivity_nativeInsets(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jobject,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    log::info!("insets: {left},{top},{right},{bottom}");
    set_content_rect(left, top, right, bottom);
    if let Ok(slot) = CTX.lock() {
        if let Some(ctx) = slot.as_ref() {
            ctx.request_repaint();
        }
    }
}

pub fn minimize_to_bubble() -> bool {
    let vm_ptr = VM.load(Ordering::Relaxed);
    if vm_ptr == 0 {
        return false;
    }
    let global = {
        let slot = match ACTIVITY.lock() {
            Ok(slot) => slot,
            Err(_) => return false,
        };
        match slot.as_ref() {
            Some(global) => Arc::clone(global),
            None => return false,
        }
    };
    let activity = global.as_obj();
    let vm = unsafe { jni::vm::JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};
        let value = env.call_static_method(
            jni_str!("com/wlx/hashimemo/BubbleBridge"),
            jni_str!("minimize"),
            jni_sig!("(Landroid/app/Activity;)Z"),
            &[JValue::Object(activity)],
        )?;
        value.z()
    });
    result.unwrap_or(false)
}

pub fn set_content_rect(left: i32, top: i32, right: i32, bottom: i32) {
    if left >= 0 && top >= 0 && right >= 0 && bottom >= 0 {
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
    let bottom = bottom.max(ime_inset());
    let l = (left as f32 / ppp).max(0.0);
    let t = (top as f32 / ppp).max(0.0);
    let r = (right as f32 / ppp).max(0.0);
    let b = (bottom as f32 / ppp).max(0.0);
    egui::Rect::from_min_max(
        screen.min + egui::vec2(l, t),
        screen.max - egui::vec2(r, b),
    )
}

/// Pede ao Android um surface com canal alfa. Sem isso a janela nasce RGB_565
/// e o `clear` transparente do egui aparece como preto.
pub fn make_window_translucent(app: &winit::platform::android::activity::AndroidApp) {
    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str};
    let vm = unsafe { jni::vm::JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity =
            unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
        let window = env
            .call_method(
                &activity,
                jni_str!("getWindow"),
                jni_sig!("()Landroid/view/Window;"),
                &[],
            )?
            .l()?;
        let format = env
            .get_static_field(
                jni_str!("android/graphics/PixelFormat"),
                jni_str!("TRANSLUCENT"),
                jni_sig!("I"),
            )?
            .i()?;
        env.call_method(
            &window,
            jni_str!("setFormat"),
            jni_sig!("(I)V"),
            &[JValue::Int(format)],
        )?;
        Ok(())
    });
    match result {
        Ok(()) => log::info!("janela: formato TRANSLUCENT aplicado"),
        Err(err) => log::warn!("janela: setFormat falhou: {err}"),
    }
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
