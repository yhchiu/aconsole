#![cfg(windows)]

use aconsole::{Size, session::Session, terminal::Screen};
use portable_pty::CommandBuilder;
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

fn exercise(mut command: CommandBuilder, script: &str, name: &str, exit: u32) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("test directory");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(name), script).unwrap();
    command.cwd(&dir);
    command.env("ACONSOLE_TEST_VALUE", "isolated value");
    command.args([name, "two words", "--flag"]);
    let size = Size(80, 24);
    let mut screen = Screen::new(size, 100, String::new());
    let (tx, rx) = mpsc::sync_channel(1);
    let session = Session::start(
        command,
        size,
        Arc::new(move || {
            let _ = tx.try_send(());
        }),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut sent = false;
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(50));
        while session.output.consume(16384, |bytes| screen.feed(bytes)) {}
        let reply = std::mem::take(&mut screen.events.0.borrow_mut().reply);
        if !reply.is_empty() {
            assert!(session.input.push(reply.as_bytes()));
        }
        let text = screen
            .term
            .grid()
            .display_iter()
            .map(|cell| cell.c)
            .collect::<String>();
        if !sent && text.contains("READY-80x24") {
            let next = Size(97, 28);
            session.resize(next);
            screen.term.resize(next);
            assert!(session.input.push(b"continue\r"));
            sent = true;
        }
        if let Some(result) = session.status() {
            assert_eq!(result, Ok(exit));
            assert!(sent);
            assert!(text.contains("FINAL-97x28"), "missing final output");
            assert_eq!(session.output.stats().0, 0);
            return;
        }
    }
    panic!("ConPTY did not finish, input sent={sent}");
}

fn powershell(program: PathBuf) {
    let mut cmd = CommandBuilder::new(program);
    cmd.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ]);
    exercise(
        cmd,
        r#"
if ($args.Count -ne 2 -or $args[0] -cne 'two words' -or $args[1] -cne '--flag') {exit 11}
if ($env:ACONSOLE_TEST_VALUE -cne 'isolated value') {exit 12}
[Console]::WriteLine("READY-$([Console]::WindowWidth)x$([Console]::WindowHeight)")
if ([Console]::ReadLine() -cne 'continue') {exit 13}
1..200 | ForEach-Object { [Console]::WriteLine('0123456789' * 7) }
[Console]::WriteLine("FINAL-$([Console]::WindowWidth)x$([Console]::WindowHeight)")
exit 9
"#,
        "test script.ps1",
        9,
    );
}

#[test]
fn windows_powershell() {
    powershell("powershell.exe".into());
}

#[test]
#[ignore = "requires PowerShell 7"]
fn powershell_7() {
    powershell(
        std::env::var_os("ACONSOLE_PWSH")
            .unwrap_or_else(|| "pwsh.exe".into())
            .into(),
    );
}

#[test]
#[ignore = "requires Git for Windows"]
fn git_bash() {
    let program = std::env::var_os("ACONSOLE_GIT_BASH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join(r"Git\bin\bash.exe")
        });
    let mut cmd = CommandBuilder::new(program);
    cmd.args(["--noprofile", "--norc"]);
    exercise(
        cmd,
        r#"
[[ $# == 2 && $1 == 'two words' && $2 == '--flag' ]] || exit 11
[[ $ACONSOLE_TEST_VALUE == 'isolated value' ]] || exit 12
size() { read -r rows cols < <(/usr/bin/stty size); printf '%s-%sx%s\n' "$1" "$cols" "$rows"; }
size READY
read -r answer
[[ $answer == continue ]] || exit 13
for ((i=0;i<200;i++)); do printf '%070d\n' "$i"; done
size FINAL
exit 0
"#,
        "test script.sh",
        0,
    );
}
