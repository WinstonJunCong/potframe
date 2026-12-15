//! potframe-render: run headless Blender to render one frame and check it worked.
//!
//! Behaviour is specified in
//! `openspec/changes/add-blender-render/specs/blender-render/spec.md`.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

/// Render `frame` of `blend` into `out_dir` and return the PNG's path.
///
/// `async fn` is Rust's version of Python's `async def`: calling it gives you a
/// "future" and nothing runs until you `.await` it (inside a runtime, here tokio).
///
/// `on_progress` is a closure: Python's `lambda line: ...`. `impl FnMut(&str)`
/// means "any function-like thing that takes a &str and may change its own
/// captured variables".
pub async fn render_frame(
    blender: &str,
    blend: &Path,
    frame: u32,
    out_dir: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<PathBuf, String> {
    // Blender swaps #### for the frame number, padded to 4 digits.
    // Order matters: -o and -F are read before -f, which starts the render.
    let mut child = Command::new(blender)
        .arg("-b")
        .arg(blend)
        .arg("-o")
        .arg(out_dir.join("frame_####"))
        .args(["-F", "PNG", "-x", "1", "-f"])
        .arg(frame.to_string())
        .stdout(Stdio::piped()) // like subprocess.PIPE: we read Blender's output
        .spawn()
        .map_err(|e| format!("cannot start {blender}: {e}"))?;

    // `take()` moves the pipe out of `child` so we can own and read it.
    // An Option is "Some(value) or None"; ok_or_else turns None into an error.
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "no output pipe".to_string())?;

    let mut lines = BufReader::new(stdout).lines();
    // next_line() gives Ok(Some(line)) per line and Ok(None) at the end.
    while let Some(line) = lines
        .next_line()
        .await
        .map_err(|e| format!("cannot read Blender output: {e}"))?
    {
        if line.starts_with("Fra:") {
            on_progress(&line);
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("cannot wait for Blender: {e}"))?;
    if !status.success() {
        return Err(format!("Blender failed: {status}"));
    }

    // Exit status 0 is not proof: Blender can exit cleanly without a frame.
    let png = out_dir.join(format!("frame_{frame:04}.png"));
    match std::fs::metadata(&png) {
        Ok(m) if m.len() > 0 => Ok(png),
        _ => Err(format!(
            "Blender finished but {} is missing or empty",
            png.display()
        )),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};
    use tempfile::tempdir;

    /// A shell script that pretends to be Blender: it reads -o and -f like the
    /// real one, prints a progress line, then misbehaves depending on the frame.
    /// It is written once, before any test starts it: writing an executable
    /// while another thread forks a process gives "Text file busy".
    fn fake_blender() -> &'static str {
        static PATH: OnceLock<String> = OnceLock::new();
        PATH.get_or_init(|| {
            let script = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in -o) out="$2";; -f) frame="$2";; esac
  shift
done
png="$(echo "$out" | sed "s/####/$(printf %04d "$frame")/").png"
echo "Fra:$frame Mem:1M | Time:00:00.1"
echo "some other noise"
case "$frame" in
  2) exit 3;;                            # Blender fails
  3) ;;                                  # exits 0, writes nothing
  4) : > "$png";;                        # writes an empty file
  5) sleep 1; printf PNG > "$png";;      # slow render
  *) printf PNG > "$png";;               # normal
esac
"#;
            let path = tempdir().unwrap().keep().join("fake-blender");
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.to_str().unwrap().to_string()
        })
    }

    async fn run(frame: u32) -> (Result<PathBuf, String>, Vec<String>) {
        let dir = tempdir().unwrap();
        let mut seen = Vec::new();
        let result = render_frame(
            fake_blender(),
            Path::new("shot.blend"),
            frame,
            dir.path(),
            |l| seen.push(l.to_string()),
        )
        .await;
        (result, seen)
    }

    #[tokio::test]
    async fn success_returns_the_png_and_reports_only_fra_lines() {
        let (result, seen) = run(1).await;
        assert!(result.unwrap().ends_with("frame_0001.png"));
        assert_eq!(seen, ["Fra:1 Mem:1M | Time:00:00.1"]);
    }

    #[tokio::test]
    async fn non_zero_exit_is_a_failure() {
        let (result, _) = run(2).await;
        assert!(result.unwrap_err().contains("exit status: 3"));
    }

    #[tokio::test]
    async fn exit_zero_without_a_file_is_a_failure() {
        let (result, _) = run(3).await;
        assert!(result.unwrap_err().contains("frame_0003.png"));
    }

    #[tokio::test]
    async fn an_empty_file_is_a_failure() {
        let (result, _) = run(4).await;
        assert!(result.unwrap_err().contains("missing or empty"));
    }

    #[tokio::test]
    async fn missing_program_is_named_in_the_error() {
        let dir = tempdir().unwrap();
        let err = render_frame(
            "/no/such/blender",
            Path::new("x.blend"),
            1,
            dir.path(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(err.contains("/no/such/blender"));
    }

    #[tokio::test]
    async fn progress_arrives_before_blender_exits() {
        let dir = tempdir().unwrap();
        let start = Instant::now();
        let mut first_line_at = None;
        render_frame(fake_blender(), Path::new("x.blend"), 5, dir.path(), |_| {
            first_line_at.get_or_insert(start.elapsed());
        })
        .await
        .unwrap();
        assert!(first_line_at.unwrap() < Duration::from_millis(800));
        assert!(start.elapsed() >= Duration::from_secs(1));
    }
}
