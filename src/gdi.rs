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

pub const NAME: &str = "Gdi";
pub struct Presenter;

pub fn probe(win: &Window) -> Option<Presenter> {
    software::uses_cpu(win, wgpu::Backends::DX12, wgpu::Backend::Dx12).then_some(Presenter)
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

impl Presenter {
    pub fn present(
        &self,
        win: &Window,
        size: PhysicalSize<u32>,
        frame: &[u8],
    ) -> Result<bool, Fault> {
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
