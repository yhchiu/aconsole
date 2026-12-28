//! Submit a BGRA frame on a matching X11 TrueColor visual. The separate
//! connection owns the GC and checks server errors without a global Xlib hook.
use super::*;
use pixels::wgpu;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::xproto::{ConnectionExt, CreateGCAux, ImageFormat, ImageOrder, VisualClass},
    rust_connection::RustConnection,
};

pub const NAME: &str = "X11";

// Only queried on the first application keypad operator after a focus or
// lock change. The named XKB indicator also works with remapped modifiers.
pub fn num_lock() -> Option<bool> {
    use x11rb::protocol::xkb::{ConnectionExt, ID, LedClass};

    let (conn, _) = RustConnection::connect(None).ok()?;
    let name = conn.intern_atom(true, b"Num Lock").ok()?;
    if !conn.xkb_use_extension(1, 0).ok()?.reply().ok()?.supported {
        return None;
    }
    let atom = name.reply().ok()?.atom;
    if atom == x11rb::NONE {
        return None;
    }
    let led = conn
        .xkb_get_named_indicator(
            ID::USE_CORE_KBD.into(),
            LedClass::DFLT_XI_CLASS,
            ID::DFLT_XI_ID,
            atom,
        )
        .ok()?
        .reply()
        .ok()?;
    led.found.then_some(led.on)
}

// Let X11 start copying earlier strips while we send the rest of the frame.
// Respect smaller server limits, including the BIG-REQUESTS length word.
fn upload_rows(stride: usize, limit: usize) -> usize {
    const MAX_PAYLOAD: usize = 256 * 1024;
    limit.saturating_sub(28).min(MAX_PAYLOAD) / stride
}

pub struct Presenter {
    conn: Box<RustConnection>,
    id: u32,
    gc: u32,
    depth: u8,
}

pub fn automatic_x11(win: &Window) -> Option<u32> {
    let RawWindowHandle::Xlib(raw) = win.window_handle().ok()?.as_raw() else {
        return None;
    };
    if std::env::var_os("WGPU_BACKEND").is_some() || std::env::var_os("WGPU_ADAPTER_NAME").is_some()
    {
        return None;
    }
    raw.window.try_into().ok()
}

pub fn probe(win: &Window) -> Option<Presenter> {
    let id = automatic_x11(win)?;
    if !software::uses_cpu(win, wgpu::Backends::VULKAN | wgpu::Backends::GL) {
        return None;
    }
    Presenter::new(id)
}

pub fn retry_gl(backend: wgpu::Backend, device: wgpu::DeviceType, previous: bool) -> bool {
    device == wgpu::DeviceType::Cpu
        && (backend == wgpu::Backend::Vulkan || (previous && backend == wgpu::Backend::Gl))
}

#[test]
fn only_redirect_vulkan_software_recovery() {
    use wgpu::{
        Backend::{Gl, Vulkan},
        DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, VirtualGpu},
    };
    assert!(retry_gl(Vulkan, Cpu, false));
    assert!(!retry_gl(Gl, Cpu, false));
    assert!(retry_gl(Gl, Cpu, true));
    for device in [DiscreteGpu, IntegratedGpu, VirtualGpu] {
        assert!(!retry_gl(Vulkan, device, false));
        assert!(!retry_gl(Gl, device, true));
    }
}

impl Presenter {
    fn new(id: u32) -> Option<Self> {
        let (conn, _) = RustConnection::connect(None).ok()?;
        let attrs = conn.get_window_attributes(id).ok()?.reply().ok()?;
        let screen = conn.setup();
        let depth = screen
            .roots
            .iter()
            .flat_map(|s| &s.allowed_depths)
            .find(|d| {
                d.visuals.iter().any(|v| {
                    v.visual_id == attrs.visual
                        && v.class == VisualClass::TRUE_COLOR
                        && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
                })
            })?
            .depth;
        if !matches!(depth, 24 | 32)
            || screen.image_byte_order != ImageOrder::LSB_FIRST
            || !screen
                .pixmap_formats
                .iter()
                .any(|f| f.depth == depth && f.bits_per_pixel == 32 && f.scanline_pad == 32)
        {
            return None;
        }
        let gc = conn.generate_id().ok()?;
        conn.create_gc(gc, id, &CreateGCAux::new())
            .ok()?
            .check()
            .ok()?;
        Some(Self {
            conn: Box::new(conn),
            id,
            gc,
            depth,
        })
    }

    pub fn present(
        &self,
        _: &Window,
        size: PhysicalSize<u32>,
        frame: &[u8],
    ) -> Result<bool, Fault> {
        self.put(size, frame, self.conn.maximum_request_bytes())
    }

    fn put(&self, size: PhysicalSize<u32>, frame: &[u8], limit: usize) -> Result<bool, Fault> {
        if size.width == 0 || size.height == 0 {
            return Err(Fault::Device);
        }
        let width = u16::try_from(size.width).map_err(|_| Fault::Device)?;
        let stride = usize::from(width) * 4;
        let rows = upload_rows(stride, limit);
        if rows == 0
            || size.height > i16::MAX as u32
            || frame.len() != stride * size.height as usize
        {
            return Err(Fault::Device);
        }
        let chunks = frame.chunks(rows * stride);
        let mut requests = Vec::with_capacity(chunks.len());
        for (i, chunk) in chunks.enumerate() {
            requests.push(
                self.conn
                    .put_image(
                        ImageFormat::Z_PIXMAP,
                        self.id,
                        self.gc,
                        width,
                        (chunk.len() / stride) as u16,
                        0,
                        (i * rows) as i16,
                        0,
                        self.depth,
                        chunk,
                    )
                    .map_err(|_| Fault::Device)?,
            );
        }
        for request in requests {
            request.check().map_err(|_| Fault::Device)?;
        }
        Ok(true)
    }
}

#[test]
fn upload_respects_server_limit_and_keeps_whole_scanlines() {
    let stride = 1460 * 4;
    assert_eq!(upload_rows(stride, stride + 27), 0);
    assert_eq!(upload_rows(stride, 2 * stride + 28), 2);
    assert_eq!(upload_rows(stride, usize::MAX), 44);
    assert_eq!(upload_rows(usize::from(u16::MAX) * 4, usize::MAX), 1);
}

#[test]
#[ignore = "requires a private X11 server"]
fn split_upload_preserves_channel_order_and_checks_server_errors() {
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};
    let (conn, index) = RustConnection::connect(None).unwrap();
    let root = conn.setup().roots[index].root;
    let id = conn.generate_id().unwrap();
    conn.create_window(
        0,
        id,
        root,
        0,
        0,
        5,
        3,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new(),
    )
    .unwrap()
    .check()
    .unwrap();
    conn.map_window(id).unwrap().check().unwrap();
    let presenter = Presenter::new(id).unwrap();
    let size = PhysicalSize::new(5, 3);
    let frame = (0..15).flat_map(|i| [i, 23, 91, 255]).collect::<Vec<u8>>();
    assert_eq!(presenter.put(size, &frame, 47), Err(Fault::Device));
    assert_eq!(presenter.put(size, &frame[..59], 48), Err(Fault::Device));
    assert_eq!(presenter.put(size, &frame, 48), Ok(true));
    let pixels = conn
        .get_image(ImageFormat::Z_PIXMAP, id, 0, 0, 5, 3, u32::MAX)
        .unwrap()
        .reply()
        .unwrap();
    for (i, pixel) in pixels.data.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(pixel[..3], frame[i * 4..i * 4 + 3]);
    }
    conn.destroy_window(id).unwrap().check().unwrap();
    assert_eq!(presenter.put(size, &frame, 48), Err(Fault::Device));
}
