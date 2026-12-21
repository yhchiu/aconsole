//! Retain the CPU canvas for native terminal presentation.
use super::*;
use pixels::wgpu;

fn valid_size(size: PhysicalSize<u32>) -> bool {
    size.width != 0
        && size.height != 0
        && size
            .width
            .checked_mul(size.height)
            .and_then(|n| n.checked_mul(4))
            .is_some()
}

#[derive(Default)]
pub enum Software {
    #[default]
    Unknown,
    Canvas(Vec<u8>, native::Presenter),
    Pixels,
}

/// Match pixels 0.16 adapter selection, stopping before device creation.
/// A failed probe must still go through the normal renderer and F5 path.
pub fn uses_cpu(window: &Window, supported: wgpu::Backends) -> bool {
    let backends = wgpu::Backends::from_env().unwrap_or_else(wgpu::Backends::all);
    if !backends.intersects(supported) {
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
        supports_adapter(supported, info.backend, info.device_type)
    })
}

fn supports_adapter(
    supported: wgpu::Backends,
    backend: wgpu::Backend,
    device: wgpu::DeviceType,
) -> bool {
    device == wgpu::DeviceType::Cpu && supported.contains(backend.into())
}

#[test]
fn native_presentation_only_replaces_supported_software_adapters() {
    use wgpu::{Backend::*, Backends, DeviceType::*};
    let x11 = Backends::VULKAN | Backends::GL;
    for backend in [Vulkan, Gl, Dx12] {
        assert_eq!(supports_adapter(x11, backend, Cpu), backend != Dx12);
        assert_eq!(
            supports_adapter(Backends::DX12, backend, Cpu),
            backend == Dx12
        );
        for device in [DiscreteGpu, IntegratedGpu, VirtualGpu, Other] {
            assert!(!supports_adapter(Backends::all(), backend, device));
        }
    }
}

impl App {
    pub fn software_frame(&mut self, win: &Window) {
        let Software::Canvas(mut buf, target) = std::mem::take(&mut self.software) else {
            unreachable!()
        };
        let size = self.extent;
        if !valid_size(size) {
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
        match target.present(win, size, &buf) {
            Ok(visible) => {
                self.software = Software::Canvas(buf, target);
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
