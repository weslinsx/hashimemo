//! Índice do tema: paletas mocha/latte/breeze, escala de fonte, ícones pintados.
use std::sync::{OnceLock, RwLock};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText};

#[derive(Clone, Copy)]
pub struct Palette {
    pub base: Color32,
    pub mantle: Color32,
    pub crust: Color32,
    pub surface0: Color32,
    pub surface1: Color32,
    pub surface2: Color32,
    pub overlay0: Color32,
    pub subtext0: Color32,
    pub subtext1: Color32,
    pub text: Color32,
    pub mauve: Color32,
    pub blue: Color32,
    pub green: Color32,
    pub yellow: Color32,
    pub red: Color32,
    pub peach: Color32,
    pub teal: Color32,
    pub pink: Color32,
    pub lavender: Color32,
    pub sapphire: Color32,
    pub maroon: Color32,
    pub rosewater: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub const MOCHA: Palette = Palette {
    base: rgb(0x1e1e2e),
    mantle: rgb(0x181825),
    crust: rgb(0x11111b),
    surface0: rgb(0x313244),
    surface1: rgb(0x45475a),
    surface2: rgb(0x585b70),
    overlay0: rgb(0x6c7086),
    subtext0: rgb(0xa6adc8),
    subtext1: rgb(0xbac2de),
    text: rgb(0xcdd6f4),
    mauve: rgb(0xcba6f7),
    blue: rgb(0x89b4fa),
    green: rgb(0xa6e3a1),
    yellow: rgb(0xf9e2af),
    red: rgb(0xf38ba8),
    peach: rgb(0xfab387),
    teal: rgb(0x94e2d5),
    pink: rgb(0xf5c2e7),
    lavender: rgb(0xb4befe),
    sapphire: rgb(0x74c7ec),
    maroon: rgb(0xeba0ac),
    rosewater: rgb(0xf5e0dc),
};

pub const LATTE: Palette = Palette {
    base: rgb(0xeff1f5),
    mantle: rgb(0xe6e9ef),
    crust: rgb(0xdce0e8),
    surface0: rgb(0xccd0da),
    surface1: rgb(0xbcc0cc),
    surface2: rgb(0xacb0be),
    overlay0: rgb(0x8c8fa1),
    subtext0: rgb(0x6c6f85),
    subtext1: rgb(0x5c5f77),
    text: rgb(0x4c4f69),
    mauve: rgb(0x8839ef),
    blue: rgb(0x1e66f5),
    green: rgb(0x40a02b),
    yellow: rgb(0xdf8e1d),
    red: rgb(0xd20f39),
    peach: rgb(0xfe640b),
    teal: rgb(0x179299),
    pink: rgb(0xea76cb),
    lavender: rgb(0x7287fd),
    sapphire: rgb(0x209fb5),
    maroon: rgb(0xe64553),
    rosewater: rgb(0xdc8a78),
};

pub const BREEZE: Palette = Palette {
    base: rgb(0x23262e),
    mantle: rgb(0x1e2127),
    crust: rgb(0x181a1f),
    surface0: rgb(0x2f3440),
    surface1: rgb(0x3c4354),
    surface2: rgb(0x4d566b),
    overlay0: rgb(0x7f8a9f),
    subtext0: rgb(0xaab4c6),
    subtext1: rgb(0xc6cfdd),
    text: rgb(0xeff1f5),
    mauve: rgb(0x8ab4f8),
    blue: rgb(0x5aa7f7),
    green: rgb(0x7fd18e),
    yellow: rgb(0xe6c07b),
    red: rgb(0xe2687a),
    peach: rgb(0xf0a35e),
    teal: rgb(0x43c6b0),
    pink: rgb(0xd998d3),
    lavender: rgb(0xb0bdf7),
    sapphire: rgb(0x6fbfe3),
    maroon: rgb(0xc98a97),
    rosewater: rgb(0xe8c3bd),
};

static CURRENT: OnceLock<RwLock<Palette>> = OnceLock::new();
static SCALE: AtomicU32 = AtomicU32::new(100);
static LIGHT: AtomicBool = AtomicBool::new(false);

fn slot() -> &'static RwLock<Palette> {
    CURRENT.get_or_init(|| RwLock::new(MOCHA))
}

pub fn set_theme(name: &str) {
    let next = match name {
        "latte" => LATTE,
        "breeze" => BREEZE,
        _ => MOCHA,
    };
    if let Ok(mut slot) = slot().write() {
        *slot = next;
    }
    LIGHT.store(name == "latte", Ordering::Relaxed);
}

pub fn palette() -> Palette {
    slot().read().map(|value| *value).unwrap_or(MOCHA)
}

pub fn set_scale(percent: u16) {
    SCALE.store(percent.clamp(80, 160) as u32, Ordering::Relaxed);
}

pub fn scale() -> f32 {
    SCALE.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn fs(size: f32) -> f32 {
    size * scale()
}

macro_rules! tone {
    ($($name:ident => $field:ident),* $(,)?) => {
        $(
            pub fn $name() -> Color32 {
                palette().$field
            }
        )*
    };
}

tone!(
    base => base,
    mantle => mantle,
    crust => crust,
    surface0 => surface0,
    surface1 => surface1,
    surface2 => surface2,
    overlay => overlay0,
    subtext => subtext0,
    subtext1 => subtext1,
    ink => text,
    mauve => mauve,
    blue => blue,
    green => green,
    yellow => yellow,
    red => red,
    peach => peach,
    teal => teal,
    pink => pink,
    lavender => lavender,
    sapphire => sapphire,
    maroon => maroon,
    rosewater => rosewater,
);

pub fn colors() -> [(&'static str, Color32); 12] {
    [
        ("mauve", mauve()),
        ("blue", blue()),
        ("green", green()),
        ("peach", peach()),
        ("red", red()),
        ("yellow", yellow()),
        ("teal", teal()),
        ("pink", pink()),
        ("lavender", lavender()),
        ("sapphire", sapphire()),
        ("maroon", maroon()),
        ("rosewater", rosewater()),
    ]
}

pub fn color_of(name: &str) -> Color32 {
    colors()
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, color)| *color)
        .unwrap_or(mauve())
}


#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Bold,
    Italic,
    Strike,
    Underline,
    Code,
    Bullet,
    Ordered,
    Task,
    Heading,
    Quote,
    Image,
    Camera,
    Bell,
}

fn draw_glyph(ui: &egui::Ui, rect: egui::Rect, text: &str, font: FontId, color: Color32) {
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, color));
    let pos = rect.center() - galley.size() / 2.0;
    ui.painter().galley(pos, galley, color);
}


pub fn pill_button(ui: &mut egui::Ui, label: &str, accent: bool) -> bool {
    let mobile = cfg!(target_os = "android");
    let size = if mobile && accent {
        16.5
    } else if mobile {
        14.0
    } else {
        11.0
    };
    let text = RichText::new(label)
        .size(fs(size))
        .font(bold(size))
        .color(if accent { ink() } else { subtext() });
    let fill = if accent {
        mauve().linear_multiply(if mobile { 0.38 } else { 0.18 })
    } else {
        surface0().linear_multiply(0.7)
    };
    let radius = if mobile && accent {
        24
    } else if mobile {
        10
    } else {
        4
    };
    let padding = if mobile && accent {
        egui::vec2(22.0, 12.0)
    } else if mobile {
        egui::vec2(14.0, 10.0)
    } else {
        egui::vec2(8.0, 4.0)
    };
    let button = egui::Button::new(text)
        .fill(fill)
        .stroke(egui::Stroke::new(
            1.0,
            if accent {
                mauve().linear_multiply(0.9)
            } else {
                egui::Color32::TRANSPARENT
            },
        ))
        .corner_radius(CornerRadius::same(radius))
        .min_size(egui::vec2(0.0, if mobile { fs(48.0) } else { fs(22.0) }));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = padding;
        ui.add(button)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    })
    .inner
}

/// Botão primário mobile: 48dp de altura, pill, rótulo 17 semibold,
/// borda de contraste e sombra curta.
pub fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    let mobile = cfg!(target_os = "android");
    let size = if mobile { 17.0 } else { 13.0 };
    let text = RichText::new(label)
        .size(fs(size))
        .font(bold(size))
        .color(ink());
    let button = egui::Button::new(text)
        .fill(mauve().linear_multiply(if mobile { 0.38 } else { 0.32 }))
        .stroke(egui::Stroke::new(1.0, mauve().linear_multiply(0.9)))
        .corner_radius(CornerRadius::same(if mobile { 26 } else { 10 }))
        .min_size(egui::vec2(0.0, if mobile { fs(48.0) } else { fs(26.0) }));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = if mobile {
            egui::vec2(24.0, 14.0)
        } else {
            egui::vec2(10.0, 5.0)
        };
        ui.add(button)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    })
    .inner
}

pub fn mix(front: Color32, back: Color32, amount: f32) -> Color32 {
    let a = amount.clamp(0.0, 1.0);
    let blend = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u8;
    Color32::from_rgb(
        blend(front.r(), back.r()),
        blend(front.g(), back.g()),
        blend(front.b(), back.b()),
    )
}

pub fn dialog_button_width(ui: &egui::Ui, label: &str, font_size: f32) -> f32 {
    let font = FontId::proportional(font_size);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, ink());
    (galley.size().x + fs(8.0) * 2.0).round()
}

pub fn dialog_button_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id_salt: &str,
    label: &str,
    color: Color32,
    fill: Color32,
    font_size: f32,
) -> bool {
    let response = ui.interact(rect, ui.id().with(id_salt), egui::Sense::click());
    let paint = if response.is_pointer_button_down_on() {
        fill.linear_multiply(0.85)
    } else if response.hovered() {
        fill.linear_multiply(1.18)
    } else {
        fill
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), paint);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn dialog_button(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    fill: Color32,
    height: f32,
    font_size: f32,
) -> bool {
    let font = FontId::proportional(font_size);
    let width = dialog_button_width(ui, label, font_size);
    let height = height.round();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let paint = if pressed {
        fill.linear_multiply(0.85)
    } else if hovered {
        fill.linear_multiply(1.18)
    } else {
        fill
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), paint);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn tool_button(ui: &mut egui::Ui, tool: Tool, active: bool, tip: &str) -> bool {
    let size = if cfg!(target_os = "android") {
        egui::vec2(fs(48.0), fs(48.0))
    } else {
        egui::vec2(fs(24.0), fs(22.0))
    };
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    if active || hovered || pressed {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            if active || pressed {
                surface1()
            } else {
                surface0().linear_multiply(0.75)
            },
        );
    }
    let color = if active { ink() } else { subtext() };
    let center = rect.center();
    let stroke = egui::Stroke::new(1.4, color);
    match tool {
        Tool::Bold => draw_glyph(ui, rect, "B", bold(12.0), color),
        Tool::Italic => {
            draw_glyph(ui, rect, "I", FontId::proportional(fs(12.0)), color);
            let p = ui.painter();
            p.line_segment([center + egui::vec2(-4.0, 6.0), center + egui::vec2(-2.0, -6.0)], stroke);
        }
        Tool::Strike => {
            draw_glyph(ui, rect, "S", FontId::proportional(fs(12.0)), color);
            ui.painter()
                .line_segment([center + egui::vec2(-5.0, 0.5), center + egui::vec2(5.0, 0.5)], stroke);
        }
        Tool::Underline => {
            draw_glyph(ui, rect, "U", FontId::proportional(fs(12.0)), color);
            ui.painter()
                .line_segment([center + egui::vec2(-4.5, 6.0), center + egui::vec2(4.5, 6.0)], stroke);
        }
        Tool::Code => draw_glyph(ui, rect, "</>", FontId::monospace(fs(10.0)), color),
        Tool::Bullet => {
            ui.painter().circle_filled(center + egui::vec2(-4.0, 0.0), 1.8, color);
            for offset in [-3.5f32, 1.5] {
                ui.painter().line_segment(
                    [center + egui::vec2(1.0, offset), center + egui::vec2(6.0, offset)],
                    egui::Stroke::new(1.2, color),
                );
            }
        }
        Tool::Ordered => {
            draw_glyph(ui, rect, "1.", FontId::proportional(fs(11.0)), color);
            for offset in [-3.5f32, 2.5] {
                ui.painter().line_segment(
                    [center + egui::vec2(4.0, offset), center + egui::vec2(8.0, offset)],
                    egui::Stroke::new(1.2, color),
                );
            }
        }
        Tool::Task => {
            let box_rect = egui::Rect::from_center_size(
                center + egui::vec2(-4.5, 0.0),
                egui::vec2(fs(9.0), fs(9.0)),
            );
            ui.painter().rect_stroke(
                box_rect,
                CornerRadius::same(2),
                egui::Stroke::new(1.2, color),
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [
                    box_rect.left_center() + egui::vec2(1.6, 0.2),
                    box_rect.center() + egui::vec2(0.2, 2.0),
                ],
                egui::Stroke::new(1.3, color),
            );
            ui.painter().line_segment(
                [
                    box_rect.center() + egui::vec2(0.2, 2.0),
                    box_rect.right_center() + egui::vec2(-1.2, -2.0),
                ],
                egui::Stroke::new(1.3, color),
            );
        }
        Tool::Heading => draw_glyph(ui, rect, "#", bold(12.0), color),
        Tool::Quote => draw_glyph(ui, rect, ">", FontId::proportional(fs(12.0)), color),
        Tool::Image => {
            let body = egui::Rect::from_center_size(center, egui::vec2(fs(14.0), fs(11.0)));
            ui.painter().rect_stroke(
                body,
                CornerRadius::same(2),
                egui::Stroke::new(1.3, color),
                egui::StrokeKind::Inside,
            );
            ui.painter().circle_filled(
                body.left_top() + egui::vec2(3.8, 3.4),
                fs(1.4),
                color,
            );
            ui.painter().add(egui::Shape::line(
                vec![
                    body.left_bottom() + egui::vec2(2.0, -2.0),
                    body.center_bottom() + egui::vec2(0.0, -5.0),
                    body.right_bottom() + egui::vec2(-2.0, -1.0),
                ],
                egui::Stroke::new(1.2, color),
            ));
        }
        Tool::Camera => {
            let body = egui::Rect::from_center_size(center + egui::vec2(0.0, 1.0), egui::vec2(fs(14.0), fs(10.0)));
            ui.painter().rect_stroke(
                body,
                CornerRadius::same(2),
                egui::Stroke::new(1.3, color),
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .circle_stroke(center + egui::vec2(0.0, 1.5), fs(2.6), egui::Stroke::new(1.2, color));
        }
        Tool::Bell => {
            let p = ui.painter();
            p.add(egui::Shape::line(
                vec![
                    center + egui::vec2(-4.0, 4.0),
                    center + egui::vec2(-3.0, -1.0),
                    center + egui::vec2(-1.5, -5.0),
                    center + egui::vec2(1.5, -5.0),
                    center + egui::vec2(3.0, -1.0),
                    center + egui::vec2(4.0, 4.0),
                    center + egui::vec2(-4.0, 4.0),
                ],
                egui::Stroke::new(1.3, color),
            ));
            p.line_segment(
                [center + egui::vec2(-1.4, 5.6), center + egui::vec2(1.4, 5.6)],
                egui::Stroke::new(1.3, color),
            );
        }
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tip).clicked()
}

pub fn bold(size: f32) -> FontId {
    FontId::new(fs(size), egui::FontFamily::Name("bold".into()))
}

pub fn apply_visuals(ctx: &egui::Context) {
    let light = LIGHT.load(Ordering::Relaxed);
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.dark_mode = !light;
    visuals.panel_fill = base();
    visuals.window_fill = mantle();
    visuals.extreme_bg_color = base();
    visuals.faint_bg_color = surface0();
    visuals.window_stroke = egui::Stroke::new(1.0, surface0());
    visuals.hyperlink_color = blue();
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = base();
    widgets.noninteractive.weak_bg_fill = base();
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, surface0());
    widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, ink());
    widgets.inactive.bg_fill = surface0();
    widgets.inactive.weak_bg_fill = surface0();
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, surface1());
    widgets.inactive.fg_stroke = egui::Stroke::new(1.0, subtext());
    widgets.hovered.bg_fill = surface1();
    widgets.hovered.weak_bg_fill = surface1();
    widgets.hovered.bg_stroke = egui::Stroke::new(1.0, mauve());
    widgets.hovered.fg_stroke = egui::Stroke::new(1.0, ink());
    widgets.active.bg_fill = surface1();
    widgets.active.weak_bg_fill = surface1();
    widgets.active.bg_stroke = egui::Stroke::new(1.0, mauve());
    widgets.active.fg_stroke = egui::Stroke::new(1.0, ink());
    widgets.open.bg_fill = surface0();
    widgets.open.weak_bg_fill = surface0();
    widgets.open.fg_stroke = egui::Stroke::new(1.0, ink());
    widgets.open.bg_stroke = egui::Stroke::new(1.0, surface1());
    visuals.selection.bg_fill = mauve().linear_multiply(0.35);
    visuals.selection.stroke = egui::Stroke::new(1.0, ink());
    visuals.override_text_color = Some(ink());
    #[cfg(target_os = "android")]
    {
        visuals.weak_text_color = Some(if light { overlay() } else { subtext() });
    }
    ctx.set_visuals(visuals);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Close,
    Chevron,
    Square,
    Dock,
    Focus,
    Gear,
    Search,
    SortUp,
    SortDown,
    SortCustom,
    Monitors,
    VResize,
    Back,
    Pin,
    Trash,
    Columns,
    Up,
    Lock,
}

pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let k = if cfg!(target_os = "android") {
        2.0
    } else {
        1.0
    };
    let s = 5.5 * k;
    let stroke = egui::Stroke::new(if cfg!(target_os = "android") { 2.0 } else { 1.3 }, color);
    let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    match icon {
        Icon::Plus => {
            line(c + egui::vec2(0.0, -s), c + egui::vec2(0.0, s));
            line(c + egui::vec2(-s, 0.0), c + egui::vec2(s, 0.0));
        }
        Icon::Close => {
            line(c + egui::vec2(-4.0 * k, -4.0 * k), c + egui::vec2(4.0 * k, 4.0 * k));
            line(c + egui::vec2(4.0 * k, -4.0 * k), c + egui::vec2(-4.0 * k, 4.0 * k));
        }
        Icon::Chevron => {
            line(c + egui::vec2(-5.0 * k, -2.0 * k), c + egui::vec2(0.0, 3.0 * k));
            line(c + egui::vec2(0.0, 3.0 * k), c + egui::vec2(5.0 * k, -2.0 * k));
        }
        Icon::Square => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(11.0 * k, 11.0 * k)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Dock => {
            let outer = egui::Rect::from_center_size(c, egui::vec2(13.0, 11.0));
            painter.rect_filled(
                egui::Rect::from_min_size(
                    outer.left_top(),
                    egui::vec2(5.0, outer.height()),
                ),
                CornerRadius::same(2),
                color.linear_multiply(0.35),
            );
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            line(
                c + egui::vec2(-2.0, -5.0),
                c + egui::vec2(-2.0, 5.0),
            );
        }
        Icon::Focus => {
            let (a, b) = (2.0, 5.0);
            line(c + egui::vec2(-b, -a), c + egui::vec2(-a, -a));
            line(c + egui::vec2(-a, -a), c + egui::vec2(-a, -b));
            line(c + egui::vec2(a, -b), c + egui::vec2(a, -a));
            line(c + egui::vec2(a, -a), c + egui::vec2(b, -a));
            line(c + egui::vec2(-b, a), c + egui::vec2(-a, a));
            line(c + egui::vec2(-a, a), c + egui::vec2(-a, b));
            line(c + egui::vec2(a, a), c + egui::vec2(b, a));
            line(c + egui::vec2(a, a), c + egui::vec2(a, b));
        }
        Icon::Gear => {
            painter.circle_stroke(c, 3.4 * k, stroke);
            for step in 0..6 {
                let angle = step as f32 * std::f32::consts::TAU / 6.0;
                let dir = egui::vec2(angle.cos(), angle.sin());
                line(c + dir * 4.6 * k, c + dir * 6.2 * k);
            }
        }
        Icon::Search => {
            painter.circle_stroke(c + egui::vec2(-1.4 * k, -1.4 * k), 4.2 * k, stroke);
            line(c + egui::vec2(1.6 * k, 1.6 * k), c + egui::vec2(5.4 * k, 5.4 * k));
        }
        Icon::SortUp => {
            line(c + egui::vec2(0.0, 5.0), c + egui::vec2(0.0, -5.0));
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(-3.5, -1.5));
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(3.5, -1.5));
        }
        Icon::SortDown => {
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(0.0, 5.0));
            line(c + egui::vec2(0.0, 5.0), c + egui::vec2(-3.5, 1.5));
            line(c + egui::vec2(0.0, 5.0), c + egui::vec2(3.5, 1.5));
        }
        Icon::SortCustom => {
            line(c + egui::vec2(-5.0, -3.0), c + egui::vec2(5.0, -3.0));
            line(c + egui::vec2(-5.0, 3.0), c + egui::vec2(5.0, 3.0));
            line(c + egui::vec2(-2.0, -5.0), c + egui::vec2(-2.0, -1.0));
            line(c + egui::vec2(2.0, 1.0), c + egui::vec2(2.0, 5.0));
        }
        Icon::VResize => {
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(0.0, 5.0));
            line(c + egui::vec2(-3.0, -2.0), c + egui::vec2(0.0, -5.0));
            line(c + egui::vec2(3.0, -2.0), c + egui::vec2(0.0, -5.0));
            line(c + egui::vec2(-3.0, 2.0), c + egui::vec2(0.0, 5.0));
            line(c + egui::vec2(3.0, 2.0), c + egui::vec2(0.0, 5.0));
        }
        Icon::Monitors => {
            painter.rect_stroke(
                egui::Rect::from_min_size(c + egui::vec2(-5.0, -5.0), egui::vec2(8.0, 7.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                egui::Rect::from_min_size(c + egui::vec2(-1.0, -1.0), egui::vec2(6.0, 5.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Pin => {
            let head = egui::Rect::from_center_size(
                c + egui::vec2(0.0, -4.0 * k),
                egui::vec2(7.0 * k, 3.0 * k),
            );
            painter.rect_stroke(
                head,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            line(
                c + egui::vec2(-3.0 * k, -2.5 * k),
                c + egui::vec2(-2.0 * k, 1.5 * k),
            );
            line(
                c + egui::vec2(3.0 * k, -2.5 * k),
                c + egui::vec2(2.0 * k, 1.5 * k),
            );
            line(
                c + egui::vec2(-2.0 * k, 1.5 * k),
                c + egui::vec2(2.0 * k, 1.5 * k),
            );
            line(
                c + egui::vec2(0.0, 1.5 * k),
                c + egui::vec2(0.0, 6.0 * k),
            );
        }
        Icon::Trash => {
            line(
                c + egui::vec2(-5.0 * k, -4.0 * k),
                c + egui::vec2(5.0 * k, -4.0 * k),
            );
            line(
                c + egui::vec2(-2.0 * k, -6.0 * k),
                c + egui::vec2(2.0 * k, -6.0 * k),
            );
            line(
                c + egui::vec2(-2.0 * k, -6.0 * k),
                c + egui::vec2(-2.0 * k, -4.0 * k),
            );
            line(
                c + egui::vec2(2.0 * k, -6.0 * k),
                c + egui::vec2(2.0 * k, -4.0 * k),
            );
            painter.rect_stroke(
                egui::Rect::from_center_size(
                    c + egui::vec2(0.0, 1.5 * k),
                    egui::vec2(8.0 * k, 9.0 * k),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            line(
                c + egui::vec2(-2.0 * k, -2.0 * k),
                c + egui::vec2(-2.0 * k, 4.0 * k),
            );
            line(
                c + egui::vec2(0.0, -2.0 * k),
                c + egui::vec2(0.0, 4.0 * k),
            );
            line(
                c + egui::vec2(2.0 * k, -2.0 * k),
                c + egui::vec2(2.0 * k, 4.0 * k),
            );
        }
        Icon::Back => {
            line(c + egui::vec2(-5.0, 0.0), c + egui::vec2(5.0, 0.0));
            line(c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.0, -4.0));
            line(c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.0, 4.0));
        }
        Icon::Columns => {
            let left = egui::Rect::from_min_size(c + egui::vec2(-6.0, -5.0), egui::vec2(5.0, 10.0));
            let right = egui::Rect::from_min_size(c + egui::vec2(1.0, -5.0), egui::vec2(5.0, 10.0));
            painter.rect_stroke(left, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(right, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
        }
        Icon::Up => {
            line(c + egui::vec2(0.0, 5.0), c + egui::vec2(0.0, -5.0));
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(-4.0, -1.0));
            line(c + egui::vec2(0.0, -5.0), c + egui::vec2(4.0, -1.0));
        }
        Icon::Lock => {
            let body = egui::Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(9.0, 7.0));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            let mut arch = Vec::new();
            for step in 0..=12 {
                let angle = std::f32::consts::PI
                    + step as f32 * std::f32::consts::PI / 12.0;
                arch.push(c + egui::vec2(angle.cos() * 3.6, 0.5 + angle.sin() * 3.6));
            }
            painter.add(egui::Shape::line(arch, stroke));
            painter.circle_filled(c + egui::vec2(0.0, 2.0), 1.1, color);
        }
    }
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, active: bool, tip: &str) -> bool {
    let size = if cfg!(target_os = "android") {
        egui::vec2(fs(48.0), fs(48.0))
    } else {
        egui::vec2(27.0, 24.0)
    };
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    if ui.is_rect_visible(rect) {
        let bg = if active {
            mauve().linear_multiply(0.22)
        } else if pressed {
            surface1()
        } else if hovered {
            surface0()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
        let color = if active {
            mauve()
        } else if hovered {
            ink()
        } else if cfg!(target_os = "android") {
            subtext()
        } else {
            overlay()
        };
        paint_icon(ui.painter(), rect, icon, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

pub fn pill(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(fs(12.0)),
        if selected { mauve() } else { subtext() },
    );
    let mobile = cfg!(target_os = "android");
    let mut size = galley.size()
        + if mobile {
            egui::vec2(24.0, 18.0)
        } else {
            egui::vec2(18.0, 8.0)
        };
    if mobile {
        size.y = size.y.max(fs(48.0));
    }
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(10), mauve().linear_multiply(0.18));
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(10), surface0().linear_multiply(0.7));
        }
        let color = if selected { mauve() } else { subtext() };
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::proportional(fs(12.0)),
            color,
        );
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    response.clicked()
}

