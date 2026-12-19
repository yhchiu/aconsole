#![cfg(windows)]

use std::io::{Read, Seek, SeekFrom};

#[test]
fn desktop_executable_does_not_request_a_console() {
    // Check the actual app, since the Cargo test harness itself needs a console.
    let mut app = std::fs::File::open(env!("CARGO_BIN_EXE_aconsole")).unwrap();
    let mut offset = [0; 4];
    app.seek(SeekFrom::Start(0x3c)).unwrap();
    app.read_exact(&mut offset).unwrap();
    app.seek(SeekFrom::Start(u32::from_le_bytes(offset).into()))
        .unwrap();
    let mut signature = [0; 4];
    app.read_exact(&mut signature).unwrap();
    assert_eq!(&signature, b"PE\0\0");

    // Skip the COFF header. Subsystem is at offset 68 in both PE32 and PE32+.
    app.seek(SeekFrom::Current(20 + 68)).unwrap();
    let mut subsystem = [0; 2];
    app.read_exact(&mut subsystem).unwrap();
    assert_eq!(u16::from_le_bytes(subsystem), 2, "expected Windows GUI");
}

#[test]
fn invalid_arguments_still_report_errors_to_redirected_stderr() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_aconsole"))
        .arg("--config")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--config"));
}
