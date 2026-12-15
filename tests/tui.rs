#![cfg(target_os = "linux")]
use aconsole::{Size, session::Session, terminal::Screen};
use alacritty_terminal::term::TermMode;
use portable_pty::CommandBuilder;
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

fn exercise(mut cmd: CommandBuilder, quit: &[u8]) {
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
    let mut sent = false;
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(100));
        session.output.consume(65536, |b| screen.feed(b));
        let events = std::mem::take(&mut *screen.events.0.borrow_mut());
        if !events.reply.is_empty() {
            assert!(session.input.push(events.reply.as_bytes()))
        }
        if !entered && screen.term.mode().contains(TermMode::ALT_SCREEN) {
            entered = true;
            let size = Size(97, 28);
            session.resize(size);
            screen.term.resize(size);
        } else if entered && !sent {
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
    exercise(c, b"\x1b:q!\r");
}
#[test]
#[ignore = "requires less"]
fn less() {
    let mut c = CommandBuilder::new("/bin/sh");
    c.args(["-c", "seq 200 | less"]);
    exercise(c, b"q");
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
    exercise(c, b"test\r");
}
