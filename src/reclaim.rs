//! Count live Rust allocations only in the separate Windows tab diagnostic.
use super::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    io::{Write, stdin, stdout},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
static COUNT: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
struct Counting;
#[global_allocator]
static ALLOC: Counting = Counting;

// SAFETY: every operation delegates the unmodified layout and pointer to
// System. The counters allocate nothing and never expose allocation contents.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            COUNT.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
        COUNT.fetch_sub(1, Relaxed);
        BYTES.fetch_sub(layout.size(), Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let out = unsafe { System.realloc(ptr, layout, new_size) };
        if !out.is_null() {
            BYTES.fetch_add(new_size.wrapping_sub(layout.size()), Relaxed);
        }
        out
    }
}

fn command() -> portable_pty::CommandBuilder {
    let mut cmd = portable_pty::CommandBuilder::new("cmd.exe");
    cmd.args(["/d", "/q", "/k", "echo", "READY"]);
    cmd
}
fn wait(mut ready: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn ready(screen: &Screen) -> bool {
    screen
        .term
        .grid()
        .display_iter()
        .take(240)
        .map(|c| c.cell.c)
        .collect::<String>()
        .contains("READY")
}
fn session(tab: &Tab) -> &Session {
    tab.io.as_ref().unwrap()
}

fn cycle(app: &mut App, mode: &str) {
    if mode == "reclaim-ime" {
        let win = app.window.as_ref().unwrap();
        // Activation and removal each reset input once.
        for _ in 0..2 {
            win.set_ime_allowed(false);
            win.set_ime_allowed(true);
        }
        return;
    }
    if mode == "reclaim-paint" {
        app.redraw();
        app.redraw();
        assert_eq!(app.recovery, Recovery::Ready);
        return;
    }
    let blank = matches!(
        mode,
        "reclaim-blank" | "reclaim-long" | "reclaim-grid" | "reclaim-noime"
    );
    // Keep the same window alive but skip the OS input-method calls
    // during the activation and removal in the grid-only control.
    let hidden = if mode == "reclaim-noime" {
        app.window.take()
    } else {
        None
    };
    let draw = app.window.is_some() && mode != "reclaim-grid";
    let tab = if blank {
        let mut screen = Screen::new(
            app.size,
            app.c.scrollback.max_lines_per_tab,
            app.c.mouse.word_delimiters.clone(),
        );
        screen.feed(b"READY");
        Tab {
            command: command(),
            activity: Activity::None,
            paste: None,
            win32_keys: Default::default(),
            pass: false,
            name: String::new(),
            color: 0,
            dir: None,
            id: next_id(),
            screen,
            budget: Budget::default(),
            io: None,
            title: "blank".into(),
            finished: None,
        }
    } else {
        Tab::spawn(&app.c, app.size, app.wake.clone(), String::new(), command())
    };
    let id = tab.id;
    let screen = std::rc::Rc::downgrade(&tab.screen.events.0);
    let pipes = tab
        .io
        .as_ref()
        .map(|io| (Arc::downgrade(&io.input), Arc::downgrade(&io.output)));
    app.tabs.push(tab);
    app.activate(1);
    wait(|| {
        app.pump();
        assert_eq!(app.active().id, id);
        ready(&app.active().screen)
    });
    if draw {
        app.redraw();
        assert_eq!(app.recovery, Recovery::Ready);
    }
    if let Some((input, output)) = pipes {
        assert!(session(app.active()).input.push(b"exit\r"));
        wait(|| {
            app.pump();
            app.tabs.len() == 1
        });
        wait(|| input.strong_count() == 0 && output.strong_count() == 0);
    } else {
        assert!(blank);
        app.remove(&[id]);
    }
    if hidden.is_some() {
        app.window = hidden;
    }
    assert!(screen.upgrade().is_none());
    if draw {
        app.redraw();
        assert_eq!(app.recovery, Recovery::Ready);
    }
}

pub fn run(mode: &str, window: Option<Arc<Window>>) {
    let mut c = Config::safe();
    c.window.initial_columns = 120;
    c.window.initial_rows = 40;
    let wake: Wake = Arc::new(|| {});
    let first = Tab::spawn(&c, Size(120, 40), wake.clone(), String::new(), command());
    let base = first.id;
    let mut app = App::new(
        c,
        "probe.toml".into(),
        Lang(false),
        first,
        wake,
        Arc::default(),
    );
    app.sequence = None;
    app.bench = false;
    app.window = window;
    app.extent = PhysicalSize::new(1460, 1006);
    wait(|| {
        app.pump();
        ready(&app.active().screen)
    });
    if app.window.is_some() {
        app.redraw();
        assert!(matches!(app.software, software::Software::Canvas(..)));
        println!("adapter Gdi Cpu");
    } else {
        println!("adapter unknown unknown");
    }
    let mut reply = String::new();
    let last = if mode == "reclaim-long" { 17 } else { 10 };
    let mut completed = 0;
    for batch in 0..=last {
        let count = match batch {
            0 => 10,
            1..=10 => 100,
            15 | 16 => 0,
            _ => 1000,
        };
        if batch != 0 {
            completed += count;
        }
        for _ in 0..count {
            cycle(&mut app, mode);
        }
        assert_eq!(app.active().id, base);
        assert!(session(app.active()).status().is_none());
        assert_eq!(app.tabs.len(), 1);
        let (allocated, committed) = heap(batch == 16);
        let objects = COUNT.load(Relaxed);
        let bytes = BYTES.load(Relaxed);
        println!(
            "retired {batch} {completed} {objects} {bytes} {} {} {} {allocated} {committed}",
            app.tabs.len(),
            app.fonts.used,
            app.active().budget.used
        );
        stdout().flush().unwrap();
        reply.clear();
        stdin().read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), "next");
    }
}

pub(super) fn heap(compact: bool) -> (usize, usize) {
    use windows_sys::Win32::System::Memory::{
        GetProcessHeap, HEAP_SUMMARY, HeapCompact, HeapSummary,
    };
    let mut stats = HEAP_SUMMARY {
        cb: size_of::<HEAP_SUMMARY>() as u32,
        ..Default::default()
    };
    // SAFETY: the default process heap stays valid for the entire probe.
    // Keep serialization enabled and provide a correctly sized output buffer.
    unsafe {
        let heap = GetProcessHeap();
        if compact {
            HeapCompact(heap, 0);
        }
        if HeapSummary(heap, 0, &mut stats) == 0 {
            return (0, 0);
        }
    }
    (stats.cbAllocated, stats.cbCommitted)
}
