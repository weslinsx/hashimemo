//! HashiMemo (egui). Índice do arquivo:
//! 1. imports  2. utilitários (fingerprint, cut, plain_line, relative)
//! 3. App + estado  4. eframe::App::update  5. rail/lista/cards  6. editor
//! 7. abas (ordem + drag)  8. configurações/modais  9. configure/main
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use animato::{Easing, Tween, Update};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText};
use notify::Watcher;
use serde_yaml_ng::{Mapping, Value};

use crate::markdown::{image_refs, leading_image, md_layout, prefix_line, strip_images, wrap_markers};
use crate::editor::{Editor, Kind, Mark};
use crate::platform::{apply_level, build_tray, focus_size, move_floating, place_window, release_appbar, reserve_appbar, set_floating, set_taskbar, set_rect, window_rect};
use crate::settings::{load_settings, notes_dir, save_settings, Settings};
use crate::store::{all_notes, blank_note, list_notes, plan_reorder, save_note, Note};
use crate::theme::*;

fn display_scale(scale: u16) -> u16 {
    scale
}

// ---------------------------------------------------------------- app

#[derive(Clone, Copy, PartialEq, Debug)]
enum NoticeKind {
    Info,
    Success,
    Warning,
    Error,
}

fn notice_kind(message: &str) -> NoticeKind {
    let text = message.to_lowercase();
    let error = text.starts_with("erro")
        || text.contains("falha")
        || text.contains("não foi possível")
        || text.contains("nao foi possivel")
        || text.contains("não consegui")
        || text.contains("nao consegui")
        || text.contains("conflito")
        || text.contains("disponível apenas no windows")
        || text.contains("disponivel apenas no windows");
    if error {
        return NoticeKind::Error;
    }
    let warning = text.contains("crie um pin")
        || text.contains("desbloqueie")
        || text.contains("pin incorreto")
        || text.contains("4 erros")
        || text.contains("proteção por pin chega")
        || text.contains("protecao por pin chega");
    if warning {
        return NoticeKind::Warning;
    }
    let success = text.contains("pin criado")
        || text.contains("pin alterado")
        || text.contains("pin removido")
        || text.contains("nota protegida")
        || text.contains("nota restaurada")
        || text.contains("prompt copiado")
        || text.contains("ordem personalizada")
        || text.contains("salvo")
        || text.contains("cofre bloqueado");
    if success {
        return NoticeKind::Success;
    }
    NoticeKind::Info
}

#[derive(Clone)]
enum AskAction {
    Back,
    Open(String),
    New,
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum PinAction {
    Create,
    Unlock,
    Change,
    Remove,
}

enum GroupAction {
    Pin,
    Unpin,
    Clear,
}

struct App {
    settings: Settings,
    dir: PathBuf,
    notes: Vec<Note>,
    draft: Option<Note>,
    saved: String,
    search: String,
    tab: Option<String>,
    raw_md: bool,
    settings_open: bool,
    confirm_delete: bool,
    notice: Option<(String, Instant)>,
    last_edit: Option<Instant>,
    fade: Tween<f32>,
    level_fade: Tween<f32>,
    list_at: Instant,
    kami: HashMap<(String, u32), egui::TextureHandle>,
    tray: Option<crate::platform::TrayHandle>,
    visible: bool,
    sel: Option<(usize, usize)>,
    focus_search: bool,
    focus_body: bool,
    paste_down: bool,
    images: HashMap<PathBuf, (u64, Option<egui::TextureHandle>)>,
    image_drag: Option<usize>,
    hover: HashMap<String, f32>,
    search_open: bool,
    drag_tab: Option<String>,
    save_ask: Option<AskAction>,
    save_ask_at: Option<Instant>,
    watcher: Option<notify::RecommendedWatcher>,
    watch_rx: std::sync::mpsc::Receiver<()>,
    fs_at: Option<Instant>,
    monitor_count: usize,
    placed: bool,
    level_stack: Vec<(String, bool)>,
    resize_base: Option<(i32, i32, i32, i32)>,
    theme_applied: String,
    scale_applied: u16,
    pin_input: String,
    pin_msg: Option<String>,
    pin_shake: Option<Instant>,
    pin_opened_at: Option<Instant>,
    pin_action: Option<PinAction>,
    vault: Option<[u8; 32]>,
    root_input: String,
    hidden_notes: Vec<Note>,
    reminders_open: bool,
    remind_anchor: egui::Pos2,
    remind_year: i32,
    remind_month: u8,
    remind_day: u8,
    remind_hour: u8,
    remind_minute: u8,
    reminders_due: Vec<Note>,
    reminder_poll: Instant,
    bubble: bool,
    bubble_prev: Option<(String, bool)>,
    bubble_since: Instant,
    bubble_pos: egui::Pos2,
    bubble_px: i32,
    bubble_vel: egui::Vec2,
    bubble_drag: Option<egui::Vec2>,
    bubble_samples: Vec<(Instant, egui::Pos2)>,
    bubble_magnet: Option<(egui::Pos2, egui::Pos2, Instant)>,
    bubble_fly: bool,
    bubble_land: Option<Instant>,
    bubble_side: Option<Side>,
    bubble_monitor: Option<usize>,
    bubble_anim: Instant,
    bubble_wake: Option<Instant>,
    bubble_custom: bool,
    bubble_menu: bool,
    bubble_menu_left: bool,
    bubble_menu_rect: Option<egui::Rect>,
    bubble_menu_origin: Option<egui::Pos2>,
    bubble_menu_at: Instant,
    start_bubble: bool,
    closing: Option<Instant>,
    ed: Option<Editor>,
    tabs_scroll: f32,
    group_open: bool,
    group_anchor: egui::Pos2,
    group_highlight: usize,
    group_width: f32,
    group_rect: egui::Rect,
    viewer: Option<Viewer>,
    viewer_rect: Option<egui::Rect>,
    note_drag: Option<String>,
    note_drag_pos: egui::Pos2,
    note_drag_size: egui::Vec2,
    note_drop: Option<usize>,
    settings_stamp: u64,
    settings_poll: Instant,
    autosave_default: bool,
    welcome_at: Option<Instant>,
    flash_at: Option<Instant>,
    bubble_wait: Option<(Instant, bool)>,
    bubble_in: Option<Instant>,
    frame_size: (i32, i32),
    pending_protect: Option<String>,
    protected_preview: Option<(String, String, String)>,
    android_pull: Option<egui::Pos2>,
    bubble_press: Option<(Instant, egui::Pos2)>,
    color_open: bool,
    color_anchor: Option<egui::Pos2>,
    toolbar_open: bool,
    toolbar_epoch: u32,
}

#[derive(Clone)]
struct Viewer {
    src: String,
    alt: String,
    path: PathBuf,
    opened: Instant,
}

const BUBBLE_SIZE: i32 = 96;
const BUBBLE_MARGIN: i32 = 6;

fn monitor_of(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
    crate::platform::monitors().into_iter().find(|(left, top, width, height)| {
        x >= *left && y >= *top && x < left + width && y < top + height
    })
}
fn bubble_default(monitor: usize, size: i32) -> (i32, i32) {
    let list = crate::platform::monitors();
    let (left, top, width, height) = list
        .get(monitor)
        .or_else(|| list.first())
        .copied()
        .unwrap_or((0, 0, 1920, 1080));
    (
        left + width - size - BUBBLE_MARGIN,
        (top + 185).clamp(top, top + height - size - 1),
    )
}

fn bubble_area(pos: egui::Pos2) -> (i32, i32, i32, i32) {
    monitor_of(pos.x as i32, pos.y as i32)
        .or_else(|| monitor_of(pos.x as i32 + BUBBLE_SIZE / 2, pos.y as i32 + BUBBLE_SIZE / 2))
        .unwrap_or((0, 0, 1920, 1080))
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

fn bubble_target(pos: egui::Pos2, size: i32) -> (i32, i32, Side) {
    let (left, top, width, height) = bubble_area(pos);
    let clamp_y = |value: i32| value.min(top + height - size - BUBBLE_MARGIN).max(top + BUBBLE_MARGIN);
    let clamp_x = |value: i32| value.min(left + width - size - BUBBLE_MARGIN).max(left + BUBBLE_MARGIN);
    let x = pos.x.round() as i32;
    let y = pos.y.round() as i32;
    let edges = [
        ((x - left).abs(), (left + BUBBLE_MARGIN, clamp_y(y)), Side::Left),
        (
            (left + width - (x + size)).abs(),
            (left + width - size - BUBBLE_MARGIN, clamp_y(y)),
            Side::Right,
        ),
        ((y - top).abs(), (clamp_x(x), top + BUBBLE_MARGIN), Side::Top),
        (
            (top + height - (y + size)).abs(),
            (clamp_x(x), top + height - size - BUBBLE_MARGIN),
            Side::Bottom,
        ),
    ];
    edges
        .into_iter()
        .min_by_key(|(distance, _, _)| *distance)
        .map(|(_, value, side)| (value.0, value.1, side))
        .unwrap_or((x, y, Side::Right))
}

fn color_swatches(ui: &mut egui::Ui, selected: &mut String) -> bool {
    let mut picked = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = fs(5.0);
        ui.spacing_mut().item_spacing.y = fs(4.0);
        for (id, color) in colors() {
            let chosen = *selected == id;
            let hit = if cfg!(target_os = "android") {
                fs(44.0)
            } else {
                fs(13.0)
            };
            let dot = if cfg!(target_os = "android") {
                fs(12.0)
            } else {
                fs(6.0)
            };
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(hit, hit), egui::Sense::click());
            ui.painter().circle_filled(rect.center(), dot, color);
            if chosen {
                ui.painter()
                    .circle_stroke(rect.center(), dot + fs(1.5), (1.4_f32, ink()));
            }
            if response.on_hover_text(id).clicked() {
                *selected = id.into();
                picked = true;
            }
        }
    });
    picked
}

fn arg_value(flag: &str) -> Option<String> {
    let mut args = std::env::args().skip_while(|arg| arg != flag);
    args.next()?;
    args.next()
}

impl App {
    fn new() -> Self {
        let mut settings = load_settings();
        if let Some(level) = arg_value("--level") {
            settings.docked = level == "docked";
            settings.level = level;
        }
        let start_bubble = std::env::args().any(|arg| arg == "--bubble");
        set_theme(&settings.theme);
        set_scale(display_scale(settings.font_scale));
        let dir = notes_dir(&settings);
        let autosave_default = settings.autosave;
        let _ = fs::create_dir_all(&dir);
        let notes = list_notes(&dir);

        let (watch_tx, watch_rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(
            move |result: Result<notify::Event, notify::Error>| {
                if result.is_ok() {
                    let _ = watch_tx.send(());
                }
            },
        )
        .ok();
        if let Some(watcher_ref) = watcher.as_mut() {
            let _ = watcher_ref.watch(&dir, notify::RecursiveMode::NonRecursive);
        }

        Self {
            settings,
            dir,
            notes,
            draft: None,
            saved: String::new(),
            search: String::new(),
            tab: None,
            raw_md: false,
            settings_open: false,
            confirm_delete: false,
            notice: None,
            last_edit: None,
            fade: Tween::new(1.0, 1.0).duration(0.01).build(),
            level_fade: Tween::new(1.0, 1.0).duration(0.01).build(),
            list_at: Instant::now(),
            kami: HashMap::new(),
            tray: None,
            visible: true,
            sel: None,
            focus_search: false,
            focus_body: false,
            paste_down: false,
            images: HashMap::new(),
            image_drag: None,
            hover: HashMap::new(),
            search_open: false,
            drag_tab: None,
            save_ask: None,
            save_ask_at: None,
            watcher,
            watch_rx,
            fs_at: None,
            monitor_count: crate::platform::monitors().len(),
            placed: false,
            level_stack: Vec::new(),
            resize_base: None,
            theme_applied: String::new(),
            scale_applied: 0,
            pin_input: String::new(),
            pin_msg: None,
            pin_shake: None,
            pin_opened_at: None,
            pin_action: None,
            vault: None,
            root_input: String::new(),
            hidden_notes: Vec::new(),
            reminders_open: false,
            remind_anchor: egui::Pos2::ZERO,
            remind_year: 2026,
            remind_month: 1,
            remind_day: 1,
            remind_hour: 9,
            remind_minute: 0,
            reminders_due: Vec::new(),
            reminder_poll: Instant::now(),
            bubble: false,
            bubble_prev: None,
            bubble_since: Instant::now(),
            bubble_pos: egui::Pos2::ZERO,
            bubble_px: BUBBLE_SIZE,
            bubble_vel: egui::Vec2::ZERO,
            bubble_drag: None,
            bubble_samples: Vec::new(),
            bubble_magnet: None,
            bubble_fly: false,
            bubble_land: None,
            bubble_side: None,
            bubble_monitor: None,
            bubble_anim: Instant::now(),
            bubble_wake: None,
            bubble_custom: false,
            bubble_menu: false,
            bubble_menu_left: false,
            bubble_menu_rect: None,
            bubble_menu_origin: None,
            bubble_menu_at: Instant::now(),
            start_bubble,
            closing: None,
            ed: None,
            tabs_scroll: 0.0,
            group_open: false,
            group_anchor: egui::Pos2::ZERO,
            group_highlight: 0,
            group_width: 0.0,
            group_rect: egui::Rect::NOTHING,
            viewer: None,
            viewer_rect: None,
            note_drag: None,
            note_drag_pos: egui::Pos2::ZERO,
            note_drag_size: egui::Vec2::ZERO,
            note_drop: None,
            settings_stamp: fs::metadata(crate::settings::config_file())
                .ok()
                .map(|meta| crate::store::mtime_ms(&meta))
                .unwrap_or(0),
            settings_poll: Instant::now(),
            autosave_default,
            welcome_at: Some(Instant::now()),
            flash_at: None,
            bubble_wait: None,
            bubble_in: None,
            frame_size: (0, 0),
            pending_protect: None,
            protected_preview: None,
            android_pull: None,
            bubble_press: None,
            color_open: false,
            color_anchor: None,
            toolbar_open: !cfg!(target_os = "android"),
            toolbar_epoch: 0,
        }
    }

    fn delete_note(&mut self, id: &str) {
        if let Some(note) = self.notes.iter().find(|note| note.id == id) {
            let _ = fs::remove_file(&note.path);
        }
        if self.draft.as_ref().map(|draft| draft.id.as_str()) == Some(id) {
            self.draft = None;
            self.saved.clear();
        }
        self.refresh();
    }

    fn toggle_pin(&mut self, id: &str) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == id) {
            note.pinned = !note.pinned;
            if let Some(frontmatter_draft) = self.draft.as_mut() {
                if frontmatter_draft.id == id {
                    frontmatter_draft.pinned = note.pinned;
                }
            }
            let _ = save_note(note);
            self.refresh();
        }
    }

    fn set_color(&mut self, id: &str, color: &str) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == id) {
            note.color = color.to_string();
            if let Some(draft) = self.draft.as_mut() {
                if draft.id == id {
                    draft.color = color.to_string();
                }
            }
            let _ = save_note(note);
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        self.notes = list_notes(&self.dir);
    }

    fn due_reminders(&mut self) {
        let now = time::OffsetDateTime::now_utc();
        let due: Vec<Note> = self
            .notes
            .iter()
            .filter(|note| {
                !note.remind_at.is_empty()
                    && time::OffsetDateTime::parse(
                        &note.remind_at,
                        &time::format_description::well_known::Rfc3339,
                    )
                    .map(|when| when <= now)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if due.is_empty() {
            return;
        }
        for mut note in due {
            note.remind_at.clear();
            if save_note(&mut note).is_ok() {
                self.notes.retain(|n| n.id != note.id);
                self.notes.push(note.clone());
                if self.draft.as_ref().map(|draft| draft.id == note.id).unwrap_or(false) {
                    if let Some(draft) = self.draft.as_mut() {
                        draft.remind_at.clear();
                    }
                }
                self.reminders_due.push(note);
            }
        }
    }

    fn select(&mut self, id: &str) {
        if self.draft.as_ref().map(|draft| draft.id.as_str()) == Some(id) {
            return;
        }
        if self.draft.is_some() && self.dirty() {
            self.save_ask = Some(AskAction::Open(id.to_string()));
            return;
        }
        self.flush();
        if let Some(note) = self.notes.iter().find(|note| note.id == id) {
            self.saved = fingerprint(note);
            self.draft = Some(note.clone());
            self.load_editor();
            self.confirm_delete = false;
            self.raw_md = false;
            self.viewer = None;
            self.fade = Tween::new(0.0, 1.0)
                .duration(self.motion_secs())
                .easing(Easing::EaseOutCubic)
                .build();
        }
    }

    fn toggle_visibility(&mut self, ctx: &egui::Context) {
        if self.bubble {
            self.exit_bubble(ctx);
            return;
        }
        if self.visible {
            if self.settings.minimize_mode == "bubble" {
                self.enter_bubble(ctx);
            } else {
                self.visible = false;
                crate::platform::hide_window();
            }
        } else {
            self.visible = true;
            crate::platform::show_window();
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn minimize(&mut self, ctx: &egui::Context) {
        self.flush();
        #[cfg(target_os = "android")]
        {
            crate::platform::minimize_to_bubble();
            return;
        }
        if self.settings.minimize_mode == "bubble" {
            self.enter_bubble(ctx);
        } else {
            self.visible = false;
            crate::platform::hide_window();
        }
    }

    fn enter_bubble(&mut self, ctx: &egui::Context) {
        if self.bubble || self.bubble_wait.is_some() {
            return;
        }
        if self.settings.reduce_motion || self.settings.motion == "off" {
            self.enter_bubble_now(ctx);
            crate::platform::set_alpha(255);
            return;
        }
        self.bubble_wait = Some((Instant::now(), true));
        self.bubble_in = None;
        ctx.request_repaint();
    }

    fn enter_bubble_now(&mut self, ctx: &egui::Context) {
        if self.bubble {
            return;
        }
        self.flush();
        log::info!("bolha: entrando em modo bolha");
        self.bubble_prev = Some((self.settings.level.clone(), self.settings.docked));
        self.bubble = true;
        self.bubble_since = Instant::now();
        self.bubble_anim = Instant::now();
        self.bubble_wake = None;
        self.bubble_land = None;
        self.bubble_vel = egui::Vec2::ZERO;
        self.bubble_fly = false;
        self.bubble_magnet = None;
        self.bubble_drag = None;
        self.visible = true;
        self.confirm_delete = false;
        self.settings_open = false;
        self.welcome_at = None;
        self.bubble_menu = false;

        let stored = match (self.settings.bubble_x, self.settings.bubble_y) {
            (Some(x), Some(y)) if monitor_of(x, y).is_some() => Some((x, y)),
            _ => None,
        };
        let size_px = (BUBBLE_SIZE as f32 * ctx.pixels_per_point()).round() as i32;
        let current_monitor = window_rect()
            .and_then(|(x, y, w, h)| monitor_of(x + w / 2, y + h / 2))
            .map(|(left, top, width, height)| {
                crate::platform::monitors()
                    .iter()
                    .position(|m| *m == (left, top, width, height))
                    .unwrap_or(self.settings.monitor)
            })
            .unwrap_or(self.settings.monitor);
        self.bubble_monitor = Some(current_monitor);
        let base = if self.settings.bubble_custom {
            stored.unwrap_or_else(|| bubble_default(current_monitor, size_px))
        } else {
            bubble_default(current_monitor, size_px)
        };
        let target = bubble_target(egui::pos2(base.0 as f32, base.1 as f32), size_px);
        self.bubble_side = Some(target.2);
        self.bubble_pos = egui::pos2(target.0 as f32, target.1 as f32);
        self.bubble_px = size_px;
        if let Some((left, top, width, height)) =
            monitor_of(target.0 + size_px / 2, target.1 + size_px / 2)
        {
            self.bubble_monitor = crate::platform::monitors()
                .iter()
                .position(|m| *m == (left, top, width, height));
        }
        self.bubble_custom = self.settings.bubble_custom;
        crate::platform::set_alpha(255);
        crate::platform::enter_bubble(Some(target.0), Some(target.1), size_px);
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        set_rect(target.0, target.1, size_px, size_px);
        self.settings.bubble_x = Some(target.0);
        self.settings.bubble_y = Some(target.1);
        save_settings(&self.settings);
    }

    fn exit_bubble(&mut self, ctx: &egui::Context) {
        if !self.bubble || self.bubble_wait.is_some() {
            return;
        }
        if self.settings.reduce_motion || self.settings.motion == "off" {
            self.exit_bubble_now(ctx);
            crate::platform::set_alpha(255);
            return;
        }
        self.bubble_wait = Some((Instant::now(), false));
        self.bubble_in = None;
        ctx.request_repaint();
    }

    fn exit_bubble_now(&mut self, ctx: &egui::Context) {
        if !self.bubble {
            return;
        }
        log::info!("bolha: restaurando janela");
        crate::platform::hide_window();
        self.bubble = false;
        // no Linux a bolha sempre volta para o rail docked: restaurar um nível
        // anterior (ex.: max) criava uma janela maximizada por um frame
        #[cfg(not(windows))]
        let (level, docked) = {
            let _ = self.bubble_prev.take();
            ("docked".to_string(), true)
        };
        #[cfg(windows)]
        let (level, docked) = self
            .bubble_prev
            .take()
            .unwrap_or_else(|| ("docked".to_string(), true));
        self.settings.bubble_x = Some(self.bubble_pos.x.round() as i32);
        self.settings.bubble_y = Some(self.bubble_pos.y.round() as i32);
        self.settings.bubble_custom = self.bubble_custom;
        if let Some(monitor) = self.bubble_monitor {
            self.settings.monitor = monitor;
        }
        save_settings(&self.settings);
        self.bubble_drag = None;
        self.bubble_fly = false;
        self.bubble_magnet = None;
        crate::platform::leave_bubble();
        self.settings.level = level.clone();
        self.settings.docked = if level == "docked" { docked } else { false };
        save_settings(&self.settings);
        let monitor = self.settings.monitor;
        if level == "docked" && !docked {
            set_floating(true);
            #[cfg(windows)]
            {
                let (left, top, width, height) = crate::platform::monitors()
                    .get(monitor)
                    .copied()
                    .unwrap_or((0, 0, 1920, 1080));
                set_rect(left + width - 360, top, 360, height);
            }
            // no Linux a janela flutuante precisa ser recriada (o hide destruiu)
            #[cfg(not(windows))]
            apply_level("float", monitor);
        } else {
            apply_level(&level, monitor);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            320.0, 400.0,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
            10000.0, 10000.0,
        )));
        crate::platform::borderless();
        if level == "docked" && !docked {
            set_floating(true);
        }
        self.sync_taskbar(ctx);
        crate::platform::set_alpha(0);
        self.bubble_in = Some(Instant::now());
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn request_back(&mut self, ctx: &egui::Context) {
        let had_layer = self.raw_md
            || self.pin_action.is_some()
            || self.pending_protect.is_some()
            || self.vault.is_some()
            || self.draft.is_some()
            || self.ed.is_some();
        self.raw_md = false;
        self.pin_action = None;
        self.pending_protect = None;
        self.vault = None;
        if self.settings.level != "docked" {
            let docked = self.settings.docked;
            self.flush();
            self.apply_state(ctx, "docked", docked);
            self.level_stack.clear();
            return;
        }
        if self.dirty() {
            self.save_ask = Some(AskAction::Back);
            return;
        }
        self.draft = None;
        self.ed = None;
        self.saved.clear();
        #[cfg(target_os = "android")]
        if !had_layer {
            self.minimize(ctx);
        }
    }

    fn run_ask(&mut self, action: AskAction) {
        match action {
            AskAction::Back => {
                self.draft = None;
                self.ed = None;
                self.saved.clear();
            }
            AskAction::Open(id) => self.select(&id),
            AskAction::New => {
                self.draft = None;
                self.ed = None;
                self.saved.clear();
                self.create();
            }
            AskAction::Quit => std::process::exit(0),
        }
    }

    fn apply_level_constraints(&self, ctx: &egui::Context, level: &str) {
        match level {
            "focus" => {
                let (width, _) = focus_size(self.settings.monitor);
                ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                    width as f32,
                    400.0,
                )));
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
                    width as f32,
                    10000.0,
                )));
            }
            "max" => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                    320.0, 480.0,
                )));
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
                    10000.0, 10000.0,
                )));
            }
            _ => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                    360.0, 480.0,
                )));
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
                    360.0, 10000.0,
                )));
            }
        }
    }

    fn sync_taskbar(&self, _ctx: &egui::Context) {
        let show = !(self.settings.docked && self.settings.level == "docked");
        set_taskbar(show);
    }

    fn push_level(&mut self) {
        if self.settings.level != "docked" {
            return;
        }
        let current = (self.settings.level.clone(), self.settings.docked);
        if self.level_stack.last() != Some(&current) {
            self.level_stack.push(current);
            if self.level_stack.len() > 16 {
                self.level_stack.remove(0);
            }
        }
    }

    fn fade_level(&mut self) {
        self.level_fade = Tween::new(0.0, 1.0)
            .duration(self.motion_secs())
            .easing(Easing::EaseOutCubic)
            .build();
    }

    fn apply_state(&mut self, ctx: &egui::Context, level: &str, docked: bool) {
        self.fade_level();
        self.settings.level = level.to_string();
        self.settings.docked = level == "docked" && docked;
        save_settings(&self.settings);
        if level == "docked" && !docked {
            #[cfg(not(windows))]
            apply_level("float", self.settings.monitor);
            release_appbar();
            set_floating(true);
            self.sync_taskbar(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                320.0, 400.0,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
                10000.0, 10000.0,
            )));
        } else {
            apply_level(level, self.settings.monitor);
            self.sync_taskbar(ctx);
            self.apply_level_constraints(ctx, level);
        }
    }

    fn set_level(&mut self, ctx: &egui::Context, level: &str) {
        self.flush();
        let docked = level == "docked";
        if self.settings.level != level || self.settings.docked != docked {
            self.push_level();
        }
        self.apply_state(ctx, level, docked);
    }

    fn toggle_dock(&mut self, ctx: &egui::Context) {
        self.flush();
        self.push_level();
        self.settings.docked = !self.settings.docked;
        save_settings(&self.settings);
        if self.settings.docked {
            self.apply_state(ctx, "docked", true);
        } else {
            self.apply_state(ctx, "docked", false);
        }
    }

    fn restore_prev(&mut self, ctx: &egui::Context) {
        let Some((level, docked)) = self.level_stack.pop() else {
            self.apply_state(ctx, "docked", true);
            return;
        };
        self.apply_state(ctx, &level, docked);
    }

    fn motion_secs(&self) -> f32 {
        if self.settings.reduce_motion {
            return 0.01;
        }
        match self.settings.motion.as_str() {
            "off" => 0.01,
            "fast" => 0.12,
            "smooth" => 0.32,
            "slow" => 0.45,
            _ => 0.22,
        }
    }

    /// Textura do Kami reduzida com Lanczos para o tamanho real em pixels,
    /// cacheada por (pose, px) para não serrilhar em nenhum DPI.
    fn kami_tex(
        &mut self,
        ctx: &egui::Context,
        pose: &str,
        points: f32,
    ) -> Option<egui::TextureHandle> {
        let px = (points * ctx.pixels_per_point()).round().max(1.0) as u32;
        let key = (pose.to_string(), px);
        if let Some(texture) = self.kami.get(&key) {
            return Some(texture.clone());
        }
        let bytes: &[u8] = match pose {
            "rosto" => include_bytes!("../assets/kami/rosto.png"),
            "dormindo" => include_bytes!("../assets/kami-dormindo-limpo.png"),
            "bolha" => include_bytes!("../assets/bolha.png"),
            "acordando" => include_bytes!("../assets/kami/acordando.png"),
            "confuso" => include_bytes!("../assets/kami/confuso.png"),
            "ideia" => include_bytes!("../assets/kami/ideia.png"),
            "descartando" => include_bytes!("../assets/kami/descartando.png"),
            "feliz" => include_bytes!("../assets/kami/feliz.png"),
            "bloqueado" => include_bytes!("../assets/kami/bloqueado.png"),
            "comemorando" => include_bytes!("../assets/kami/comemorando.png"),
            "acenando" => include_bytes!("../assets/kami/acenando.png"),
            _ => return None,
        };
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        let small =
            image::imageops::resize(&image, px, px, image::imageops::FilterType::Lanczos3);
        let pixels = egui::ColorImage::from_rgba_unmultiplied(
            [px as usize, px as usize],
            small.as_raw(),
        );
        let texture = ctx.load_texture(
            format!("kami-{pose}-{px}"),
            pixels,
            egui::TextureOptions::LINEAR,
        );
        self.kami.insert(key, texture.clone());
        Some(texture)
    }

    /// Movimento de cada pose, espelhando os keyframes do CSS original.
    /// Devolve (rotação em radianos, escala, deslocamento vertical em pontos).
    fn kami_motion(&self, pose: &str, time: f32) -> (f32, f32, f32) {
        if self.settings.reduce_motion || self.settings.motion == "off" {
            return (0.0, 1.0, 0.0);
        }
        fn ease(t: f32) -> f32 {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        fn swing(p: f32, low: f32, high: f32) -> f32 {
            if p < 0.5 {
                low + (high - low) * ease(p * 2.0)
            } else {
                high + (low - high) * ease((p - 0.5) * 2.0)
            }
        }
        match pose {
            "confuso" => (
                swing((time / 3.4).fract(), -1.5, 1.5).to_radians(),
                1.0,
                0.0,
            ),
            "bloqueado" => (
                swing((time / 2.6).fract(), -2.5, 2.5).to_radians(),
                1.0,
                0.0,
            ),
            "descartando" | "triste" => {
                let p = (time / 4.0).fract();
                let k = if p < 0.5 { ease(p * 2.0) } else { ease((1.0 - p) * 2.0) };
                (0.0, 1.0, k * 1.5)
            }
            "ideia" => {
                let p = (time / 3.0).fract();
                let k = if p < 0.5 { ease(p * 2.0) } else { ease((1.0 - p) * 2.0) };
                (0.0, 1.0 + 0.05 * k, 0.0)
            }
            "feliz" | "comemorando" | "orgulhoso" => {
                let t = (time / 0.9).clamp(0.0, 1.0);
                let dy = if t < 0.30 {
                    -6.0 * ease(t / 0.30)
                } else if t < 0.55 {
                    -6.0 + 6.0 * ease((t - 0.30) / 0.25)
                } else if t < 0.75 {
                    -3.0 * ease((t - 0.55) / 0.20)
                } else {
                    -3.0 + 3.0 * ease((t - 0.75) / 0.25)
                };
                (0.0, 1.0, dy)
            }
            _ => (0.0, 1.0, 0.0),
        }
    }

    /// Desenha o Kami com o movimento da pose, sem deslocar o layout.
    fn kami_paint(&mut self, ui: &mut egui::Ui, pose: &str, points: f32, time: f32) {
        let (angle, scale, dy) = self.kami_motion(pose, time);
        let Some(texture) = self.kami_tex(ui.ctx(), pose, points) else {
            return;
        };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(points, points),
            egui::Sense::hover(),
        );
        if angle.abs() > 0.0001 || (scale - 1.0).abs() > 0.0001 || dy.abs() > 0.01 {
            ui.ctx().request_repaint();
        }
        if angle.abs() < 0.0001 && (scale - 1.0).abs() < 0.0001 && dy.abs() < 0.01 {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            return;
        }
        let half = points * scale * 0.5;
        let center = rect.center() + egui::vec2(0.0, dy);
        let (sin, cos) = angle.sin_cos();
        let corners = [
            (-half, -half),
            (half, -half),
            (half, half),
            (-half, half),
        ];
        let uvs = [
            egui::pos2(0.0, 0.0),
            egui::pos2(1.0, 0.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(0.0, 1.0),
        ];
        let mut mesh = egui::Mesh::with_texture(texture.id());
        for (index, (x, y)) in corners.iter().enumerate() {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: center + egui::vec2(x * cos - y * sin, x * sin + y * cos),
                uv: uvs[index],
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
    }

    fn closing_screen(&mut self, ctx: &egui::Context) {
        let Some(start) = self.closing else {
            return;
        };
        let fast = self.settings.reduce_motion || self.settings.motion == "off";
        let dur = if fast { 0.06 } else { 0.45 };
        let elapsed = start.elapsed().as_secs_f32();
        if elapsed >= dur {
            std::process::exit(0);
        }
        ctx.request_repaint();
        let k = (elapsed / dur).clamp(0.0, 1.0);
        let window_alpha = if k < 0.78 {
            255
        } else {
            (255.0 * (1.0 - (k - 0.78) / 0.22)) as u8
        };
        crate::platform::set_alpha(window_alpha);

        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("closing"),
        ));
        let dim = (k * 3.0).min(1.0);
        painter.rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(
                base().r(),
                base().g(),
                base().b(),
                (235.0 * dim) as u8,
            ),
        );

        let size = fs(120.0).min(screen.height() * 0.6);
        let bob = (elapsed * 16.0).sin() * fs(3.0);
        let center = screen.center() + egui::vec2(0.0, -fs(6.0) + bob);
        if let Some(tex) = self.kami_tex(ctx, "acenando", size) {
            let rect = egui::Rect::from_center_size(center, egui::vec2(size, size));
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        painter.text(
            center + egui::vec2(0.0, size * 0.58),
            egui::Align2::CENTER_CENTER,
            "até logo",
            FontId::proportional(fs(12.5)),
            subtext(),
        );
    }

    fn autosave_on(&self) -> bool {
        self.draft
            .as_ref()
            .map(|note| !note.path.as_os_str().is_empty())
            .unwrap_or(false)
            && self
                .draft
                .as_ref()
                .and_then(|note| note.autosave)
                .unwrap_or(self.settings.autosave)
    }

    fn dirty(&self) -> bool {
        self.draft
            .as_ref()
            .map(|note| fingerprint(note) != self.saved)
            .unwrap_or(false)
    }

    fn capture_into(&mut self, draft: &mut Note, ed: &mut Editor) {
        let media = self.media_dir();
        if let Err(error) = fs::create_dir_all(&media) {
            self.notice = Some((format!("captura: {error}"), Instant::now()));
            return;
        }
        match crate::platform::capture_active() {
            Ok(shot) => {
                let file = format!("captura-{}.png", uuid::Uuid::now_v7());
                let path = media.join(&file);
                if let Err(error) = image::save_buffer(
                    &path,
                    &shot.pixels,
                    shot.width,
                    shot.height,
                    image::ColorType::Rgba8,
                ) {
                    self.notice = Some((format!("captura: {error}"), Instant::now()));
                    return;
                }
                let alt = if shot.title.trim().is_empty() {
                    format!("captura {}", &file[..12.min(file.len())])
                } else {
                    format!("capturado de: {}", shot.title.trim())
                };
                ed.insert_image(&format!("../media/{file}"), &alt);
                draft.body = ed.markdown();
                self.last_edit = Some(Instant::now());
                let label = if shot.title.trim().is_empty() {
                    "Captura adicionada".to_string()
                } else {
                    format!("Captura de {}", cut(&shot.title, 40))
                };
                self.notice = Some((label, Instant::now()));
            }
            Err(error) => {
                self.notice = Some((format!("captura: {error}"), Instant::now()));
            }
        }
    }

    fn media_dir(&self) -> PathBuf {
        self.dir.parent().unwrap_or(Path::new(".")).join("media")
    }

    fn store_image(&mut self, bytes: &[u8], ext: &str) -> Result<String, String> {
        let media = self.media_dir();
        fs::create_dir_all(&media).map_err(|error| error.to_string())?;
        let file = format!("colado-{}.{}", uuid::Uuid::now_v7(), ext);
        let path = media.join(&file);
        fs::write(&path, bytes).map_err(|error| error.to_string())?;
        self.images.remove(&path);
        Ok(format!("../media/{file}"))
    }

    fn append_image(&mut self, note: &mut Note, src: &str, alt: &str) {
        let alt = alt.replace(['[', ']'], "").trim().to_string();
        let alt = if alt.is_empty() { "imagem".to_string() } else { alt };
        let marker = format!("![{alt}]({src})");
        let chars = note.body.chars().count();
        let at = self.sel.map(|(_, end)| end).unwrap_or(chars).min(chars);
        let byte = note
            .body
            .char_indices()
            .nth(at)
            .map(|(index, _)| index)
            .unwrap_or(note.body.len());
        let before = note.body[..byte].trim_end().to_string();
        let after = note.body[byte..].trim_start().to_string();
        let mut body = before;
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(&marker);
        if !after.is_empty() {
            body.push_str("\n\n");
            body.push_str(&after);
        }
        note.body = body;
        self.sel = None;
        self.last_edit = Some(Instant::now());
    }

    fn add_image_bytes(&mut self, note: &mut Note, bytes: &[u8], name: &str) -> bool {
        if bytes.is_empty() {
            return false;
        }
        let ext = image_ext(bytes, name);
        let alt = Path::new(name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("imagem")
            .to_string();
        match self.store_image(bytes, ext) {
            Ok(src) => {
                self.append_image(note, &src, &alt);
                self.notice = Some(("Imagem adicionada".into(), Instant::now()));
                true
            }
            Err(error) => {
                self.notice = Some((format!("imagem: {error}"), Instant::now()));
                false
            }
        }
    }

    fn add_image_file(&mut self, note: &mut Note, path: &Path) -> bool {
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("imagem");
        if !looks_like_image(&bytes, name) {
            return false;
        }
        self.add_image_bytes(note, &bytes, name)
    }

    fn paste_image(&mut self, note: &mut Note, ed: &mut Editor, announce: bool) -> bool {
        let Some(image) = crate::platform::clipboard_image() else {
            if announce {
                self.notice = Some((
                    "Nenhuma imagem na área de transferência".into(),
                    Instant::now(),
                ));
            }
            return false;
        };
        let media = self.media_dir();
        if let Err(error) = fs::create_dir_all(&media) {
            self.notice = Some((format!("imagem: {error}"), Instant::now()));
            return false;
        }
        let file = format!("colado-{}.png", uuid::Uuid::now_v7());
        let path = media.join(&file);
        if let Err(error) = image::save_buffer(
            &path,
            &image.rgba,
            image.width,
            image.height,
            image::ColorType::Rgba8,
        ) {
            self.notice = Some((format!("imagem: {error}"), Instant::now()));
            return false;
        }
        ed.insert_image(&format!("../media/{file}"), &file);
        note.body = ed.markdown();
        self.last_edit = Some(Instant::now());
        self.notice = Some(("Imagem colada".into(), Instant::now()));
        true
    }

    fn texture_for(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        let mtime = fs::metadata(path)
            .ok()
            .map(|meta| crate::store::mtime_ms(&meta))
            .unwrap_or(0);
        if let Some((cached, texture)) = self.images.get(path) {
            if *cached == mtime {
                return texture.clone();
            }
        }
        let loaded = image::open(path).ok().and_then(|image| {
            let rgba = image.to_rgba8();
            let (width, height) = rgba.dimensions();
            if width == 0 || height == 0 {
                return None;
            }
            let pixels =
                egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
            Some(ctx.load_texture(
                path.to_string_lossy(),
                pixels,
                egui::TextureOptions::LINEAR,
            ))
        });
        self.images.insert(path.to_path_buf(), (mtime, loaded.clone()));
        loaded
    }

    fn image_gallery(&mut self, ui: &mut egui::Ui, note: &mut Note) {
        let refs = image_refs(&note.body);
        if refs.is_empty() {
            self.image_drag = None;
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("imagens · {}", refs.len()))
                    .size(fs(10.5))
                    .color(overlay()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("arraste para mover")
                        .size(fs(9.5))
                        .color(overlay()),
                );
            });
        });
        let mut remove: Option<(usize, usize)> = None;
        let mut rects: Vec<egui::Rect> = Vec::new();
        let mut textures: Vec<Option<egui::TextureHandle>> = Vec::new();
        let avail = (ui.available_width() - 6.0).max(80.0);
        for (index, (alt, src, start, end)) in refs.iter().enumerate() {
            let path = resolve_image(&note.path, src);
            let texture = path
                .as_deref()
                .filter(|path| path.exists())
                .and_then(|path| self.texture_for(ui.ctx(), path));
            let mut image_rect = egui::Rect::NOTHING;
            let frame = egui::Frame::new()
                .fill(mantle())
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if self.image_drag == Some(index) {
                        mauve().linear_multiply(0.8)
                    } else {
                        surface0().linear_multiply(0.7)
                    },
                ))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(6, 6));
            ui.allocate_ui_with_layout(
                egui::vec2(avail, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    frame.show(ui, |ui| {
                        ui.set_width((avail - 12.0).max(60.0));
                        if let Some(texture) = &texture {
                            let natural = texture.size_vec2();
                            let scale = (avail - fs(12.0)) / natural.x.max(1.0);
                            let scale = scale.min(fs(320.0) / natural.y.max(1.0)).min(1.0);
                            let response = ui.add(
                                egui::Image::new(texture)
                                    .fit_to_exact_size(natural * scale)
                                    .corner_radius(CornerRadius::same(5))
                                    .sense(egui::Sense::hover()),
                            );
                            image_rect = response.rect;
                        } else {
                            let response = ui.add_sized(
                                egui::vec2(avail - fs(12.0), fs(72.0)),
                                egui::Label::new(
                                    RichText::new(format!(
                                        "imagem não encontrada · {}",
                                        cut(src, 56)
                                    ))
                                    .size(fs(10.0))
                                    .color(red()),
                                )
                                .sense(egui::Sense::hover()),
                            );
                            image_rect = response.rect;
                        }
                        ui.horizontal(|ui| {
                            let name = if alt.trim().is_empty() { "imagem" } else { &alt };
                            ui.label(
                                RichText::new(cut(name, 36))
                                    .size(fs(10.0))
                                    .color(subtext()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("remover")
                                                    .size(fs(9.5))
                                                    .color(overlay()),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        remove = Some((*start, *end));
                                    }
                                },
                            );
                        });
                    });
                },
            );
            if image_rect.is_positive() {
                rects.push(image_rect);
                textures.push(texture);
                let id = egui::Id::new(("img", note.id.clone(), index, *start));
                let hit = ui.interact(image_rect, id, egui::Sense::click_and_drag());
                if hit.drag_started() {
                    self.image_drag = Some(index);
                }
                if hit.hovered() && self.image_drag.is_none() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
            } else {
                rects.push(egui::Rect::NOTHING);
                textures.push(texture);
            }
            ui.add_space(fs(6.0));
        }

        if let Some(from) = self.image_drag {
            let pointer = ui.input(|input| input.pointer.interact_pos());
            if let Some(point) = pointer {
                let target = rects
                    .iter()
                    .position(|rect| point.y < rect.center().y)
                    .unwrap_or(rects.len());
                let line_y = if target < rects.len() {
                    rects[target].top() - fs(3.0)
                } else {
                    rects.last().map(|rect| rect.bottom() + fs(3.0)).unwrap_or(point.y)
                };
                let left = rects.first().map(|rect| rect.left()).unwrap_or(point.x);
                let right = rects.first().map(|rect| rect.right()).unwrap_or(point.x + fs(120.0));
                ui.painter().line_segment(
                    [egui::pos2(left, line_y), egui::pos2(right, line_y)],
                    egui::Stroke::new(2.0, mauve()),
                );
                if let Some(Some(texture)) = textures.get(from) {
                    let size = egui::vec2(fs(140.0), fs(90.0));
                    let rect = egui::Rect::from_min_size(
                        point + egui::vec2(fs(12.0), fs(10.0)),
                        size,
                    );
                    ui.painter().rect_filled(
                        rect.expand(fs(2.0)),
                        CornerRadius::same(6),
                        Color32::from_black_alpha(70),
                    );
                    ui.painter().image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::from_white_alpha(190),
                    );
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                ui.ctx().request_repaint();
            }
            if ui.input(|input| input.pointer.any_released()) {
                if let Some(point) = pointer {
                    let slot = rects
                        .iter()
                        .position(|rect| point.y < rect.center().y)
                        .unwrap_or(rects.len());
                    let to = if slot > from {
                        slot.saturating_sub(1)
                    } else {
                        slot
                    }
                    .min(refs.len().saturating_sub(1));
                    if to != from {
                        note.body = move_image(&note.body, from, to);
                        self.last_edit = Some(Instant::now());
                    }
                }
                self.image_drag = None;
            }
        }

        if let Some((start, end)) = remove {
            note.body.replace_range(start..end, "");
            let body = note.body.replace("\n\n\n", "\n\n");
            note.body = body.trim_end().to_string();
            self.last_edit = Some(Instant::now());
            self.image_drag = None;
        }
    }

    fn open_reminder(&mut self, note: &Note, ui: &egui::Ui) {
        if self.reminders_open {
            self.reminders_open = false;
            return;
        }
        let (year, month, day, hour, minute) = remind_view(&note.remind_at).unwrap_or_else(|| {
            let when = local_now() + time::Duration::hours(1);
            (
                when.year(),
                when.month() as u8,
                when.day(),
                when.hour(),
                0,
            )
        });
        self.remind_year = year;
        self.remind_month = month;
        self.remind_day = day;
        self.remind_hour = hour;
        self.remind_minute = minute;
        self.remind_anchor = ui
            .input(|input| input.pointer.hover_pos())
            .unwrap_or_else(|| ui.max_rect().center());
        self.reminders_open = true;
    }

    fn reminder_popup(&mut self, ui: &egui::Ui, note: &mut Note) {
        let screen = ui.ctx().content_rect();
        let width = fs(252.0);
        let low = screen.left() + fs(8.0);
        let high = (screen.right() - width - fs(8.0)).max(low);
        let x = (self.remind_anchor.x - width * 0.5).clamp(low, high);
        let y = (self.remind_anchor.y + fs(18.0))
            .min(screen.bottom() - fs(306.0))
            .max(screen.top() + fs(8.0));
        let mut changed = false;
        let mut close = false;
        let mut clear = false;

        egui::Area::new(egui::Id::new("remind-pop"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(crust())
                    .stroke(egui::Stroke::new(1.0, surface1()))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(10))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 20,
                        spread: 0,
                        color: Color32::from_black_alpha(96),
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - fs(20.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Lembrete")
                                    .size(fs(12.0))
                                    .font(bold(12.0))
                                    .color(ink()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("×")
                                                    .size(fs(14.0))
                                                    .color(overlay()),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(fs(4.0));

                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("‹").size(fs(15.0)).color(subtext()),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                if self.remind_month == 1 {
                                    self.remind_month = 12;
                                    self.remind_year -= 1;
                                } else {
                                    self.remind_month -= 1;
                                }
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {}",
                                            month_name(self.remind_month),
                                            self.remind_year
                                        ))
                                        .size(fs(11.5))
                                        .color(subtext1()),
                                    );
                                },
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("›")
                                                    .size(fs(15.0))
                                                    .color(subtext()),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        if self.remind_month == 12 {
                                            self.remind_month = 1;
                                            self.remind_year += 1;
                                        } else {
                                            self.remind_month += 1;
                                        }
                                    }
                                },
                            );
                        });

                        let cell = (width - fs(20.0)) / 7.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            for name in ["S", "T", "Q", "Q", "S", "S", "D"] {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(cell, fs(18.0)),
                                    egui::Sense::hover(),
                                );
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    name,
                                    FontId::proportional(fs(9.5)),
                                    overlay(),
                                );
                            }
                        });

                        let first = weekday_first(self.remind_year, self.remind_month) as usize;
                        let total = days_in_month(self.remind_year, self.remind_month) as usize;
                        let mut day = 1usize;
                        for week in 0..6 {
                            if day > total {
                                break;
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                for col in 0..7 {
                                    if (week == 0 && col < first) || day > total {
                                        ui.add_space(cell);
                                        continue;
                                    }
                                    let selected = day == self.remind_day as usize;
                                    let text = RichText::new(day.to_string())
                                        .size(fs(11.0))
                                        .color(if selected { crust() } else { subtext1() });
                                    let button = egui::Button::new(text)
                                        .min_size(egui::vec2(cell, fs(24.0)))
                                        .fill(if selected {
                                            mauve()
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(CornerRadius::same(6));
                                    if ui.add(button).clicked() {
                                        self.remind_day = day as u8;
                                        changed = true;
                                    }
                                    day += 1;
                                }
                            });
                        }

                        ui.add_space(fs(4.0));
                        ui.separator();
                        ui.add_space(fs(2.0));

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("hora")
                                    .size(fs(10.0))
                                    .color(overlay()),
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("−").size(fs(13.0)).color(subtext()),
                                    )
                                    .min_size(egui::vec2(fs(20.0), fs(20.0)))
                                    .fill(surface0().linear_multiply(0.7)),
                                )
                                .clicked()
                            {
                                self.remind_hour = (self.remind_hour + 23) % 24;
                                changed = true;
                            }
                            ui.label(
                                RichText::new(format!("{:02}", self.remind_hour))
                                    .size(fs(12.0))
                                    .color(ink()),
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+").size(fs(13.0)).color(subtext()),
                                    )
                                    .min_size(egui::vec2(fs(20.0), fs(20.0)))
                                    .fill(surface0().linear_multiply(0.7)),
                                )
                                .clicked()
                            {
                                self.remind_hour = (self.remind_hour + 1) % 24;
                                changed = true;
                            }
                            ui.label(RichText::new(":").size(fs(12.0)).color(overlay()));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("−").size(fs(13.0)).color(subtext()),
                                    )
                                    .min_size(egui::vec2(fs(20.0), fs(20.0)))
                                    .fill(surface0().linear_multiply(0.7)),
                                )
                                .clicked()
                            {
                                self.remind_minute =
                                    (self.remind_minute + 55) % 60;
                                changed = true;
                            }
                            ui.label(
                                RichText::new(format!("{:02}", self.remind_minute))
                                    .size(fs(12.0))
                                    .color(ink()),
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+").size(fs(13.0)).color(subtext()),
                                    )
                                    .min_size(egui::vec2(fs(20.0), fs(20.0)))
                                    .fill(surface0().linear_multiply(0.7)),
                                )
                                .clicked()
                            {
                                self.remind_minute = (self.remind_minute + 5) % 60;
                                changed = true;
                            }
                        });

                        ui.add_space(fs(2.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = fs(4.0);
                            if pill_button(ui, "Em 1 hora", false) {
                                let when = local_now() + time::Duration::hours(1);
                                self.remind_year = when.year();
                                self.remind_month = when.month() as u8;
                                self.remind_day = when.day();
                                self.remind_hour = when.hour();
                                self.remind_minute = 0;
                                changed = true;
                            }
                            if pill_button(ui, "Amanhã 9h", false) {
                                let when = local_now() + time::Duration::days(1);
                                self.remind_year = when.year();
                                self.remind_month = when.month() as u8;
                                self.remind_day = when.day();
                                self.remind_hour = 9;
                                self.remind_minute = 0;
                                changed = true;
                            }
                        });

                        ui.add_space(fs(4.0));
                        ui.horizontal(|ui| {
                            if !note.remind_at.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("remover")
                                                .size(fs(10.5))
                                                .color(red()),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                            {
                                clear = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if pill_button(ui, "Pronto", true) {
                                        close = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if changed {
            note.remind_at = remind_iso(
                self.remind_year,
                self.remind_month,
                self.remind_day,
                self.remind_hour,
                self.remind_minute,
            );
            self.last_edit = Some(Instant::now());
        }
        if clear {
            note.remind_at.clear();
            self.last_edit = Some(Instant::now());
            close = true;
        }
        if close {
            self.reminders_open = false;
        }
        ui.ctx().request_repaint();
    }

    fn apply_group(&mut self, group: &str) {
        let name = group.trim().to_string();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.group == name {
            return;
        }
        draft.group = name;
        self.last_edit = Some(Instant::now());
    }

    fn load_editor(&mut self) {
        let caret = self.ed.as_ref().map(Editor::caret);
        let mut ed = self
            .draft
            .as_ref()
            .map(|draft| Editor::new(&draft.body));
        if let (Some(editor), Some((block, offset))) = (ed.as_mut(), caret) {
            editor.set_caret(block, offset);
        }
        if let (Some(draft), Some(editor)) = (self.draft.as_mut(), ed.as_mut()) {
            draft.body = editor.markdown();
            self.saved = fingerprint(draft);
        }
        self.ed = ed;
    }

    fn sync_editor(&mut self) {
        if let (Some(draft), Some(ed)) = (self.draft.as_mut(), self.ed.as_ref()) {
            draft.body = ed.markdown();
        }
    }

    fn save_draft(&mut self) {
        self.sync_editor();
        let new = self
            .draft
            .as_ref()
            .map(|draft| draft.path.as_os_str().is_empty())
            .unwrap_or(false);
        if !self.dirty() && !new {
            return;
        }
        let Some(mut draft) = self.draft.clone() else {
            return;
        };
        let result = if new {
            crate::store::save_new(&self.dir, &mut draft)
        } else {
            save_note(&mut draft)
        };
        match result {
            Ok(()) => {
                self.saved = fingerprint(&draft);
                self.draft = Some(draft);
                self.refresh();
            }
            Err(error) => {
                self.notice = Some((error, Instant::now()));
            }
        }
    }

    fn flush(&mut self) {
        if self.dirty() && self.autosave_on() {
            self.save_draft();
        }
    }

    fn create(&mut self) {
        if self.draft.is_some() && self.dirty() {
            self.save_ask = Some(AskAction::New);
            return;
        }
        self.flush();
        let group = self.tab.clone().unwrap_or_default();
        let order = self
            .notes
            .iter()
            .filter(|note| note.group == group)
            .map(|note| note.order)
            .fold(0.0_f64, f64::max)
            + 10.0;
        let note = blank_note(&group, order);
        self.saved = fingerprint(&note);
        self.draft = Some(note);
        self.load_editor();
        self.raw_md = false;
        self.fade = Tween::new(0.0, 1.0)
            .duration(self.motion_secs())
            .easing(Easing::EaseOutCubic)
            .build();
    }


    fn format_selection(&mut self, before: &str, after: &str) {
        let sel = self.sel.unwrap_or((0, 0));
        if let Some(draft) = self.draft.as_mut() {
            let range = smart_range(&draft.body, sel);
            if range.0 == range.1 {
                return;
            }
            draft.body = wrap_markers(&draft.body, range, before, after);
            self.last_edit = Some(Instant::now());
        }
    }


    fn prefix_selection(&mut self, mark: &str) {
        let sel = self.sel.unwrap_or((0, 0));
        if let Some(draft) = self.draft.as_mut() {
            draft.body = prefix_line(&draft.body, sel, mark);
            self.last_edit = Some(Instant::now());
        }
    }

    fn delete_draft(&mut self) {
        if let Some(draft) = self.draft.take() {
            if !draft.path.as_os_str().is_empty() {
                let _ = fs::remove_file(&draft.path);
            }
        }
        self.confirm_delete = false;
        self.refresh();
        self.saved.clear();
    }

    fn groups(&self) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        for note in &self.notes {
            let group = note.group.trim();
            if !group.is_empty() && !list.iter().any(|item| item == group) {
                list.push(group.to_string());
            }
        }
        let order = &self.settings.group_order;
        let pinned = &self.settings.pinned_groups;
        list.sort_by(|a, b| {
            let pa = pinned.iter().position(|item| item == a);
            let pb = pinned.iter().position(|item| item == b);
            match (pa, pb) {
                (Some(x), Some(y)) => return x.cmp(&y),
                (Some(_), None) => return std::cmp::Ordering::Less,
                (None, Some(_)) => return std::cmp::Ordering::Greater,
                (None, None) => {}
            }
            let ia = order.iter().position(|item| item == a);
            let ib = order.iter().position(|item| item == b);
            match (ia, ib) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.to_lowercase().cmp(&b.to_lowercase()),
            }
        });
        list
    }

    fn filtered(&self) -> Vec<Note> {
        let needle = self.search.trim().to_lowercase();
        let mut list: Vec<Note> = self
            .notes
            .iter()
            .filter(|note| {
                self.tab
                    .as_ref()
                    .map(|tab| &note.group == tab)
                    .unwrap_or(true)
            })
            .filter(|note| {
                needle.is_empty()
                    || note.title.to_lowercase().contains(&needle)
                    || note.body.to_lowercase().contains(&needle)
                    || note.group.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
        let sort = self.settings.sort.as_str();
        list.sort_by(|a, b| {
            b.pinned.cmp(&a.pinned).then_with(|| match sort {
                "new" => b.mtime.cmp(&a.mtime),
                "old" => a.mtime.cmp(&b.mtime),
                _ => a.order.total_cmp(&b.order).then(b.mtime.cmp(&a.mtime)),
            })
        });
        list
    }

}

fn bubble_menu_width(ctx: &egui::Context) -> f32 {
    let font = FontId::proportional(fs(11.5));
    let mut widest = 0.0_f32;
    for label in [
        "Restaurar",
        "Resetar posição",
        "Bloquear posição",
        "Desbloquear posição",
    ] {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(label.to_string(), font.clone(), ink())
        });
        widest = widest.max(galley.size().x);
    }
    (widest + 8.0 + 6.0 + 12.0).ceil().max(110.0)
}

fn fingerprint(note: &Note) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        note.title, note.body, note.color, note.group, note.remind_at
    )
}

fn pad() -> egui::Margin {
    egui::Margin {
        left: 12,
        right: 12,
        top: 2,
        bottom: 2,
    }
}

fn pad_top() -> egui::Margin {
    egui::Margin {
        left: 12,
        right: 12,
        top: 4,
        bottom: 2,
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut short: String = text.chars().take(max).collect();
        short.push('…');
        short
    }
}

fn plain_line(line: &str) -> String {
    let mut text = line.trim().to_string();
    loop {
        let trimmed = text.trim_start();
        let rest = trimmed
            .strip_prefix("#### ")
            .or_else(|| trimmed.strip_prefix("### "))
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
            .or_else(|| trimmed.strip_prefix("> "))
            .or_else(|| trimmed.strip_prefix("- [ ] "))
            .or_else(|| trimmed.strip_prefix("- [x] "))
            .or_else(|| trimmed.strip_prefix("- "))
            .or_else(|| trimmed.strip_prefix("* "));
        match rest {
            Some(value) => text = value.trim_start().to_string(),
            None => break,
        }
    }
    let text = text
        .replace("**", "")
        .replace("~~", "")
        .replace("<u>", "")
        .replace("</u>", "")
        .replace('`', "")
        .replace('*', "");
    if let Some(dot) = text.find(". ") {
        if dot > 0 && text[..dot].chars().all(|ch| ch.is_ascii_digit()) {
            return text[dot + 2..].trim_start().to_string();
        }
    }
    text
}

fn relative(mtime: u64) -> String {
    if mtime == 0 {
        return String::new();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis() as u64)
        .unwrap_or(0);
    let minutes = now.saturating_sub(mtime) / 60_000;
    if minutes < 1 {
        "agora".into()
    } else if minutes < 60 {
        format!("há {minutes} min")
    } else if minutes < 60 * 24 {
        format!("há {} h", minutes / 60)
    } else if minutes < 60 * 24 * 7 {
        format!("há {} d", minutes / (60 * 24))
    } else {
        let seconds = mtime / 1000;
        let datetime = time::OffsetDateTime::from_unix_timestamp(seconds as i64)
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
        datetime
            .format(&time::format_description::well_known::Rfc3339)
            .map(|value| value.get(..10).unwrap_or_default().to_string())
            .unwrap_or_default()
    }
}

impl App {
    fn logic_impl(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        let android_back = crate::platform::take_back()
            || ctx.input(|i| i.key_pressed(egui::Key::BrowserBack));
        #[cfg(target_os = "android")]
        if android_back {
            if let Some(action) = self.save_ask.take() {
                self.save_ask_at = None;
                if matches!(action, AskAction::Back) {
                    self.draft = None;
                    self.ed = None;
                    self.saved.clear();
                }
            } else if self.pin_action.is_some() {
                self.pin_action = None;
                self.pin_input.clear();
                self.pending_protect = None;
            } else if self.confirm_delete {
                self.confirm_delete = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.reminders_open {
                self.reminders_open = false;
            } else if self.search_open {
                self.search_open = false;
                self.search.clear();
            } else if self.group_open {
                self.group_open = false;
            } else if self.raw_md {
                self.raw_md = false;
            } else {
                self.request_back(ctx);
            }
        }
        match crate::platform::take_request() {
            1 => self.toggle_visibility(ctx),
            3 => {
                if !self.visible {
                    self.visible = true;
                    crate::platform::show_window();
                }
            }
            2 => {
                if self.closing.is_none() {
                    self.flush();
                    if self.dirty() {
                        self.save_draft();
                    }
                    save_settings(&self.settings);
                    if self.bubble || !crate::platform::window_visible() {
                        std::process::exit(0);
                    } else {
                        self.closing = Some(Instant::now());
                        ctx.request_repaint();
                    }
                }
            }
            _ => {}
        }
    }

    #[cfg(target_os = "android")]
    fn android_shell(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let screen = ctx.input(|i| i.viewport_rect());
        let safe = crate::platform::safe_rect(screen, ctx.pixels_per_point());
        static SHELL_LOG: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !SHELL_LOG.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::info!(
                "android_shell: bubble={} screen={screen:?} safe={safe:?} ppp={}",
                self.bubble,
                ctx.pixels_per_point()
            );
        }
        let bg = ctx.layer_painter(egui::LayerId::background());

        if self.bubble {
            root.scope_builder(egui::UiBuilder::new().max_rect(safe), |ui| {
                ui.set_clip_rect(safe);
                self.ui_impl(ui);
            });
            return;
        }

        #[cfg(target_os = "android")]
        let keyboard = crate::platform::ime_inset() > 0
            || ctx.input(|input| match input.viewport().monitor_size {
                Some(size) => size.y - input.viewport_rect().height() > 150.0,
                None => input.viewport_rect().height() < 620.0,
            });
        #[cfg(not(target_os = "android"))]
        let keyboard = false;
        let margin = fs(14.0);
        let mut card = safe.shrink2(egui::vec2(margin, margin));
        if keyboard {
            card.max.y -= fs(12.0);
        }
        let radius = CornerRadius::same(fs(22.0).round().clamp(1.0, 255.0) as u8);
        let glass = Color32::from_rgba_unmultiplied(30, 30, 46, 212);
        bg.rect_filled(
            card.translate(egui::vec2(0.0, fs(4.0))),
            radius,
            Color32::from_black_alpha(45),
        );
        bg.rect_filled(card, radius, glass);
        bg.rect_stroke(
            card,
            radius,
            egui::Stroke::new(1.0, Color32::from_white_alpha(45)),
            egui::StrokeKind::Inside,
        );
        bg.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(card.left() + fs(14.0), card.top() + fs(1.0)),
                egui::pos2(card.right() - fs(14.0), card.top() + fs(1.8)),
            ),
            CornerRadius::same(1),
            Color32::from_white_alpha(30),
        );
        let handle_h = fs(16.0);
        let handle = egui::Rect::from_min_size(card.min, egui::vec2(card.width(), handle_h));
        let response = root.interact(handle, egui::Id::new("android-pull"), egui::Sense::drag());
        if response.drag_started() {
            self.android_pull = response.interact_pointer_pos();
        }
        if response.dragged() {
            if let (Some(origin), Some(pos)) = (self.android_pull, response.interact_pointer_pos())
            {
                if pos.y - origin.y > fs(96.0) {
                    self.android_pull = None;
                    self.minimize(&ctx);
                    return;
                }
            }
        }
        if response.drag_stopped() {
            self.android_pull = None;
        }
        root.painter().rect_filled(
            egui::Rect::from_center_size(
                egui::pos2(card.center().x, card.top() + handle_h * 0.42),
                egui::vec2(fs(32.0), fs(3.0)),
            ),
            CornerRadius::same(2),
            Color32::from_white_alpha(90),
        );

        let inner = card.shrink(fs(6.0));
        let inner = egui::Rect::from_min_max(
            inner.min + egui::vec2(0.0, handle_h),
            inner.max,
        );
        root.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(inner);
            self.ui_impl(ui);
        });
    }

    fn ui_impl(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        ctx.request_repaint_after(Duration::from_millis(400));
        #[cfg(target_os = "android")]
        for event in ctx.input(|input| input.events.clone()) {
            if let egui::Event::Key {
                key,
                pressed: true,
                ..
            } = event
            {
                log::info!("tecla Android: {key:?}");
            }
        }
        if let Some((_, _, w, h)) = window_rect() {
            if (w, h) != self.frame_size {
                self.frame_size = (w, h);
                crate::platform::clip_top();
            }
        }
        if self.reminder_poll.elapsed() >= Duration::from_secs(20) {
            self.reminder_poll = Instant::now();
            self.due_reminders();
        }
        if let Some(at) = self.welcome_at {
            if at.elapsed() > Duration::from_millis(1700) {
                self.welcome_at = None;
            } else {
                ctx.request_repaint();
            }
        }
        if let Some(at) = self.flash_at {
            if at.elapsed() > Duration::from_millis(1100) {
                self.flash_at = None;
            } else {
                ctx.request_repaint();
            }
        }
        if self.tray.is_none() {
            self.tray = build_tray(self.settings.minimize_mode == "bubble");
        }
        if self.settings_poll.elapsed() > Duration::from_millis(600) {
            self.settings_poll = Instant::now();
            let stamp = fs::metadata(crate::settings::config_file())
                .ok()
                .map(|meta| crate::store::mtime_ms(&meta))
                .unwrap_or(0);
            if stamp != self.settings_stamp {
                self.settings_stamp = stamp;
                let disk = load_settings();
                if disk.minimize_mode != self.settings.minimize_mode {
                    self.settings.minimize_mode = disk.minimize_mode;
                    self.tray = None;
                }
                self.settings.bubble_locked = disk.bubble_locked;
                self.settings.hotkey = disk.hotkey;
            }
        }
        if !self.placed {
            self.placed = true;
            let level = self.settings.level.clone();
            apply_level(&level, self.settings.monitor);
            crate::platform::borderless();
            self.sync_taskbar(ctx);
            if !cfg!(windows) {
                crate::platform::set_autostart(self.settings.autostart);
            }
            self.apply_level_constraints(ctx, &level);
            if self.start_bubble {
                self.start_bubble = false;
                self.enter_bubble(ctx);
            } else {
                let retry = level.clone();
                let monitor = self.settings.monitor;
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(450));
                    apply_level(&retry, monitor);
                });
            }
        }
        if self.theme_applied != self.settings.theme {
            self.theme_applied = self.settings.theme.clone();
            set_theme(&self.theme_applied);
            apply_visuals(ctx);
        }
        if self.scale_applied != self.settings.font_scale {
            self.scale_applied = self.settings.font_scale;
            let scale = display_scale(self.scale_applied);
            set_scale(scale);
            apply_style(ctx, scale);
        }
        if self.closing.is_some() {
            self.closing_screen(ctx);
            return;
        }
        if let Some((start, to_bubble)) = self.bubble_wait {
            let fade = 0.10;
            let t = start.elapsed().as_secs_f32();
            if t < fade {
                crate::platform::set_alpha((255.0 * (1.0 - t / fade)) as u8);
                ctx.request_repaint();
            } else {
                self.bubble_wait = None;
                if to_bubble {
                    self.enter_bubble_now(ctx);
                    self.bubble_in = Some(Instant::now());
                } else {
                    self.exit_bubble_now(ctx);
                }
                ctx.request_repaint();
            }
        }
        if let Some(start) = self.bubble_in {
            let k = (start.elapsed().as_secs_f32() / 0.12).min(1.0);
            crate::platform::set_alpha((255.0 * k) as u8);
            if k >= 1.0 {
                self.bubble_in = None;
            } else {
                ctx.request_repaint();
            }
        }
        if self.bubble {
            if ctx.input(|input| input.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.exit_bubble(ctx);
            } else {
                if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                    // consome para o handler global não trocar de nível junto
                    ctx.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                    });
                    // só fecha o menu; sem menu, Esc não faz nada na bolha
                    if self.bubble_menu {
                        self.close_bubble_menu(ctx);
                    }
                }
                self.bubble_screen(root);
                return;
            }
        }
        let dt = ctx.input(|input| input.stable_dt).min(0.05);
        self.fade.update(dt);
        if !self.fade.is_complete() {
            ctx.request_repaint();
        }
        self.level_fade.update(dt);
        if !self.level_fade.is_complete() {
            ctx.request_repaint();
        }

        let command = ctx.input(|input| input.modifiers.command);
        let alt = ctx.input(|input| input.modifiers.alt);
        if self.viewer.is_some() {
            let esc = ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
            });
            let clicked = ctx.input(|input| input.pointer.any_click());
            let inside = ctx
                .input(|input| input.pointer.interact_pos())
                .zip(self.viewer_rect)
                .map(|(pos, rect)| rect.contains(pos))
                .unwrap_or(false);
            if esc || (clicked && !inside) {
                self.viewer = None;
            }
        }
        if command && !alt && ctx.input(|input| input.key_pressed(egui::Key::N)) {
            self.create();
        }
        if command && ctx.input(|input| input.key_pressed(egui::Key::S)) {
            self.save_draft();
        }
        if command && self.draft.is_some() && !alt && self.ed.is_some() && self.raw_md {
            let shift = ctx.input(|input| input.modifiers.shift);
            if !shift {
                if ctx.input(|input| input.key_pressed(egui::Key::B)) {
                    self.format_selection("**", "**");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::I)) {
                    self.format_selection("*", "*");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::U)) {
                    self.format_selection("<u>", "</u>");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::E)) {
                    self.format_selection("`", "`");
                }
            } else {
                if ctx.input(|input| input.key_pressed(egui::Key::X)) {
                    self.format_selection("~~", "~~");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::Num8)) {
                    self.prefix_selection("- ");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::Num7)) {
                    self.prefix_selection("1. ");
                }
                if ctx.input(|input| input.key_pressed(egui::Key::Num9)) {
                    self.prefix_selection("- [ ] ");
                }
            }
        }
        if command && ctx.input(|input| input.key_pressed(egui::Key::F)) {
            self.search_open = true;
            self.focus_search = true;
        }
        if !self.bubble && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            if self.pin_action.is_some() {
                self.pin_action = None;
                self.pin_input.clear();
                self.pending_protect = None;
            } else if self.save_ask.is_some() {
                self.save_ask = None;
            } else if self.reminders_open {
                self.reminders_open = false;
            } else if self.confirm_delete {
                self.confirm_delete = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.search_open {
                self.search_open = false;
                self.search.clear();
            } else if self.group_open {
                self.group_open = false;
            } else if self.raw_md {
                self.raw_md = false;
            } else if self.draft.is_some() {
                self.request_back(ctx);
            } else if self.settings.level != "docked" || !self.settings.docked {
                self.restore_prev(ctx);
            }
        }

        if ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.dirty() && self.draft.is_some() {
                self.save_ask = Some(AskAction::Quit);
            } else {
                std::process::exit(0);
            }
        }

        while self.watch_rx.try_recv().is_ok() {
            self.fs_at = Some(Instant::now());
        }
        if let Some(when) = self.fs_at {
            if when.elapsed() > Duration::from_millis(250) {
                self.fs_at = None;
                let editing = ctx.memory(|memory| {
                    memory.has_focus(egui::Id::new("rich-editor"))
                });
                if !self.dirty() && !editing {
                    let previous = self.draft.as_ref().map(|draft| draft.id.clone());
                    self.refresh();
                    if let Some(id) = previous {
                        if let Some(note) = self.notes.iter().find(|note| note.id == id) {
                            if Some(fingerprint(note)) != self.draft.as_ref().map(fingerprint) {
                                self.saved = fingerprint(note);
                                self.draft = Some(note.clone());
                                self.load_editor();
                            }
                        }
                    }
                }
            }
        }

        if self.dirty()
            && self.autosave_on()
            && self
                .last_edit
                .map(|when| when.elapsed() > Duration::from_millis(700))
                .unwrap_or(false)
        {
            self.save_draft();
            self.last_edit = None;
        }

        let wide = ctx
            .input(|input| input.viewport().inner_rect.map(|rect| rect.width()))
            .unwrap_or(360.0)
            > 700.0;
        if self.settings_open {
            self.settings_screen(root);
        } else if self.settings.level == "max" {
            self.max_screen(root);
        } else if self.settings.level == "focus" || wide {
            self.focus_screen(root);
        } else if self.draft.is_some() {
            egui::Panel::bottom("note-status")
                .frame(egui::Frame::new().fill(mantle()).inner_margin(pad()))
                .show(root, |ui| self.note_status_bar(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
                .show(root, |ui| self.editor(ui));
        } else {
            self.rail(root);
        }
        if !self.settings_open && self.pin_action.is_none() && self.vault.is_some() {
            self.vault = None;
        }
        self.pin_dialog(ctx);

        if self.confirm_delete {
            egui::Window::new("Excluir nota?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let now = ui.input(|input| input.time) as f32;
                    ui.vertical_centered(|ui| {
                        self.kami_paint(ui, "descartando", fs(34.0), now);
                    });
                    ui.label("O arquivo .md será apagado do disco.");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if dialog_button(
                            ui,
                            "Excluir",
                            red(),
                            mix(red(), mantle(), 0.15),
                            fs(24.0),
                            fs(12.0),
                        ) {
                            self.delete_draft();
                        }
                        if dialog_button(
                            ui,
                            "Cancelar",
                            subtext1(),
                            mix(surface0(), mantle(), 0.7),
                            fs(24.0),
                            fs(12.0),
                        ) {
                            self.confirm_delete = false;
                        }
                    });
                });
        }

        if let Some(action) = self.save_ask.clone() {
            let mut decision = 0u8;
            let started = *self.save_ask_at.get_or_insert_with(Instant::now);
            let appear = (started.elapsed().as_secs_f32() / 0.14).min(1.0);
            let screen = ctx.content_rect();
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("ask-dim"),
            ))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(
                crust().r(),
                crust().g(),
                crust().b(),
                178,
            ));
            egui::Area::new(egui::Id::new("ask-kami"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_opacity(appear);
                    let pad = fs(16.0);
                    let card_w = (screen.width() - fs(32.0)).max(fs(240.0));
                    let content_w = card_w - pad * 2.0;
                    egui::Frame::new()
                        .fill(mantle())
                        .stroke(egui::Stroke::new(1.0, surface1().linear_multiply(0.7)))
                        .corner_radius(CornerRadius::same(12))
                        .shadow(egui::Shadow {
                            offset: [0, 8],
                            blur: 24,
                            spread: 0,
                            color: Color32::from_black_alpha(120),
                        })
                        .inner_margin(egui::Margin::same(pad.round() as i8))
                        .show(ui, |ui| {
                            let now = ui.input(|input| input.time) as f32;
                            ui.set_width(content_w);
                            ui.vertical_centered(|ui| {
                                self.kami_paint(ui, "confuso", fs(72.0), now);
                                ui.add_space(fs(8.0));
                                ui.label(
                                    RichText::new("Salvar nota?")
                                        .size(fs(14.0))
                                        .font(bold(14.0))
                                        .color(ink()),
                                );
                                ui.add_space(fs(8.0));
                                ui.label(
                                    RichText::new("As alterações desta nota ainda não foram salvas.")
                                        .size(fs(12.0))
                                        .color(subtext()),
                                );
                            });
                            ui.add_space(fs(12.0));
                            let mobile = cfg!(target_os = "android");
                            let font = if mobile { fs(14.0) } else { fs(12.0) };
                            let height = if mobile { fs(48.0) } else { fs(24.0) }.round();
                            let gap = if mobile { fs(10.0) } else { fs(8.0) };
                            let w_cancel = dialog_button_width(ui, "Cancelar", font);
                            let w_discard = dialog_button_width(ui, "Descartar", font);
                            let w_save = dialog_button_width(ui, "Salvar", font);
                            let total = w_cancel + w_discard + w_save + gap * 2.0;
                            let (row, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width().max(total), height),
                                egui::Sense::hover(),
                            );
                            let mut x = row.left() + ((row.width() - total) * 0.5).max(0.0);
                            let top = row.top();
                            if dialog_button_at(
                                ui,
                                egui::Rect::from_min_size(
                                    egui::pos2(x, top),
                                    egui::vec2(w_cancel, height),
                                ),
                                "ask-cancel",
                                "Cancelar",
                                subtext1(),
                                mix(surface0(), mantle(), 0.7),
                                font,
                            ) {
                                decision = 3;
                            }
                            x += w_cancel + gap;
                            if dialog_button_at(
                                ui,
                                egui::Rect::from_min_size(
                                    egui::pos2(x, top),
                                    egui::vec2(w_discard, height),
                                ),
                                "ask-discard",
                                "Descartar",
                                red(),
                                mix(red(), mantle(), 0.15),
                                font,
                            ) {
                                decision = 2;
                            }
                            x += w_discard + gap;
                            if dialog_button_at(
                                ui,
                                egui::Rect::from_min_size(
                                    egui::pos2(x, top),
                                    egui::vec2(w_save, height),
                                ),
                                "ask-save",
                                "Salvar",
                                mauve(),
                                mix(mauve(), mantle(), 0.2),
                                font,
                            ) {
                                decision = 1;
                            }
                        });
                });
            if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                decision = 3;
            }
            if appear < 1.0 {
                ctx.request_repaint();
            }
            match decision {
                1 => {
                    self.save_ask = None;
                    self.save_ask_at = None;
                    self.save_draft();
                    self.run_ask(action);
                }
                2 => {
                    self.save_ask = None;
                    self.save_ask_at = None;
                    self.draft = None;
                    self.ed = None;
                    self.saved.clear();
                    self.refresh();
                    self.run_ask(action);
                }
                3 => {
                    self.save_ask = None;
                    self.save_ask_at = None;
                }
                _ => {}
            }
        }

        if !self.settings.docked {
            let screen = ctx.content_rect();
            let e = 6.0;
            if let Some(pos) = ctx.input(|input| input.pointer.hover_pos()) {
                let right = pos.x >= screen.right() - e;
                let bottom = pos.y >= screen.bottom() - e;
                let corner = pos.x >= screen.right() - 14.0 && pos.y >= screen.bottom() - 14.0;
                let direction = if corner {
                    Some(egui::viewport::ResizeDirection::SouthEast)
                } else if right {
                    Some(egui::viewport::ResizeDirection::East)
                } else if bottom {
                    Some(egui::viewport::ResizeDirection::South)
                } else {
                    None
                };
                if let Some(direction) = direction {
                    ctx.set_cursor_icon(if corner {
                        egui::CursorIcon::ResizeNwSe
                    } else if right {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::ResizeVertical
                    });
                    if ctx.input(|input| input.pointer.primary_pressed()) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                    }
                }
            }
        }

        if let Some(at) = self.welcome_at {
            let elapsed = at.elapsed().as_secs_f32();
            let alpha = ((elapsed / 0.25).min(1.0) * ((1.7 - elapsed) / 0.35).clamp(0.0, 1.0))
                .max(0.0);
            if alpha > 0.01 {
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("welcome-dim"),
                ))
                .rect_filled(
                    ctx.content_rect(),
                    0.0,
                    Color32::from_black_alpha((alpha * 110.0) as u8),
                );
                let since = self
                    .welcome_at
                    .map(|at| at.elapsed().as_secs_f32())
                    .unwrap_or(0.0);
                egui::Area::new(egui::Id::new("welcome-kami"))
                    .order(egui::Order::Tooltip)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, -14.0])
                    .show(ctx, |ui| {
                        ui.set_opacity(alpha);
                        ui.vertical_centered(|ui| {
                            self.kami_paint(ui, "comemorando", fs(120.0), since);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Bem-vindo ao HashiMemo")
                                    .size(fs(13.0))
                                    .color(ink()),
                            );
                        });
                    });
            }
        }

        if let Some(at) = self.flash_at {
            let elapsed = at.elapsed().as_secs_f32();
            let alpha = ((elapsed / 0.15).min(1.0) * ((1.1 - elapsed) / 0.3).clamp(0.0, 1.0))
                .max(0.0);
            if alpha > 0.01 {
                egui::Area::new(egui::Id::new("pin-flash"))
                    .order(egui::Order::Tooltip)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, -8.0])
                    .show(ctx, |ui| {
                        ui.set_opacity(alpha);
                        self.kami_paint(ui, "feliz", fs(92.0), elapsed);
                    });
            }
        }

        let level_alpha = if cfg!(target_os = "android") {
            1.0
        } else {
            self.level_fade.value().clamp(0.0, 1.0)
        };
        if level_alpha < 0.999 {
            let alpha = ((1.0 - level_alpha) * 255.0) as u8;
            let color = Color32::from_rgba_unmultiplied(
                base().r(),
                base().g(),
                base().b(),
                alpha,
            );
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("level-fade"),
            ));
            painter.rect_filled(ctx.content_rect(), 0.0, color);
        }

        if self.viewer.is_some() {
            self.viewer_overlay(ctx);
        }

        self.protected_preview_window(ctx);

        if let Some((message, when)) = self.notice.clone() {
            let kind = notice_kind(&message);
            let total = match kind {
                NoticeKind::Error => 7.0,
                NoticeKind::Warning => 6.0,
                _ => 3.5,
            };
            if when.elapsed().as_secs_f32() > total {
                self.notice = None;
            } else {
                let elapsed = when.elapsed().as_secs_f32();
                let enter = (elapsed / 0.18).clamp(0.0, 1.0);
                let leave = ((total - elapsed) / 0.35).clamp(0.0, 1.0);
                let alpha = enter.min(leave);
                let lift = (1.0 - enter) * 14.0;
                let (fill, border, text) = match kind {
                    NoticeKind::Error => (
                        red().linear_multiply(0.10),
                        red().linear_multiply(0.40),
                        red(),
                    ),
                    NoticeKind::Warning => (
                        yellow().linear_multiply(0.10),
                        yellow().linear_multiply(0.40),
                        yellow(),
                    ),
                    NoticeKind::Success => (
                        green().linear_multiply(0.10),
                        green().linear_multiply(0.40),
                        green(),
                    ),
                    NoticeKind::Info => (surface0(), surface1(), subtext()),
                };
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -42.0 + lift])
                    .show(ctx, |ui| {
                        ui.set_opacity(alpha);
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0_f32, border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_max_width(
                                    (ctx.content_rect().width() - fs(24.0)).max(fs(120.0)),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(message.clone()).size(fs(12.0)).color(text),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(message);
                            });
                    });
                ctx.request_repaint();
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        #[cfg(target_os = "android")]
        {
            return [0.0, 0.0, 0.0, 0.0];
        }
        if self.bubble {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            base().to_normalized_gamma_f32()
        }
    }

    fn exit_cleanup(&mut self) {
        self.flush();
        save_settings(&self.settings);
        release_appbar();
    }
}

#[cfg(any(windows, target_os = "android"))]
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic_impl(ctx);
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        {
            self.android_shell(root);
        }
        #[cfg(not(target_os = "android"))]
        {
            self.ui_impl(root);
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        App::clear_color(self, visuals)
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.exit_cleanup();
    }
}

impl App {
    fn viewer_overlay(&mut self, ctx: &egui::Context) {
        let Some(viewer) = self.viewer.clone() else {
            return;
        };
        let texture = self.texture_for(ctx, &viewer.path);
        let screen = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("viewer-dim"),
        ))
        .rect_filled(screen, 0.0, Color32::from_black_alpha(217));
        self.viewer_rect = None;
        let mut close = false;
        egui::Area::new(egui::Id::new("viewer"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.left_top())
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                ui.add_space(fs(10.0));
                ui.horizontal(|ui| {
                    ui.add_space(fs(14.0));
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("← voltar").size(fs(12.5)).color(ink()),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                });
                ui.add_space(fs(6.0));
                let room = egui::vec2(
                    (screen.width() - fs(24.0)).max(fs(120.0)),
                    (screen.height() - fs(84.0)).max(fs(100.0)),
                );
                let natural = texture
                    .as_ref()
                    .map(|texture| texture.size_vec2())
                    .unwrap_or(room);
                egui::ScrollArea::both()
                    .id_salt("viewer-scroll")
                    .auto_shrink([false, false])
                    .max_width(screen.width())
                    .max_height(room.y)
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        if let Some(texture) = texture {
                            let pad = ((ui.available_width() - natural.x) / 2.0).max(0.0);
                            ui.horizontal(|ui| {
                                ui.add_space(pad);
                                let response = ui.add(
                                    egui::Image::new(&texture)
                                        .fit_to_exact_size(natural),
                                );
                                self.viewer_rect = Some(response.rect);
                            });
                        } else {
                            ui.label(
                                RichText::new("imagem não encontrada")
                                    .size(fs(13.0))
                                    .color(red()),
                            );
                        }
                    });
                let caption = if viewer.alt.trim().is_empty() {
                    viewer.src.clone()
                } else {
                    viewer.alt.clone()
                };
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(caption)
                            .size(fs(10.5))
                            .color(overlay()),
                    );
                });
            });
        if close {
            self.viewer = None;
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let level = self.settings.docked;
        let count = self.filtered().len();
        ui.horizontal(|ui| {
            let line = ui.text_style_height(&egui::TextStyle::Body);
            let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, line), egui::Sense::hover());
            ui.painter().circle_filled(
                dot.center(),
                3.0,
                if level { green() } else { yellow() },
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if level { "docked" } else { "flutuante" })
                    .size(fs(11.0))
                    .color(subtext()),
            );
            ui.label(RichText::new("·").size(fs(11.0)).color(overlay()));
            ui.label(
                RichText::new(format!("{count} notas"))
                    .size(fs(11.0))
                    .color(overlay()),
            );
            if !self.reminders_due.is_empty() {
                let titles: Vec<String> = self
                    .reminders_due
                    .iter()
                    .map(|note| {
                        if note.title.is_empty() {
                            "Lembrete".into()
                        } else {
                            note.title.clone()
                        }
                    })
                    .collect();
                let id = self.reminders_due[0].id.clone();
                if ui
                    .label(
                        RichText::new(format!("lembrete · {}", titles.join(" · ")))
                            .size(fs(11.0))
                            .color(yellow()),
                    )
                    .on_hover_text("Abrir nota com lembrete")
                    .clicked()
                {
                    self.reminders_due.clear();
                    self.select(&id);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.monitor_count > 1 {
                    let next = (self.settings.monitor + 1) % self.monitor_count;
                    if icon_button(
                        ui,
                        Icon::Monitors,
                        false,
                        &format!("Mover para Tela {}", next + 1),
                    ) {
                        self.settings.monitor = next;
                        save_settings(&self.settings);
                        if self.settings.docked {
                            apply_level(&self.settings.level, next);
                        } else {
                            move_floating(next);
                        }
                        self.sync_taskbar(ui.ctx());
                        self.apply_level_constraints(ui.ctx(), &self.settings.level);
                    }
                }
                let sort = self.settings.sort.clone();
                let (icon, tip) = match sort.as_str() {
                    "old" => (Icon::SortDown, "antigas no topo"),
                    "custom" => (Icon::SortCustom, "ordem personalizada"),
                    _ => (Icon::SortUp, "recentes no topo"),
                };
                if icon_button(ui, icon, false, tip) {
                    self.settings.sort = match sort.as_str() {
                        "new" => "old".into(),
                        "old" => "custom".into(),
                        _ => "new".into(),
                    };
                    save_settings(&self.settings);
                }
            });
        });
    }

    fn note_status_bar(&mut self, ui: &mut egui::Ui) {
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let mut on = draft.autosave.unwrap_or(self.settings.autosave);
        let mut toggle = false;
        let mut raw = self.raw_md;
        ui.horizontal(|ui| {
            #[cfg(not(target_os = "android"))]
            {
                let short: String = draft.id.chars().take(8).collect();
                ui.label(RichText::new(short).size(fs(9.5)).color(overlay()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let autosave_label = if cfg!(target_os = "android") {
                    if on {
                        "Autosave ligado"
                    } else {
                        "Autosave desligado"
                    }
                } else {
                    "Autosave"
                };
                ui.label(
                    RichText::new(autosave_label).size(fs(9.5)).color(if cfg!(
                        target_os = "android"
                    ) {
                        subtext()
                    } else {
                        overlay()
                    }),
                );
                let hit = if cfg!(target_os = "android") {
                    egui::vec2(fs(44.0), fs(44.0))
                } else {
                    egui::vec2(fs(22.0), fs(11.0))
                };
                let (rect, response) = ui.allocate_exact_size(hit, egui::Sense::click());
                if ui.is_rect_visible(rect) {
                    let track_size = if cfg!(target_os = "android") {
                        egui::vec2(fs(30.0), fs(15.0))
                    } else {
                        rect.size()
                    };
                    let track = egui::Rect::from_center_size(rect.center(), track_size);
                    let fill = if on { mauve().linear_multiply(0.7) } else { surface1() };
                    let radius = if cfg!(target_os = "android") { 8 } else { 6 };
                    ui.painter()
                        .rect_filled(track, CornerRadius::same(radius), fill);
                    let knob_r = if cfg!(target_os = "android") {
                        fs(5.0)
                    } else {
                        fs(4.0)
                    };
                    let knob = if on {
                        track.right() - knob_r - fs(2.0)
                    } else {
                        track.left() + knob_r + fs(2.0)
                    };
                    ui.painter().circle_filled(
                        egui::pos2(knob, track.center().y),
                        knob_r,
                        if on { mauve() } else { overlay() },
                    );
                }
                if response.clicked() {
                    toggle = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if raw { "editor" } else { "md" })
                                .size(fs(10.0))
                                .color(if raw { mauve() } else { overlay() }),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    raw = !raw;
                }
                if self.dirty() {
                    ui.label(RichText::new("•").size(fs(12.0)).color(yellow()));
                }
            });
        });
        if toggle {
            on = !on;
            if let Some(draft) = self.draft.as_mut() {
                draft.autosave = Some(on);
            }
            let new = self
                .draft
                .as_ref()
                .map(|draft| draft.path.as_os_str().is_empty())
                .unwrap_or(false);
            if !new {
                self.save_draft();
            }
        }
        if raw != self.raw_md {
            self.raw_md = raw;
            if !raw {
                if let (Some(draft), Some(ed)) = (self.draft.as_ref(), self.ed.as_mut()) {
                    ed.reset(&draft.body);
                }
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let level = self.settings.level.clone();
        let docked = self.settings.docked;
        if !self.settings.docked || level != "docked" {
            let rect = ui.available_rect_before_wrap();
            let response = ui.interact(rect, egui::Id::new("header-drag"), egui::Sense::drag());
            if response.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
        let mut open_settings = false;
        let mut minimize = false;
        let mut dock_click = false;
        let mut maximize = false;
        let mut focus = false;
        let mut vresize = false;
        let mut create = false;
        let tight = fs(1.0) > 1.0;
        let gap = if tight { fs(1.5) } else { fs(4.0) };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if let Some(face) = self.kami_tex(ui.ctx(), "rosto", fs(30.0)) {
                ui.add(
                    egui::Image::new(&face)
                        .fit_to_exact_size(egui::vec2(fs(30.0), fs(30.0))),
                )
                ;
            }
            let icons = if cfg!(target_os = "android") {
                3
            } else if level == "focus" {
                7
            } else {
                6
            };
            let icon_size = if cfg!(target_os = "android") {
                fs(48.0)
            } else {
                27.0
            };
            let reserve = icons as f32 * icon_size + icons as f32 * gap + gap;
            let available = (ui.available_width() - reserve - fs(8.0)).max(0.0);
            let full_font = fs(15.0);
            let bold_family = egui::FontFamily::Name("bold".into());
            let measure = |size: f32| {
                ui.ctx().fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            "HashiMemo".to_owned(),
                            egui::FontId::new(size, bold_family.clone()),
                            ink(),
                        )
                        .size()
                        .x
                })
            };
            let need = measure(full_font);
            let scale = fs(1.0);
            let (show_title, title_font) = if need <= available {
                (true, full_font)
            } else if scale > 1.15 {
                (false, 12.0)
            } else {
                let fitted = full_font * (available / need.max(1.0));
                if fitted >= 12.0 {
                    (true, fitted)
                } else {
                    (false, 12.0)
                }
            };
            let title_width = if show_title {
                measure(title_font) + fs(2.0)
            } else {
                0.0
            };
            if show_title {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(title_width, fs(24.0)),
                    egui::Sense::hover(),
                );
                ui.painter().text(
                    rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    "HashiMemo",
                    egui::FontId::new(
                        title_font,
                        egui::FontFamily::Name("bold".into()),
                    ),
                    ink(),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(fs(6.0));
                if icon_button(ui, Icon::Gear, self.settings_open, "configurações") {
                    open_settings = true;
                }
                if icon_button(
                    ui,
                    Icon::Chevron,
                    false,
                    if self.settings.minimize_mode == "bubble" {
                        "minimizar na bolinha"
                    } else {
                        "minimizar"
                    },
                ) {
                    minimize = true;
                }
                #[cfg(not(target_os = "android"))]
                if icon_button(ui, Icon::Dock, docked, "encaixar/desencaixar") {
                    dock_click = true;
                }
                #[cfg(not(target_os = "android"))]
                if icon_button(ui, Icon::Square, level == "max", "maximizar") {
                    maximize = true;
                }
                #[cfg(not(target_os = "android"))]
                if icon_button(ui, Icon::Focus, level == "focus", "modo foco") {
                    focus = true;
                }
                #[cfg(not(target_os = "android"))]
                if level == "focus"
                    && icon_button(
                        ui,
                        Icon::VResize,
                        false,
                        "alternar altura (70% / tela cheia)",
                    )
                {
                    vresize = true;
                }
                if icon_button(ui, Icon::Plus, false, "nova nota") {
                    create = true;
                }
            });
        });
        if open_settings {
            self.settings_open = !self.settings_open;
        }
        if minimize {
            self.minimize(ui.ctx());
        }
        if dock_click {
            self.toggle_dock(ui.ctx());
        }
        if maximize {
            if self.settings.level == "max" {
                self.restore_prev(ui.ctx());
            } else {
                self.set_level(ui.ctx(), "max");
            }
        }
        if focus {
            if self.settings.level == "focus" {
                self.restore_prev(ui.ctx());
            } else {
                self.set_level(ui.ctx(), "focus");
            }
        }
        if vresize {
            crate::platform::toggle_focus_height();
        }
        if create {
            self.create();
        }
    }

    fn rail(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        egui::Panel::top("top")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad_top()))
            .show(root, |ui| {
                self.header(ui);
            });

        #[cfg(not(target_os = "android"))]
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad()))
            .show(root, |ui| self.status_bar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
            .show(root, |ui| {
                let out = egui::ScrollArea::horizontal()
                    .id_salt("tabs")
                    .auto_shrink([false, true])
                    .horizontal_scroll_offset(self.tabs_scroll)
                    .scroll_source(egui::scroll_area::ScrollSource {
                        scroll_bar: false,
                        drag: egui::scroll_area::DragScroll::Always,
                        mouse_wheel: false,
                    })
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| self.tabs(ui));
                self.tabs_scroll = out.state.offset().x;
                let band = egui::Rect::from_min_size(
                    out.inner_rect.min,
                    egui::vec2(out.inner_rect.width(), fs(34.0)),
                );
                let pointer = ui.ctx().input(|input| input.pointer.hover_pos());
                if pointer.map(|pos| band.contains(pos)).unwrap_or(false) {
                    let delta = ui.ctx().input(|input| input.smooth_scroll_delta);
                    let step = if delta.y.abs() > 0.5 { delta.y } else { delta.x };
                    if step.abs() > 0.5 {
                        let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
                        self.tabs_scroll = (self.tabs_scroll - step).clamp(0.0, max);
                        ui.ctx().request_repaint();
                    }
                }
                self.list(ui);
            });
    }

    fn drop_tab(&mut self, name: &str, slot: usize) {
        let mut list = self.groups();
        let Some(from) = list.iter().position(|group| group == name) else {
            return;
        };
        let mut to = slot.min(list.len());
        if to > from {
            to -= 1;
        }
        list.remove(from);
        let at = to.min(list.len());
        list.insert(at, name.to_string());
        self.settings.group_order = list;
        save_settings(&self.settings);
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        let names: Vec<String> = std::iter::once("Todos".to_string())
            .chain(self.groups())
            .collect();
        let mut rects: Vec<egui::Rect> = Vec::new();
        let mut group_action: Option<(String, GroupAction)> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for name in &names {
                let is_todos = name == "Todos";
                let pinned = !is_todos
                    && self
                        .settings
                        .pinned_groups
                        .iter()
                        .any(|group| group == name);
                let galley =
                    ui.painter()
                        .layout_no_wrap(name.clone(), FontId::proportional(fs(11.5)), overlay());
                let extra = if pinned { 10.0 } else { 0.0 };
                let size = galley.size() + egui::vec2(18.0 + extra, 8.0);
                let (rect, response) =
                    ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                let selected = if is_todos {
                    self.tab.is_none()
                } else {
                    self.tab.as_deref() == Some(name.as_str())
                };
                let dragging = self.drag_tab.as_deref() == Some(name.as_str());
                if ui.is_rect_visible(rect) {
                    let bg = if selected {
                        mauve().linear_multiply(0.18)
                    } else if response.hovered() {
                        surface0().linear_multiply(0.7)
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
                    let color = if selected {
                        mauve().gamma_multiply(if dragging { 0.35 } else { 1.0 })
                    } else {
                        overlay().gamma_multiply(if dragging { 0.35 } else { 1.0 })
                    };
                    if pinned {
                        ui.painter().circle_filled(
                            rect.left_center() + egui::vec2(9.0, 0.0),
                            1.7,
                            yellow(),
                        );
                    }
                    let galley = ui.painter().layout_no_wrap(
                        name.clone(),
                        FontId::proportional(fs(11.5)),
                        color,
                    );
                    let center = rect.center() + egui::vec2(if pinned { 5.0 } else { 0.0 }, 0.0);
                    ui.painter()
                        .galley(center - galley.size() / 2.0, galley, color);
                }
                if response.drag_started() && !is_todos {
                    self.drag_tab = Some(name.clone());
                }
                if response.clicked() && self.drag_tab.is_none() {
                    self.flush();
                    self.tab = if is_todos {
                        None
                    } else {
                        Some(name.clone())
                    };
                    self.list_at = Instant::now();
                }
                if !is_todos {
                    response.context_menu(|ui| {
                        if ui
                            .button(if pinned {
                                "Desafixar grupo"
                            } else {
                                "Fixar no início"
                            })
                            .clicked()
                        {
                            group_action = Some((
                                name.clone(),
                                if pinned {
                                    GroupAction::Unpin
                                } else {
                                    GroupAction::Pin
                                },
                            ));
                            ui.close();
                        }
                        if ui.button("Limpar grupo").clicked() {
                            group_action = Some((name.clone(), GroupAction::Clear));
                            ui.close();
                        }
                    });
                }
                rects.push(rect);
            }
        });

        if let Some((name, action)) = group_action {
            match action {
                GroupAction::Pin => {
                    if !self.settings.pinned_groups.iter().any(|group| group == &name) {
                        self.settings.pinned_groups.push(name);
                        save_settings(&self.settings);
                    }
                }
                GroupAction::Unpin => {
                    self.settings.pinned_groups.retain(|group| group != &name);
                    save_settings(&self.settings);
                }
                GroupAction::Clear => {
                    let targets: Vec<Note> = self
                        .notes
                        .iter()
                        .filter(|note| note.group == name)
                        .cloned()
                        .collect();
                    for mut note in targets {
                        note.group = String::new();
                        let _ = save_note(&mut note);
                    }
                    if self.tab.as_deref() == Some(name.as_str()) {
                        self.tab = None;
                    }
                    self.refresh();
                }
            }
        }

        let Some(name) = self.drag_tab.clone() else {
            return;
        };
        let pointer = ui.input(|input| input.pointer.interact_pos()).unwrap_or_default();
        let mut slot = 0;
        for rect in rects.iter().skip(1) {
            if pointer.x > rect.center().x {
                slot += 1;
            }
        }
        let y = rects.get(1).map(|rect| rect.center().y).unwrap_or(pointer.y);
        let x = if slot + 1 < rects.len() {
            rects[slot + 1].left() - 3.0
        } else {
            rects.last().map(|rect| rect.right() + 3.0).unwrap_or(pointer.x)
        };
        ui.painter().rect_filled(
            egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(2.0, 16.0)),
            CornerRadius::same(1),
            mauve(),
        );

        let galley =
            ui.painter()
                .layout_no_wrap(name.clone(), FontId::proportional(fs(12.0)), ink());
        let size = galley.size() + egui::vec2(18.0, 8.0);
        let pos = pointer + egui::vec2(12.0, -10.0);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(pos, size),
            CornerRadius::same(10),
            mantle().gamma_multiply(0.9),
        );
        ui.painter()
            .galley(pos + egui::vec2(9.0, 4.0), galley, ink());

        if ui.input(|input| input.pointer.any_released()) {
            self.drop_tab(&name, slot);
            self.drag_tab = None;
        }
    }

    fn focus_screen(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        egui::Panel::top("focus-top")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad_top()))
            .show(root, |ui| {
                self.header(ui);
                egui::ScrollArea::horizontal()
                    .id_salt("tabs-wide")
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| self.tabs(ui));
            });
        egui::Panel::bottom("focus-status")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad()))
            .show(root, |ui| {
                if self.draft.is_some() {
                    self.note_status_bar(ui);
                } else {
                    self.status_bar(ui);
                }
            });
        egui::Panel::left("focus-list")
            .exact_size(360.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
            .show(root, |ui| self.list(ui));
        if self.draft.is_some() {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
                .show(root, |ui| self.editor(ui));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
                .show(root, |ui| {
                    ui.add_space(((ui.available_height() - 92.0) / 2.0).max(0.0));
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Nenhuma nota aberta")
                                .size(fs(14.5))
                                .color(subtext()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Clique numa nota à esquerda para editar aqui.")
                                .size(fs(11.5))
                                .color(overlay()),
                        );
                        ui.add_space(10.0);
                        let spacing = ui.spacing().item_spacing.x;
                        let left = 86.0;
                        let right = 74.0;
                        let total = left + right + spacing;
                        let pad = ((ui.available_width() - total) / 2.0).max(0.0);
                        ui.horizontal(|ui| {
                            ui.add_space(pad);
                            if ui
                                .add_sized(
                                    [left, 23.0],
                                    egui::Button::new(
                                        RichText::new("nova nota").size(fs(11.5)),
                                    ),
                                )
                                .clicked()
                            {
                                self.create();
                            }
                            if ui
                                .add_sized(
                                    [right, 23.0],
                                    egui::Button::new(
                                        RichText::new("← rail").size(fs(11.5)),
                                    ),
                                )
                                .clicked()
                            {
                                self.restore_prev(ui.ctx());
                            }
                        });
                    });
                });
        }
    }

    fn max_screen(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        egui::Panel::top("max-top")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad_top()))
            .show(root, |ui| {
                self.header(ui);
                egui::ScrollArea::horizontal()
                    .id_salt("tabs-max")
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| self.tabs(ui));
            });
        egui::Panel::bottom("max-status")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad()))
            .show(root, |ui| {
                if self.draft.is_some() {
                    self.note_status_bar(ui);
                } else {
                    self.status_bar(ui);
                }
            });
        if self.draft.is_some() {
            egui::Panel::left("max-list")
                .exact_size(360.0)
                .resizable(false)
                .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
                .show(root, |ui| self.list(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(base()).inner_margin(pad()))
                .show(root, |ui| self.editor(ui));
        } else {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(base())
                        .inner_margin(egui::Margin::symmetric(0, 0)),
                )
                .show(root, |ui| {
                    let full = ui.available_width();
                    let col = 768.0_f32.min(full);
                    let pad = ((full - col) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(col);
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if pill_button(ui, "← Rail", false) {
                                    self.restore_prev(ui.ctx());
                                }
                                ui.label(
                                    RichText::new("maximizado")
                                        .size(fs(11.0))
                                        .color(overlay()),
                                );
                            });
                            ui.add_space(8.0);
                            self.list(ui);
                        });
                    });
                });
        }
    }

    fn bubble_screen(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
            .show(root, |ui| {
                let ppp = ctx.pixels_per_point();
                let size_px = (BUBBLE_SIZE as f32 * ppp).round() as i32;
                self.bubble_px = size_px;
                // no Linux a bolha vive numa superfície de tela cheia fixa em
                // (0,0): o retângulo é o da bolha e o ponteiro já é absoluto
                let absolute = cfg!(not(windows));
                let rect = if absolute {
                    egui::Rect::from_min_size(
                        egui::pos2(
                            self.bubble_pos.x / ppp,
                            self.bubble_pos.y / ppp,
                        ),
                        egui::vec2(size_px as f32 / ppp, size_px as f32 / ppp),
                    )
                } else {
                    ui.max_rect()
                };
                let unit = 1.0_f32;
                let response =
                    ui.interact(rect, egui::Id::new("bubble"), egui::Sense::click_and_drag());
                let now = Instant::now();
                let (pressed, released, press_pos, release_pos) = ui.input(|input| {
                    let pointer = &input.pointer;
                    (
                        pointer.any_pressed(),
                        pointer.any_released(),
                        pointer.press_origin(),
                        pointer.interact_pos(),
                    )
                });
                if pressed {
                    if let Some(pos) = press_pos {
                        if rect.contains(pos) {
                            self.bubble_press = Some((now, pos));
                            log::info!("bolha: press {pos:?} rect={rect:?}");
                        }
                    }
                }
                if released {
                    if let Some((at, start)) = self.bubble_press.take() {
                        let end = release_pos.unwrap_or(start);
                        let dist = (end - start).length();
                        log::info!(
                            "bolha: release dist={dist:.1} dt={:?} menu={}",
                            at.elapsed(),
                            self.bubble_menu
                        );
                        if at.elapsed() < Duration::from_millis(600)
                            && dist < fs(24.0)
                            && !self.bubble_menu
                        {
                            log::info!("bolha: toque -> restaurar");
                            self.bubble_wake = Some(Instant::now());
                        }
                    }
                }
                let pointer = response.interact_pointer_pos().map(|point| {
                    if absolute {
                        egui::pos2(point.x * ppp, point.y * ppp)
                    } else {
                        self.bubble_pos + point.to_vec2() * ppp
                    }
                });
                let locked = self.settings.bubble_locked;

                let inside = ui
                    .input(|input| input.pointer.hover_pos())
                    .map(|pos| (pos - rect.center()).length() <= 40.0)
                    .unwrap_or(false);
                if response.drag_started() {
                    self.bubble_press = response.interact_pointer_pos().map(|pos| (now, pos));
                }
                if response.drag_started() && !locked && !self.bubble_menu && inside {
                    crate::platform::capture_pointer(true);
                    if let Some(point) = pointer {
                        self.bubble_drag = Some(point - self.bubble_pos);
                        self.bubble_samples.clear();
                        self.bubble_samples.push((now, self.bubble_pos));
                        self.bubble_fly = false;
                        self.bubble_magnet = None;
                        self.bubble_land = None;
                        self.bubble_wake = None;
                    }
                }

                if response.dragged() {
                    if let (Some(grab), Some(point)) = (self.bubble_drag, pointer) {
                        let (left, top, width, height) = bubble_area(point);
                        let (target_x, target_y) = (point.x - grab.x, point.y - grab.y);
                        let x = target_x.round().clamp(
                            (left + BUBBLE_MARGIN) as f32,
                            (left + width - self.bubble_px - BUBBLE_MARGIN) as f32,
                        ) as i32;
                        let y = target_y.round().clamp(
                            (top + BUBBLE_MARGIN) as f32,
                            (top + height - self.bubble_px - BUBBLE_MARGIN) as f32,
                        ) as i32;
                        self.bubble_pos = egui::pos2(x as f32, y as f32);
                        if let Some((left, top, width, height)) =
                            monitor_of(x + size_px / 2, y + size_px / 2)
                        {
                            self.bubble_monitor = crate::platform::monitors()
                                .iter()
                                .position(|m| *m == (left, top, width, height));
                        }
                        set_rect(x, y, size_px, size_px);
                        self.bubble_samples.push((now, self.bubble_pos));
                        while self.bubble_samples.len() > 12 {
                            self.bubble_samples.remove(0);
                        }
                    }
                }

                if response.drag_stopped() {
                    crate::platform::capture_pointer(false);
                    let tapped = self
                        .bubble_press
                        .take()
                        .map(|(at, start)| {
                            let end = response.interact_pointer_pos().unwrap_or(start);
                            at.elapsed() < Duration::from_millis(450)
                                && (end - start).length() < fs(10.0)
                        })
                        .unwrap_or(false);
                    if tapped && !self.bubble_menu {
                        self.bubble_wake = Some(Instant::now());
                    }
                    if self.bubble_drag.take().is_some() && !tapped {
                        let mut velocity = egui::Vec2::ZERO;
                        if let (Some(last), Some(first)) = (
                            self.bubble_samples.last().copied(),
                            self.bubble_samples.first().copied(),
                        ) {
                            let elapsed = last.0.duration_since(first.0).as_secs_f32().max(0.016);
                            velocity = (last.1 - first.1) / elapsed;
                        }
                        self.bubble_vel = egui::vec2(
                            velocity.x.clamp(-2200.0, 2200.0),
                            velocity.y.clamp(-2200.0, 2200.0),
                        );
                        self.bubble_custom = true;
                        self.settings.bubble_custom = true;
                        if self.bubble_vel.length() > 90.0 {
                            self.bubble_fly = true;
                        } else {
                            let to = bubble_target(self.bubble_pos, self.bubble_px);
                self.bubble_side = Some(to.2);
                            self.bubble_magnet = Some((
                                self.bubble_pos,
                                egui::pos2(to.0 as f32, to.1 as f32),
                                Instant::now(),
                            ));
                        }
                    }
                }

                if response.clicked()
                    && inside
                    && self.bubble_since.elapsed() > Duration::from_millis(350)
                    && self.bubble_wake.is_none()
                {
                    log::info!("bolha: toque simples -> restaurar");
                    self.bubble_wake = Some(now);
                }
                if response.secondary_clicked() && inside && !self.bubble_menu {
                    log::info!("bolha: toque longo -> menu");
                    self.bubble_menu = true;
                    self.bubble_menu_at = Instant::now();
                    self.bubble_menu_left = self.bubble_pos.x as i32 + (188.0 * ppp) as i32
                        > bubble_area(self.bubble_pos).0 + bubble_area(self.bubble_pos).2;
                    let menu_h = (118.0 * ppp).round() as i32;
                    let menu_w = (bubble_menu_width(ctx) * ppp).round() as i32;
                    let (left, top, width, height) = bubble_area(self.bubble_pos);
                    let raw_x = self.bubble_pos.x.round() as i32
                        - if self.bubble_menu_left {
                            (menu_w - size_px).max(0)
                        } else {
                            0
                        };
                    // no Linux a bolha continua visível: o menu abre ao lado dela
                    let x = if cfg!(not(windows)) {
                        let gap = (4.0 * ppp) as i32;
                        let bubble_x = self.bubble_pos.x.round() as i32;
                        if self.bubble_menu_left {
                            (bubble_x - menu_w - gap).max(left)
                        } else {
                            (bubble_x + size_px + gap).min((left + width - menu_w).max(left))
                        }
                    } else {
                        raw_x.clamp(left, (left + width - menu_w).max(left))
                    };
                    let y = (self.bubble_pos.y.round() as i32)
                        .clamp(top, (top + height - menu_h).max(top));
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                        menu_w as f32 / ppp,
                        menu_h as f32 / ppp,
                    )));
                    ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
                        menu_w as f32 / ppp,
                        menu_h as f32 / ppp,
                    )));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        menu_w as f32 / ppp,
                        menu_h as f32 / ppp,
                    )));
                    self.bubble_menu_origin = Some(egui::pos2(x as f32, y as f32));
                    set_rect(x, y, menu_w, menu_h);
                    crate::platform::clip_bubble(0);
                    crate::platform::borderless();
                    crate::platform::reset_menu_poll();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
                }
                if let Some(wake) = self.bubble_wake {
                    if wake.elapsed() >= Duration::from_millis(220) {
                        self.exit_bubble(ctx);
                        return;
                    }
                }

                let dt = ctx.input(|input| input.stable_dt).min(0.05);
                if !self.bubble_menu {
                    self.bubble_physics(dt);
                }

                let time = self.bubble_anim.elapsed().as_secs_f32();
                let float = (1.0 - (time * std::f32::consts::TAU / 4.6).cos()) * 0.5;
                let breathe = (1.0 - (time * std::f32::consts::TAU / 3.2).cos()) * 0.5;
                let mut scale_x = 1.0 + 0.02 * float;
                let mut scale_y = scale_x;
                let side = self.bubble_side.unwrap_or(Side::Right);
                if let Some(land) = self.bubble_land {
                    let progress = (land.elapsed().as_secs_f32() / 0.38).min(1.0);
                    let (bulge, squash) = if progress < 0.45 {
                        let t = progress / 0.45;
                        (1.12 + (0.94 - 1.12) * t, 0.88 + (1.07 - 0.88) * t)
                    } else if progress < 0.75 {
                        let t = (progress - 0.45) / 0.30;
                        (0.94 + (1.03 - 0.94) * t, 1.07 + (0.98 - 1.07) * t)
                    } else {
                        let t = (progress - 0.75) / 0.25;
                        (1.03 + (1.0 - 1.03) * t, 0.98 + (1.0 - 0.98) * t)
                    };
                    match side {
                        Side::Left | Side::Right => {
                            scale_x *= squash;
                            scale_y *= bulge;
                        }
                        Side::Top | Side::Bottom => {
                            scale_x *= bulge;
                            scale_y *= squash;
                        }
                    }
                } else if self.bubble_magnet.is_none()
                    && !self.bubble_fly
                    && self.bubble_drag.is_none()
                {
                    // encostada na borda: achatamento leve no eixo da borda
                    let resting = match side {
                        Side::Left => (self.bubble_pos.x - bubble_area(self.bubble_pos).0 as f32
                            - BUBBLE_MARGIN as f32)
                            .abs()
                            < 1.5,
                        Side::Right => {
                            let (left, _, width, _) = bubble_area(self.bubble_pos);
                            (self.bubble_pos.x + self.bubble_px as f32
                                - (left + width - BUBBLE_MARGIN) as f32)
                                .abs()
                                < 1.5
                        }
                        Side::Top => {
                            let (_, top, _, _) = bubble_area(self.bubble_pos);
                            (self.bubble_pos.y - top as f32 - BUBBLE_MARGIN as f32).abs() < 1.5
                        }
                        Side::Bottom => {
                            let (_, top, _, height) = bubble_area(self.bubble_pos);
                            (self.bubble_pos.y + self.bubble_px as f32
                                - (top + height - BUBBLE_MARGIN) as f32)
                                .abs()
                                < 1.5
                        }
                    };
                    if resting {
                        match side {
                            Side::Left | Side::Right => {
                                scale_x *= 0.97;
                                scale_y *= 1.02;
                            }
                            Side::Top | Side::Bottom => {
                                scale_x *= 1.02;
                                scale_y *= 0.97;
                            }
                        }
                    }
                }
                if self.bubble_drag.is_some() {
                    let cycle = (time % 0.9) / 0.9;
                    let wave = (1.0 - (cycle * std::f32::consts::TAU).cos()) * 0.5;
                    scale_x *= 0.96 + 0.10 * wave;
                    scale_y *= 1.06 - 0.10 * wave;
                }
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(egui::Id::new("bubble-hover"), response.hovered(), 0.22);
                scale_x *= 1.0 + 0.06 * hover;
                scale_y *= 1.0 + 0.06 * hover;

                let center = if self.bubble_menu {
                    let base = if self.bubble_menu_left {
                        rect.right_top() + egui::vec2(-42.0, 42.0)
                    } else {
                        rect.left_top() + egui::vec2(42.0, 42.0)
                    };
                    base + egui::vec2(0.0, -4.0 * unit * float)
                } else {
                    rect.center() + egui::vec2(0.0, -4.0 * unit * float)
                };
                let radius = 37.0 * unit;
                let pivot = match side {
                    Side::Left => center + egui::vec2(-radius, 0.0),
                    Side::Right => center + egui::vec2(radius, 0.0),
                    Side::Top => center + egui::vec2(0.0, -radius),
                    Side::Bottom => center + egui::vec2(0.0, 12.8 * unit),
                };
                let map = |point: egui::Pos2| {
                    pivot
                        + egui::vec2(
                            (point.x - pivot.x) * scale_x,
                            (point.y - pivot.y) * scale_y,
                        )
                };
                let rx = radius * scale_x;
                let ry = radius * scale_y;
                let at = map(center);

                let bolha = self.kami_tex(ui.ctx(), "bolha", 64.0);
                let painter = ui.painter();
                let soft = |center: egui::Pos2,
                            radius: f32,
                            inner: Color32,
                            outer: Color32| {
                    let mut mesh = egui::Mesh::default();
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: center,
                        uv: egui::epaint::WHITE_UV,
                        color: inner,
                    });
                    let steps = 48;
                    for step in 0..=steps {
                        let angle =
                            step as f32 * std::f32::consts::TAU / steps as f32;
                        let (sin, cos) = angle.sin_cos();
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: center + egui::vec2(cos * radius, sin * radius),
                            uv: egui::epaint::WHITE_UV,
                            color: outer,
                        });
                    }
                    for step in 1..=steps {
                        mesh.add_triangle(0, step, step + 1);
                    }
                    painter.add(egui::Shape::mesh(mesh));
                };
                let ellipse = |center: egui::Pos2, rx: f32, ry: f32| {
                    let mut points = Vec::with_capacity(49);
                    for step in 0..=48 {
                        let angle = step as f32 * std::f32::consts::TAU / 48.0;
                        let (sin, cos) = angle.sin_cos();
                        points.push(center + egui::vec2(cos * rx, sin * ry));
                    }
                    points
                };

                soft(
                    at + egui::vec2(0.0, 7.0 * unit),
                    radius * 1.06,
                    Color32::from_black_alpha(34),
                    Color32::TRANSPARENT,
                );
                if let Some(texture) = bolha {
                    let rect = egui::Rect::from_center_size(
                        at,
                        egui::vec2(rx * 2.0, ry * 2.0),
                    );
                    painter.image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                let waking = self.bubble_wake.is_some();
                let texture = self.kami_tex(
                    ui.ctx(),
                    if waking { "acordando" } else { "dormindo" },
                    56.0,
                );
                if let Some(texture) = texture {
                    let bottom = at.y + 27.0 * unit * scale_y;
                    let size_x = 56.0 * unit * scale_x * (1.0 + 0.06 * breathe);
                    let size_y = 56.0 * unit * scale_y * (1.0 + 0.03 * breathe);
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(at.x - size_x / 2.0, bottom - size_y),
                        egui::vec2(size_x, size_y),
                    );
                    painter.image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                if !waking {
                    for (index, offset) in [(0u8, 0.0f32), (1u8, 2.2f32)] {
                        let phase = ((time - offset).rem_euclid(4.4)) / 4.4;
                        let fade_in = (phase / 0.10).clamp(0.0, 1.0);
                        let fade_out = ((1.0 - phase) / 0.55).clamp(0.0, 1.0);
                        let alpha = (fade_in * fade_in * (3.0 - 2.0 * fade_in))
                            * (fade_out * fade_out * (3.0 - 2.0 * fade_out));
                        let start_x = 16.0;
                        let start_y = -20.0;
                        let end_x = 34.0;
                        let end_y = -40.0;
                        let eased = (phase * std::f32::consts::FRAC_PI_2).sin();
                        let shrink = 1.0 - 0.25 * ((phase - 0.6) / 0.4).clamp(0.0, 1.0);
                        let size = if index == 0 { 11.5 } else { 9.5 }
                            * unit
                            * (0.85 + 0.15 * eased)
                            * shrink;
                        let margin = 6.0 * unit + size;
                        let anchor = (at
                            + egui::vec2(
                                (start_x + (end_x - start_x) * eased) * unit * scale_x,
                                (start_y + (end_y - start_y) * eased) * unit * scale_y,
                            ))
                        .clamp(
                            egui::pos2(rect.left() + margin, rect.top() + margin),
                            egui::pos2(rect.right() - margin, rect.bottom() - margin),
                        );
                        painter.text(
                            anchor,
                            egui::Align2::RIGHT_TOP,
                            "z",
                            FontId::proportional(size.max(1.0)),
                            Color32::from_rgba_unmultiplied(
                                200,
                                208,
                                232,
                                (alpha * 215.0).clamp(0.0, 255.0) as u8,
                            ),
                        );
                    }
                }

                if self.bubble_menu {
                    let menu_pos = match (absolute, self.bubble_menu_origin) {
                        (true, Some(origin)) => egui::pos2(origin.x / ppp, origin.y / ppp),
                        _ => rect.left_top(),
                    };
                    let mut choose = 0u8;
                    let t = (self.bubble_menu_at.elapsed().as_secs_f32() / 0.14).min(1.0);
                    let eased = 1.0 - (1.0 - t).powi(3);
                    if t < 1.0 {
                        ctx.request_repaint();
                    }
                    let area = egui::Area::new(egui::Id::new("bubble-menu"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(menu_pos + egui::vec2(0.0, (1.0 - eased) * 5.0))
                        .show(ctx, |ui| {
                            ui.set_opacity(eased);
                            ui.set_clip_rect(if absolute {
                                ui.ctx().content_rect()
                            } else {
                                rect
                            });
                            egui::Frame::new()
                                .fill(mantle())
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    surface1().linear_multiply(0.8),
                                ))
                                .corner_radius(CornerRadius::same(12))
                                .shadow(egui::epaint::Shadow {
                                    offset: [0, 10],
                                    blur: 24,
                                    spread: 0,
                                    color: Color32::from_black_alpha(140),
                                })
                                .inner_margin(egui::Margin::symmetric(6, 6))
                                .show(ui, |ui| {
                                    // no Linux a janela é a tela inteira, então a
                                    // largura do menu vem do tamanho pedido (188)
                                    let menu_box = if absolute {
                                        bubble_menu_width(ctx)
                                    } else {
                                        rect.width()
                                    };
                                    ui.set_width(menu_box - 12.0);
                                    let menu_width = menu_box - 12.0;
                                    let item = |ui: &mut egui::Ui,
                                                label: &str,
                                                danger: bool|
                                     -> bool {
                                        let (rect_row, response) = ui.allocate_exact_size(
                                            egui::vec2(menu_width, 26.0),
                                            egui::Sense::click(),
                                        );
                                        if ui.is_rect_visible(rect_row) {
                                            if response.is_pointer_button_down_on() {
                                                ui.painter().rect_filled(
                                                    rect_row,
                                                    CornerRadius::same(6),
                                                    surface1(),
                                                );
                                            } else if response.hovered() {
                                                ui.painter().rect_filled(
                                                    rect_row,
                                                    CornerRadius::same(6),
                                                    surface0().linear_multiply(0.85),
                                                );
                                            }
                                            let color = if danger {
                                                red()
                                            } else if response.hovered() {
                                                ink()
                                            } else {
                                                subtext()
                                            };
                                            let galley = ui.painter().layout_no_wrap(
                                                label.to_string(),
                                                FontId::proportional(fs(11.5)),
                                                color,
                                            );
                                            ui.painter().galley(
                                                rect_row.left_center()
                                                    + egui::vec2(8.0, -galley.size().y / 2.0),
                                                galley,
                                                color,
                                            );
                                        }
                                        if response.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        response.clicked()
                                    };
                                    if item(ui, "Restaurar", false) {
                                        choose = 1;
                                    }
                                    if item(ui, "Resetar posição", false) {
                                        choose = 2;
                                    }
                                    let lock_label = if self.settings.bubble_locked {
                                        "Desbloquear posição"
                                    } else {
                                        "Bloquear posição"
                                    };
                                    if item(ui, lock_label, false) {
                                        choose = 3;
                                    }
                                });
                        });
                    self.bubble_menu_rect = Some(area.response.rect);
                    if crate::platform::menu_close_requested() {
                        self.close_bubble_menu(ctx);
                        return;
                    }
                    let esc = ctx.input(|input| input.key_pressed(egui::Key::Escape));
                    let outside = ctx.input(|input| {
                        input.pointer.primary_clicked()
                            && input
                                .pointer
                                .interact_pos()
                                .map(|pos| {
                                    !area.response.rect.contains(pos)
                                        && pos.distance(at) > radius * 1.05
                                })
                                .unwrap_or(false)
                    });
                    match choose {
                        1 => {
                            self.bubble_wake = Some(Instant::now());
                            self.close_bubble_menu(ctx);
                        }
                        2 => {
                            self.close_bubble_menu(ctx);
                            self.bubble_custom = false;
                            self.settings.bubble_custom = false;
                            let base = bubble_default(self.settings.monitor, self.bubble_px);
                            let base = bubble_target(
                                egui::pos2(base.0 as f32, base.1 as f32),
                                size_px,
                            );
                            self.bubble_pos = egui::pos2(base.0 as f32, base.1 as f32);
                            set_rect(base.0, base.1, size_px, size_px);
                            self.settings.bubble_x = Some(base.0);
                            self.settings.bubble_y = Some(base.1);
                            save_settings(&self.settings);
                        }
                        3 => {
                            self.settings.bubble_locked = !self.settings.bubble_locked;
                            save_settings(&self.settings);
                            self.close_bubble_menu(ctx);
                        }
                        _ => {
                            if esc || outside {
                                self.close_bubble_menu(ctx);
                            }
                        }
                    }
                }

                if self.bubble_menu || !inside {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                } else if locked {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                } else if self.bubble_drag.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                } else {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                ui.ctx().request_repaint();
            });
    }

    fn close_bubble_menu(&mut self, ctx: &egui::Context) {
        if !self.bubble_menu {
            return;
        }
        self.bubble_menu = false;
        self.bubble_menu_rect = None;
        self.bubble_menu_origin = None;
        let ppp = ctx.pixels_per_point();
        crate::platform::borderless();
        crate::platform::reset_menu_poll();
        let size_px = (BUBBLE_SIZE as f32 * ppp).round() as i32;
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            BUBBLE_SIZE as f32,
            BUBBLE_SIZE as f32,
        )));
        set_rect(
            self.bubble_pos.x.round() as i32,
            self.bubble_pos.y.round() as i32,
            size_px,
            size_px,
        );
        crate::platform::clip_bubble(size_px);
    }

    fn bubble_physics(&mut self, dt: f32) {
        if self.bubble_fly {
            let mut position = self.bubble_pos + self.bubble_vel * dt;
            let (left, top, width, height) = bubble_area(position);
            let min_x = (left + BUBBLE_MARGIN) as f32;
            let max_x = (left + width - self.bubble_px - BUBBLE_MARGIN) as f32;
            let min_y = (top + BUBBLE_MARGIN) as f32;
            let max_y = (top + height - self.bubble_px - BUBBLE_MARGIN) as f32;
            if position.x < min_x {
                position.x = min_x;
                self.bubble_vel.x = -self.bubble_vel.x * 0.55;
            } else if position.x > max_x {
                position.x = max_x;
                self.bubble_vel.x = -self.bubble_vel.x * 0.45;
            }
            if position.y < min_y {
                position.y = min_y;
                self.bubble_vel.y = -self.bubble_vel.y * 0.55;
            } else if position.y > max_y {
                position.y = max_y;
                self.bubble_vel.y = -self.bubble_vel.y * 0.45;
            }
            // magnetismo: bordas puxam a bolha (espaço com gravidade nas paredes)
            let edges = [
                (position.x - min_x, egui::vec2(-1.0, 0.0)),
                (max_x - position.x, egui::vec2(1.0, 0.0)),
                (position.y - min_y, egui::vec2(0.0, -1.0)),
                (max_y - position.y, egui::vec2(0.0, 1.0)),
            ];
            if let Some((distance, pull)) = edges
                .into_iter()
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            {
                let reach = 190.0f32;
                if distance < reach {
                    let force = 1500.0 * (1.0 - distance / reach);
                    self.bubble_vel += pull * force * dt;
                }
            }
            self.bubble_vel = egui::vec2(
                self.bubble_vel.x.clamp(-2600.0, 2600.0),
                self.bubble_vel.y.clamp(-2600.0, 2600.0),
            );
            self.bubble_vel *= 0.985f32.powf(dt / 0.016);
            self.bubble_pos = position;
            if let Some((left, top, width, height)) = monitor_of(
                position.x.round() as i32 + self.bubble_px / 2,
                position.y.round() as i32 + self.bubble_px / 2,
            ) {
                self.bubble_monitor = crate::platform::monitors()
                    .iter()
                    .position(|m| *m == (left, top, width, height));
            }
            set_rect(
                position.x.round() as i32,
                position.y.round() as i32,
                self.bubble_px,
                self.bubble_px,
            );
            if self.bubble_vel.length() < 150.0 {
                self.bubble_fly = false;
                let target = bubble_target(position, self.bubble_px);
                self.bubble_side = Some(target.2);
                self.bubble_magnet = Some((
                    position,
                    egui::pos2(target.0 as f32, target.1 as f32),
                    Instant::now(),
                ));
            }
        }
        if let Some((from, to, since)) = self.bubble_magnet {
            let progress = (since.elapsed().as_secs_f32() / 0.45).min(1.0);
            let eased = 1.0 - (1.0 - progress).powi(3);
            let position = from + (to - from) * eased;
            self.bubble_pos = position;
            set_rect(
                position.x.round() as i32,
                position.y.round() as i32,
                self.bubble_px,
                self.bubble_px,
            );
            if progress >= 1.0 {
                self.bubble_magnet = None;
                self.bubble_land = Some(Instant::now());
                self.settings.bubble_x = Some(to.x.round() as i32);
                self.settings.bubble_y = Some(to.y.round() as i32);
                save_settings(&self.settings);
            }
        }
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        if self.search_open {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Buscar…")
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(8, 4)),
            );
            if self.focus_search {
                search.request_focus();
                self.focus_search = false;
            }
            ui.add_space(6.0);
        }
        let notes = self.filtered();
        let mut card_rects: Vec<(String, egui::Rect)> = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                let list_width = ui.available_width();
                ui.set_max_width(list_width);
                ui.spacing_mut().item_spacing.x = 0.0;
                if notes.is_empty() {
                    ui.add_space(24.0);
                    let now = ui.input(|input| input.time) as f32;
                    ui.vertical_centered(|ui| {
                        self.kami_paint(ui, "ideia", fs(72.0), now);
                        ui.add_space(6.0);
                        ui.label(RichText::new("Nenhuma nota ainda").size(fs(12.0)).color(if cfg!(target_os = "android") { subtext() } else { overlay() }));
                        ui.add_space(6.0);
                        if primary_button(ui, "Criar nota") {
                            self.create();
                        }
                    });
                }
                let elapsed = self.list_at.elapsed().as_secs_f32();
                let dur = self.motion_secs().max(0.06);
                let total = notes.len();
                for (index, note) in notes.iter().enumerate() {
                    let delay = (index.min(12) as f32) * 0.022;
                    let t = ((elapsed - delay) / dur).clamp(0.0, 1.0);
                    let eased = if cfg!(target_os = "android") {
                        1.0
                    } else {
                        1.0 - (1.0 - t).powi(3)
                    };
                    let dragging = self.note_drag.as_deref() == Some(note.id.as_str());
                    let mut rect = egui::Rect::NOTHING;
                    ui.scope(|ui| {
                        ui.set_opacity(eased);
                        rect = self.card(ui, note, list_width, dragging);
                    });
                    card_rects.push((note.id.clone(), rect));
                    ui.add_space(8.0);
                    if index + 1 < total && eased < 1.0 {
                        ui.ctx().request_repaint();
                    }
                }
            });
        self.note_drag_overlay(ui, &notes, &card_rects);
    }

    fn note_drag_overlay(
        &mut self,
        ui: &mut egui::Ui,
        notes: &[Note],
        rects: &[(String, egui::Rect)],
    ) {
        let Some(id) = self.note_drag.clone() else {
            self.note_drop = None;
            return;
        };
        let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()) else {
            return;
        };
        if !ui.ctx().input(|input| input.pointer.primary_down()) {
            let slot = self.note_drop.take().unwrap_or_else(|| {
                rects
                    .iter()
                    .filter(|(_, rect)| pointer.y > rect.center().y)
                    .count()
            });
            self.finish_note_drag(&id, slot, notes);
            return;
        }
        let mut slot = 0usize;
        for (_, rect) in rects {
            if pointer.y > rect.center().y {
                slot += 1;
            }
        }
        if slot > 0 && slot <= rects.len() {
            let (_, above) = &rects[slot - 1];
            if pointer.y - above.center().y < 4.0 {
                slot -= 1;
            }
        }
        self.note_drop = Some(slot);
        let line_y = if slot < rects.len() {
            rects[slot].1.top() - 4.0
        } else {
            rects
                .last()
                .map(|(_, rect)| rect.bottom() + 4.0)
                .unwrap_or(pointer.y)
        };
        let left = rects
            .first()
            .map(|(_, rect)| rect.left())
            .unwrap_or(pointer.x);
        let right = rects
            .first()
            .map(|(_, rect)| rect.right())
            .unwrap_or(pointer.x + fs(120.0));
        ui.painter().line_segment(
            [egui::pos2(left, line_y), egui::pos2(right, line_y)],
            egui::Stroke::new(2.0, mauve()),
        );
        let ghost = egui::Rect::from_min_size(
            pointer + egui::vec2(fs(12.0), fs(6.0)) - egui::vec2(self.note_drag_size.x / 2.0, 0.0),
            self.note_drag_size,
        );
        ui.painter().rect_filled(
            ghost,
            CornerRadius::same(10),
            mantle().gamma_multiply(0.85),
        );
        ui.painter().rect_stroke(
            ghost,
            CornerRadius::same(10),
            egui::Stroke::new(1.0, mauve().linear_multiply(0.8)),
            egui::StrokeKind::Inside,
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ui.ctx().request_repaint();
    }

    fn finish_note_drag(&mut self, id: &str, slot: usize, notes: &[Note]) {
        self.note_drag = None;
        self.note_drop = None;
        let plan = plan_reorder(notes, id, slot);
        for (note_id, value) in &plan {
            if let Some(item) = self.notes.iter_mut().find(|item| item.id == *note_id) {
                item.order = *value;
                let _ = save_note(item);
            }
        }
        if let Some(draft) = self.draft.as_mut() {
            if let Some((_, value)) = plan.iter().find(|(note_id, _)| note_id == id) {
                draft.order = *value;
            }
        }
        self.settings.sort = "custom".into();
        save_settings(&self.settings);
        self.refresh();
        self.notice = Some(("Ordem personalizada".into(), Instant::now()));
    }

    fn card(&mut self, ui: &mut egui::Ui, note: &Note, width: f32, dragging: bool) -> egui::Rect {
        let mobile = cfg!(target_os = "android");
        let accent = color_of(&note.color);
        let active = self.draft.as_ref().map(|draft| draft.id.as_str()) == Some(note.id.as_str());
        let lifted = self.hover.get(&note.id).copied().unwrap_or(0.0);
        let fill = if active {
            surface0().linear_multiply(0.55).lerp_to_gamma(accent, 0.10)
        } else {
            mantle()
                .lerp_to_gamma(accent, 0.09)
                .lerp_to_gamma(surface0().linear_multiply(0.55), lifted * 0.6)
        };
        let fill = if dragging { fill.gamma_multiply(0.45) } else { fill };
        let border = if active {
            accent.linear_multiply(0.8)
        } else {
            surface0()
                .linear_multiply(0.6)
                .lerp_to_gamma(accent.linear_multiply(0.7), lifted * 0.35)
        };
        let frame = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(
                if active { 1.5 } else { 1.0 + 0.4 * lifted },
                border,
            ))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(if mobile {
                egui::Margin::symmetric(16, 12)
            } else {
                egui::Margin::symmetric(14, 8)
            });
        let response = ui
            .allocate_ui_with_layout(
                egui::vec2(width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    frame
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.horizontal(|ui| {
                                let title = if note.title.trim().is_empty() {
                                    "Sem título"
                                } else {
                                    &note.title
                                };
                                let reserve = if note.pinned { 44.0 } else { 0.0 };
                                let max = (ui.available_width() - reserve).max(80.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(max, if mobile { 24.0 } else { 18.0 }),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        let title_size = if mobile { 16.5 } else { 14.5 };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(title)
                                                    .size(fs(title_size))
                                                    .font(bold(title_size))
                                                    .color(ink()),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(title);
                                    },
                                );
                                if note.pinned {
                                    let text = ui.painter().layout_no_wrap(
                                        "FIXA".to_owned(),
                                        FontId::proportional(fs(9.0)),
                                        subtext(),
                                    );
                                    let size = text.size() + egui::vec2(10.0, 4.0);
                                    let (rect, _) =
                                        ui.allocate_exact_size(size, egui::Sense::hover());
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(4),
                                        surface0(),
                                    );
                                    ui.painter().galley(
                                        rect.center() - text.size() / 2.0,
                                        text,
                                        subtext(),
                                    );
                                }
                            });
                            if let Some((alt, src, _, _)) = leading_image(&note.body) {
                                if let Some(path) = resolve_image(&note.path, &src) {
                                    if let Some(texture) = self.texture_for(ui.ctx(), &path) {
                                        let width = ui.available_width();
                                        let height = fs(72.0);
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(width, height),
                                            egui::Sense::hover(),
                                        );
                                        let size = texture.size_vec2();
                                        let scale =
                                            (width / size.x.max(1.0)).max(height / size.y.max(1.0));
                                        let crop_w = (width / (size.x * scale)).min(1.0);
                                        let crop_h = (height / (size.y * scale)).min(1.0);
                                        let uv = Rect::from_min_max(
                                            egui::pos2(
                                                (1.0 - crop_w) / 2.0,
                                                (1.0 - crop_h) / 2.0,
                                            ),
                                            egui::pos2(
                                                (1.0 + crop_w) / 2.0,
                                                (1.0 + crop_h) / 2.0,
                                            ),
                                        );
                                        ui.painter().image(
                                            texture.id(),
                                            rect,
                                            uv,
                                            Color32::WHITE,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(6),
                                            egui::Stroke::new(
                                                1.0,
                                                surface1().linear_multiply(0.55),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let _ = alt;
                                        ui.add_space(3.0);
                                    }
                                }
                            }
                            let snippet = preview_text(&note.body);
                            ui.label(
                                RichText::new(snippet)
                                    .size(fs(if mobile { 13.5 } else { 12.5 }))
                                    .color(subtext()),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let group = if note.group.trim().is_empty() {
                                    "sem grupo"
                                } else {
                                    &note.group
                                };
                                let chip = ui.painter().layout_no_wrap(
                                    cut(group, 18),
                                    FontId::proportional(fs(if mobile { 11.5 } else { 10.0 })),
                                    subtext(),
                                );
                                let chip_size =
                                    chip.size() + egui::vec2(24.0, 5.0);
                                let (chip_rect, _) =
                                    ui.allocate_exact_size(chip_size, egui::Sense::hover());
                                ui.painter().rect_filled(
                                    chip_rect,
                                    CornerRadius::same(5),
                                    surface0().linear_multiply(0.7),
                                );
                                ui.painter().circle_filled(
                                    egui::pos2(chip_rect.left() + 8.0, chip_rect.center().y),
                                    2.6,
                                    accent,
                                );
                                ui.painter().galley(
                                    egui::pos2(
                                        chip_rect.left() + 15.0,
                                        chip_rect.center().y - chip.size().y / 2.0,
                                    ),
                                    chip,
                                    subtext(),
                                );
                                if !note.remind_at.is_empty() {
                                    let remind = ui.painter().layout_no_wrap(
                                        format!("lembrete {}", pretty_remind(&note.remind_at)),
                                        FontId::proportional(fs(10.0)),
                                        yellow(),
                                    );
                                    let size = remind.size() + egui::vec2(12.0, 5.0);
                                    let (rect, _) =
                                        ui.allocate_exact_size(size, egui::Sense::hover());
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(5),
                                        yellow().linear_multiply(0.16),
                                    );
                                    ui.painter().galley(
                                        rect.center() - remind.size() / 2.0,
                                        remind,
                                        yellow(),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(relative(note.mtime))
                                                .size(fs(10.0))
                                                .color(overlay()),
                                        );
                                    },
                                );
                            });
                        })
                        .response
                },
            )
            .inner;
        let rect = response.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.left_top(), egui::vec2(3.0, rect.height())),
            CornerRadius::same(2),
            accent,
        );
        let hit = ui.interact(
            rect,
            egui::Id::new(("card", note.id.clone())),
            egui::Sense::click_and_drag(),
        );
        if hit.drag_started() {
            self.note_drag = Some(note.id.clone());
            self.note_drag_size = rect.size();
            self.note_drag_pos = ui
                .ctx()
                .input(|input| input.pointer.interact_pos())
                .unwrap_or(rect.center());
        }
        let target = if hit.hovered() { 1.0 } else { 0.0 };
        let dt = ui.ctx().input(|input| input.stable_dt).min(0.05);
        let next = lifted + (target - lifted) * (dt / 0.10).min(1.0);
        if (next - target).abs() > 0.002 {
            ui.ctx().request_repaint();
        }
        self.hover.insert(note.id.clone(), next);
        if hit.clicked() && self.note_drag.is_none() {
            self.select(&note.id);
        }
        let id = note.id.clone();
        let mut action: Option<u8> = None;
        let mut picked: Option<&str> = None;
        let pinned = note.pinned;
        hit.context_menu(|ui| {
            ui.set_width(168.0);
            let item = |ui: &mut egui::Ui, label: &str, danger: bool| {
                let color = if danger { red() } else { subtext() };
                ui.add(
                    egui::Button::new(RichText::new(label).size(fs(11.0)).color(color))
                        .frame(false)
                        .min_size(egui::vec2(160.0, 22.0)),
                )
                .clicked()
            };
            if item(ui, "Editar nota", false) {
                action = Some(0);
                ui.close();
            }
            if item(ui, "Abrir no foco", false) {
                action = Some(1);
                ui.close();
            }
            if item(ui, if pinned { "Desafixar" } else { "Fixar no topo" }, false) {
                action = Some(2);
                ui.close();
            }
            if item(
                ui,
                if note.hidden { "Mostrar nota" } else { "Proteger nota" },
                false,
            ) {
                action = Some(3);
                ui.close();
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (name, swatch) in colors() {
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                    ui.painter().circle_filled(rect.center(), 7.0, swatch);
                    if note.color == name {
                        ui.painter()
                            .circle_stroke(rect.center(), 8.5, (1.5_f32, ink()));
                    }
                    if response.clicked() {
                        picked = Some(name);
                        ui.close();
                    }
                }
            });
            ui.separator();
            if item(ui, "Excluir nota", true) {
                action = Some(4);
                ui.close();
            }
        });
        match action {
            Some(0) => self.select(&id),
            Some(1) => {
                self.select(&id);
                self.set_level(ui.ctx(), "focus");
            }
            Some(2) => self.toggle_pin(&id),
            Some(3) => self.protect_note(&id),
            Some(4) => self.delete_note(&id),
            _ => {}
        }
        if let Some(color) = picked {
            self.set_color(&id, color);
        }
        rect
    }

    fn color_picker(&mut self, ui: &mut egui::Ui, color: &mut String) {
        let current = color_of(color);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(fs(48.0), fs(48.0)),
            egui::Sense::click(),
        );
        ui.painter()
            .circle_filled(rect.center(), fs(12.0), current);
        ui.painter()
            .circle_stroke(rect.center(), fs(12.0), (1.2_f32, ink()));
        let just_opened = response.clicked();
        if just_opened {
            self.color_open = !self.color_open;
            self.color_anchor = Some(rect.left_bottom());
        }
        if self.color_open {
            let anchor = self.color_anchor.unwrap_or(rect.left_bottom());
            let width = fs(210.0);
            let content = ui.ctx().content_rect();
            let x = anchor
                .x
                .min(content.right() - width - fs(8.0))
                .max(content.left() + fs(8.0));
            let mut picked = false;
            let area = egui::Area::new(egui::Id::new("color-grid"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(x, anchor.y + fs(4.0)))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(mantle())
                        .stroke(egui::Stroke::new(1.0, surface1().linear_multiply(0.8)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(8, 8))
                        .show(ui, |ui| {
                            ui.set_min_width(width - fs(16.0));
                            ui.set_max_width(width - fs(16.0));
                            picked = color_swatches(ui, color);
                        });
                });
            let clicked_outside = ui.ctx().input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .map(|pos| !area.response.rect.contains(pos))
                        .unwrap_or(false)
            });
            if picked
                || (!just_opened
                    && (clicked_outside
                        || ui.ctx()
                            .input(|input| input.key_pressed(egui::Key::Escape))))
            {
                self.color_open = false;
            }
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        #[cfg(target_os = "android")]
        let keyboard = crate::platform::ime_inset() > 0
            || ui.ctx().input(|input| match input.viewport().monitor_size {
                Some(size) => size.y - input.viewport_rect().height() > 150.0,
                None => input.viewport_rect().height() < 620.0,
            });
        #[cfg(not(target_os = "android"))]
        let keyboard = false;
        let Some(mut draft) = self.draft.clone() else {
            return;
        };
        let mut ed = self
            .ed
            .take()
            .unwrap_or_else(|| Editor::new(&draft.body));
        ed.keys_blocked = self.save_ask.is_some()
            || self.confirm_delete
            || self.viewer.is_some()
            || self.group_open;
        let mut back = false;
        let mut save = false;
        let mut reparse = false;

        ui.spacing_mut().item_spacing.y = fs(8.0);
        let page_opacity = if cfg!(target_os = "android") {
            1.0
        } else {
            self.fade.value().clamp(0.0, 1.0)
        };
        ui.set_opacity(page_opacity);

        egui::Frame::new()
            .fill(base())
            .inner_margin(egui::Margin::symmetric(0, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = fs(6.0);
                    let back_label = if cfg!(target_os = "android") {
                        "Voltar"
                    } else {
                        "← Voltar"
                    };
                    if pill_button(ui, back_label, false) {
                        back = true;
                    }
                    if pill_button(ui, "Salvar", true) {
                        save = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, Icon::Trash, false, "Excluir nota") {
                            self.confirm_delete = true;
                        }
                        if icon_button(
                            ui,
                            Icon::Pin,
                            draft.pinned,
                            if draft.pinned { "Desafixar" } else { "Fixar no topo" },
                        ) {
                            draft.pinned = !draft.pinned;
                        }
                        #[cfg(not(target_os = "android"))]
                        if ui.available_width() > fs(88.0) {
                            ui.label(
                                RichText::new(format!("criada {}", clock(&draft.created)))
                                    .size(fs(9.5))
                                    .color(overlay()),
                            );
                        }
                    });
                });
            });
        ui.separator();

        #[cfg(target_os = "android")]
        {
            let title = ui
                .scope(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().interact_size.y = fs(44.0);
                        let width = if keyboard {
                            ui.available_width()
                        } else {
                            (ui.available_width() - fs(102.0)).max(fs(120.0))
                        };
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut draft.title)
                                .hint_text("Título")
                                .font(bold(20.0))
                                .frame(egui::Frame::NONE)
                                .desired_width(width),
                        );
                        if !keyboard {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (rect, response) = ui.allocate_exact_size(
                                        egui::vec2(fs(48.0), fs(48.0)),
                                        egui::Sense::click(),
                                    );
                                    let active = self.toolbar_open;
                                    if active {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(10),
                                            mauve().linear_multiply(0.18),
                                        );
                                    }
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "Aa",
                                        FontId::proportional(fs(15.0)),
                                        if active { mauve() } else { subtext() },
                                    );
                                    if response.clicked() {
                                        self.toolbar_open = !self.toolbar_open;
                                        self.toolbar_epoch =
                                            self.toolbar_epoch.wrapping_add(1);
                                    }
                                    self.color_picker(ui, &mut draft.color);
                                },
                            );
                        }
                        resp
                    })
                    .inner
                })
                .inner;
            let line_y = title.rect.bottom() + fs(2.0);
            ui.painter().line_segment(
                [
                    egui::pos2(title.rect.left(), line_y),
                    egui::pos2(title.rect.right(), line_y),
                ],
                egui::Stroke::new(1.0, surface1().linear_multiply(0.55)),
            );
            ui.add_space(fs(3.0));
        }
        #[cfg(not(target_os = "android"))]
        {
            egui::Frame::new()
                .fill(mantle().lerp_to_gamma(color_of(&draft.color), 0.10))
                .stroke(egui::Stroke::new(1.0, surface0().linear_multiply(0.6)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.title)
                            .hint_text("Nova nota")
                            .font(bold(13.0))
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY),
                    );
                });
        }

        if !keyboard {
        let mut group_opened_now = false;
        let mut field_focused = false;
        let mut group_toggle = false;
        let mut group_box = egui::Rect::NOTHING;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut apply = false;
            let frame = egui::Frame::new()
                .fill(mantle().linear_multiply(0.6))
                .stroke(egui::Stroke::new(1.0, surface0().linear_multiply(0.6)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 3));
            let out = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = fs(4.0);
                    let arrow = fs(16.0);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut draft.group)
                            .font(egui::TextStyle::Small)
                            .frame(egui::Frame::NONE)
                            .desired_width(fs(78.0)),
                    );
                    if draft.group.is_empty() && !field.has_focus() {
                        ui.painter().text(
                            field.rect.left_center() + egui::vec2(fs(2.0), 0.0),
                            egui::Align2::LEFT_CENTER,
                            "Grupo",
                            FontId::proportional(fs(10.5)),
                            overlay(),
                        );
                    }
                    field_focused = field.has_focus();
                    if field.has_focus()
                        && !self.group_open
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        apply = true;
                    }
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(arrow, fs(20.0)), egui::Sense::click());
                    let color = if self.group_open {
                        mauve()
                    } else if response.hovered() {
                        ink()
                    } else {
                        overlay()
                    };
                    if self.group_open || response.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(4), surface0().linear_multiply(0.7));
                    }
                    paint_icon(ui.painter(), rect, Icon::Chevron, color);
                    if response.on_hover_text("Lista de grupos").clicked() {
                        group_toggle = true;
                    }
                });
            });
            group_box = out.response.rect;
            if group_toggle {
                self.group_open = !self.group_open;
                self.group_anchor = egui::pos2(group_box.left(), group_box.bottom() + 4.0);
                self.group_width = group_box.width();
                self.group_highlight = if draft.group.trim().is_empty() {
                    0
                } else {
                    self.groups()
                        .iter()
                        .position(|group| group == draft.group.trim())
                        .map(|index| index + 1)
                        .unwrap_or(0)
                };
                group_opened_now = self.group_open;
            }
            if apply {
                self.group_open = false;
                let name = draft.group.trim().to_string();
                if draft.group != name {
                    draft.group = name;
                    self.last_edit = Some(Instant::now());
                }
            }
            ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        });
        if self.group_open
            && ui.ctx().input(|input| input.smooth_scroll_delta.length() > 1.0)
            && !ui
                .ctx()
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|pos| self.group_rect.contains(pos))
        {
            self.group_open = false;
        }
        if self.group_open {
            let groups: Vec<String> = self.groups();
            let total = groups.len() + 1;
            if self.group_highlight >= total {
                self.group_highlight = total - 1;
            }
            if !field_focused {
                if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
                    self.group_highlight = (self.group_highlight + 1).min(total - 1);
                }
                if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
                    self.group_highlight = self.group_highlight.saturating_sub(1);
                }
            }
            let width = self
                .group_width
                .max(fs(180.0))
                .min((ui.ctx().content_rect().width() - fs(16.0)).max(fs(180.0)));
            let anchor = egui::pos2(
                self.group_anchor
                    .x
                    .min(ui.ctx().content_rect().right() - width - fs(8.0)),
                self.group_anchor.y,
            );
            let mut chosen: Option<String> = None;
            let area = egui::Area::new(egui::Id::new("grupo-lista"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(mantle())
                        .stroke(egui::Stroke::new(1.0, surface1().linear_multiply(0.8)))
                        .corner_radius(CornerRadius::same(8))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 12,
                            spread: 0,
                            color: Color32::from_black_alpha(90),
                        })
                        .inner_margin(egui::Margin::symmetric(6, 5))
                        .show(ui, |ui| {
                            ui.set_width(width - fs(12.0));
                            egui::ScrollArea::vertical()
                                .max_height(fs(212.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = fs(2.0);
                                    let row_w = ui.available_width();
                                    let mut row = |ui: &mut egui::Ui,
                                                   index: usize,
                                                   label: &str|
                                     -> bool {
                                        let (rect, response) = ui.allocate_exact_size(
                                            egui::vec2(row_w, fs(22.0)),
                                            egui::Sense::click(),
                                        );
                                        let selected = index == self.group_highlight;
                                        if selected || response.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(5),
                                                if selected {
                                                    mauve().linear_multiply(0.22)
                                                } else {
                                                    surface0().linear_multiply(0.7)
                                                },
                                            );
                                        }
                                        let color = if selected { ink() } else { subtext() };
                                        let galley = ui.painter().layout_no_wrap(
                                            label.to_owned(),
                                            FontId::proportional(fs(11.5)),
                                            color,
                                        );
                                        ui.painter().with_clip_rect(rect).galley(
                                            egui::pos2(
                                                rect.left() + fs(8.0),
                                                rect.center().y - galley.size().y * 0.5,
                                            ),
                                            galley,
                                            color,
                                        );
                                        response.clicked()
                                    };
                                    if row(ui, 0, "sem grupo") {
                                        chosen = Some(String::new());
                                    }
                                    for (index, group) in groups.iter().enumerate() {
                                        if row(ui, index + 1, group) {
                                            chosen = Some(group.clone());
                                        }
                                    }
                                });
                        });
                });
            self.group_rect = area.response.rect;
            let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if enter && !field_focused {
                if self.group_highlight == 0 {
                    chosen = Some(String::new());
                } else if let Some(group) = groups.get(self.group_highlight - 1) {
                    chosen = Some(group.clone());
                }
            }
            let clicked_outside = ui.ctx().input(|input| input.pointer.any_click())
                && !area.response.rect.contains(
                    ui.ctx()
                        .input(|input| input.pointer.interact_pos())
                        .unwrap_or(egui::Pos2::ZERO),
                );
            if !group_opened_now
                && (clicked_outside
                    || ui.ctx().input(|input| input.key_pressed(egui::Key::Escape)))
            {
                self.group_open = false;
            }
            if let Some(group) = chosen {
                self.group_open = false;
                if draft.group != group {
                    draft.group = group;
                    self.last_edit = Some(Instant::now());
                }
            }
        }
        }

        #[cfg(not(target_os = "android"))]
        {
            color_swatches(ui, &mut draft.color);
        }

        if !draft.remind_at.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = fs(5.0);
                let chip = egui::Button::new(
                    RichText::new(format!("lembrete · {}", pretty_remind(&draft.remind_at)))
                        .size(fs(10.5))
                        .color(yellow()),
                )
                .fill(yellow().linear_multiply(0.12))
                .corner_radius(CornerRadius::same(5));
                if ui.add(chip).on_hover_text("Editar lembrete").clicked() {
                    self.open_reminder(&draft, ui);
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("limpar").size(fs(9.5)).color(overlay()),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    draft.remind_at.clear();
                    self.reminders_open = false;
                    self.last_edit = Some(Instant::now());
                }
            });
        }

        let bold_on = ed.mark_active(Mark::Bold);
        let strike_on = ed.mark_active(Mark::Strike);
        let under_on = ed.mark_active(Mark::Underline);
        let code_on = ed.mark_active(Mark::Code);
        let kind = ed.block_kind();
        let bullet_on = kind == Kind::Bullet;
        let ordered_on = kind == Kind::Ordered;
        let task_on = matches!(kind, Kind::Task(_));
        let head_on = matches!(kind, Kind::H1 | Kind::H2 | Kind::H3);
        let mut mark_action: Option<Mark> = None;
        let mut kind_action: Option<Kind> = None;
        let mut capture = false;
        let toolbar_visible =
            !keyboard && (!cfg!(target_os = "android") || self.toolbar_open);
        if toolbar_visible {
            let frame = egui::Frame::new();
            let frame = if cfg!(target_os = "android") {
                frame.inner_margin(egui::Margin::symmetric(0, 0))
            } else {
                frame
                    .fill(mantle().linear_multiply(0.6))
                    .stroke(egui::Stroke::new(1.0, surface0().linear_multiply(0.6)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(4, 2))
            };
            let toolbar_epoch = self.toolbar_epoch;
            frame.show(ui, |ui| {
                let mut tools = |ui: &mut egui::Ui| {
                            if tool_button(ui, Tool::Bold, bold_on, "Negrito (Ctrl+B)") {
                                mark_action = Some(Mark::Bold);
                            }
                            if tool_button(ui, Tool::Strike, strike_on, "Tachado (Ctrl+Shift+X)") {
                                mark_action = Some(Mark::Strike);
                            }
                            if tool_button(ui, Tool::Underline, under_on, "Sublinhado (Ctrl+U)") {
                                mark_action = Some(Mark::Underline);
                            }
                            if tool_button(ui, Tool::Code, code_on, "Código (Ctrl+E)") {
                                mark_action = Some(Mark::Code);
                            }
                            if tool_button(
                                ui,
                                Tool::Bullet,
                                bullet_on,
                                "Lista com marcadores (Ctrl+Shift+8)",
                            ) {
                                kind_action = Some(Kind::Bullet);
                            }
                            if tool_button(
                                ui,
                                Tool::Ordered,
                                ordered_on,
                                "Lista numerada (Ctrl+Shift+7)",
                            ) {
                                kind_action = Some(Kind::Ordered);
                            }
                            if tool_button(
                                ui,
                                Tool::Task,
                                task_on,
                                "Lista de tarefas (Ctrl+Shift+9)",
                            ) {
                                kind_action = Some(Kind::Task(false));
                            }
                            if tool_button(ui, Tool::Heading, head_on, "Título") {
                                kind_action = Some(Kind::H2);
                            }
                            if tool_button(ui, Tool::Camera, false, "Capturar janela ativa") {
                                capture = true;
                            }
                            if tool_button(ui, Tool::Bell, self.reminders_open, "Lembrete") {
                                self.open_reminder(&draft, ui);
                            }
                };
                #[cfg(target_os = "android")]
                egui::ScrollArea::horizontal()
                    .id_salt(("editor-tools", toolbar_epoch))
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                    )
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = fs(2.0);
                            tools(ui);
                        });
                    });
                #[cfg(not(target_os = "android"))]
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = fs(2.0);
                    tools(ui);
                });
            });
        }
        if self.reminders_open {
            self.reminder_popup(ui, &mut draft);
        }
        if let Some(mark) = mark_action {
            ed.toggle_mark(mark);
            self.last_edit = Some(Instant::now());
            self.focus_body = true;
        }
        if let Some(kind) = kind_action {
            ed.set_kind(kind);
            self.last_edit = Some(Instant::now());
            self.focus_body = true;
        }
        if capture {
            self.capture_into(&mut draft, &mut ed);
            self.focus_body = true;
        }
        if !self.raw_md {
            let held = crate::platform::ctrl_v_down();
            let just_pasted = held && !self.paste_down;
            self.paste_down = held;
            if (just_pasted
                || ui.input(|input| {
                    input.modifiers.command
                        && !input.modifiers.alt
                        && input.key_pressed(egui::Key::V)
                }))
                && self.paste_image(&mut draft, &mut ed, false)
            {
                self.focus_body = true;
            }
            let dropped = ui.input(|input| input.raw.dropped_files.clone());
            for file in dropped {
                let path = file.path();
                if let Some((src, alt)) = self.image_file(path) {
                    ed.insert_image(&src, &alt);
                    self.focus_body = true;
                    continue;
                }
                if let Ok(bytes) = file.bytes() {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("imagem")
                        .to_string();
                    if let Ok(src) = self.image_bytes(&bytes, &name) {
                        let alt = Path::new(&name)
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                            .unwrap_or("imagem")
                            .to_string();
                        ed.insert_image(&src, &alt);
                        self.focus_body = true;
                    }
                }
            }
        }

        let footer_height = if cfg!(target_os = "android") {
            fs(52.0)
        } else {
            fs(30.0)
        };
        let body_height = (ui.available_height() - footer_height).max(fs(120.0));
        let mut image_action: Option<crate::editor::Action> = None;
        egui::Frame::new()
            .fill(mantle().linear_multiply(0.6))
            .stroke(egui::Stroke::new(1.0, surface0().linear_multiply(0.6)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_min_height(body_height);
                ui.set_max_height(body_height);
                egui::ScrollArea::vertical()
                    .id_salt("editor-body")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        if self.raw_md {
                            let rows = (draft.body.lines().count() + 1).clamp(6, 40) as usize;
                            let output = egui::TextEdit::multiline(&mut draft.body)
                                .hint_text("Markdown cru…")
                                .desired_width(ui.available_width() - fs(14.0))
                                .desired_rows(rows)
                                .frame(egui::Frame::NONE)
                                .font(egui::TextStyle::Monospace)
                                .show(ui);
                            if output.response.changed() {
                                self.last_edit = Some(Instant::now());
                            }
                        } else {
                            if self.focus_body {
                                ui.memory_mut(|memory| {
                                    memory.request_focus(egui::Id::new("rich-editor"))
                                });
                                self.focus_body = false;
                            }
                            let list = ed.doc.image_list();
                            let mut textures = std::collections::HashMap::new();
                            for src in list {
                                if let Some(path) = resolve_image(&draft.path, &src) {
                                    if let Some(texture) = self.texture_for(ui.ctx(), &path) {
                                        textures.insert(src, texture);
                                    }
                                }
                            }
                            let before = ed.markdown();
                            image_action = ed.view(ui, &textures);
                            draft.body = ed.markdown();
                            if before != draft.body {
                                self.last_edit = Some(Instant::now());
                            }
                        }
                    });
            });
        if let Some(action) = image_action {
            self.handle_image_action(action, &mut ed);
        }

        if reparse {
            ed.reset(&draft.body);
        }
        if !self.raw_md {
            draft.body = ed.markdown();
        }
        self.ed = Some(ed);
        self.draft = Some(draft);
        if save {
            self.save_draft();
        }
        if back {
            self.request_back(ui.ctx());
        }
    }

    fn handle_image_action(&mut self, action: crate::editor::Action, ed: &mut Editor) {
        match action {
            crate::editor::Action::Image(src) => {
                let Some(draft) = self.draft.as_ref() else {
                    return;
                };
                let Some(path) = resolve_image(&draft.path, &src) else {
                    self.notice = Some(("imagem não encontrada".into(), Instant::now()));
                    return;
                };
                if !path.exists() {
                    self.notice = Some(("imagem não encontrada".into(), Instant::now()));
                    return;
                }
                let alt = ed
                    .doc
                    .blocks
                    .iter()
                    .find_map(|block| {
                        block
                            .image
                            .as_ref()
                            .filter(|image| image.src == src)
                            .map(|image| image.alt.clone())
                    })
                    .unwrap_or_default();
                self.viewer = Some(Viewer {
                    src,
                    alt,
                    path,
                    opened: Instant::now(),
                });
            }
            crate::editor::Action::OpenImage(src) => {
                if let Some(draft) = self.draft.as_ref() {
                    if let Some(path) = resolve_image(&draft.path, &src) {
                        open_in_explorer(&path);
                    }
                }
            }
            crate::editor::Action::DeleteImage(src) => {
                let Some(draft) = self.draft.as_ref() else {
                    return;
                };
                let path = resolve_image(&draft.path, &src);
                ed.remove_image(&src);
                if let Some(path) = path {
                    let used_elsewhere = self.notes.iter().any(|note| {
                        note.id != draft.id
                            && crate::markdown::image_refs(&note.body)
                                .iter()
                                .any(|(_, other, _, _)| {
                                    resolve_image(&note.path, other).as_deref() == Some(path.as_path())
                                })
                    });
                    if !used_elsewhere {
                        let _ = fs::remove_file(&path);
                        self.images.remove(&path);
                    }
                }
                self.last_edit = Some(Instant::now());
            }
            _ => {}
        }
    }

    fn image_bytes(&mut self, bytes: &[u8], name: &str) -> Result<String, String> {
        let ext = image_ext(bytes, name);
        self.store_image(bytes, ext)
    }

    fn image_file(&mut self, path: &Path) -> Option<(String, String)> {
        let bytes = fs::read(path).ok()?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("imagem");
        if !looks_like_image(&bytes, name) {
            return None;
        }
        let alt = Path::new(name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("imagem")
            .to_string();
        self.image_bytes(&bytes, name).ok().map(|src| (src, alt))
    }


    fn pin_set(&self) -> bool {
        !self.settings.pin_check.is_empty()
    }

    fn section(ui: &mut egui::Ui, title: &str) {
        ui.add_space(8.0);
        ui.label(
            RichText::new(title.to_uppercase())
                .size(fs(10.0))
                .font(bold(10.0))
                .color(overlay()),
        );
        ui.add_space(2.0);
    }


    fn protected_preview_window(&mut self, ctx: &egui::Context) {
        let Some((id, title, body)) = self.protected_preview.clone() else {
            return;
        };
        let mut open = true;
        let mut close = false;
        let mut restore = false;
        egui::Window::new("Nota protegida")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(fs(300.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(&title)
                        .size(fs(14.0))
                        .font(bold(14.0))
                        .color(ink()),
                );
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(fs(320.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&body).size(fs(12.0)).color(subtext()),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Fechar").clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Restaurar").clicked() {
                            restore = true;
                        }
                    });
                });
            });
        if restore {
            self.restore_note(&id);
            self.protected_preview = None;
            return;
        }
        if close || !open {
            self.protected_preview = None;
        }
    }

    fn settings_screen(&mut self, root: &mut egui::Ui) {
        let ctx_owned = root.ctx().clone();
        let ctx = &ctx_owned;
        if self.root_input.is_empty() {
            self.root_input = self.settings.notes_root.clone().unwrap_or_default();
        }
        self.hidden_notes = all_notes(&self.dir)
            .into_iter()
            .filter(|note| note.hidden)
            .collect();

        let mut close = false;
        egui::Panel::top("settings-top")
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad_top()))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Configurações")
                            .size(fs(13.0))
                            .font(bold(13.0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Fechar").clicked() {
                            close = true;
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(mantle()).inner_margin(pad()))
            .show(root, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        Self::section(ui, "Aparência");
                        let width = (ui.available_width() - 2.0).max(120.0);
                        ui.label(RichText::new("Tema").size(fs(12.0)).color(subtext()));
                        ui.add_space(2.0);
                        let label = match self.settings.theme.as_str() {
                            "latte" => "Catppuccin Latte (claro)",
                            "breeze" => "Breeze Dark",
                            _ => "Catppuccin Mocha",
                        };
                        egui::ComboBox::from_id_salt("theme")
                            .width(width)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for (id, name) in [
                                    ("mocha", "Catppuccin Mocha"),
                                    ("latte", "Catppuccin Latte (claro)"),
                                    ("breeze", "Breeze Dark"),
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.theme,
                                            id.to_string(),
                                            name,
                                        )
                                        .changed()
                                    {
                                        save_settings(&self.settings);
                                    }
                                }
                            });

                        ui.add_space(6.0);
                        ui.label(RichText::new("Animação").size(fs(12.0)).color(subtext()));
                        ui.add_space(2.0);
                        let label = match self.settings.motion.as_str() {
                            "off" => "Desligado",
                            "fast" => "Ágil",
                            "smooth" => "Sereno",
                            "slow" => "Cadenciado",
                            _ => "Fluido",
                        };
                        egui::ComboBox::from_id_salt("motion")
                            .width(width)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for (id, name) in [
                                    ("off", "Desligado"),
                                    ("fast", "Ágil"),
                                    ("fluid", "Fluido"),
                                    ("smooth", "Sereno"),
                                    ("slow", "Cadenciado"),
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.motion,
                                            id.to_string(),
                                            name,
                                        )
                                        .changed()
                                    {
                                        save_settings(&self.settings);
                                    }
                                }
                            });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Tamanho da fonte")
                                    .size(fs(12.0))
                                    .color(subtext()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{}%", display_scale(self.settings.font_scale)))
                                            .size(fs(10.0))
                                            .color(overlay()),
                                    );
                                },
                            );
                        });
                        ui.spacing_mut().slider_width = width;
                        if ui
                            .add(
                                egui::Slider::new(&mut self.settings.font_scale, 80..=200)
                                    .step_by(5.0)
                                    .show_value(false),
                            )
                            .changed()
                        {
                            save_settings(&self.settings);
                        }

                        Self::section(ui, "Janela");
                        ui.label(
                            RichText::new("Ao minimizar").size(fs(12.0)).color(subtext()),
                        );
                        ui.add_space(2.0);
                        let label = if self.settings.minimize_mode == "hide" {
                            "Só ocultar"
                        } else {
                            "Bolinha (Kami)"
                        };
                        if true {
                            egui::ComboBox::from_id_salt("minimize")
                                .width(width)
                                .selected_text(label)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.minimize_mode,
                                            "bubble".to_string(),
                                            "Bolinha (Kami)",
                                        )
                                        .changed()
                                        || ui
                                            .selectable_value(
                                                &mut self.settings.minimize_mode,
                                                "hide".to_string(),
                                                "Só ocultar",
                                            )
                                            .changed()
                                    {
                                        save_settings(&self.settings);
                                    }
                                });
                        } else if crate::platform::layer_fallback() {
                            ui.label(RichText::new(label).size(fs(12.0)).color(subtext()));
                            ui.label(
                                RichText::new(
                                    "Sem layer-shell neste compositor: a janela fica solta, sem reservar espaço.",
                                )
                                .size(fs(10.0))
                                .color(peach()),
                            );
                        }
                        ui.add_space(4.0);

                        if ui
                            .checkbox(&mut self.settings.autostart, "Abrir com o sistema")
                            .changed()
                        {
                            crate::platform::set_autostart(self.settings.autostart);
                            save_settings(&self.settings);
                        }
                        ui.label(
                            RichText::new("Inicia oculto na bandeja.")
                                .size(fs(10.0))
                                .color(overlay()),
                        );

                        ui.add_space(4.0);

                        Self::section(ui, "Notas");
                        ui.label(RichText::new("Pasta das notas").size(fs(12.0)).color(subtext()));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.root_input)
                                    .hint_text(self.dir.display().to_string())
                                    .desired_width(170.0),
                            );
                            if ui.button("Aplicar").clicked() {
                                let value = self.root_input.trim().to_string();
                                self.settings.notes_root = if value.is_empty() {
                                    None
                                } else {
                                    Some(value)
                                };
                                save_settings(&self.settings);
                                self.dir = notes_dir(&self.settings);
                                let _ = fs::create_dir_all(&self.dir);
                                self.restart_watcher();
                                self.refresh();
                            }
                            if ui.button("Abrir").clicked() {
                                let _ = std::process::Command::new("explorer")
                                    .arg(&self.dir)
                                    .spawn();
                            }
                        });
                        ui.label(
                            RichText::new(self.dir.display().to_string())
                                .size(fs(9.0))
                                .color(overlay()),
                        );

                        if ui
                            .checkbox(&mut self.settings.autosave, "Salvamento automático")
                            .changed()
                        {
                            save_settings(&self.settings);
                        }
                        ui.label(
                            RichText::new(if self.settings.autosave {
                                "Ligado: grava sozinho depois de editar."
                            } else {
                                "Desligado: só grava ao clicar em Salvar."
                            })
                            .size(fs(10.0))
                            .color(overlay()),
                        );

                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(base())
                            .stroke(egui::Stroke::new(1.0, surface0().linear_multiply(0.6)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let unlocked = self.vault.is_some();
                                    let pose = if unlocked {
                                        self.kami_tex(ui.ctx(), "feliz", fs(26.0))
                                    } else {
                                        self.kami_tex(ui.ctx(), "bloqueado", fs(26.0))
                                    };
                                    if let Some(pose) = pose {
                                        ui.add(
                                            egui::Image::new(&pose)
                                                .fit_to_exact_size(egui::vec2(fs(26.0), fs(26.0))),
                                        );
                                    }
                                    let (lock_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        lock_rect,
                                        Icon::Lock,
                                        if self.pin_set() { peach() } else { overlay() },
                                    );
                                    ui.label(
                                        RichText::new("Notas protegidas")
                                            .size(fs(12.0))
                                            .color(subtext()),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let count = self.hidden_notes.len().to_string();
                                            let text = ui.painter().layout_no_wrap(
                                                count,
                                                FontId::proportional(fs(9.0)),
                                                subtext(),
                                            );
                                            let size = text.size() + egui::vec2(10.0, 4.0);
                                            let (rect, _) = ui.allocate_exact_size(
                                                size,
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(4),
                                                surface0(),
                                            );
                                            ui.painter().galley(
                                                rect.center() - text.size() / 2.0,
                                                text,
                                                subtext(),
                                            );
                                        },
                                    );
                                });
                                if !self.pin_set() {
                                    ui.label(
                                        RichText::new(
                                            "Proteger uma nota cifra o conteúdo com o PIN. Sem ele, não há como ler.",
                                        )
                                        .size(fs(10.0))
                                        .color(overlay()),
                                    );
                                    if ui.button("Criar PIN").clicked() {
                                        self.pin_action = Some(PinAction::Create);
                                        self.pin_input.clear();
                                    }
                                } else if self.vault.is_some() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("desbloqueado")
                                                .size(fs(10.0))
                                                .color(green()),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("Travar").clicked() {
                                                    self.vault = None;
                                                    self.refresh();
                                                }
                                                if ui.button("Remover").clicked() {
                                                    self.pin_action = Some(PinAction::Remove);
                                                    self.pin_input.clear();
                                                }
                                                if ui.button("Alterar").clicked() {
                                                    self.pin_action = Some(PinAction::Change);
                                                    self.pin_input.clear();
                                                }
                                            },
                                        );
                                    });
                                    if self.hidden_notes.is_empty() {
                                        ui.label(
                                            RichText::new(
                                                "Nenhuma nota protegida. Botão direito na nota → Proteger.",
                                            )
                                            .size(fs(10.0))
                                            .color(overlay()),
                                        );
                                    } else {
                                        let hidden = self.hidden_notes.clone();
                                        ui.style_mut().wrap_mode =
                                            Some(egui::TextWrapMode::Extend);
                                        for note in hidden {
                                            ui.horizontal(|ui| {
                                                let reserve = fs(150.0);
                                                let max = (ui.available_width() - reserve)
                                                    .max(fs(60.0));
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(max, fs(20.0)),
                                                    egui::Layout::left_to_right(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(cut(
                                                                    &note.title,
                                                                    22,
                                                                ))
                                                                .size(fs(10.0))
                                                                .color(subtext()),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui.button("Restaurar").clicked() {
                                                            self.restore_note(&note.id);
                                                        }
                                                        if ui.button("Mostrar").clicked() {
                                                            self.reveal_note(&note.id);
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    }
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} nota(s) cifrada(s) — 4 erros apagam",
                                                self.hidden_notes.len()
                                            ))
                                            .size(fs(10.0))
                                            .color(subtext()),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("Desbloquear").clicked() {
                                                    self.pin_action = Some(PinAction::Unlock);
                                                    self.pin_input.clear();
                                                }
                                            },
                                        );
                                    });

                                }
                            });

                        Self::section(ui, "Integração IA");
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Texto para colar na sua IA")
                                    .size(fs(12.0))
                                    .color(subtext()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Copiar").clicked() {
                                        ui.ctx().copy_text(Self::AI_PROMPT.to_string());
                                        self.notice =
                                            Some(("Prompt copiado".into(), Instant::now()));
                                    }
                                },
                            );
                        });
                        egui::Frame::new()
                            .fill(base().linear_multiply(0.6))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Cole este texto na IA que você usa: ela instala o HashiMemo e uma skill de notas no ambiente dela.",
                                    )
                                    .size(fs(10.0))
                                    .color(subtext()),
                                );
                                ui.separator();
                                ui.label(
                                    RichText::new(Self::AI_PROMPT)
                                        .size(fs(10.0))
                                        .color(subtext()),
                                );
                            });

                        Self::section(ui, "Sobre");
                        let rows = [
                            ("Mostrar/ocultar", self.settings.hotkey.clone()),
                            ("Voltar ao rail", "Esc".to_string()),
                            ("Versão", format!("{} · build {}", env!("CARGO_PKG_VERSION"), env!("BUILD_STAMP"))),
                        ];
                        for (label, value) in rows {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(label).size(fs(10.0)).color(overlay()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(value)
                                                .size(fs(10.0))
                                                .color(subtext()),
                                        );
                                    },
                                );
                            });
                        }
                    });
            });

        if close {
            self.settings_open = false;
        }
    }
    fn pin_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pin_action else {
            self.pin_opened_at = None;
            return;
        };
        let first = self.pin_opened_at.is_none();
        if first {
            self.pin_opened_at = Some(Instant::now());
            self.pin_msg = None;
            self.pin_shake = None;
            self.pin_input.clear();
        }
        let title = match action {
            PinAction::Create => "Criar PIN",
            PinAction::Unlock => "Desbloquear",
            PinAction::Change => "Alterar PIN",
            PinAction::Remove => "Remover PIN",
        };
        let subtitle = match action {
            PinAction::Create => "proteja as notas com 4 a 8 dígitos",
            PinAction::Unlock => "digite o PIN do cofre",
            PinAction::Change => "informe o novo PIN (4 a 8 dígitos)",
            PinAction::Remove => "confirme o PIN atual",
        };

        let screen = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("pin-dim"),
        ))
        .rect_filled(screen, 0.0, Color32::from_black_alpha(130));

        let shake = self
            .pin_shake
            .map(|at| {
                let elapsed = at.elapsed().as_secs_f32();
                if elapsed > 0.3 {
                    0.0
                } else {
                    (elapsed * 55.0).sin() * 5.0 * (1.0 - elapsed / 0.3)
                }
            })
            .unwrap_or(0.0);
        if shake.abs() > 0.1 {
            ctx.request_repaint();
        }
        let card = egui::vec2(fs(310.0), fs(236.0));
        let pos = screen.center() - card * 0.5 + egui::vec2(shake, 0.0);

        let mut run = false;
        let mut cancel = false;
        let area = egui::Area::new(egui::Id::new("pin-card"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(mantle())
                    .stroke(egui::Stroke::new(1.0, surface1().linear_multiply(0.9)))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .inner_margin(egui::Margin::symmetric(20, 18))
                    .show(ui, |ui| {
                        ui.set_width(fs(270.0));
                        ui.vertical_centered(|ui| {
                            if let Some(kami) = self.kami_tex(ui.ctx(), "bloqueado", fs(54.0)) {
                                let image = ui.add(
                                    egui::Image::new(&kami)
                                        .fit_to_exact_size(egui::vec2(fs(54.0), fs(54.0))),
                                );
                                let badge = image.rect.center()
                                    + egui::vec2(fs(20.0), fs(18.0));
                                ui.painter().circle_filled(badge, fs(9.0), surface0());
                                ui.painter().circle_stroke(
                                    badge + egui::vec2(0.0, -fs(2.0)),
                                    fs(3.2),
                                    egui::Stroke::new(1.2, mauve()),
                                );
                                ui.painter().rect_filled(
                                    egui::Rect::from_center_size(
                                        badge + egui::vec2(0.0, fs(2.4)),
                                        egui::vec2(fs(8.0), fs(6.4)),
                                    ),
                                    CornerRadius::same(2),
                                    mauve(),
                                );
                            }
                            ui.add_space(fs(6.0));
                            ui.label(RichText::new(title).size(fs(14.0)).color(ink()));
                            ui.label(
                                RichText::new(subtitle).size(fs(10.0)).color(overlay()),
                            );
                            ui.add_space(fs(8.0));
                            let entry = ui.add_sized(
                                [fs(150.0), fs(28.0)],
                                egui::TextEdit::singleline(&mut self.pin_input)
                                    .password(true)
                                    .font(egui::TextStyle::Body)
                                    .horizontal_align(egui::Align::Center),
                            );
                            if !entry.has_focus() && self.pin_input.is_empty() {
                                entry.request_focus();
                            }
                            if entry.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                            {
                                run = true;
                            }
                            if let Some(message) = self.pin_msg.clone() {
                                ui.add_space(fs(4.0));
                                ui.label(
                                    RichText::new(message).size(fs(10.0)).color(red()),
                                );
                                ui.add_space(fs(2.0));
                            }
                            ui.add_space(fs(8.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = fs(8.0);
                                let shift = (ui.available_width() - fs(150.0)) * 0.5;
                                ui.add_space(shift.max(0.0));
                                if pill_button(ui, "Confirmar", true) {
                                    run = true;
                                }
                                if pill_button(ui, "Cancelar", false) {
                                    cancel = true;
                                }
                            });
                        });
                    });
            });
        let rect = area.response.rect;
        let recent = self
            .pin_opened_at
            .map(|when| when.elapsed() < Duration::from_millis(250))
            .unwrap_or(false);
        let outside = ctx.input(|input| {
            input.pointer.primary_clicked()
                && input
                    .pointer
                    .interact_pos()
                    .map(|pos| !rect.contains(pos))
                    .unwrap_or(false)
        });
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) || (outside && !recent) {
            cancel = true;
        }
        if run {
            self.apply_pin(action);
        }
        if cancel {
            self.pin_action = None;
            self.pin_input.clear();
            self.pin_msg = None;
            self.pending_protect = None;
        }
    }

    fn apply_pin(&mut self, action: PinAction) {
        let pin = self.pin_input.trim().to_string();
        if !crate::secure::check_digits(&pin) {
            self.pin_msg = Some("use de 4 a 8 dígitos".into());
            self.pin_shake = Some(Instant::now());
            return;
        }
        match action {
            PinAction::Create => {
                let Some(salt) = crate::secure::new_salt() else { return };
                let Some(key) = crate::secure::derive(&pin, &salt) else { return };
                let Some(check) = crate::secure::encrypt(&key, "ok") else { return };
                self.settings.pin_salt = salt;
                self.settings.pin_check = check;
                self.settings.pin_fails = 0;
                self.settings.pin_fail_at.clear();
                save_settings(&self.settings);
                self.vault = Some(key);
                self.pin_action = None;
                self.pin_input.clear();
                self.notice = Some(("PIN criado".into(), Instant::now()));
                if let Some(id) = self.pending_protect.clone() {
                    self.encrypt_note(&id);
                }
            }
            PinAction::Unlock => {
                let key = crate::secure::derive(&pin, &self.settings.pin_salt);
                let ok = key
                    .and_then(|key| crate::secure::decrypt(&key, &self.settings.pin_check))
                    .map(|text| text == "ok")
                    .unwrap_or(false);
                if ok {
                    self.vault = key;
                    self.settings.pin_fails = 0;
                    self.settings.pin_fail_at.clear();
                    save_settings(&self.settings);
                    self.pin_action = None;
                    self.pin_input.clear();
                    self.refresh();
                    self.flash_at = Some(Instant::now());
                    if let Some(id) = self.pending_protect.clone() {
                        self.encrypt_note(&id);
                    }
                } else {
                    self.pin_msg = Some("PIN incorreto".into());
                    self.pin_shake = Some(Instant::now());
                    let expired = time::OffsetDateTime::parse(
                        &self.settings.pin_fail_at,
                        &time::format_description::well_known::Rfc3339,
                    )
                    .map(|when| {
                        (time::OffsetDateTime::now_utc() - when).whole_seconds() > 30
                    })
                    .unwrap_or(true);
                    if expired {
                        self.settings.pin_fails = 0;
                    }
                    self.settings.pin_fails += 1;
                    self.settings.pin_fail_at = time::OffsetDateTime::now_utc()
                        .format(&time::format_description::well_known::Rfc3339)
                        .unwrap_or_default();
                    if self.settings.pin_fails >= 4 {
                        self.wipe_protected();
                        self.notice = Some((
                            "4 erros: notas protegidas apagadas".into(),
                            Instant::now(),
                        ));
                    } else {
                        self.notice = Some((
                            format!(
                                "PIN incorreto ({} de 4)",
                                self.settings.pin_fails
                            ),
                            Instant::now(),
                        ));
                    }
                    save_settings(&self.settings);
                    self.pin_input.clear();
                }
            }
            PinAction::Change => {
                let Some(old) = self.vault else {
                    self.notice = Some(("Desbloqueie antes de alterar".into(), Instant::now()));
                    return;
                };
                let Some(salt) = crate::secure::new_salt() else { return };
                let Some(key) = crate::secure::derive(&pin, &salt) else { return };
                let notes: Vec<Note> = all_notes(&self.dir)
                    .into_iter()
                    .filter(|note| note.hidden)
                    .collect();
                for mut note in notes {
                    if let Some(title) = crate::secure::decrypt(&old, &note.secret_title) {
                        note.secret_title = crate::secure::encrypt(&key, &title).unwrap_or_default();
                    }
                    if let Some(body) = crate::secure::decrypt(&old, &note.secret_body) {
                        note.secret_body = crate::secure::encrypt(&key, &body).unwrap_or_default();
                    }
                    let _ = save_note(&mut note);
                }
                self.settings.pin_salt = salt;
                self.settings.pin_check = crate::secure::encrypt(&key, "ok").unwrap_or_default();
                save_settings(&self.settings);
                self.vault = Some(key);
                self.pin_action = None;
                self.pin_input.clear();
                self.notice = Some(("PIN alterado".into(), Instant::now()));
            }
            PinAction::Remove => {
                let Some(key) = self.vault else {
                    self.notice = Some(("Desbloqueie antes de remover".into(), Instant::now()));
                    return;
                };
                let notes: Vec<Note> = all_notes(&self.dir)
                    .into_iter()
                    .filter(|note| note.hidden)
                    .collect();
                let mut kept = 0usize;
                for mut note in notes {
                    let (Some(title), Some(body)) = (
                        crate::secure::decrypt(&key, &note.secret_title),
                        crate::secure::decrypt(&key, &note.secret_body),
                    ) else {
                        kept += 1;
                        continue;
                    };
                    note.title = title;
                    note.body = body;
                    note.protected = false;
                    note.hidden = false;
                    note.secret_title.clear();
                    note.secret_body.clear();
                    let _ = save_note(&mut note);
                }
                self.settings.pin_salt.clear();
                self.settings.pin_check.clear();
                self.settings.pin_fails = 0;
                save_settings(&self.settings);
                self.vault = None;
                self.pin_action = None;
                self.pin_input.clear();
                self.refresh();
                let text = if kept > 0 {
                    format!("PIN removido; {kept} nota(s) de outro PIN ficaram intactas")
                } else {
                    "PIN removido".into()
                };
                self.notice = Some((text, Instant::now()));
            }
        }
    }

    fn wipe_protected(&mut self) {
        let notes: Vec<Note> = all_notes(&self.dir)
            .into_iter()
            .filter(|note| note.hidden)
            .collect();
        for note in notes {
            let _ = fs::remove_file(&note.path);
        }
        self.settings.pin_salt.clear();
        self.settings.pin_check.clear();
        self.settings.pin_fails = 0;
        self.settings.pin_fail_at.clear();
        save_settings(&self.settings);
        self.vault = None;
        self.pin_action = None;
        self.pin_input.clear();
        self.refresh();
    }

    fn protect_note(&mut self, id: &str) {
        if !self.pin_set() {
            self.pending_protect = Some(id.to_string());
            self.pin_action = Some(PinAction::Create);
            self.pin_input.clear();
            self.notice = Some((
                "Crie um PIN de 4 a 8 dígitos para proteger".into(),
                Instant::now(),
            ));
            return;
        }
        if self.vault.is_none() {
            self.pending_protect = Some(id.to_string());
            self.pin_action = Some(PinAction::Unlock);
            self.pin_input.clear();
            return;
        }
        self.encrypt_note(id);
    }

    fn encrypt_note(&mut self, id: &str) {
        let Some(key) = self.vault else {
            return;
        };
        let Some(note) = self.notes.iter().find(|note| note.id == id).cloned() else {
            return;
        };
        let mut note = note;
        let (Some(title), Some(body)) = (
            crate::secure::encrypt(&key, &note.title),
            crate::secure::encrypt(&key, &note.body),
        ) else {
            self.notice = Some(("Falha ao cifrar a nota".into(), Instant::now()));
            return;
        };
        note.secret_title = title;
        note.secret_body = body;
        note.title = "Nota protegida".into();
        note.body = String::new();
        note.protected = true;
        note.hidden = true;
        let _ = save_note(&mut note);
        if self.draft.as_ref().map(|draft| draft.id.as_str()) == Some(id) {
            self.draft = None;
        }
        self.pending_protect = None;
        self.flash_at = Some(Instant::now());
        self.refresh();
        self.notice = Some(("Nota protegida".into(), Instant::now()));
    }

    fn reveal_note(&mut self, id: &str) {
        let Some(key) = self.vault else {
            self.notice = Some(("Desbloqueie o cofre primeiro".into(), Instant::now()));
            return;
        };
        let Some(note) = all_notes(&self.dir)
            .into_iter()
            .find(|note| note.id == id)
        else {
            return;
        };
        let (Some(title), Some(body)) = (
            crate::secure::decrypt(&key, &note.secret_title),
            crate::secure::decrypt(&key, &note.secret_body),
        ) else {
            self.notice = Some((
                "Não foi possível decifrar esta nota".into(),
                Instant::now(),
            ));
            return;
        };
        self.protected_preview = Some((id.to_string(), title, body));
    }

    fn restore_note(&mut self, id: &str) {
        let Some(key) = self.vault else {
            return;
        };
        let Some(mut note) = all_notes(&self.dir)
            .into_iter()
            .find(|note| note.id == id)
        else {
            return;
        };
        let (Some(title), Some(body)) = (
            crate::secure::decrypt(&key, &note.secret_title),
            crate::secure::decrypt(&key, &note.secret_body),
        ) else {
            self.notice = Some(("Não foi possível decifrar esta nota".into(), Instant::now()));
            return;
        };
        note.title = title;
        note.body = body;
        note.protected = false;
        note.hidden = false;
        note.secret_title.clear();
        note.secret_body.clear();
        let _ = save_note(&mut note);
        self.refresh();
        self.notice = Some(("Nota restaurada".into(), Instant::now()));
    }

    fn restart_watcher(&mut self) {
        let dir = self.dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(
            move |result: Result<notify::Event, notify::Error>| {
                if result.is_ok() {
                    let _ = tx.send(());
                }
            },
        )
        .ok();
        if let Some(reference) = watcher.as_mut() {
            let _ = reference.watch(&dir, notify::RecursiveMode::NonRecursive);
        }
        self.watcher = watcher;
        self.watch_rx = rx;
    }

    const AI_PROMPT: &'static str = "Instale e configure o HashiMemo neste ambiente.\n\n1. Descubra os caminhos padrão do sistema (apps instalados, skills do agente, documentos do usuário).\n2. Instale o HashiMemo (desktop, Windows ou Linux) e deixe o comando hashimemo no PATH.\n3. Crie a pasta de notas: um .md por nota com frontmatter YAML (title, group, color, pinned, hidden, remind_at, protected).\n4. Registre a skill de notas: listar/buscar/ler/criar/editar pela CLI (list, search, read, new, edit, context, path); guardar no grupo IA o que for para o usuário; nunca copiar senhas; notas com protected: true são cifradas.\n5. Confirme os caminhos, crie uma nota de teste no grupo IA e leia de volta.";

}

fn smart_range(body: &str, sel: (usize, usize)) -> (usize, usize) {
    let chars: Vec<char> = body.chars().collect();
    let mut a = sel.0.min(chars.len());
    let mut b = sel.1.min(chars.len()).max(a);
    if a != b {
        return (a, b);
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '-' || c == '\'';
    let mut start = a;
    let mut end = a;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    if start != end {
        return (start, end);
    }
    let mut line_start = a;
    while line_start > 0 && chars[line_start - 1] != '\n' {
        line_start -= 1;
    }
    let mut line_end = a;
    while line_end < chars.len() && chars[line_end] != '\n' {
        line_end += 1;
    }
    let line: String = chars[line_start..line_end].iter().collect();
    let trimmed = line.trim_start_matches([' ', '#', '>', '-', '*', '+']);
    let offset = line.chars().count() - trimmed.chars().count();
    a = line_start + offset;
    b = line_end;
    while b > a && chars[b - 1] == ' ' {
        b -= 1;
    }
    (a, b)
}

fn clock(created: &str) -> String {
    let format = time::format_description::parse("[day]/[month] [hour]:[minute]")
        .unwrap_or_default();
    let parsed = time::OffsetDateTime::parse(
        created,
        &time::format_description::well_known::Rfc3339,
    )
    .ok()
    .or_else(|| {
        time::PrimitiveDateTime::parse(
            created,
            &time::format_description::parse(
                "[year]-[month]-[day] [hour]:[minute]:[second]",
            )
            .unwrap_or_default(),
        )
        .ok()
        .map(|when| when.assume_utc())
    });
    parsed
        .map(|when| {
            when.to_offset(local_offset())
                .format(&format)
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

pub fn local_offset() -> time::UtcOffset {
    time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC)
}

fn local_now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc().to_offset(local_offset())
}

fn remind_view(iso: &str) -> Option<(i32, u8, u8, u8, u8)> {
    let when = time::OffsetDateTime::parse(iso, &time::format_description::well_known::Rfc3339)
        .ok()?
        .to_offset(local_offset());
    Some((
        when.year(),
        when.month() as u8,
        when.day(),
        when.hour(),
        when.minute(),
    ))
}

fn remind_iso(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> String {
    let Ok(month) = time::Month::try_from(month) else {
        return String::new();
    };
    let Some(date) = time::Date::from_calendar_date(year, month, day).ok() else {
        return String::new();
    };
    let Some(clock) = time::Time::from_hms(hour, minute, 0).ok() else {
        return String::new();
    };
    time::PrimitiveDateTime::new(date, clock)
        .assume_offset(local_offset())
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn pretty_remind(iso: &str) -> String {
    let Some((_, month, day, hour, minute)) = remind_view(iso) else {
        return String::new();
    };
    let names = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    let name = names
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{day:02} {name} · {hour:02}:{minute:02}")
}

fn month_name(month: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ];
    NAMES
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("")
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn weekday_first(year: i32, month: u8) -> u32 {
    let Ok(month) = time::Month::try_from(month) else {
        return 0;
    };
    time::Date::from_calendar_date(year, month, 1)
        .map(|date| date.weekday().number_days_from_monday() as u32)
        .unwrap_or(0)
}


fn marker_active(body: &str, sel: (usize, usize), before: &str, after: &str) -> bool {
    let (a, b) = smart_range(body, sel);
    let chars: Vec<char> = body.chars().collect();
    let open: Vec<char> = before.chars().collect();
    let close: Vec<char> = after.chars().collect();
    a >= open.len()
        && b + close.len() <= chars.len()
        && chars[a - open.len()..a] == open[..]
        && chars[b..b + close.len()] == close[..]
}

fn line_prefix(body: &str, sel: (usize, usize)) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut index = sel.0.min(chars.len());
    while index > 0 && chars[index - 1] != '\n' {
        index -= 1;
    }
    let mut end = index;
    while end < chars.len() && chars[end] != '\n' {
        end += 1;
    }
    let line: String = chars[index..end].iter().collect();
    for mark in ["- [ ] ", "- [x] ", "- ", "* ", "1. ", "2. ", "3. ", "> ", "## ", "# ", "### "] {
        if line.starts_with(mark) {
            return if mark == "- [x] " {
                "- [ ] ".to_string()
            } else if mark == "2. " || mark == "3. " {
                "1. ".to_string()
            } else if mark == "# " || mark == "### " {
                "## ".to_string()
            } else {
                mark.to_string()
            };
        }
    }
    String::new()
}

fn looks_like_image(bytes: &[u8], name: &str) -> bool {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xFF, 0xD8])
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 12 && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"BM")
    {
        return true;
    }
    matches!(
        Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    )
}

fn image_ext(bytes: &[u8], name: &str) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"BM") {
        "bmp"
    } else {
        match Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("png")
            .to_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => "jpg",
            "gif" => "gif",
            "webp" => "webp",
            "bmp" => "bmp",
            _ => "png",
        }
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = |value: u8| match value {
                b'0'..=b'9' => Some(value - b'0'),
                b'a'..=b'f' => Some(value - b'a' + 10),
                b'A'..=b'F' => Some(value - b'A' + 10),
                _ => None,
            };
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn resolve_image(note_path: &Path, src: &str) -> Option<PathBuf> {
    let raw = src
        .trim()
        .trim_matches(|ch| ch == '<' || ch == '>')
        .trim_matches('"');
    let decoded = percent_decode(raw);
    let decoded = decoded
        .strip_prefix("http://asset.localhost/")
        .or_else(|| decoded.strip_prefix("https://asset.localhost/"))
        .or_else(|| decoded.strip_prefix("asset://localhost/"))
        .unwrap_or(&decoded)
        .to_string();
    if decoded.starts_with("http://")
        || decoded.starts_with("https://")
        || decoded.starts_with("data:")
    {
        return None;
    }
    let decoded = decoded
        .strip_prefix("file:///")
        .or_else(|| decoded.strip_prefix("file://"))
        .unwrap_or(&decoded)
        .to_string();
    let decoded = if decoded.len() > 2
        && decoded.starts_with('/')
        && decoded.as_bytes()[2] == b':'
    {
        decoded[1..].to_string()
    } else {
        decoded
    };
    let path = PathBuf::from(decoded);
    if path.is_absolute() {
        Some(path)
    } else {
        note_path.parent().map(|parent| parent.join(path))
    }
}

fn is_image_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("![") && trimmed.ends_with(')') && image_refs(trimmed).len() == 1
}

fn move_image(body: &str, from: usize, to: usize) -> String {
    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let slots: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| is_image_line(line))
        .map(|(index, _)| index)
        .collect();
    if from >= slots.len() || to >= slots.len() || from == to {
        return body.to_string();
    }
    let mut markers: Vec<String> = slots
        .iter()
        .map(|index| lines[*index].trim().to_string())
        .collect();
    let moved = markers.remove(from);
    markers.insert(to, moved);
    for (slot, line) in slots.iter().enumerate() {
        lines[*line] = markers[slot].clone();
    }
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line.trim().is_empty()
            && out
                .last()
                .map(|last: &String| last.trim().is_empty())
                .unwrap_or(false)
        {
            continue;
        }
        out.push(line);
    }
    out.join("\n").trim_end().to_string()
}

fn open_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let absolute = path
            .canonicalize()
            .unwrap_or_else(|_| path.to_path_buf());
        let folder = absolute
            .parent()
            .map(|parent| parent.file_name().and_then(|name| name.to_str()) == Some("media"))
            .unwrap_or(false);
        let mut command = std::process::Command::new("explorer");
        if folder || !absolute.exists() {
            let target = if absolute.exists() {
                absolute.parent().unwrap_or(&absolute)
            } else {
                absolute.parent().unwrap_or(&absolute)
            };
            command.arg(target);
        } else {
            command.arg(format!("/select,\"{}\"", absolute.display()));
        }
        let _ = command.spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

fn preview_text(body: &str) -> String {
    let body = strip_images(body);
    let joined = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("!["))
        .map(plain_line)
        .filter(|line| !line.trim().is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = String::new();
    let mut chars = joined.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '*' | '`' | '~' => {
                while chars.peek() == Some(&ch) {
                    chars.next();
                }
            }
            _ => text.push(ch),
        }
    }
    let text = text.trim().trim_start_matches('#').trim().to_string();
    if text.is_empty() {
        return "Vazia".into();
    }
    let total = text.chars().count();
    let cut: String = text.chars().take(150).collect();
    if total > 150 {
        format!("{cut}…")
    } else {
        cut
    }
}

fn configure(cc: &eframe::CreationContext<'_>) {
    configure_ctx(&cc.egui_ctx);
}

fn configure_ctx(egui_ctx: &egui::Context) {
    apply_visuals(egui_ctx);

    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(bytes).into());
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "segoe".into());
        }
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts
            .font_data
            .insert("segoe-bold".into(), egui::FontData::from_owned(bytes).into());
        fonts.families.insert(
            egui::FontFamily::Name("bold".into()),
            vec!["segoe-bold".into()],
        );
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguiemj.ttf") {
        fonts
            .font_data
            .insert("segoe-emoji".into(), egui::FontData::from_owned(bytes).into());
    }
    #[cfg(not(windows))]
    {
        // sem a familia "bold" os titulos saem como quadrados
        let candidates = [
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/cantarell/Cantarell-Bold.otf",
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("linux-bold".into(), egui::FontData::from_owned(bytes).into());
                fonts.families.insert(
                    egui::FontFamily::Name("bold".into()),
                    vec!["linux-bold".into()],
                );
                break;
            }
        }
        if !fonts
            .families
            .contains_key(&egui::FontFamily::Name("bold".into()))
        {
            let proportional = fonts
                .families
                .get(&egui::FontFamily::Proportional)
                .cloned()
                .unwrap_or_default();
            fonts
                .families
                .insert(egui::FontFamily::Name("bold".into()), proportional);
        }
        // emoji colorido: as fontes embutidas do egui são monocromáticas
        for path in [
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "linux-emoji".into(),
                    egui::FontData::from_owned(bytes).into(),
                );
                for family in [
                    egui::FontFamily::Proportional,
                    egui::FontFamily::Monospace,
                    egui::FontFamily::Name("bold".into()),
                ] {
                    if let Some(list) = fonts.families.get_mut(&family) {
                        list.insert(1, "linux-emoji".into());
                    }
                }
                break;
            }
        }
        // setas, caixas de marcar, travessões: as fontes padrão do egui não têm
        for (path, name) in [
            ("/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf", "linux-symbols2"),
            ("/usr/share/fonts/noto/NotoSansSymbols-Regular.ttf", "linux-symbols"),
            ("/usr/share/fonts/TTF/DejaVuSans.ttf", "linux-dejavu"),
            ("/usr/share/fonts/truetype/ttf-dejavu/DejaVuSans.ttf", "linux-dejavu"),
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                if fonts.font_data.contains_key(name) {
                    continue;
                }
                fonts.font_data.insert(
                    name.into(),
                    egui::FontData::from_owned(bytes).into(),
                );
                for family in [
                    egui::FontFamily::Proportional,
                    egui::FontFamily::Monospace,
                    egui::FontFamily::Name("bold".into()),
                ] {
                    if let Some(list) = fonts.families.get_mut(&family) {
                        list.push(name.into());
                    }
                }
            }
        }
    }
    // emoji em qualquer familia (inclusive negrito/titulos)
    let emoji: Vec<String> = ["NotoEmoji-Regular", "emoji-icon-font", "segoe-emoji"]
        .iter()
        .filter(|name| fonts.font_data.contains_key(**name))
        .map(|name| name.to_string())
        .collect();
    for family in [
        egui::FontFamily::Proportional,
        egui::FontFamily::Monospace,
        egui::FontFamily::Name("bold".into()),
    ] {
        if let Some(list) = fonts.families.get_mut(&family) {
            for name in &emoji {
                if !list.iter().any(|item| item == name) {
                    let at = list.len().min(1);
                    list.insert(at, name.clone());
                }
            }
        }
    }
    egui_ctx.set_fonts(fonts);

    apply_style(egui_ctx, 100);
}

fn apply_style(ctx: &egui::Context, percent: u16) {
    let factor = percent.clamp(80, 200) as f32 / 100.0;
    let mobile = cfg!(target_os = "android");
    ctx.all_styles_mut(|style| {
        let spacing = if mobile { 10.0 } else { 6.0 };
        style.spacing.item_spacing = egui::vec2(spacing, if mobile { 9.0 } else { 6.0 }) * factor;
        style.spacing.button_padding =
            egui::vec2(if mobile { 14.0 } else { 8.0 }, if mobile { 10.0 } else { 4.0 }) * factor;
        style.spacing.interact_size = if mobile {
            egui::vec2(48.0, 48.0) * factor
        } else {
            egui::vec2(style.spacing.interact_size.x, 20.0 * factor)
        };
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            foreground_color: false,
            bar_width: 5.0,
            floating_width: 3.0,
            floating_allocated_width: 0.0,
            bar_inner_margin: 2.0,
            bar_outer_margin: 0.0,
            handle_min_length: 16.0,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_handle_opacity: 0.45,
            interact_handle_opacity: 0.8,
            ..Default::default()
        };
        let text = if mobile { 0.8 } else { 0.0 };
        style.text_styles = [
            (
                egui::TextStyle::Small,
                egui::FontId::proportional((11.5 + text) * factor),
            ),
            (
                egui::TextStyle::Body,
                egui::FontId::proportional((14.0 + text) * factor),
            ),
            (
                egui::TextStyle::Button,
                egui::FontId::proportional((13.5 + text) * factor),
            ),
            (
                egui::TextStyle::Heading,
                egui::FontId::proportional((18.0 + text) * factor),
            ),
            (
                egui::TextStyle::Monospace,
                egui::FontId::monospace((12.5 + text) * factor),
            ),
        ]
        .into();
    });
}

#[cfg(not(target_os = "android"))]
pub fn run() -> eframe::Result<()> {
    if let Some(code) = crate::cli::run() {
        std::process::exit(code);
    }
    if let Ok(seconds) = std::env::var("HASHIMEMO_PGO_SECONDS") {
        if let Ok(seconds) = seconds.parse::<u64>() {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                std::process::exit(0);
            });
        }
    }
    #[cfg(not(windows))]
    if crate::platform::second_instance() {
        // já existe uma instância: ela é quem mostra a janela; se ela não
        // responder (travada, sem D-Bus), segue e abre outra em vez de sair mudo
        if crate::linux_focus::request_show() {
            return Ok(());
        }
        eprintln!("HashiMemo: instância anterior não respondeu; abrindo outra");
    }
    #[cfg(windows)]
    if crate::platform::second_instance() {
        return Ok(());
    }
    crate::platform::start_control();
    eprintln!(
        "HashiMemo: {} build {}",
        env!("CARGO_PKG_VERSION"),
        env!("BUILD_STAMP")
    );
    #[cfg(not(windows))]
    {
        crate::linux_focus::start();
        match crate::shell::run(App::new()) {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!("HashiMemo: {err}");
                std::process::exit(1);
            }
        }
    }
    #[cfg(windows)]
    {
        let icon = image::load_from_memory(include_bytes!("../assets/app-256.png"))
            .map(|image| image.to_rgba8())
            .ok()
            .map(|rgba| egui::IconData {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            });
        let mut viewport = egui::ViewportBuilder::default()
            .with_inner_size([360.0, 900.0])
            .with_min_inner_size([320.0, 480.0])
            .with_decorations(false)
            .with_always_on_top()
            .with_transparent(true)
            .with_resizable(true)
            .with_title("HashiMemoNative");
        if let Some(icon) = icon {
            viewport = viewport.with_icon(icon);
        }
        let options = eframe::NativeOptions {
            viewport,
            ..Default::default()
        };
        eframe::run_native(
            "HashiMemo",
            options,
            Box::new(|cc| {
                configure(cc);
                crate::platform::set_context(cc.egui_ctx.clone());
                Ok(Box::new(App::new()))
            }),
        )
    }
}

#[cfg(target_os = "android")]
pub fn run_android(android_app: winit::platform::android::activity::AndroidApp) -> eframe::Result<()> {
    let Some(path) = android_app.internal_data_path() else {
        log::error!("HashiMemo: Android sem diretório de dados");
        std::process::exit(1);
    };
    log::info!("run_android: início");
    crate::settings::set_base_dir(path);
    crate::platform::set_android_app(&android_app);
    log::info!("run_android: app registrado");
    crate::platform::make_window_translucent(&android_app);
    log::info!("run_android: janela translúcida");
    if let Some(window) = android_app.native_window() {
        let before = window.format();
        let format = ndk::hardware_buffer_format::HardwareBufferFormat::R8G8B8A8_UNORM;
        match window.set_buffers_geometry(0, 0, Some(format)) {
            Ok(()) => log::info!("native window: {before:?} -> RGBA8888"),
            Err(err) => log::warn!("native window RGBA8888 falhou: {err}"),
        }
    }
    log::info!("run_android: entrando no eframe");
    let options = eframe::NativeOptions {
        android_app: Some(android_app),
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("HashiMemo")
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native(
        "HashiMemo",
        options,
        Box::new(|cc| {
            configure(cc);
            crate::platform::set_context(cc.egui_ctx.clone());
            Ok(Box::new(App::new()))
        }),
    )
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[test]
    fn classifica_toasts() {
        assert_eq!(notice_kind("Ordem personalizada"), NoticeKind::Success);
        assert_eq!(notice_kind("Nota protegida"), NoticeKind::Success);
        assert_eq!(notice_kind("Prompt copiado"), NoticeKind::Success);
        assert_eq!(notice_kind("erro ao salvar: disco cheio"), NoticeKind::Error);
        assert_eq!(notice_kind("Falha ao cifrar a nota"), NoticeKind::Error);
        assert_eq!(notice_kind("PIN incorreto (2 de 4)"), NoticeKind::Warning);
        assert_eq!(notice_kind("Desbloqueie o cofre primeiro"), NoticeKind::Warning);
        assert_eq!(notice_kind("Crie um PIN de 4 a 8 dígitos"), NoticeKind::Warning);
        assert_eq!(notice_kind("alguma coisa neutra"), NoticeKind::Info);
    }
}
