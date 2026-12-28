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
fn create_then_members_works_offline_and_a_pc_can_have_several_teams() {
    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    // A second team is fine, even with the same name; both are listed.
    run_ok(a.path(), &["create", "other", "alice"]);
    run_ok(a.path(), &["create", "studio", "alice"]);
    let teams = run_ok(a.path(), &["teams"]);
    assert_eq!(teams.matches("you: alice  1 members").count(), 3, "{teams}");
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
    assert!(!c.path().join("teams").exists());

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
    let team = std::fs::read(a.path().join("teams/studio/team.json")).unwrap();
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
    assert!(run_ok(a.path(), &["members"]).contains("(left)"));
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
    carol.wait_for("online: bob");
    // Bob's `run` is stopped, so only `leave` itself can tell anyone.
    drop(bob);
    alice.wait_for("offline: bob");
    carol.wait_for("offline: bob");

    run_ok(b.path(), &["leave"]);
    // Alice and carol are both reachable, and each ends up knowing.
    wait_members(a.path(), "(left)");
    wait_members(c.path(), "(left)");
}

/// The folder names under `teams/`.
fn team_folders(home: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(home.join("teams"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn an_old_single_team_file_moves_into_its_team_folder_once() {
    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let key = std::fs::read(a.path().join("key")).unwrap();
    // Put it back the way an older program kept it.
    std::fs::rename(
        a.path().join("teams/studio/team.json"),
        a.path().join("team.json"),
    )
    .unwrap();
    std::fs::remove_dir(a.path().join("teams/studio")).unwrap();
    std::fs::remove_dir(a.path().join("teams")).unwrap();

    assert!(run_ok(a.path(), &["teams"]).contains("studio  you: alice"));
    assert!(!a.path().join("team.json").exists());
    assert!(a.path().join("teams/studio/team.json").exists());
    assert_eq!(std::fs::read(a.path().join("key")).unwrap(), key);
    // The next start finds nothing to move and changes nothing.
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    assert_eq!(team_folders(a.path()), ["studio"]);
}

#[test]
fn missing_words_name_the_command_and_show_only_its_usage() {
    let a = tempfile::tempdir().unwrap();
    let out = cmd(a.path()).args(["join", "pf1-abc"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("join needs an invite code and your name"),
        "{err}"
    );
    assert!(
        err.contains("join <invite-code> <your-name>") && !err.contains("create"),
        "{err}"
    );
    // An unknown command lists the commands.
    let out = cmd(a.path()).arg("frobnicate").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("unknown command frobnicate") && err.contains("leave"),
        "{err}"
    );
    // --team where it does not belong, and without a name.
    assert!(
        run_err(a.path(), &["create", "x", "y", "--team", "z"]).contains("does not take --team")
    );
    assert!(run_err(a.path(), &["members", "--team"]).contains("--team needs"));
}

#[test]
fn choosing_a_team_with_one_two_and_clashing_names() {
    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    // One team: --team is optional.
    assert!(run_ok(a.path(), &["members"]).contains("team: studio"));
    assert!(run_ok(a.path(), &["members", "--team", "studio"]).contains("team: studio"));
    // A second team with the same name gets an id suffix on its folder.
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(a.path(), &["create", "class", "alice"]);
    let folders = team_folders(a.path());
    assert_eq!(folders.len(), 3, "{folders:?}");
    let suffixed = folders.iter().find(|f| f.starts_with("studio-")).unwrap();
    let id_start = &suffixed["studio-".len()..];

    // Without --team, `members` lists every team; `remove` and `leave` need one.
    let all = run_ok(a.path(), &["members"]);
    assert_eq!(all.matches("team: ").count(), 3, "{all}");
    let err = run_err(a.path(), &["remove", "bob"]);
    assert!(
        err.contains("several teams") && err.contains("class") && err.contains("studio"),
        "{err}"
    );
    assert!(run_err(a.path(), &["leave"]).contains("several teams"));
    assert!(run_err(a.path(), &["run", "--invite"]).contains("several teams"));
    // A name matching two teams stops and lists them; the start of an id picks one.
    let err = run_err(a.path(), &["members", "--team", "studio"]);
    assert!(
        err.contains("several teams match studio") && err.contains(id_start),
        "{err}"
    );
    let one = run_ok(a.path(), &["members", "--team", id_start]);
    assert_eq!(one.matches("team: ").count(), 1, "{one}");
    assert!(run_err(a.path(), &["members", "--team", "nope"]).contains("no team matches nope"));
    // A team that is picked and has no such member.
    assert!(
        run_err(a.path(), &["remove", "bob", "--team", "class"]).contains("no member called bob")
    );
}

#[test]
fn a_pc_in_two_teams_runs_both_and_leaving_one_leaves_the_other_online() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    // Alice runs studio and carol runs class; bob is in both, under a different name in each.
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(c.path(), &["create", "class", "carol"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    let mut carol = Running::start(c.path(), &["--invite"]);
    let code = carol.first_line();
    run_ok(b.path(), &["join", &code, "robert"]);
    // The class code was used up; joining the same team again says so before anything is sent.
    assert!(run_err(b.path(), &["join", &code, "robert"]).contains("already"));

    let teams = run_ok(b.path(), &["teams"]);
    assert!(teams.contains("studio  you: bob  2 members"), "{teams}");
    assert!(teams.contains("class  you: robert  2 members"), "{teams}");
    let members = run_ok(b.path(), &["members"]);
    assert!(
        members.contains("team: studio") && members.contains("team: class"),
        "{members}"
    );
    let key = std::fs::read(b.path().join("key")).unwrap();

    // One run serves both, with the team on each line.
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for("online: alice (studio)");
    bob.wait_for("online: carol (class)");
    alice.wait_for("online: bob");
    carol.wait_for("online: robert");

    // Bob leaves studio only.
    run_ok(b.path(), &["leave", "--team", "studio"]);
    alice.wait_for("offline: bob");
    bob.wait_for("offline: alice (studio)");
    let teams = run_ok(b.path(), &["teams"]);
    assert!(
        teams.contains("studio  you: bob  1 members  (left)"),
        "{teams}"
    );
    assert!(teams.contains("class  you: robert  2 members\n"), "{teams}");
    // Class is untouched: bob is still running and still online there.
    std::thread::sleep(Duration::from_secs(4));
    while let Ok(l) = carol.lines.try_recv() {
        carol.seen.push(l);
    }
    assert!(bob.child.try_wait().unwrap().is_none(), "bob's run stopped");
    assert!(
        !carol.seen.iter().any(|l| l.starts_with("offline")),
        "{:?}",
        carol.seen
    );
    assert_eq!(std::fs::read(b.path().join("key")).unwrap(), key);
    // Leaving class too leaves nothing to run.
    run_ok(b.path(), &["leave", "--team", "class"]);
    bob.wait_exit();
    assert!(run_err(b.path(), &["run"]).contains("out of all of them"));
}

#[test]
fn a_new_pc_joining_is_not_shown_members_that_were_removed() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    run_ok(b.path(), &["join", &alice.first_line(), "bob"]);
    drop(alice);
    run_ok(a.path(), &["remove", "bob"]);

    // Carol joins after the removal: she gets two live members and no trace of bob in the list.
    let mut alice = Running::start(a.path(), &["--invite"]);
    let out = run_ok(c.path(), &["join", &alice.first_line(), "carol"]);
    assert!(out.contains("alice") && out.contains("carol"), "{out}");
    assert!(!out.contains("bob"), "join listed a removed member: {out}");
    assert!(run_ok(c.path(), &["teams"]).contains("2 members"));
    // The removal itself did reach her: members still shows bob, marked.
    assert!(run_ok(c.path(), &["members"]).contains("bob"));
    assert!(run_ok(c.path(), &["members"]).contains("(removed)"));
}
