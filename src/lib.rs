//! Núcleo do HashiMemo: store, markdown, editor, tema e UI.

pub mod app;
pub mod cli;
pub mod editor;
pub mod markdown;
#[cfg(not(target_os = "android"))]
pub mod platform;
#[cfg(target_os = "android")]
#[path = "platform_android.rs"]
pub mod platform;
pub mod secure;
pub mod settings;
pub mod store;
pub mod theme;

#[cfg(all(not(windows), not(target_os = "android")))]
pub mod linux_focus;
#[cfg(all(not(windows), not(target_os = "android")))]
pub mod linux_hotkey;
#[cfg(all(not(windows), not(target_os = "android")))]
pub mod linux_tray;
#[cfg(all(not(windows), not(target_os = "android")))]
pub mod shell;

#[cfg(test)]
mod editor_tests;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    if let Err(err) = app::run_android(app) {
        eprintln!("HashiMemo: {err}");
    }
}
