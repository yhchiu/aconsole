//! Present the existing top-down BGRA canvas directly on Windows CPU adapters.
use super::*;
use pixels::wgpu;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetClipBox, GetDC, NULLREGION,
        ReleaseDC, SetDIBitsToDevice,
    },
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Default)]
pub enum Software {
    #[default]
    Unknown,
    Canvas(Vec<u8>),
    Pixels,
}

/// Match pixels 0.16 adapter selection, stopping before device creation.
/// A failed probe must still go through the normal renderer and F5 path.
pub fn uses_cpu(window: &Window) -> bool {
    let backends = wgpu::Backends::from_env().unwrap_or_else(wgpu::Backends::all);
    if !backends.contains(wgpu::Backends::DX12) {
        return false;
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        ..Default::default()
    });
    let Ok(surface) = instance.create_surface(window) else {
        return false;
    };
    pollster::block_on(wgpu::util::initialize_adapter_from_env_or_default(
        &instance,
        Some(&surface),
    ))
    .is_ok_and(|adapter| {
        let info = adapter.get_info();
        info.backend == wgpu::Backend::Dx12 && info.device_type == wgpu::DeviceType::Cpu
    })
}

fn header(size: PhysicalSize<u32>) -> Option<BITMAPINFOHEADER> {
    let (w, h) = (
        i32::try_from(size.width).ok()?,
        i32::try_from(size.height).ok()?,
    );
    // Canvas indexes pixels in u32 byte offsets.
    size.width.checked_mul(size.height)?.checked_mul(4)?;
    if w == 0 || h == 0 {
        return None;
    }
    Some(BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    })
}

fn present(win: &Window, size: PhysicalSize<u32>, frame: &[u8]) -> Result<bool, Fault> {
    let Some(info) = header(size) else {
        return Err(Fault::Device);
    };
    let Ok(handle) = win.window_handle() else {
        return Err(Fault::Device);
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return Err(Fault::Device);
    };
    if frame.len() != (size.width * size.height * 4) as usize {
        return Err(Fault::Device);
    }
    let info = BITMAPINFO {
        bmiHeader: info,
        ..Default::default()
    };
    let hwnd = raw.hwnd.get() as _;
    // SAFETY: the borrowed HWND is live on its event thread. The DIB header
    // describes exactly the checked slice, 32 bits per pixel, DWORD-aligned
    // scanlines. GDI reads both synchronously. Release the DC on this thread.
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return Err(Fault::Device);
        }
        let lines = SetDIBitsToDevice(
            dc,
            0,
            0,
            size.width,
            size.height,
            0,
            0,
            0,
            size.height,
            frame.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        let hidden = lines == 0 && GetClipBox(dc, &mut RECT::default()) == NULLREGION;
        ReleaseDC(hwnd, dc);
        match (lines, hidden) {
            (0, true) => Ok(false),
            (1.., _) => Ok(true),
            _ => Err(Fault::Device),
        }
    }
}

impl App {
    pub fn software_frame(&mut self, win: &Window) {
        let Software::Canvas(mut buf) = std::mem::take(&mut self.software) else {
            unreachable!()
        };
        let size = self.extent;
        if header(size).is_none() {
            self.display_fault(Fault::Init);
            return;
        }
        let bytes = (size.width * size.height * 4) as usize;
        if buf
            .try_reserve_exact(bytes.saturating_sub(buf.len()))
            .is_err()
        {
            self.display_fault(Fault::Memory);
            return;
        }
        buf.resize(bytes, 0);
        if let Some(t) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
            t.painting = Some(Instant::now());
        }
        self.paint(&mut buf, true);
        if let Some(t) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
            t.painted = Some(Instant::now());
            t.acquired = t.painted;
        }
        match present(win, size, &buf) {
            Ok(visible) => {
                self.software = Software::Canvas(buf);
                // A fully clipped DC did not submit a frame for this key.
                if visible {
                    self.submitted();
                }
            }
            Err(fault) => {
                self.software = Software::Pixels;
                self.display_fault(fault);
            }
        }
    }
}

#[test]
fn dib_uses_canvas_channel_order_and_rejects_invalid_extents() {
    let info = header(PhysicalSize::new(13, 17)).unwrap();
    assert_eq!((info.biWidth, info.biHeight), (13, -17));
    assert_eq!((info.biBitCount, info.biCompression), (32, BI_RGB));
    for (w, h) in [(0, 10), (10, 0), (u32::MAX, 1), (32768, 32768)] {
        assert!(header(PhysicalSize::new(w, h)).is_none());
    }
}
