//! Run the real program: one process sends, another receives.

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Output, Stdio};
use tempfile::tempdir;

const EXE: &str = env!("CARGO_BIN_EXE_potframe-send");

/// Start `send` and read the ticket (its first stdout line).
fn start_sender(file: &std::path::Path) -> (Child, String) {
    let mut child = Command::new(EXE)
        .args(["send", file.to_str().unwrap()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ticket = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ticket)
        .unwrap();
    (child, ticket.trim().to_string())
}

fn receive(ticket: &str, dest: &std::path::Path) -> Output {
    Command::new(EXE)
        .args(["receive", ticket, dest.to_str().unwrap()])
        .output()
        .unwrap()
}

#[test]
fn a_file_arrives_identical_and_the_hash_matches() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("in.bin");
    // 1 MiB of a repeating pattern: big enough to need several chunks.
    let bytes: Vec<u8> = (0..1_048_576u32).map(|i| (i % 251) as u8).collect();
    fs::write(&src, &bytes).unwrap();
    let dest = dir.path().join("out.bin");
    fs::write(&dest, b"old contents").unwrap();

    let (mut sender, ticket) = start_sender(&src);
    let out = receive(&ticket, &dest);
    sender.kill().unwrap();
    sender.wait().unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(&dest).unwrap(), bytes);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        blake3::hash(&bytes).to_hex().as_str()
    );
}

#[test]
fn sending_something_that_is_not_a_file_fails() {
    let dir = tempdir().unwrap();
    for path in [dir.path().join("nope"), dir.path().to_path_buf()] {
        let out = Command::new(EXE)
            .args(["send", path.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("is not a file"));
    }
}

#[test]
fn wrong_arguments_print_usage() {
    let out = Command::new(EXE)
        .args(["receive", "only-one"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage"));
}

#[test]
fn an_invalid_ticket_fails_and_writes_nothing() {
    let dir = tempdir().unwrap();
    let dest = dir.path().join("out.bin");
    let out = receive("not-a-ticket", &dest);
    assert_eq!(out.status.code(), Some(1));
    assert!(!dest.exists());
}
