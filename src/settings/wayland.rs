//! The compositor decides whether to grant focus. winit can apply an activation
//! token at creation, but an existing window needs xdg_activation_v1.activate.
use super::*;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::{Backend, ObjectId},
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{wl_keyboard, wl_registry, wl_seat, wl_surface::WlSurface},
};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1, xdg_activation_v1::XdgActivationV1,
};
use winit::{
    platform::{
        startup_notify::{EventLoopExtStartupNotify, WindowAttributesExtStartupNotify},
        wayland::ActiveEventLoopExtWayland,
    },
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
    window::{UserAttentionType, WindowAttributes},
};

pub fn is_wayland(window: &Window) -> bool {
    window
        .window_handle()
        .is_ok_and(|h| matches!(h.as_raw(), RawWindowHandle::Wayland(_)))
}

pub fn startup(el: &ActiveEventLoop, attrs: WindowAttributes) -> WindowAttributes {
    if el.is_wayland()
        && let Some(token) = el.read_token_from_env()
    {
        return attrs.with_activation_token(token);
    }
    attrs
}

// Allocate only on the first settings request. A compositor without the
// protocol needs no further discovery and no timer or background task.
#[derive(Default)]
pub struct Activation(std::cell::OnceCell<Option<Box<Protocol>>>);

impl Activation {
    fn protocol(&mut self, window: &Arc<Window>) -> Option<&mut Protocol> {
        self.0.get_or_init(|| Protocol::bind(window).map(Box::new));
        self.0.get_mut()?.as_deref_mut()
    }

    pub fn raise(&mut self, window: &Arc<Window>, token: Option<String>) {
        if let Some(token) = token
            && let Some(p) = self.protocol(window)
        {
            p.manager.activate(token, &p.surface);
            let _ = p.queue.flush();
        } else {
            window.request_user_attention(Some(UserAttentionType::Informational));
        }
    }

    pub fn request(&mut self, window: &Arc<Window>) -> Option<String> {
        if !is_wayland(window) || !window.has_focus() {
            return None;
        }
        let p = self.protocol(window)?;
        let mut state = State::default();
        let handle = p.queue.handle();
        let token = p.manager.get_activation_token(&handle, ());
        token.set_surface(&p.surface);
        // winit does not expose the input serial. A temporary keyboard gets
        // an enter event only for the surface that actually has seat focus.
        // Never keep a second input subscription or interpret any key events.
        if let Ok(seat) = p.globals.bind::<wl_seat::WlSeat, _, _>(&handle, 5..=5, ()) {
            p.queue.roundtrip(&mut state).ok()?;
            if state.keyboard {
                let keyboard = seat.get_keyboard(&handle, ());
                p.queue.roundtrip(&mut state).ok()?;
                keyboard.release();
                if let Some((serial, surface)) = state.enter.take()
                    && surface == p.surface
                {
                    token.set_serial(serial, &seat);
                }
            }
            seat.release();
        }
        token.commit();
        p.queue.roundtrip(&mut state).ok()?;
        token.destroy();
        state.token
    }
}

// All proxies and the guest backend are dropped before the borrowed window.
struct Protocol {
    manager: XdgActivationV1,
    surface: WlSurface,
    globals: GlobalList,
    queue: EventQueue<State>,
    _window: Arc<Window>,
}

impl Protocol {
    fn bind(window: &Arc<Window>) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: both pointers come from the same live winit window. The
        // event-loop thread owns these proxies and drops them before exiting.
        // Guest mode leaves the display and the original wl_surface with winit.
        let (backend, id) = unsafe {
            (
                Backend::from_foreign_display(display.display.as_ptr().cast()),
                ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()).ok()?,
            )
        };
        let connection = Connection::from_backend(backend);
        let surface = WlSurface::from_id(&connection, id).ok()?;
        let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
        let manager = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        Some(Self {
            manager,
            surface,
            globals,
            queue,
            _window: window.clone(),
        })
    }
}

impl Drop for Protocol {
    fn drop(&mut self) {
        self.manager.destroy();
    }
}

#[derive(Default)]
struct State {
    keyboard: bool,
    enter: Option<(u32, WlSurface)>,
    token: Option<String>,
}

wayland_client::delegate_noop!(State: XdgActivationV1);
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            state.keyboard = caps.contains(wl_seat::Capability::Keyboard);
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter {
                serial, surface, ..
            } => state.enter = Some((serial, surface)),
            wl_keyboard::Event::Leave { .. } => state.enter = None,
            _ => (),
        }
    }
}

impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_activation_token_v1::XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            state.token = Some(token);
        }
    }
}
