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

/// `join <name>` with the invite code on standard input, as a person pastes it.
fn join(home: &std::path::Path, code: &str, name: &str) -> std::process::Output {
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

fn join_ok(home: &std::path::Path, code: &str, name: &str) -> String {
    let out = join(home, code, name);
    assert!(
        out.status.success(),
        "join {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn join_err(home: &std::path::Path, code: &str, name: &str) -> String {
    let out = join(home, code, name);
    assert!(!out.status.success(), "join {name} should fail");
    String::from_utf8(out.stderr).unwrap()
}

/// A running `run` process; its stdout lines arrive on a channel so tests can wait with a timeout.
struct Running {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
    errs: Receiver<String>,
}

/// Send every line of a pipe to a channel, from a thread, so a test can wait with a timeout.
fn lines_of(pipe: impl std::io::Read + Send + 'static) -> Receiver<String> {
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
    fn start(home: &std::path::Path, args: &[&str]) -> Running {
        let mut child = cmd(home)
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

    /// Wait until a line on standard error contains `want`.
    fn wait_for_err(&mut self, want: &str) {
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
    fn lines_for(&mut self, time: Duration) -> Vec<String> {
        let deadline = std::time::Instant::now() + time;
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) => self.seen.push(l),
                Err(_) => break,
            }
        }
        self.seen.clone()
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

    join_ok(b.path(), &code, "bob");
    assert!(run_ok(b.path(), &["members"]).contains("alice"));

    // Same code again: refused, and nothing is stored on the second PC.
    let err = join_err(c.path(), &code, "carol");
    assert!(err.contains("already used"), "{err}");
    assert!(!c.path().join("teams").exists());

    // Garbage is not a code.
    assert!(join_err(c.path(), "pf1-nonsense", "carol").contains("not a valid invite code"));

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
    join_ok(b.path(), &code, "bob");

    let mut bob = Running::start(b.path(), &["--invite"]);
    let code2 = bob.first_line();
    join_ok(c.path(), &code2, "carol");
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
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start(b.path(), &["--invite"]);
    join_ok(c.path(), &bob.first_line(), "carol");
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
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start(b.path(), &[]);
    alice.wait_for("online: bob");
    bob.wait_for("online: alice");
}

#[test]
fn a_pc_that_was_offline_learns_it_was_removed_when_it_next_connects() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    join_ok(b.path(), &alice.first_line(), "bob");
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
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start(b.path(), &["--invite"]);
    join_ok(c.path(), &bob.first_line(), "carol");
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
    join_ok(b.path(), &alice.first_line(), "bob");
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
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start(b.path(), &["--invite"]);
    join_ok(c.path(), &bob.first_line(), "carol");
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
    let out = cmd(a.path()).arg("join").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("join needs your name"), "{err}");
    assert!(
        err.contains("join <your-name>") && !err.contains("create"),
        "{err}"
    );
    // The invite code on the command line (the old way) is refused before anything is read:
    // other users of the PC could see it in the process list.
    for args in [&["join", "pf1-abc", "bob"][..], &["join", "pf1-abc"]] {
        let out = cmd(a.path()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("no longer goes on the command line"), "{err}");
    }
    assert!(!a.path().join("teams").exists());
    // Two words: a name with a space, or a code without its prefix.
    let out = cmd(a.path())
        .args(["join", "Bob", "Smith"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("join takes only your name"), "{err}");
    // No code at all on standard input.
    assert!(join_err(a.path(), "", "bob").contains("no invite code given"));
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
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut carol = Running::start(c.path(), &["--invite"]);
    let code = carol.first_line();
    join_ok(b.path(), &code, "robert");
    // The class code was used up; joining the same team again says so before anything is sent.
    assert!(join_err(b.path(), &code, "robert").contains("already"));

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
    join_ok(b.path(), &alice.first_line(), "bob");
    drop(alice);
    run_ok(a.path(), &["remove", "bob"]);

    // Carol joins after the removal: she gets two live members and no trace of bob in the list.
    let mut alice = Running::start(a.path(), &["--invite"]);
    let out = join_ok(c.path(), &alice.first_line(), "carol");
    assert!(out.contains("alice") && out.contains("carol"), "{out}");
    assert!(!out.contains("bob"), "join listed a removed member: {out}");
    assert!(run_ok(c.path(), &["teams"]).contains("2 members"));
    // The removal itself did reach her: members still shows bob, marked.
    assert!(run_ok(c.path(), &["members"]).contains("bob"));
    assert!(run_ok(c.path(), &["members"]).contains("(removed)"));
}

/// Change one member's `joined` time in a team file by hand (each "PC" has its own copy).
fn set_joined(home: &std::path::Path, name: &str, joined: u64) {
    let path = home.join("teams/studio/team.json");
    let mut team: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for m in team["members"].as_array_mut().unwrap() {
        if m["name"] == name {
            m["joined"] = joined.into();
        }
    }
    std::fs::write(&path, serde_json::to_vec(&team).unwrap()).unwrap();
}

/// The known reconnect bug: two PCs disagree on whether one of them is still in the team.
/// Alice counts bob as removed, bob counts himself back in (a newer join on his side). Bob used
/// to show alice online forever over a link alice no longer served, while alice showed him
/// offline. Now neither shows the other online, and bob says why.
#[test]
fn two_pcs_that_disagree_on_membership_show_each_other_offline_and_say_so() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    run_ok(a.path(), &["create", "studio", "alice"]);
    // Alice keeps running throughout, so bob's copy of her address stays good.
    let mut alice = Running::start(a.path(), &["--invite"]);
    join_ok(b.path(), &alice.first_line(), "bob");
    run_ok(a.path(), &["remove", "bob"]);
    // Alice's run picks the removal up from the file on its 1 s tick; give it a few.
    std::thread::sleep(Duration::from_secs(3));
    // Bob's copy: he joined again a minute after that removal (as a clock that runs ahead does).
    let later = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    set_joined(b.path(), "bob", later);

    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for_err("alice does not count this PC as a member of team studio");
    // Several swap rounds later, still nobody online on either side.
    let seen = bob.lines_for(Duration::from_secs(8));
    assert!(
        !seen.iter().any(|l| l.starts_with("online:")),
        "bob: {seen:?}"
    );
    let seen = alice.lines_for(Duration::from_secs(1));
    assert!(
        !seen.iter().any(|l| l.starts_with("online:")),
        "alice: {seen:?}"
    );
}

/// Connections that send nothing, keep a refused connection open, or never read the answer are
/// closed by the member within a set time instead of holding a task there forever.
#[tokio::test(flavor = "multi_thread")]
async fn silent_refused_and_non_reading_strangers_are_disconnected() {
    use iroh::Endpoint;
    use iroh::endpoint::{QuicTransportConfig, VarInt, presets};
    use tokio::time::{Instant, timeout};
    const HELLO: &[u8] = b"potframe/hello/0";
    const JOIN: &[u8] = b"potframe/join/0";
    const NOPE: &[u8] = br#"{"team":"nope","members":[]}"#;

    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    let addr = potframe_team::Invite::decode(&alice.first_line())
        .unwrap()
        .addr;
    let stranger = Endpoint::builder(presets::N0).bind().await.unwrap();
    // This one never lets alice send it a single byte of an answer.
    let no_window = QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(0))
        .build();
    let deaf = Endpoint::builder(presets::N0)
        .transport_config(no_window)
        .bind()
        .await
        .unwrap();

    // Refused: says hello for a team alice is not in, reads the refusal, never hangs up.
    let refused = async {
        let conn = stranger.connect(addr.clone(), HELLO).await.unwrap();
        let started = Instant::now();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        send.write_all(NOPE).await.unwrap();
        send.finish().unwrap();
        let reply = recv.read_to_end(64 * 1024).await.unwrap();
        assert!(String::from_utf8_lossy(&reply).contains("not a member"));
        timeout(Duration::from_secs(20), conn.closed())
            .await
            .expect("a refused stranger was left connected");
        assert!(
            started.elapsed() >= Duration::from_secs(3),
            "closed before the grace time"
        );
    };
    // Silent, on both protocols: connects and sends nothing at all.
    let silent = |alpn: &'static [u8]| {
        let (stranger, addr) = (&stranger, addr.clone());
        async move {
            let conn = stranger.connect(addr, alpn).await.unwrap();
            timeout(Duration::from_secs(30), conn.closed())
                .await
                .expect("a silent stranger was left connected");
        }
    };
    // Sends a request on each protocol and never reads the answer.
    let not_reading = |alpn: &'static [u8], request: &'static [u8]| {
        let (deaf, addr) = (&deaf, addr.clone());
        async move {
            let conn = deaf.connect(addr, alpn).await.unwrap();
            let (mut send, _recv) = conn.open_bi().await.unwrap();
            send.write_all(request).await.unwrap();
            send.finish().unwrap();
            timeout(Duration::from_secs(30), conn.closed())
                .await
                .expect("a stranger that does not read was left connected");
        }
    };
    tokio::join!(
        refused,
        silent(HELLO),
        silent(JOIN),
        not_reading(HELLO, NOPE),
        not_reading(JOIN, br#"{"secret":"x","name":"x"}"#),
    );
    stranger.close().await;
    deaf.close().await;
}

#[test]
fn a_stray_file_or_a_damaged_team_does_not_stop_the_other_teams() {
    let a = tempfile::tempdir().unwrap();
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(a.path(), &["create", "class", "alice"]);
    std::fs::write(a.path().join("teams/desktop.ini"), b"x").unwrap();
    assert_eq!(run_ok(a.path(), &["teams"]).lines().count(), 2);
    std::fs::write(a.path().join("teams/class/team.json"), b"{ broken").unwrap();
    let out = cmd(a.path()).arg("teams").output().unwrap();
    assert!(out.status.success());
    let (stdout, stderr) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert!(
        stdout.contains("studio") && !stdout.contains("class"),
        "{stdout}"
    );
    assert!(
        stderr.contains("damaged") && stderr.contains("class"),
        "{stderr}"
    );
}

// ---- the data folder ----

#[test]
fn the_default_data_folder_on_the_local_disk_gets_no_warning() {
    let a = tempfile::tempdir().unwrap();
    // The default place (Linux: $XDG_DATA_HOME/potframe), not POTFRAME_HOME.
    let mut c = Command::new(BIN);
    c.env_remove("POTFRAME_HOME").env("XDG_DATA_HOME", a.path());
    if cfg!(windows) {
        c.env("POTFRAME_HOME", a.path()); // %LOCALAPPDATA% is the runner's own: leave it alone
    }
    let out = c.args(["create", "studio", "alice"]).output().unwrap();
    assert!(out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("warning"), "{err}");
    if cfg!(unix) {
        assert!(a.path().join("potframe/key").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_command_as_another_user_on_my_folder_is_refused_before_it_changes_anything() {
    // Only meaningful as root; CI checks the same with the built program as root (folder-checks.sh).
    if potframe_team::folder::my_uid() != 0 {
        return;
    }
    let a = tempfile::tempdir().unwrap();
    std::os::unix::fs::chown(a.path(), Some(65534), None).unwrap();
    let err = run_err(a.path(), &["members"]);
    assert!(err.contains("belongs to another user"), "{err}");
    assert_eq!(std::fs::read_dir(a.path()).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn the_data_folder_belongs_to_this_account_alone() {
    let a = tempfile::tempdir().unwrap();
    let root = a.path().join("pf");
    run_ok(&root, &["create", "studio", "alice"]);
    // Read back by security id: owner, protected list, one entry, all this account.
    let sddl = potframe_team::win::folder_sddl(&root).unwrap();
    assert!(
        potframe_team::win::is_locked_to_me(&root).unwrap(),
        "{sddl}"
    );
}

#[cfg(windows)]
#[test]
fn a_data_folder_on_a_network_share_gets_a_warning() {
    let a = tempfile::tempdir().unwrap();
    // The same folder, reached through the administrative share of this PC.
    let local = a.path().join("pf").to_string_lossy().into_owned();
    let share = format!(r"\\localhost\{}$\{}", &local[..1], &local[3..]);
    let out = cmd(std::path::Path::new(&share))
        .args(["create", "studio", "alice"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("is on a network drive"), "{err}");
    assert!(
        out.status.success(),
        "a warning, then the command runs: {err}"
    );
}
