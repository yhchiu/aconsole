//! Supplement winit's translated text with the original window message.
//! The event loop still dispatches every message normally, including IME
//! messages and the real or synthetic events winit derives from them.
use super::{Event, Key, key_state};
use std::{cell::Cell, rc::Rc};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetKeyboardState, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK, MapVirtualKeyW,
    },
    WindowsAndMessaging::{MSG, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP},
};
use winit::{
    event::KeyEvent,
    event_loop::EventLoopBuilder,
    keyboard::PhysicalKey,
    platform::{
        modifier_supplement::KeyEventExtModifierSupplement, scancode::PhysicalKeyExtScancode,
        windows::EventLoopBuilderExtWindows,
    },
    window::WindowId,
};

#[derive(Clone, Copy)]
struct Message {
    window: u64,
    vk: u16,
    bits: u32,
    down: bool,
}

// Window messages are dispatched on the GUI thread. Keep a single slot:
// WM_CHAR can complete a key-down, while the next WM_KEY* supersedes it
// (notably the synthetic Control before AltGr that winit filters out).
#[derive(Default)]
pub struct Source(Rc<Cell<Option<Message>>>);

impl Source {
    pub fn install(&self, builder: &mut EventLoopBuilder<()>) {
        let slot = self.0.clone();
        builder.with_msg_hook(move |ptr| {
            // SAFETY: winit supplies a valid MSG for the duration of the hook.
            let msg = unsafe { &*ptr.cast::<MSG>() };
            let down = match msg.message {
                WM_KEYDOWN | WM_SYSKEYDOWN => true,
                WM_KEYUP | WM_SYSKEYUP => false,
                _ => return false,
            };
            slot.set(Some(Message {
                window: msg.hwnd as u64,
                vk: msg.wParam as u16,
                bits: msg.lParam as u32,
                down,
            }));
            false
        });
    }

    pub fn event<'a>(&self, window: WindowId, event: &'a KeyEvent) -> Event<'a> {
        let physical = event.physical_key;
        let down = event.state.is_pressed();
        let message = self.0.take().filter(|msg| {
            let scan = (msg.bits >> 16) & 255;
            let prefix = if msg.bits & (1 << 24) != 0 { 0xe000 } else { 0 };
            msg.window == u64::from(window)
                && msg.down == down
                && (scan == 0 || PhysicalKey::from_scancode(scan | prefix) == physical)
        });
        let mut state = [0; 256];
        // SAFETY: state has the 256 bytes required by GetKeyboardState.
        unsafe { GetKeyboardState(state.as_mut_ptr()) };
        let (vk, mut bits) = match message {
            Some(msg) => (msg.vk, msg.bits),
            None => {
                // A nested OS message loop can bypass the outer message hook.
                let scan = physical.to_scancode().unwrap_or(0);
                // SAFETY: MapVirtualKeyW accepts numeric key codes by value.
                let vk = unsafe { MapVirtualKeyW(scan, MAPVK_VSC_TO_VK) };
                (vk as u16, scan_bits(scan) | 1)
            }
        };
        if bits & 0xff0000 == 0 {
            // Touch keyboards and media keys can report a zero scan code.
            // SAFETY: MapVirtualKeyW accepts numeric key codes by value.
            bits |= scan_bits(unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) });
        }
        Event {
            physical,
            key: Key::from_message(vk, bits, key_state(&state)),
            down,
            repeat: event.repeat,
            count: bits as u16,
            text: event.text_with_all_modifiers(),
        }
    }
}

pub(crate) fn scan_bits(scan: u32) -> u32 {
    ((scan & 0xff) << 16) | (u32::from(scan >> 8 == 0xe0) << 24)
}
