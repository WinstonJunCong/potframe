//! Run the compiled program like a user would. The success path needs a
//! Blender stand-in and is covered in lib.rs; here we check argument handling.

#[cfg(unix)] // only the Unix-only test below uses these
use std::fs;
use std::process::{Command, Output};
#[cfg(unix)]
use tempfile::tempdir;

fn run(args: &[&str], blender: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_potframe-render"))
        .args(args)
        .env("BLENDER", blender)
        .output()
        .unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn wrong_number_of_arguments_prints_usage() {
    let out = run(&["a.blend", "1"], "blender");
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("usage"));
}

#[test]
fn non_numeric_frame_prints_usage() {
    let out = run(&["a.blend", "abc", "out"], "blender");
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("usage"));
}

#[test]
fn missing_blend_file_is_named_and_blender_not_started() {
    // /bin/false would also fail, but with a different message: this proves the check came first.
    let out = run(&["/no/such.blend", "1", "out"], "/bin/false");
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("/no/such.blend not found"));
}

// shortcut: /bin/false has no Windows twin here; add a Windows Blender stand-in with the real render work.
#[cfg(unix)]
#[test]
fn failing_blender_gives_a_non_zero_exit_and_no_stdout() {
    let dir = tempdir().unwrap();
    let blend = dir.path().join("a.blend");
    fs::write(&blend, b"").unwrap();
    let out = run(
        &[blend.to_str().unwrap(), "1", dir.path().to_str().unwrap()],
        "/bin/false",
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(stderr(&out).contains("Blender failed"));
}
