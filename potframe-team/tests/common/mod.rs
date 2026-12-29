//! Helpers shared by the end-to-end tests: each "PC" is a real potframe-team process with its
//! own data folder.
#![allow(dead_code)] // each test file uses its own share of these

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub const BIN: &str = env!("CARGO_BIN_EXE_potframe-team");

pub fn cmd(home: &std::path::Path) -> Command {
    let mut c = Command::new(BIN);
    c.env("POTFRAME_HOME", home);
    // Windows runners are always elevated, and run refuses that outside tests.
    c.env("POTFRAME_TEST_ALLOW_ELEVATED", "1");
    c
}

pub fn run_ok(home: &std::path::Path, args: &[&str]) -> String {
    let out = cmd(home).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

pub fn run_err(home: &std::path::Path, args: &[&str]) -> String {
    let out = cmd(home).args(args).output().unwrap();
    assert!(!out.status.success(), "{args:?} should fail");
    String::from_utf8(out.stderr).unwrap()
}

/// `join <name>` with the invite code on standard input, as a person pastes it.
pub fn join(home: &std::path::Path, code: &str, name: &str) -> std::process::Output {
    use std::io::Write;
    let mut child = cmd(home)
        .args(["join", name])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{code}").unwrap();
    child.wait_with_output().unwrap()
}

pub fn join_ok(home: &std::path::Path, code: &str, name: &str) -> String {
    let out = join(home, code, name);
    assert!(
        out.status.success(),
        "join {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

pub fn join_err(home: &std::path::Path, code: &str, name: &str) -> String {
    let out = join(home, code, name);
    assert!(!out.status.success(), "join {name} should fail");
    String::from_utf8(out.stderr).unwrap()
}

/// A running `run` process; its stdout lines arrive on a channel so tests can wait with a timeout.
pub struct Running {
    pub child: Child,
    pub lines: Receiver<String>,
    pub seen: Vec<String>,
    pub errs: Receiver<String>,
}

/// Send every line of a pipe to a channel, from a thread, so a test can wait with a timeout.
pub fn lines_of(pipe: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(pipe).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    rx
}

impl Running {
    pub fn start(home: &std::path::Path, args: &[&str]) -> Running {
        Running::start_env(home, args, &[])
    }

    /// `run` with extra environment settings (the test-only ones).
    pub fn start_env(home: &std::path::Path, args: &[&str], env: &[(&str, &str)]) -> Running {
        let mut child = cmd(home)
            .envs(env.iter().copied())
            .arg("run")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = lines_of(child.stdout.take().unwrap());
        let errs = lines_of(child.stderr.take().unwrap());
        Running {
            child,
            lines,
            seen: vec![],
            errs,
        }
    }

    /// Wait until some line equals `want` (or the timeout passes).
    pub fn wait_for(&mut self, want: &str) {
        if self.seen.iter().any(|l| l == want) {
            return;
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) if l == want => return,
                Ok(l) => self.seen.push(l),
                Err(_) => break,
            }
        }
        panic!("never saw {want:?}; saw {:?}", self.seen);
    }

    /// Wait for the program to end by itself.
    pub fn wait_exit(&mut self) -> std::process::ExitStatus {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!("the program did not stop; saw {:?}", self.seen);
    }

    /// Wait until the agent answers on its channel.
    pub fn wait_ready(&mut self, home: &std::path::Path) {
        wait_ready(home);
    }

    /// Ask the agent to stop the way a service manager does (SIGTERM on Linux).
    #[cfg(unix)]
    pub fn terminate(&mut self) {
        // SAFETY: kill only sends a signal to our own child.
        unsafe { libc::kill(self.child.id() as i32, libc::SIGTERM) };
    }

    /// Wait until a line on standard error contains `want`.
    pub fn wait_for_err(&mut self, want: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut got = vec![];
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.errs.recv_timeout(left) {
                Ok(l) if l.contains(want) => return,
                Ok(l) => got.push(l),
                Err(_) => break,
            }
        }
        panic!("never saw {want:?} on stderr; saw {got:?}");
    }

    /// Every standard output line that arrives within `time`.
    pub fn lines_for(&mut self, time: Duration) -> Vec<String> {
        let deadline = std::time::Instant::now() + time;
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) => self.seen.push(l),
                Err(_) => break,
            }
        }
        self.seen.clone()
    }

    pub fn first_line(&mut self) -> String {
        let l = self.lines.recv_timeout(Duration::from_secs(20)).unwrap();
        self.seen.push(l.clone());
        l
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Wait until an agent answers `ping` for this data folder.
pub fn wait_ready(home: &std::path::Path) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if cmd(home).arg("ping").output().unwrap().status.success() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("no agent answered for {}", home.display());
}

/// A command started in the background, its output read as it comes.
pub struct Started {
    pub child: Child,
    pub lines: Receiver<String>,
    pub errs: Receiver<String>,
}

pub fn start(
    home: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    stdin: Option<&str>,
) -> Started {
    use std::io::Write;
    let mut child = cmd(home)
        .envs(env.iter().copied())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    if let Some(text) = stdin {
        writeln!(input, "{text}").unwrap();
    }
    drop(input);
    let lines = lines_of(child.stdout.take().unwrap());
    let errs = lines_of(child.stderr.take().unwrap());
    Started { child, lines, errs }
}

impl Started {
    /// Wait for the command to end: (succeeded, standard output, standard error).
    pub fn finish(mut self, within: Duration) -> (bool, String, String) {
        let deadline = std::time::Instant::now() + within;
        let status = loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                break s;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the command did not end in {within:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        std::thread::sleep(Duration::from_millis(200));
        let out: Vec<String> = self.lines.try_iter().collect();
        let err: Vec<String> = self.errs.try_iter().collect();
        (status.success(), out.join("\n"), err.join("\n"))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A fresh code from a running agent, asked for with `run --invite` (which ends at once).
pub fn invite(home: &std::path::Path, team: Option<&str>) -> String {
    let mut args = vec!["run", "--invite"];
    if let Some(t) = team {
        args.extend(["--team", t]);
    }
    let out = run_ok(home, &args);
    out.lines().next().unwrap().to_string()
}
