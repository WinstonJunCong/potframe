//! Integration tests: run the real compiled program like a user would.

use std::fs;
use std::process::Command;
use tempfile::tempdir;

/// Cargo builds the binary for us and tells us where it is.
fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_potframe-hash"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn prints_json_array_and_succeeds() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("sub/b.txt"), b"12345").unwrap();

    let out = run(&[dir.path().to_str().unwrap()]);
    assert!(out.status.success());

    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value[0]["path"], "sub/b.txt");
    assert_eq!(value[0]["size"], 5);
    assert_eq!(value[0]["hash"].as_str().unwrap().len(), 64);
}

#[test]
fn output_is_identical_on_repeat_runs() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a"), b"1").unwrap();
    fs::write(dir.path().join("b"), b"2").unwrap();
    let arg = dir.path().to_str().unwrap();
    assert_eq!(run(&[arg]).stdout, run(&[arg]).stdout);
}

#[test]
fn missing_argument_prints_usage() {
    let out = run(&[]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage"));
}

#[test]
fn nonexistent_path_is_an_error() {
    let out = run(&["/definitely/not/here"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("/definitely/not/here"));
}

#[test]
fn a_file_instead_of_a_folder_is_an_error() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("f");
    fs::write(&file, b"x").unwrap();
    let out = run(&[file.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
}
