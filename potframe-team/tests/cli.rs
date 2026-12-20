// End-to-end tests: each "PC" is a real potframe-team process with its own data folder.
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_potframe-team");

fn cmd(home: &std::path::Path) -> Command {
    let mut c = Command::new(BIN);
    c.env("POTFRAME_HOME", home);
    c
}

fn run_ok(home: &std::path::Path, args: &[&str]) -> String {
    let out = cmd(home).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn run_err(home: &std::path::Path, args: &[&str]) -> String {
    let out = cmd(home).args(args).output().unwrap();
    assert!(!out.status.success(), "{args:?} should fail");
    String::from_utf8(out.stderr).unwrap()
}

/// A running `run` process; its stdout lines arrive on a channel so tests can wait with a timeout.
struct Running {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl Running {
    fn start(home: &std::path::Path, args: &[&str]) -> Running {
        let mut child = cmd(home)
            .arg("run")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Running {
            child,
            lines,
            seen: vec![],
        }
    }

    /// Wait until some line equals `want` (or the timeout passes).
    fn wait_for(&mut self, want: &str) {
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
    fn wait_exit(&mut self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            if self.child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!("the program did not stop; saw {:?}", self.seen);
    }

    fn first_line(&mut self) -> String {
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

#[test]
fn create_then_members_works_offline_and_one_team_per_pc() {
    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    assert!(run_err(a.path(), &["create", "other", "alice"]).contains("already"));
}

#[test]
fn join_with_code_then_code_is_dead_and_everyone_sees_each_other_online() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    let code = alice.first_line();
    assert!(code.starts_with("pf1-"));

    run_ok(b.path(), &["join", &code, "bob"]);
    assert!(run_ok(b.path(), &["members"]).contains("alice"));

    // Same code again: refused, and nothing is stored on the second PC.
    let err = run_err(c.path(), &["join", &code, "carol"]);
    assert!(err.contains("already used"), "{err}");
    assert!(!c.path().join("team.json").exists());

    // Garbage is not a code.
    assert!(
        run_err(c.path(), &["join", "pf1-nonsense", "carol"]).contains("not a valid invite code")
    );

    // Presence both ways.
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for("online: alice");
    alice.wait_for("online: bob");

    // The key never shows up in the team file.
    let key = std::fs::read(a.path().join("key")).unwrap();
    let team = std::fs::read(a.path().join("team.json")).unwrap();
    assert!(!team.windows(32).any(|w| w == key.as_slice()));

    // Bob stops: alice sees him go offline.
    drop(bob);
    alice.wait_for("offline: bob");

    // Bob comes back: alice reconnects on her own.
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for("online: alice");
    alice.wait_for("online: bob");
}

#[test]
fn member_invited_by_another_member_becomes_known_to_the_first() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    let code = alice.first_line();
    run_ok(b.path(), &["join", &code, "bob"]);

    let mut bob = Running::start(b.path(), &["--invite"]);
    let code2 = bob.first_line();
    run_ok(c.path(), &["join", &code2, "carol"]);
    let mut carol = Running::start(c.path(), &[]);

    // Alice never met carol directly; she learns her through bob.
    alice.wait_for("online: carol");
    carol.wait_for("online: alice");
}

#[test]
fn removed_member_is_cut_off_everywhere_and_can_return_with_a_fresh_invite() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut bob = Running::start(b.path(), &["--invite"]);
    run_ok(c.path(), &["join", &bob.first_line(), "carol"]);
    let mut carol = Running::start(c.path(), &[]);
    alice.wait_for("online: bob");
    alice.wait_for("online: carol");
    carol.wait_for("online: bob");

    // You cannot remove yourself or someone who is not there.
    assert!(run_err(a.path(), &["remove", "alice"]).contains("yourself"));
    assert!(run_err(a.path(), &["remove", "dave"]).contains("no member"));

    // Alice removes bob while everyone is running.
    run_ok(a.path(), &["remove", "bob"]);
    assert!(run_ok(a.path(), &["members"]).contains("(removed)"));
    alice.wait_for("offline: bob");
    // Carol hears it from alice and drops bob too, though bob still has his key.
    carol.wait_for("offline: bob");
    // Bob is told before alice lets go: his run stops by itself and he knows he is out.
    bob.wait_exit();
    assert!(run_ok(b.path(), &["members"]).contains("no longer"));
    assert!(run_err(b.path(), &["run"]).contains("new invite code"));

    // Back with a fresh code. Bob's old team file and key are still there.
    drop(alice);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut bob = Running::start(b.path(), &[]);
    alice.wait_for("online: bob");
    bob.wait_for("online: alice");
}

#[test]
fn a_pc_that_was_offline_learns_it_was_removed_when_it_next_connects() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let bob = Running::start(b.path(), &[]);
    alice.wait_for("online: bob");

    // Bob goes away, then alice removes him, so he cannot be told directly.
    drop(bob);
    alice.wait_for("offline: bob");
    run_ok(a.path(), &["remove", "bob"]);
    assert!(!run_ok(b.path(), &["members"]).contains("no longer"));

    // When bob comes back, alice answers his hello with the removals.
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_exit();
    assert!(run_ok(b.path(), &["members"]).contains("no longer"));
}

/// Run `members` on `home` until its output contains `want` (or time runs out).
fn wait_members(home: &std::path::Path, want: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if run_ok(home, &["members"]).contains(want) {
            return;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    panic!(
        "`members` never showed {want:?}: {}",
        run_ok(home, &["members"])
    );
}

#[test]
fn leaving_tells_the_members_and_a_fresh_invite_brings_the_pc_back() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut bob = Running::start(b.path(), &["--invite"]);
    run_ok(c.path(), &["join", &bob.first_line(), "carol"]);
    let mut carol = Running::start(c.path(), &[]);
    alice.wait_for("online: bob");
    alice.wait_for("online: carol");
    carol.wait_for("online: bob");
    let key_before = std::fs::read(b.path().join("key")).unwrap();

    // Bob leaves while his `run` is going and he is connected to both.
    let out = run_ok(b.path(), &["leave"]);
    assert!(out.contains("Left team studio"), "{out}");
    // Both hear it, and bob's own `run` steps out.
    alice.wait_for("offline: bob");
    carol.wait_for("offline: bob");
    bob.wait_exit();
    assert!(run_ok(a.path(), &["members"]).contains("(removed)"));
    assert!(run_ok(b.path(), &["members"]).contains("no longer"));
    assert!(run_err(b.path(), &["run"]).contains("new invite code"));
    // Leaving again is refused, and the key and folder are kept.
    assert!(run_err(b.path(), &["leave"]).contains("not in team"));
    assert_eq!(std::fs::read(b.path().join("key")).unwrap(), key_before);

    // A fresh invite brings him back with the same key.
    drop(alice);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut bob = Running::start(b.path(), &[]);
    alice.wait_for("online: bob");
    bob.wait_for("online: alice");
    assert_eq!(std::fs::read(b.path().join("key")).unwrap(), key_before);
}

#[test]
fn leaving_with_no_run_going_still_reaches_a_member_who_passes_it_on() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut bob = Running::start(b.path(), &["--invite"]);
    run_ok(c.path(), &["join", &bob.first_line(), "carol"]);
    let mut carol = Running::start(c.path(), &[]);
    alice.wait_for("online: bob");
    alice.wait_for("online: carol");
    // Bob's `run` is stopped, so only `leave` itself can tell anyone.
    drop(bob);
    alice.wait_for("offline: bob");
    carol.wait_for("offline: bob");

    run_ok(b.path(), &["leave"]);
    // Alice and carol are both reachable, and each ends up knowing.
    wait_members(a.path(), "(removed)");
    wait_members(c.path(), "(removed)");
}
