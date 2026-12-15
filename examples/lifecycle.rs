use aconsole::{Size, session::Session};
use portable_pty::CommandBuilder;
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
fn main() {
    let wake = Arc::new(|| {});
    let start = || {
        Session::start(
            CommandBuilder::new(if cfg!(windows) {
                "powershell.exe"
            } else {
                "/bin/sh"
            }),
            Size(120, 40),
            wake.clone(),
        )
        .unwrap()
    };
    let _base = start();
    for batch in 1..=10 {
        for _ in 0..100 {
            let s = start();
            assert!(s.input.push(b"echo 0123456789\rexit 0\r"));
            let mut data = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                data.extend(s.output.take(65536));
                if let Some(code) = s.status() {
                    assert_eq!(code, Ok(0));
                    break;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(3))
            }
            assert!(data.windows(10).any(|w| w == b"0123456789"));
        }
        thread::sleep(Duration::from_millis(100));
        #[cfg(target_os = "linux")]
        println!(
            "batch={batch} fds={} tasks={}",
            std::fs::read_dir("/proc/self/fd").unwrap().count(),
            std::fs::read_dir("/proc/self/task").unwrap().count()
        );
        #[cfg(not(target_os = "linux"))]
        println!("batch={batch}");
    }
}
