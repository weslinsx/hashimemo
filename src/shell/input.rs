//! Tradução de eventos Wayland (teclado, ponteiro e IME) para eventos do egui.

use std::os::fd::AsRawFd;

use egui::{Event, ImeEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2};
use wayland_client::protocol::{
    wl_keyboard, wl_pointer, wl_seat,
};
use wayland_client::{Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3;
use xkbcommon::xkb;

use super::State;

fn modifiers(depressed: u32) -> Modifiers {
    let ctrl = depressed & 4 != 0;
    Modifiers {
        alt: depressed & 8 != 0,
        ctrl,
        shift: depressed & 1 != 0,
        mac_cmd: false,
        command: ctrl,
    }
}

fn key_from_sym(sym: u32) -> Option<Key> {
    use xkb::keysyms as k;
    Some(match sym {
        k::KEY_BackSpace => Key::Backspace,
        k::KEY_Tab => Key::Tab,
        k::KEY_Return | k::KEY_KP_Enter => Key::Enter,
        k::KEY_Escape => Key::Escape,
        k::KEY_space => Key::Space,
        k::KEY_Delete | k::KEY_KP_Delete => Key::Delete,
        k::KEY_Insert | k::KEY_KP_Insert => Key::Insert,
        k::KEY_Home | k::KEY_KP_Home => Key::Home,
        k::KEY_End | k::KEY_KP_End => Key::End,
        k::KEY_Page_Up | k::KEY_KP_Page_Up => Key::PageUp,
        k::KEY_Page_Down | k::KEY_KP_Page_Down => Key::PageDown,
        k::KEY_Left | k::KEY_KP_Left => Key::ArrowLeft,
        k::KEY_Right | k::KEY_KP_Right => Key::ArrowRight,
        k::KEY_Up | k::KEY_KP_Up => Key::ArrowUp,
        k::KEY_Down | k::KEY_KP_Down => Key::ArrowDown,
        k::KEY_F1 => Key::F1,
        k::KEY_F2 => Key::F2,
        k::KEY_F3 => Key::F3,
        k::KEY_F4 => Key::F4,
        k::KEY_F5 => Key::F5,
        k::KEY_F6 => Key::F6,
        k::KEY_F7 => Key::F7,
        k::KEY_F8 => Key::F8,
        k::KEY_F9 => Key::F9,
        k::KEY_F10 => Key::F10,
        k::KEY_F11 => Key::F11,
        k::KEY_F12 => Key::F12,
        k::KEY_comma => Key::Comma,
        k::KEY_period => Key::Period,
        k::KEY_minus => Key::Minus,
        k::KEY_equal => Key::Equals,
        k::KEY_plus => Key::Plus,
        k::KEY_slash => Key::Slash,
        k::KEY_backslash => Key::Backslash,
        k::KEY_semicolon => Key::Semicolon,
        k::KEY_apostrophe => Key::Quote,
        k::KEY_grave => Key::Backtick,
        k::KEY_bracketleft => Key::OpenBracket,
        k::KEY_bracketright => Key::CloseBracket,
        _ => {
            let ch = char::from_u32(sym)?;
            match ch {
                'a'..='z' => Key::from_name(&ch.to_ascii_uppercase().to_string())?,
                'A'..='Z' => Key::from_name(&ch.to_string())?,
                '0'..='9' => match ch {
                    '0' => Key::Num0,
                    '1' => Key::Num1,
                    '2' => Key::Num2,
                    '3' => Key::Num3,
                    '4' => Key::Num4,
                    '5' => Key::Num5,
                    '6' => Key::Num6,
                    '7' => Key::Num7,
                    '8' => Key::Num8,
                    _ => Key::Num9,
                },
                _ => return None,
            }
        }
    })
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        st: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: <wl_keyboard::WlKeyboard as Proxy>::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                if !matches!(format, WEnum::Value(wl_keyboard::KeymapFormat::XkbV1)) {
                    return;
                }
                let text = unsafe {
                    let ptr = libc::mmap(
                        std::ptr::null_mut(),
                        size as usize,
                        libc::PROT_READ,
                        libc::MAP_PRIVATE,
                        fd.as_raw_fd(),
                        0,
                    ) as *mut u8;
                    if ptr == libc::MAP_FAILED as *mut u8 {
                        return;
                    }
                    let data = std::slice::from_raw_parts(ptr, size as usize);
                    let text = String::from_utf8_lossy(data).replace('\0', "");
                    libc::munmap(ptr as *mut libc::c_void, size as usize);
                    text
                };
                if let Some(keymap) = xkb::Keymap::new_from_string(
                    &st.xkb_ctx,
                    text,
                    xkb::KEYMAP_FORMAT_TEXT_V1,
                    xkb::KEYMAP_COMPILE_NO_FLAGS,
                ) {
                    st.xkb_state = Some(xkb::State::new(&keymap));
                }
            }
            wl_keyboard::Event::Enter { .. } => {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: teclado entrou");
                }
                st.focused = true;
                if let Some(ime) = st.text_input.as_ref() {
                    ime.enable();
                    ime.set_content_type(
                        zwp_text_input_v3::ContentHint::None,
                        zwp_text_input_v3::ContentPurpose::Normal,
                    );
                    ime.commit();
                }
                st.events.push(Event::WindowFocused(true));
                st.redraw = true;
            }
            wl_keyboard::Event::Leave { .. } => {
                st.focused = false;
                if let Some(ime) = st.text_input.as_ref() {
                    ime.disable();
                    ime.commit();
                }
                st.events.push(Event::WindowFocused(false));
                st.redraw = true;
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(state) = st.xkb_state.as_mut() {
                    state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
                st.mods = modifiers(mods_depressed);
                // egui só atualiza input.modifiers por este evento
                st.events.push(Event::ModifiersChanged(st.mods));
                st.redraw = true;
            }
            wl_keyboard::Event::Key {
                key,
                state: keystate,
                ..
            } => {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: tecla crua {}", key + 8);
                }
                let pressed = matches!(keystate, WEnum::Value(wl_keyboard::KeyState::Pressed));
                let keycode = key + 8;
                let Some(xkb_state) = st.xkb_state.as_ref() else {
                    return;
                };
                let sym = xkb_state.key_get_one_sym(keycode.into());
                if let Some(key) = key_from_sym(sym.raw()) {
                    st.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: st.mods,
                    });
                }
                if pressed
                    && st.mods.ctrl
                    && matches!(sym.raw(), xkb::keysyms::KEY_v)
                    && let Ok(mut clipboard) = arboard::Clipboard::new()
                    && let Ok(text) = clipboard.get_text()
                    && !text.is_empty()
                {
                    st.events.push(Event::Paste(text));
                }
                if pressed && !st.mods.ctrl && !st.mods.alt {
                    let text = xkb_state.key_get_utf8(xkb::Keycode::new(keycode));
                    if !text.is_empty() && !text.chars().all(|ch| ch.is_control()) {
                        st.events.push(Event::Text(text));
                    }
                }
                st.redraw = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        st: &mut Self,
        _: &wl_pointer::WlPointer,
        event: <wl_pointer::WlPointer as Proxy>::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: ponteiro entrou em {surface_x},{surface_y}");
                }
                st.enter_serial = Some(serial);
                if let Some(cursor) = st.cursor.as_ref() {
                    cursor.set_shape(serial, super::cursor_shape(st.cursor_icon));
                }
                let pos = Pos2::new(surface_x as f32, surface_y as f32);
                st.pointer_pos = Some(pos);
                st.events.push(Event::PointerMoved(pos));
                st.redraw = true;
            }
            wl_pointer::Event::Leave { .. } => {
                st.enter_serial = None;
                st.redraw = true;
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let pos = Pos2::new(surface_x as f32, surface_y as f32);
                st.pointer_pos = Some(pos);
                st.events.push(Event::PointerMoved(pos));
                st.redraw = true;
            }
            wl_pointer::Event::Button {
                button, state, ..
            } => {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: botão {:?} em {:?}", button, st.pointer_pos);
                }
                let Some(pos) = st.pointer_pos else {
                    return;
                };
                let pressed = matches!(state, WEnum::Value(wl_pointer::ButtonState::Pressed));
                let button = match button {
                    272 => PointerButton::Primary,
                    273 => PointerButton::Secondary,
                    274 => PointerButton::Middle,
                    275 => PointerButton::Extra1,
                    276 => PointerButton::Extra2,
                    _ => return,
                };
                st.events.push(Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: st.mods,
                });
                st.redraw = true;
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                if !st.axis_has_120 {
                    let step = match axis {
                        WEnum::Value(wl_pointer::Axis::VerticalScroll) => Vec2::new(0.0, value as f32 / 15.0),
                        WEnum::Value(wl_pointer::Axis::HorizontalScroll) => Vec2::new(value as f32 / 15.0, 0.0),
                        _ => Vec2::ZERO,
                    };
                    st.axis_value += step;
                    st.axis_pending = true;
                }
                st.redraw = true;
            }
            wl_pointer::Event::AxisValue120 { axis, value120 } => {
                let step = match axis {
                    WEnum::Value(wl_pointer::Axis::VerticalScroll) => {
                        Vec2::new(0.0, value120 as f32 / 120.0)
                    }
                    WEnum::Value(wl_pointer::Axis::HorizontalScroll) => {
                        Vec2::new(value120 as f32 / 120.0, 0.0)
                    }
                    _ => Vec2::ZERO,
                };
                st.axis_120 += step;
                st.axis_has_120 = true;
                st.axis_pending = true;
                st.redraw = true;
            }
            wl_pointer::Event::AxisSource { axis_source } => {
                st.axis_wheel = matches!(axis_source, WEnum::Value(wl_pointer::AxisSource::Wheel));
                st.redraw = true;
            }
            wl_pointer::Event::AxisStop { .. } => {
                flush_axis(st);
            }
            wl_pointer::Event::Frame => flush_axis(st),
            _ => {}
        }
    }
}

impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for State {
    fn event(
        st: &mut Self,
        _: &zwp_text_input_v3::ZwpTextInputV3,
        event: <zwp_text_input_v3::ZwpTextInputV3 as Proxy>::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::PreeditString {
                text,
                cursor_begin,
                cursor_end,
            } => {
                st.events.push(Event::Ime(ImeEvent::Preedit {
                    text: text.unwrap_or_default(),
                    active_range_chars: if cursor_begin < 0 && cursor_end < 0 {
                        None
                    } else {
                        Some(cursor_begin.max(0) as usize..cursor_end.max(0) as usize)
                    },
                }));
                st.redraw = true;
            }
            zwp_text_input_v3::Event::CommitString { text } => {
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    st.events.push(Event::Ime(ImeEvent::Commit(text)));
                }
                st.redraw = true;
            }
            zwp_text_input_v3::Event::DeleteSurroundingText {
                before_length,
                after_length,
            } => {
                st.events.push(Event::Ime(ImeEvent::DeleteSurrounding {
                    before_chars: before_length as usize,
                    after_chars: after_length as usize,
                }));
                st.redraw = true;
            }
            _ => {}
        }
    }
}

#[allow(dead_code)]
fn flush_axis(st: &mut State) {
    if !st.axis_pending {
        return;
    }
    // Wayland manda positivo ao rolar para baixo; egui usa o oposto.
    let delta = if st.axis_has_120 {
        -st.axis_120
    } else {
        -st.axis_value
    };
    if delta != Vec2::ZERO {
        st.events.push(Event::MouseWheel {
            unit: if st.axis_has_120 || st.axis_wheel {
                MouseWheelUnit::Line
            } else {
                MouseWheelUnit::Point
            },
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: st.mods,
        });
    }
    st.axis_value = Vec2::ZERO;
    st.axis_120 = Vec2::ZERO;
    st.axis_has_120 = false;
    st.axis_pending = false;
    st.axis_wheel = false;
}

#[allow(dead_code)]
fn seat_caps(event: &wl_seat::Event) -> Option<wl_seat::Capability> {
    if let wl_seat::Event::Capabilities { capabilities } = event {
        capabilities.into_result().ok()
    } else {
        None
    }
}
