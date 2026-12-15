use super::*;
use pixels::wgpu::{self, SurfaceError};
use std::sync::atomic::AtomicU8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Timeout,
    Surface,
    Device,
    Memory,
    Init,
}

impl From<pixels::Error> for Fault {
    fn from(error: pixels::Error) -> Self {
        match error {
            pixels::Error::Surface(SurfaceError::Timeout) => Self::Timeout,
            pixels::Error::Surface(SurfaceError::Lost | SurfaceError::Outdated) => Self::Surface,
            pixels::Error::Surface(SurfaceError::OutOfMemory) => Self::Memory,
            _ => Self::Device,
        }
    }
}

impl Fault {
    fn title(self, l: Lang) -> String {
        let reason = match self {
            Self::Timeout => l.tr("Display timed out", "顯示逾時"),
            Self::Surface => l.tr("Display surface unavailable", "顯示表面無法使用"),
            Self::Device => l.tr("Graphics device lost", "繪圖裝置遺失"),
            Self::Memory => l.tr("Out of graphics memory", "繪圖記憶體不足"),
            Self::Init => l.tr("Display initialization failed", "顯示初始化失敗"),
        };
        format!(
            "aconsole — {reason} — {}",
            l.tr("Press F5 to retry", "按 F5 重試")
        )
    }
}

// Each device owns a separate signal, even if callbacks outlive its Pixels.
#[derive(Default)]
pub struct Signal(AtomicU8);
impl Signal {
    fn notify(&self, memory: bool, wake: &Wake) {
        if self
            .0
            .fetch_max(if memory { 2 } else { 1 }, Ordering::Release)
            == 0
        {
            wake()
        }
    }
    pub fn listen(self: &Arc<Self>, device: &wgpu::Device, wake: Wake) {
        let (lost, notify) = (self.clone(), wake.clone());
        device.set_device_lost_callback(move |_, _| lost.notify(false, &notify));
        let errors = self.clone();
        device.on_uncaptured_error(Arc::new(move |error| {
            errors.notify(matches!(error, wgpu::Error::OutOfMemory { .. }), &wake)
        }));
    }
    pub fn pending(&self) -> Option<Fault> {
        match self.0.load(Ordering::Acquire) {
            0 => None,
            1 => Some(Fault::Device),
            _ => Some(Fault::Memory),
        }
    }
}

#[derive(Default, Debug, PartialEq)]
pub enum Recovery {
    #[default]
    Ready,
    Timeout(Instant),
    Retrying,
    Manual,
}
impl Recovery {
    pub fn blocked(&self) -> bool {
        matches!(self, Self::Retrying | Self::Manual)
    }
    pub fn can_draw(&self, now: Instant) -> bool {
        match self {
            Self::Manual => false,
            Self::Timeout(due) => now >= *due,
            _ => true,
        }
    }
    fn fail(&mut self, fault: Fault) {
        *self = match (&self, fault) {
            (_, Fault::Init | Fault::Memory) => Self::Manual,
            (Self::Ready, Fault::Timeout) => {
                Self::Timeout(Instant::now() + Duration::from_millis(50))
            }
            (Self::Ready, _) => Self::Retrying,
            _ => Self::Manual,
        }
    }
    pub fn retry(&mut self, repeat: bool) -> bool {
        if !repeat && *self == Self::Manual {
            *self = Self::Retrying;
            return true;
        }
        false
    }
}

impl App {
    pub fn check_device(&mut self) {
        if let Some(fault) = self.signal.pending() {
            self.display_fault(fault);
        }
    }
    pub fn display_fault(&mut self, fault: Fault) {
        self.recovery.fail(fault);
        // pixels already retried acquisition once. Reconfigure at the next
        // valid extent, preserving the device unless it is unusable.
        if matches!(fault, Fault::Device | Fault::Memory | Fault::Init) {
            self.signal = Arc::default();
            self.reset_settings_gpu();
            self.gpu = None;
        } else if fault == Fault::Surface {
            self.pending.get_or_insert(self.extent);
        }
        self.dirty = true;
        if self.recovery == Recovery::Manual
            && let Some(w) = &self.window
        {
            w.set_title(&fault.title(self.lang))
        }
    }
}

#[test]
fn one_retry_until_submission() {
    for (error, expected) in [
        (SurfaceError::Timeout, Fault::Timeout),
        (SurfaceError::Lost, Fault::Surface),
        (SurfaceError::Outdated, Fault::Surface),
        (SurfaceError::OutOfMemory, Fault::Memory),
        (SurfaceError::Other, Fault::Device),
    ] {
        let fault = Fault::from(pixels::Error::Surface(error));
        assert_eq!(fault, expected);
        let mut policy = Recovery::Ready;
        policy.fail(fault);
        if fault == Fault::Timeout {
            assert!(!policy.blocked());
            assert!(!policy.can_draw(Instant::now()));
        }
        if fault != Fault::Memory {
            assert!(policy.can_draw(Instant::now() + Duration::from_secs(1)));
            policy.fail(fault);
        }
        for _ in 0..100 {
            assert!(!policy.can_draw(Instant::now() + Duration::from_secs(1)));
            assert!(!policy.retry(true));
        }
        assert!(policy.retry(false));
        assert!(!policy.retry(false));
        policy.fail(fault);
        assert_eq!(policy, Recovery::Manual);
    }
    let mut policy = Recovery::Ready;
    policy.fail(Fault::Init);
    assert_eq!(policy, Recovery::Manual);
    assert_ne!(
        Fault::Init.title(Lang(true)),
        Fault::Init.title(Lang(false))
    );
}
