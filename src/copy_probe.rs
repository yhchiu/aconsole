//! Numeric diagnostics for synthetic clipboard workloads. No payload is logged.
use super::*;

#[derive(Default)]
pub struct Probe {
    pub event: Option<Instant>,
    sample: Option<Sample>,
}

struct Sample {
    event: Instant,
    start: Instant,
    encoded: Instant,
    written: Instant,
    bytes: usize,
    capacity: usize,
    writes: usize,
    success: bool,
}

impl Probe {
    pub fn new() -> Option<Self> {
        std::env::var_os("ACONSOLE_COPY_TRACE").map(|_| Self::default())
    }

    pub fn captured(&mut self, start: Instant, out: Option<&copy::Output>) {
        let encoded = Instant::now();
        let (bytes, capacity) = out.map_or((0, 0), |data| {
            let html = data.html.as_ref();
            (
                data.text.len() + html.map_or(0, String::len),
                data.text.capacity() + html.map_or(0, String::capacity),
            )
        });
        if self.sample.is_some() {
            println!("copy_invalid overlap");
        }
        self.sample = Some(Sample {
            event: self.event.unwrap_or(start),
            start,
            encoded,
            written: encoded,
            bytes,
            capacity,
            writes: 0,
            success: false,
        });
    }

    pub fn written(&mut self, success: bool) {
        if let Some(s) = &mut self.sample {
            s.written = Instant::now();
            s.writes += 1;
            s.success = success;
        }
    }

    pub fn submitted(&mut self) {
        if let Some(s) = self.sample.take() {
            println!(
                "copy_time {} {} {} {} {} {} {} {}",
                (s.start - s.event).as_micros(),
                (s.encoded - s.start).as_micros(),
                (s.written - s.encoded).as_micros(),
                s.written.elapsed().as_micros(),
                s.bytes,
                s.capacity,
                s.writes,
                u8::from(s.success)
            );
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn empty_success_failure_and_duplicate_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.copy_probe = Some(Probe::default());
    app.copy_using("copy", |_, _| panic!("empty selection"));
    let probe = app.copy_probe.as_mut().unwrap();
    let sample = probe.sample.as_ref().unwrap();
    assert_eq!((sample.writes, sample.bytes, sample.success), (0, 0, false));
    probe.submitted();
    assert!(probe.sample.is_none());

    app.tab().screen.feed("中e".as_bytes());
    selection::all(&mut app.tab().screen);
    let mut old = String::from("previous");
    for ok in [false, true] {
        app.copy_using("copy", |_, data| {
            if ok {
                old = data.text;
            }
            ok
        });
        assert_eq!(old, if ok { "中e" } else { "previous" });
        app.click(MouseButton::Left, false);
        let probe = app.copy_probe.as_mut().unwrap();
        let sample = probe.sample.as_ref().unwrap();
        assert_eq!((sample.writes, sample.bytes, sample.success), (1, 4, ok));
        assert!(sample.capacity >= sample.bytes);
        probe.submitted();
        probe.submitted();
        assert!(probe.sample.is_none());
    }
}

#[test]
#[ignore = "release-only diagnostic, run without concurrent workloads"]
fn encode_numbered_rows() {
    use alacritty_terminal::{
        index::{Column, Line, Point},
        selection::SelectionRange,
    };
    let mut screen = Screen::new(Size(120, 40), 10000, String::new());
    let lines: Vec<_> = (0..5000)
        .map(|i| {
            let bits: String = (0..10)
                .map(|j| if i & (1 << j) != 0 { 'x' } else { '.' })
                .collect();
            let content = "synthetic terminal output with 中文 and punctuation -+/*()[]";
            format!("row {i:04} | {bits} | {content} | {i}")
        })
        .collect();
    screen.feed(lines.join("\r\n").as_bytes());
    let colors = Config::safe().colors;
    for n in [30, 1000, 4980, 5000] {
        let end = if n == 5000 { 5000 } else { 4999 };
        let expected = lines[end - n..end].join("\n");
        let r = SelectionRange::new(
            Point::new(Line((end - n) as i32 - 4960), Column(0)),
            Point::new(Line(end as i32 - 4961), Column(119)),
            false,
        );
        let mut times = vec![];
        for i in 0..21 {
            let start = Instant::now();
            let mut e = copy::Encoder::new("plain", colors);
            e.add(&screen, r, n == 5000).unwrap();
            let out = e.finish().unwrap();
            let us = start.elapsed().as_micros();
            assert_eq!(out.text, expected);
            if i > 0 {
                times.push(us);
            }
        }
        times.sort_unstable();
        println!(
            "encode {n} {} {} {}",
            expected.len(),
            (times[9] + times[10]) as f64 / 2.,
            times[18]
        );
    }
}
