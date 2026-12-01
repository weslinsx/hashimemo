//! Backend Linux/Wayland: rail em layer-shell (com espaço reservado) e janela xdg nos outros níveis.

use std::ffi::c_void;
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use egui::{Modifiers, Pos2, Rect, Vec2};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};
use wayland_client::globals::{registry_queue_init, GlobalList};
use wayland_client::protocol::{
    wl_callback, wl_compositor::WlCompositor, wl_keyboard, wl_output, wl_pointer,
    wl_region::WlRegion, wl_registry::WlRegistry, wl_seat, wl_surface::WlSurface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape as CursorShape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3::ZwpTextInputManagerV3, zwp_text_input_v3::ZwpTextInputV3,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};
use xkbcommon::xkb;

use crate::platform;

mod input;

pub const RAIL_WIDTH: u32 = 360;
const RAIL_MIN_HEIGHT: u32 = 480;
const BUBBLE_SIZE: u32 = 96;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Docked,
    Float,
    Max,
    Focus,
    Bubble,
}

impl Mode {
    fn from_level(level: &str) -> Self {
        match level {
            "float" => Self::Float,
            "max" => Self::Max,
            "focus" => Self::Focus,
            "bubble" => Self::Bubble,
            _ => Self::Docked,
        }
    }

    fn size(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::Docked => (RAIL_WIDTH, height.max(RAIL_MIN_HEIGHT)),
            Self::Float => (RAIL_WIDTH, 900),
            Self::Focus => (
                ((width as f32 * 0.7) as u32).max(640),
                ((height as f32 * 0.7) as u32).max(RAIL_MIN_HEIGHT),
            ),
            Self::Max => (width.max(640), height.max(RAIL_MIN_HEIGHT)),
            Self::Bubble => (BUBBLE_SIZE, BUBBLE_SIZE),
        }
    }
}

pub struct OutputInfo {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
    wl: wl_output::WlOutput,
}

enum Role {
    Layer(ZwlrLayerSurfaceV1),
    Xdg {
        xdg: xdg_surface::XdgSurface,
        top: xdg_toplevel::XdgToplevel,
    },
}

struct Surf {
    // o wgpu precisa soltar a superfície antes do wl_surface
    wgpu: wgpu::Surface<'static>,
    wl: WlSurface,
    role: Role,
    logical: (u32, u32),
    physical: (u32, u32),
    scale: f32,
    ready: bool,
    serial: u32,
    zone: i32,
    zone_applied: bool,
}

impl Surf {
    fn reconfigure(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, alpha: wgpu::CompositeAlphaMode) {
        let width = (self.logical.0 as f32 * self.scale).round().max(1.0) as u32;
        let height = (self.logical.1 as f32 * self.scale).round().max(1.0) as u32;
        if self.physical == (width, height) {
            return;
        }
        self.wgpu.configure(
            device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width,
                height,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: alpha,
                color_space: wgpu::SurfaceColorSpace::Auto,
                view_formats: vec![],
            },
        );
        self.physical = (width, height);
    }
}

pub struct State {
    compositor: WlCompositor,
    wm_base: xdg_wm_base::XdgWmBase,
    layer_shell: Option<ZwlrLayerShellV1>,
    text_manager: Option<ZwpTextInputManagerV3>,
    cursor_manager: Option<WpCursorShapeManagerV1>,
    outputs: Vec<OutputInfo>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    cursor: Option<WpCursorShapeDeviceV1>,
    text_input: Option<ZwpTextInputV3>,
    xkb_ctx: xkb::Context,
    xkb_state: Option<xkb::State>,
    mods: Modifiers,
    events: Vec<egui::Event>,
    pointer_pos: Option<Pos2>,
    axis_value: Vec2,
    axis_120: Vec2,
    axis_has_120: bool,
    axis_pending: bool,
    axis_wheel: bool,
    enter_serial: Option<u32>,
    cursor_icon: egui::CursorIcon,
    focused: bool,
    ime_rect: Option<Rect>,
    surface: Option<Surf>,
    bubble_at: Option<(i32, i32)>,
    bubble_rect: Option<(i32, i32, i32, i32)>,
    bubble_extra: Option<(i32, i32, i32, i32)>,
    bubble_grabbed: bool,
    format: wgpu::TextureFormat,
    alpha: wgpu::CompositeAlphaMode,
    redraw: bool,
    repaint_at: Option<Instant>,
    quit: bool,
}

impl State {
    fn new(globals: &GlobalList, qh: &QueueHandle<Self>) -> Self {
        let compositor = globals
            .bind::<WlCompositor, _, _>(qh, 4..=6, ())
            .expect("wl_compositor");
        let wm_base = globals
            .bind::<xdg_wm_base::XdgWmBase, _, _>(qh, 1..=6, ())
            .expect("xdg_wm_base");
        let layer_shell = globals.bind::<ZwlrLayerShellV1, _, _>(qh, 1..=4, ()).ok();
        let text_manager = globals
            .bind::<ZwpTextInputManagerV3, _, _>(qh, 1..=2, ())
            .ok();
        let cursor_manager = globals
            .bind::<WpCursorShapeManagerV1, _, _>(qh, 1..=2, ())
            .ok();
        let seat = globals.bind::<wl_seat::WlSeat, _, _>(qh, 1..=9, ()).ok();

        let mut names = Vec::new();
        globals.contents().with_list(|list| {
            for global in list {
                if global.interface == "wl_output" {
                    names.push(global.version);
                }
            }
        });
        let mut outputs = Vec::new();
        for (index, version) in names.into_iter().enumerate() {
            let Ok(wl) = globals.bind::<wl_output::WlOutput, _, _>(qh, 1..=version.min(4), ())
            else {
                continue;
            };
            outputs.push(OutputInfo {
                name: format!("output{index}"),
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                scale: 1,
                wl,
            });
        }

        Self {
            compositor,
            wm_base,
            layer_shell,
            text_manager,
            cursor_manager,
            outputs,
            seat,
            pointer: None,
            keyboard: None,
            cursor: None,
            text_input: None,
            xkb_ctx: xkb::Context::new(xkb::CONTEXT_NO_FLAGS),
            xkb_state: None,
            mods: Modifiers::NONE,
            events: Vec::new(),
            pointer_pos: None,
            axis_value: Vec2::ZERO,
            axis_120: Vec2::ZERO,
            axis_has_120: false,
            axis_pending: false,
            axis_wheel: false,
            enter_serial: None,
            cursor_icon: egui::CursorIcon::Default,
            focused: false,
            ime_rect: None,
            surface: None,
            bubble_at: None,
            bubble_rect: None,
            bubble_extra: None,
            bubble_grabbed: false,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            alpha: wgpu::CompositeAlphaMode::Auto,
            redraw: true,
            repaint_at: None,
            quit: false,
        }
    }

    fn sort_outputs(&mut self) {
        self.outputs.sort_by(|a, b| a.name.cmp(&b.name));
        self.outputs
            .retain(|output| output.width > 0 && output.height > 0);
    }

    fn output_index(&self, monitor: usize) -> Option<usize> {
        if self.outputs.is_empty() {
            None
        } else {
            Some(monitor.min(self.outputs.len() - 1))
        }
    }

    fn output_size(&self, monitor: usize) -> ((u32, u32), f32) {
        match self.output_index(monitor) {
            Some(index) => {
                let output = &self.outputs[index];
                (
                    (output.width as u32, output.height as u32),
                    output.scale as f32,
                )
            }
            None => ((1920, 1080), 1.0),
        }
    }
}

fn create_surface(
    st: &mut State,
    queue: &mut EventQueue<State>,
    instance: &wgpu::Instance,
    mode: Mode,
    monitor: usize,
) -> Result<(), String> {
    let qh = queue.handle();
    let index = st.output_index(monitor);
    let ((ow, oh), scale) = st.output_size(monitor);
    let (logical_w, logical_h) = mode.size(ow, oh);
    let format = st.format;

    let wl = st.compositor.create_surface(&qh, ());
    let handle = WaylandSurfaceH::new(&wl);
    let wgpu = instance
        .create_surface(wgpu::SurfaceTarget::Window(Box::new(handle)))
        .map_err(|err| format!("superfície wgpu: {err}"))?;

    let role = if mode == Mode::Bubble && st.layer_shell.is_some() {
        let shell = st.layer_shell.as_ref().unwrap();
        let output = index.map(|i| st.outputs[i].wl.clone());
        let layer = shell.get_layer_surface(
            &wl,
            output.as_ref(),
            Layer::Overlay,
            "hashimemo-bubble".into(),
            &qh,
            (),
        );
        let ((ow, oh), _) = st.output_size(monitor);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_size(ow.max(BUBBLE_SIZE), oh.max(BUBBLE_SIZE));
        layer.set_exclusive_zone(-1);
        // OnDemand: clicar na bolha dá foco a ela (Esc fecha o menu)
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        layer.set_margin(0, 0, 0, 0);
        Role::Layer(layer)
    } else if mode == Mode::Docked && st.layer_shell.is_some() {
        let shell = st.layer_shell.as_ref().unwrap();
        let output = index.map(|i| st.outputs[i].wl.clone());
        let layer = shell.get_layer_surface(
            &wl,
            output.as_ref(),
            Layer::Top,
            "hashimemo".into(),
            &qh,
            (),
        );
        layer.set_layer(Layer::Top);
        layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Right);
        layer.set_size(RAIL_WIDTH, 0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        // o KWin só reserva a área quando o exclusive zone chega depois do
        // primeiro configure (ver handle_configure mais abaixo)
        layer.set_exclusive_zone(0);
        Role::Layer(layer)
    } else {
        let xdg = st.wm_base.get_xdg_surface(&wl, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_title("HashiMemo".into());
        top.set_app_id("HashiMemo".into());
        top.set_min_size(320, RAIL_MIN_HEIGHT as i32);
        if mode == Mode::Max {
            top.set_maximized();
        }
        Role::Xdg { xdg, top }
    };

    if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
        eprintln!("HashiMemo: criando superfície {mode:?}");
    }
    st.surface = Some(Surf {
        wgpu,
        wl: wl.clone(),
        role,
        logical: (logical_w, logical_h),
        physical: (0, 0),
        scale,
        ready: false,
        serial: 0,
        zone: if mode == Mode::Docked {
            RAIL_WIDTH as i32
        } else {
            -1
        },
        zone_applied: false,
    });
    let _ = format;
    wl.commit();
    queue
        .roundtrip(st)
        .map_err(|err| format!("configure da superfície: {err}"))?;
    if mode == Mode::Float {
        // xdg não tem posição: pede ao KWin para encostar na direita
        crate::linux_focus::place_floating(RAIL_WIDTH as i32);
    }
    if mode == Mode::Bubble {
        // sem região de input a superfície de tela cheia engole todo clique
        update_input(st, &qh);
    }
    Ok(())
}

fn teardown(st: &mut State, conn: &Connection) {
    if let Some(surf) = st.surface.take() {
        drop(surf.wgpu);
        match surf.role {
            Role::Layer(layer) => layer.destroy(),
            Role::Xdg { xdg, top } => {
                top.destroy();
                xdg.destroy();
            }
        }
        surf.wl.destroy();
    }
    let _ = conn.flush();
}

pub fn run(mut app: crate::App) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|err| format!("sem Wayland: {err}"))?;
    let (globals, mut queue) =
        registry_queue_init::<State>(&conn).map_err(|err| format!("registro Wayland: {err}"))?;
    let qh = queue.handle();
    let mut st = State::new(&globals, &qh);
    queue
        .roundtrip(&mut st)
        .map_err(|err| format!("globais Wayland: {err}"))?;
    st.sort_outputs();
    platform::set_outputs(
        st.outputs
            .iter()
            .map(|output| (output.x, output.y, output.width, output.height))
            .collect(),
    );
    let fallback = st.layer_shell.is_none();
    platform::set_layer_fallback(fallback);

    if let Some(seat) = st.seat.clone()
        && let Some(manager) = &st.text_manager
    {
        st.text_input = Some(manager.get_text_input(&seat, &qh, ()));
    }

    let instance = wgpu::Instance::new(
        wgpu::InstanceDescriptor::new_with_display_handle(Box::new(WaylandDisplayH::new(&conn)))
            .with_env(),
    );

    let mut mode = Mode::from_level(&app.settings.level);
    if mode == Mode::Docked && !app.settings.docked {
        // desencaixado: janela normal, sem reservar espaço
        mode = Mode::Float;
    }
    if fallback && mode == Mode::Docked {
        mode = Mode::Float;
    }
    create_surface(&mut st, &mut queue, &instance, mode, app.settings.monitor)?;

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: st.surface.as_ref().map(|surf| &surf.wgpu),
        ..Default::default()
    }))
    .map_err(|err| format!("adaptador de vídeo: {err}"))?;
    if let Some(surf) = st.surface.as_ref() {
        let caps = surf.wgpu.get_capabilities(&adapter);
        st.format = caps
            .formats
            .iter()
            .copied()
            .find(|format| format.is_srgb())
            .unwrap_or(caps.formats[0]);
        // transparência de verdade: o modo "opaco" pintaria a bolha de preto
        st.alpha = caps
            .alpha_modes
            .iter()
            .copied()
            .find(|mode| matches!(mode, wgpu::CompositeAlphaMode::PreMultiplied))
            .or_else(|| {
                caps.alpha_modes
                    .iter()
                    .copied()
                    .find(|mode| matches!(mode, wgpu::CompositeAlphaMode::PostMultiplied))
            })
            .unwrap_or_else(|| {
                caps.alpha_modes
                    .first()
                    .copied()
                    .unwrap_or(wgpu::CompositeAlphaMode::Auto)
            });
        st.surface.as_mut().unwrap().physical = (0, 0);
    }
    let (device, gpu_queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("hashimemo"),
        ..Default::default()
    }))
    .map_err(|err| format!("dispositivo de vídeo: {err}"))?;

    let mut renderer = egui_wgpu::Renderer::new(&device, st.format, Default::default());

    let ctx = egui::Context::default();
    crate::configure_ctx(&ctx);
    platform::set_context(ctx.clone());

    let (wake_read, wake_write) = wake_pipe()?;
    platform::set_wake_fd(wake_write);
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
    platform::set_shell_tx(cmd_tx);

    let start = Instant::now();
    let mut drawn_once = false;

    while !st.quit {
        if st.surface.is_none() {
            // sem superfície o frame não roda, mas os pedidos (bandeja/atalho)
            // ainda precisam ser atendidos
            app.logic_impl(&ctx);
        }
        let mut recreate = false;
        let mut visibility = None;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                platform::ShellCmd::Show => {
                    if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                        eprintln!("HashiMemo: cmd Show");
                    }
                    visibility = Some(true);
                }
                platform::ShellCmd::Hide => {
                    if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                        eprintln!("HashiMemo: cmd Hide");
                    }
                    visibility = Some(false);
                }
                platform::ShellCmd::Level(level) => {
                    if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                        eprintln!("HashiMemo: cmd Level {level} (modo atual {mode:?})");
                    }
                    let next = Mode::from_level(&level);
                    let next = if fallback && next == Mode::Docked {
                        Mode::Float
                    } else {
                        next
                    };
                    if next != mode || st.surface.is_none() {
                        mode = next;
                        recreate = true;
                        visibility = Some(true);
                    }
                }
                platform::ShellCmd::Bubble { x, y } => {
                    st.bubble_at = Some((x, y));
                    st.bubble_rect = Some((x, y, BUBBLE_SIZE as i32, BUBBLE_SIZE as i32));
                    st.bubble_extra = None;
                    if mode != Mode::Bubble || st.surface.is_none() {
                        mode = Mode::Bubble;
                        recreate = true;
                        visibility = Some(true);
                    } else {
                        update_input(&mut st, &qh);
                    }
                }
                platform::ShellCmd::BubbleRect { x, y, w, h } => {
                    if h as u32 > BUBBLE_SIZE {
                        // menu: área de input extra, superfície continua fixa
                        st.bubble_extra = Some((x, y, w, h));
                    } else {
                        st.bubble_at = Some((x, y));
                        st.bubble_rect = Some((x, y, w, h));
                        st.bubble_extra = None;
                    }
                    if let Some(surf) = st.surface.as_ref()
                        && let Role::Layer(layer) = &surf.role
                    {
                        layer.set_keyboard_interactivity(if st.bubble_extra.is_some() {
                            KeyboardInteractivity::Exclusive
                        } else {
                            KeyboardInteractivity::OnDemand
                        });
                        surf.wl.commit();
                    }
                    update_input(&mut st, &qh);
                }
                platform::ShellCmd::Quit => st.quit = true,
            }
        }
        if recreate {
            teardown(&mut st, &conn);
            create_surface(&mut st, &mut queue, &instance, mode, app.settings.monitor)?;
            drawn_once = false;
            st.redraw = true;
        }
        match (visibility, st.surface.is_some()) {
            (Some(true), false) => {
                create_surface(&mut st, &mut queue, &instance, mode, app.settings.monitor)?;
                drawn_once = false;
                st.redraw = true;
            }
            (Some(false), true) => teardown(&mut st, &conn),
            _ => {}
        }

        let now = Instant::now();
        let due = st.redraw || st.repaint_at.is_some_and(|at| at <= now);
        if st.surface.is_some() && (due || !drawn_once) {
            st.redraw = false;
            drawn_once = true;
            draw(&mut st, &ctx, &mut app, &mut renderer, &device, &gpu_queue, start);
        }

        let _ = conn.flush();
        let mut fds = [
            libc::pollfd {
                fd: conn.backend().poll_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_read.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let timeout = if st.redraw {
            0
        } else {
            st.repaint_at
                .map(|at| at.saturating_duration_since(Instant::now()))
                .unwrap_or(Duration::from_millis(1000))
                .min(Duration::from_millis(1000))
                .as_millis() as i32
        };
        if let Some(guard) = queue.prepare_read() {
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) } > 0;
            if ready && fds[0].revents & libc::POLLIN != 0 {
                let _ = guard.read();
            }
        }
        if fds[1].revents & libc::POLLIN != 0 {
            let mut buf = [0u8; 64];
            while unsafe {
                libc::read(wake_read.as_raw_fd(), buf.as_mut_ptr() as *mut c_void, buf.len())
            } > 0
            {}
            st.redraw = true;
        }
        queue
            .dispatch_pending(&mut st)
            .map_err(|err| format!("evento Wayland: {err}"))?;
    }

    teardown(&mut st, &conn);
    drop(wake_read);
    app.exit_cleanup();
    Ok(())
}

fn draw(
    st: &mut State,
    ctx: &egui::Context,
    app: &mut crate::App,
    renderer: &mut egui_wgpu::Renderer,
    device: &wgpu::Device,
    gpu_queue: &wgpu::Queue,
    start: Instant,
) {
    let (logical, scale) = {
        let Some(surf) = st.surface.as_mut() else {
            return;
        };
        if !surf.ready {
            return;
        }
        surf.reconfigure(device, st.format, st.alpha);
        (surf.logical, surf.scale)
    };

    let surface_texture = {
        let Some(surf) = st.surface.as_mut() else {
            return;
        };
        match surf.wgpu.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            _ => {
                surf.physical = (0, 0);
                st.redraw = true;
                return;
            }
        }
    };
    let (width, height) = st.surface.as_ref().map(|s| s.physical).unwrap_or((1, 1));

    ctx.set_pixels_per_point(scale);
    app.logic_impl(ctx);

    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(logical.0 as f32, logical.1 as f32),
        )),
        time: Some(start.elapsed().as_secs_f64()),
        focused: st.focused,
        events: mem::take(&mut st.events),
        ..Default::default()
    };

    let mut output = ctx.run_ui(input, |ui| app.ui_impl(ui));

    for (id, deltas) in &output.textures_delta.set {
        for delta in deltas {
            renderer.update_texture(device, gpu_queue, *id, delta);
        }
    }

    let primitives = ctx.tessellate(output.shapes, ctx.pixels_per_point());
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point: ctx.pixels_per_point(),
    };
    let clear = app.clear_color(&egui::Visuals::dark());
    let clear = wgpu::Color {
        r: clear[0] as f64,
        g: clear[1] as f64,
        b: clear[2] as f64,
        a: clear[3] as f64,
    };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("hashimemo"),
    });
    renderer.update_buffers(device, gpu_queue, &mut encoder, &primitives, &screen);
    {
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hashimemo"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        renderer.render(&mut pass.forget_lifetime(), &primitives, &screen);
    }
    gpu_queue.submit([encoder.finish()]);
    gpu_queue.present(surface_texture);
    for id in &output.textures_delta.free {
        renderer.free_texture(id);
    }
    output.textures_delta.clear();

    apply_platform_output(st, &output.platform_output, scale);
    let delay = output
        .viewport_output
        .values()
        .map(|viewport| viewport.repaint_delay)
        .min()
        .unwrap_or(Duration::MAX);
    st.repaint_at = if delay == Duration::MAX {
        None
    } else {
        Some(Instant::now() + delay)
    };
}

fn apply_platform_output(st: &mut State, output: &egui::PlatformOutput, scale: f32) {
    for command in &output.commands {
        match command {
            egui::OutputCommand::CopyText(text) if !text.is_empty() => {
                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                    let _ = clipboard.set_text(text.clone());
                }
            }
            egui::OutputCommand::OpenUrl(url) => {
                let _ = std::process::Command::new("xdg-open").arg(&url.url).spawn();
            }
            _ => {}
        }
    }
    if output.cursor_icon != st.cursor_icon {
        st.cursor_icon = output.cursor_icon;
        if let (Some(cursor), Some(serial)) = (st.cursor.as_ref(), st.enter_serial) {
            cursor.set_shape(serial, cursor_shape(output.cursor_icon));
        }
    }
    let rect = output.ime.as_ref().map(|ime| ime.cursor_rect);
    if rect != st.ime_rect {
        st.ime_rect = rect;
        if let (Some(ime), Some(rect)) = (st.text_input.as_ref(), rect) {
            ime.set_cursor_rectangle(
                (rect.min.x * scale) as i32,
                (rect.min.y * scale) as i32,
                (rect.width() * scale).max(1.0) as i32,
                (rect.height() * scale).max(1.0) as i32,
            );
            ime.commit();
        }
    }
}

fn cursor_shape(icon: egui::CursorIcon) -> CursorShape {
    use egui::CursorIcon as C;
    match icon {
        C::Default => CursorShape::Default,
        C::PointingHand => CursorShape::Pointer,
        C::Text => CursorShape::Text,
        C::Crosshair => CursorShape::Crosshair,
        C::Move | C::AllScroll => CursorShape::Move,
        C::Grab => CursorShape::Grab,
        C::Grabbing => CursorShape::Grabbing,
        C::NotAllowed | C::NoDrop => CursorShape::NotAllowed,
        C::Wait | C::Progress => CursorShape::Wait,
        C::Help => CursorShape::Help,
        C::ResizeHorizontal | C::ResizeColumn | C::ResizeEast | C::ResizeWest => {
            CursorShape::EwResize
        }
        C::ResizeVertical | C::ResizeRow | C::ResizeNorth | C::ResizeSouth => CursorShape::NsResize,
        C::ResizeNeSw => CursorShape::NeswResize,
        C::ResizeNwSe => CursorShape::NwseResize,
        C::Copy => CursorShape::Copy,
        C::Alias => CursorShape::Alias,
        _ => CursorShape::Default,
    }
}

#[derive(Debug)]
struct WaylandDisplayH(WaylandDisplayHandle);

impl WaylandDisplayH {
    fn new(conn: &Connection) -> Self {
        Self(WaylandDisplayHandle::new(
            NonNull::new(conn.backend().display_ptr() as *mut c_void).unwrap(),
        ))
    }
}

impl HasDisplayHandle for WaylandDisplayH {
    fn display_handle(&self) -> Result<DisplayHandle<'static>, HandleError> {
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::Wayland(self.0)) })
    }
}

unsafe impl Send for WaylandDisplayH {}
unsafe impl Sync for WaylandDisplayH {}

struct WaylandSurfaceH(WaylandWindowHandle);

impl WaylandSurfaceH {
    fn new(surface: &WlSurface) -> Self {
        Self(WaylandWindowHandle::new(
            NonNull::new(surface.id().as_ptr() as *mut c_void).unwrap(),
        ))
    }
}

impl HasWindowHandle for WaylandSurfaceH {
    fn window_handle(&self) -> Result<WindowHandle<'static>, HandleError> {
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Wayland(self.0)) })
    }
}

unsafe impl Send for WaylandSurfaceH {}
unsafe impl Sync for WaylandSurfaceH {}

fn update_input(st: &mut State, qh: &QueueHandle<State>) {
    if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
        eprintln!(
            "HashiMemo: input rect={:?} extra={:?} grabbed={}",
            st.bubble_rect, st.bubble_extra, st.bubble_grabbed
        );
    }
    let Some(surf) = st.surface.as_ref() else {
        return;
    };
    let region = st.compositor.create_region(qh, ());
    if st.bubble_grabbed || st.bubble_extra.is_some() {
        // arraste ou menu aberto: a superfície inteira recebe o ponteiro,
        // senão o clique fora do menu (e o Esc) nunca chegam no app
        region.add(0, 0, 1_000_000, 1_000_000);
    } else {
        if let Some((x, y, w, h)) = st.bubble_rect {
            region.add(x, y, w.max(1), h.max(1));
        }
        if let Some((x, y, w, h)) = st.bubble_extra {
            region.add(x, y, w.max(1), h.max(1));
        }
    }
    surf.wl.set_input_region(Some(&region));
    // a região vale no commit; destruir depois dele (antes, o KWin ignora)
    surf.wl.commit();
    region.destroy();
}

fn wake_pipe() -> Result<(OwnedFd, i32), String> {
    let mut fds = [0i32; 2];
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
    if rc != 0 {
        return Err(format!("pipe: {}", std::io::Error::last_os_error()));
    }
    Ok((unsafe { OwnedFd::from_raw_fd(fds[0]) }, fds[1]))
}

impl Dispatch<WlRegistry, wayland_client::globals::GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        st: &mut Self,
        proxy: &wl_output::WlOutput,
        event: <wl_output::WlOutput as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = st.outputs.iter_mut().find(|output| output.wl == *proxy) else {
            return;
        };
        match event {
            wl_output::Event::Geometry { x, y, .. } => {
                output.x = x;
                output.y = y;
            }
            wl_output::Event::Mode {
                flags,
                width,
                height,
                ..
            } => {
                if flags
                    .into_result()
                    .map(|flags| flags.contains(wl_output::Mode::Current))
                    .unwrap_or(false)
                {
                    output.width = width;
                    output.height = height;
                }
            }
            wl_output::Event::Scale { factor } => output.scale = factor.max(1),
            wl_output::Event::Name { name } => output.name = name,
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        st: &mut Self,
        _: &ZwlrLayerSurfaceV1,
        event: <ZwlrLayerSurfaceV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event;
        match event {
            Event::Configure {
                serial,
                width,
                height,
            } => {
                if let Some(surf) = st.surface.as_mut()
                    && let Role::Layer(layer) = &surf.role
                {
                    layer.ack_configure(serial);
                    surf.serial = serial;
                    if width > 0 && height > 0 {
                        surf.logical = (width, height);
                    }
                    if !surf.zone_applied {
                        surf.zone_applied = true;
                        layer.set_exclusive_zone(surf.zone);
                    }
                    surf.wl.commit();
                    surf.ready = true;
                    st.redraw = true;
                }
            }
            Event::Closed => st.quit = true,
            _ => {}
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        st: &mut Self,
        _: &xdg_surface::XdgSurface,
        event: <xdg_surface::XdgSurface as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event
            && let Some(surf) = st.surface.as_mut()
            && let Role::Xdg { xdg, .. } = &surf.role
        {
            xdg.ack_configure(serial);
            surf.serial = serial;
            surf.wl.commit();
            surf.ready = true;
            st.redraw = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        st: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: <xdg_toplevel::XdgToplevel as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                if let Some(surf) = st.surface.as_mut()
                    && width > 0
                    && height > 0
                {
                    surf.logical = (width as u32, height as u32);
                    st.redraw = true;
                }
            }
            xdg_toplevel::Event::Close => st.quit = true,
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: <xdg_wm_base::XdgWmBase as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        st: &mut Self,
        seat: &wl_seat::WlSeat,
        event: <wl_seat::WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event
            && let Ok(caps) = capabilities.into_result()
        {
            use wl_seat::Capability;
            if caps.contains(Capability::Keyboard) && st.keyboard.is_none() {
                st.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if caps.contains(Capability::Pointer) && st.pointer.is_none() {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: criando ponteiro");
                }
                let pointer = seat.get_pointer(qh, ());
                if let Some(manager) = &st.cursor_manager {
                    st.cursor = Some(manager.get_pointer(&pointer, qh, ()));
                }
                st.pointer = Some(pointer);
            }
        }
    }
}

delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore ZwpTextInputManagerV3);
delegate_noop!(State: ignore WpCursorShapeManagerV1);
delegate_noop!(State: ignore WpCursorShapeDeviceV1);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore wl_callback::WlCallback);
delegate_noop!(State: ignore ZwlrLayerShellV1);
