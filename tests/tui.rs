#![cfg(target_os = "linux")]
use aconsole::{Size, session::Session, terminal::Screen};
use alacritty_terminal::term::TermMode;
use portable_pty::CommandBuilder;
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

fn exercise(mut cmd: CommandBuilder, quit: &[u8], check_resize: impl Fn(&Screen)) {
    cmd.env("TERM", "xterm-256color");
    cmd.env("LC_ALL", "C");
    cmd.env("LESS", "");
    cmd.env("TMUX", "");
    let (tx, rx) = mpsc::sync_channel(1);
    let size = Size(80, 24);
    let mut screen = Screen::new(size, 50, String::new());
    let session = Session::start(
        cmd,
        size,
        Arc::new(move || {
            let _ = tx.try_send(());
        }),
    )
    .unwrap();
    let mut entered = false;
    let mut last_output = Instant::now();
    let mut sent = false;
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(100));
        if session.output.consume(65536, |b| screen.feed(b)) {
            last_output = Instant::now();
        }
        let events = std::mem::take(&mut *screen.events.0.borrow_mut());
        if !events.reply.is_empty() {
            assert!(session.input.push(events.reply.as_bytes()))
        }
        // The alternate screen escape can arrive before the first prompt.
        // Resizing mid-paint can make less consume the quit key on redraw.
        let settled = last_output.elapsed() >= Duration::from_millis(100);
        if !entered && settled && screen.term.mode().contains(TermMode::ALT_SCREEN) {
            entered = true;
            let size = Size(97, 28);
            session.resize(size);
            screen.term.resize(size);
            last_output = Instant::now();
        } else if entered && !sent && settled {
            check_resize(&screen);
            sent = true;
            assert!(session.input.push(quit));
        }
        if let Some(exit) = session.status() {
            assert_eq!(exit, Ok(0));
            assert!(entered && sent);
            assert!(!screen.term.mode().contains(TermMode::ALT_SCREEN));
            return;
        }
    }
    panic!("TUI did not complete, entered={entered}, quit sent={sent}")
}

#[test]
#[ignore = "requires Vim"]
fn vim() {
    let mut c = CommandBuilder::new("vim");
    c.args(["-Nu", "NONE", "-i", "NONE", "-n", "-N"]);
    exercise(c, b"\x1b:q!\r", |_| {});
}
#[test]
#[ignore = "requires less"]
fn less() {
    let mut c = CommandBuilder::new("/bin/sh");
    c.args(["-c", "seq 200 | less"]);
    exercise(c, b"q", |s| {
        use alacritty_terminal::index::{Column, Line};
        let row = &s.term.grid()[Line(26)];
        assert_eq!((row[Column(0)].c, row[Column(1)].c), ('2', '7'));
    });
}
#[test]
#[ignore = "requires tmux"]
fn tmux() {
    let mut c = CommandBuilder::new("tmux");
    let socket = format!("aconsole-test-{}", std::process::id());
    c.args([
        "-f",
        "/dev/null",
        "-L",
        &socket,
        "new-session",
        "exec /bin/sh -c 'read line'",
    ]);
    exercise(c, b"test\r", |_| {});
}
