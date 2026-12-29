// End-to-end tests of the team agent: `run` owns the data folder and the other commands ask it.
// Behaviour: openspec/changes/add-team-agent/specs/team-agent/spec.md
mod common;
use common::*;

use std::path::Path;
use std::time::{Duration, Instant};

use potframe_team::folder::Lock;

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// alice runs team studio with bob in it, both online. Returns (alice's home, bob's home, alice, bob).
fn studio_of_two() -> (tempfile::TempDir, tempfile::TempDir, Running, Running) {
    studio_of_two_env(&[])
}

fn studio_of_two_env(
    env: &[(&str, &str)],
) -> (tempfile::TempDir, tempfile::TempDir, Running, Running) {
    let (a, b) = (home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start_env(a.path(), &["--invite"], env);
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start_env(b.path(), &[], env);
    alice.wait_for("online: bob");
    bob.wait_for("online: alice");
    alice.wait_ready(a.path());
    (a, b, alice, bob)
}

#[test]
fn a_second_run_is_refused_and_the_lock_file_stays_after_a_stop_and_a_kill() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    let err = run_err(a.path(), &["run"]);
    assert!(err.contains("an agent is already running"), "{err}");
    assert!(
        alice.child.try_wait().unwrap().is_none(),
        "the first run stopped"
    );
    // Killed with no chance to clean up: the next command takes over and deletes the leftovers.
    alice.child.kill().unwrap();
    alice.child.wait().unwrap();
    assert!(
        a.path().join("agent.json").exists(),
        "a killed agent leaves agent.json"
    );
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    assert!(!a.path().join("agent.json").exists());
    assert!(a.path().join("agent.lock").exists());
    let mut again = Running::start(a.path(), &[]);
    again.wait_ready(a.path());
    #[cfg(unix)]
    {
        again.terminate();
        assert!(again.wait_exit().success());
        assert!(!a.path().join("agent.json").exists() && !a.path().join("agent.sock").exists());
        assert!(a.path().join("agent.lock").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_lock_file_deleted_by_hand_stops_the_agent_and_leaves_the_new_holder_alone() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    std::fs::remove_file(a.path().join("agent.lock")).unwrap();
    // Another program may already hold the new file and write: the agent steps aside.
    alice.wait_for_err("agent.lock was deleted or replaced");
    assert!(!alice.wait_exit().success());
    let mut again = Running::start(a.path(), &[]);
    again.wait_ready(a.path());
}

/// Every file and folder in the data folder with its change time.
#[cfg(unix)]
fn change_times(root: &Path) -> Vec<(std::path::PathBuf, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let mut all = vec![];
    let mut todo = vec![root.to_path_buf()];
    while let Some(p) = todo.pop() {
        let m = std::fs::symlink_metadata(&p).unwrap();
        all.push((p.clone(), m.ctime(), m.ctime_nsec()));
        if m.is_dir() {
            todo.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
        }
    }
    all.sort();
    all
}

#[cfg(unix)]
#[test]
fn a_command_that_asks_the_agent_changes_no_file_not_even_a_permission() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    let before = change_times(a.path());
    std::thread::sleep(Duration::from_millis(50));
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    run_ok(a.path(), &["teams"]);
    assert_eq!(before, change_times(a.path()));
}

#[test]
fn members_and_teams_print_the_same_with_and_without_the_agent() {
    let (a, _b, mut alice, _bob) = studio_of_two();
    let with = (run_ok(a.path(), &["members"]), run_ok(a.path(), &["teams"]));
    let err = run_err(a.path(), &["remove", "nobody"]);
    alice.child.kill().unwrap();
    alice.child.wait().unwrap();
    let without = (run_ok(a.path(), &["members"]), run_ok(a.path(), &["teams"]));
    assert_eq!(with, without);
    assert_eq!(err, run_err(a.path(), &["remove", "nobody"]));
    assert!(err.contains("no member called nobody"), "{err}");
}

#[test]
fn a_command_waits_while_another_program_holds_the_lock_and_gives_up_after_the_limit() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let held = Lock::try_take(a.path()).unwrap().expect("free");
    let started = Instant::now();
    let (ok, _, err) = start(a.path(), &["members"], &[("POTFRAME_WAIT_SECS", "1")], None)
        .finish(Duration::from_secs(20));
    assert!(
        !ok && err.contains("another potframe-team program is using this folder"),
        "{err}"
    );
    assert_eq!(
        err.matches("waiting for another potframe-team program")
            .count(),
        1,
        "{err}"
    );
    assert!(started.elapsed() >= Duration::from_secs(1));
    // The lock comes free during the wait: the command does its work on the files.
    let waiting = start(a.path(), &["members"], &[], None);
    std::thread::sleep(Duration::from_millis(700));
    drop(held);
    let (ok, out, err) = waiting.finish(Duration::from_secs(20));
    assert!(ok && out.contains("alice"), "{out} {err}");
}

#[test]
fn run_started_while_a_command_works_on_the_files_waits_for_it() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let held = Lock::try_take(a.path()).unwrap().expect("free");
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_for_err("waiting for another potframe-team program");
    drop(held);
    alice.wait_ready(a.path());
}

#[test]
fn a_killed_agent_leaves_nothing_that_stops_the_next_command_or_run() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    alice.child.kill().unwrap();
    alice.child.wait().unwrap();
    let started = Instant::now();
    assert!(run_ok(a.path(), &["members"]).contains("alice"));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "members waited for a dead agent"
    );
    let mut again = Running::start(a.path(), &[]);
    again.wait_ready(a.path());
}

#[test]
fn the_last_leave_tells_the_members_before_the_agent_stops_and_a_queued_command_then_uses_the_files()
 {
    // Commands wait 2 s for their turn in bob's agent, so `members` is queued behind `leave`.
    let (a, b, mut alice, mut bob) = studio_of_two_env(&[("POTFRAME_TEST_HOLD_WRITER", "2")]);
    let leave = start(b.path(), &["leave"], &[], None);
    std::thread::sleep(Duration::from_millis(500));
    let members = start(b.path(), &["members"], &[], None);
    let (ok, out, err) = leave.finish(Duration::from_secs(30));
    assert!(ok && out.contains("Told 1 of 1 members"), "{out} {err}");
    let (ok, out, err) = members.finish(Duration::from_secs(30));
    assert!(ok && out.contains("no longer in it"), "{out} {err}");
    assert!(bob.wait_exit().success());
    alice.wait_for("offline: bob");
    assert!(run_ok(a.path(), &["members"]).contains("(left)"));
}

/// An invite code for a PC that never answers: a made-up key at a documentation-only address.
fn silent_code() -> String {
    let secret = iroh::SecretKey::generate();
    let addr =
        iroh::EndpointAddr::new(secret.public()).with_ip_addr("192.0.2.1:9".parse().unwrap());
    potframe_team::Invite {
        team: "abcdef0123456789".into(),
        secret: "s".into(),
        expires: potframe_team::now() + 600,
        addr,
    }
    .encode()
}

#[test]
fn a_join_to_an_inviter_that_never_answers_gives_up_after_20_seconds() {
    let a = home();
    let started = Instant::now();
    let err = join_err(a.path(), &silent_code(), "bob");
    assert!(err.contains("did not answer within 20 seconds"), "{err}");
    assert!(started.elapsed() < Duration::from_secs(45));
}

#[test]
fn a_slow_join_does_not_hold_up_teammates_and_an_agent_stopped_mid_join_is_reported() {
    let (a, _b, mut alice, _bob) = studio_of_two();
    let joining = start(a.path(), &["join", "alice2"], &[], Some(&silent_code()));
    // Bob's swaps every 5 s keep being answered: no offline line while the join waits.
    let seen = alice.lines_for(Duration::from_secs(12));
    assert!(!seen.iter().any(|l| l.starts_with("offline")), "{seen:?}");
    // The agent goes away before the inviter answers.
    alice.child.kill().unwrap();
    let (ok, _, err) = joining.finish(Duration::from_secs(30));
    assert!(
        !ok && err.contains("the agent stopped before answering"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn a_stale_address_served_by_someone_else_gets_nothing_and_the_command_gives_up() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let held = Lock::try_take(a.path()).unwrap().expect("free");
    let sock = a.path().join("fake.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    let file = potframe_team::wire::AgentFile {
        address: sock.to_string_lossy().into_owned(),
        agent_token: "the-real-token".into(),
        client_token: "the-client-token".into(),
        pid: 1,
        protocol: [1, 1],
        version: "0.4.0".into(),
    };
    std::fs::write(
        a.path().join("agent.json"),
        serde_json::to_vec(&file).unwrap(),
    )
    .unwrap();
    let received = std::thread::spawn(move || {
        let mut got = vec![];
        for stream in listener.incoming().take(2) {
            let mut s = stream.unwrap();
            s.write_all(b"{\"token\":\"someone-else\"}\n").unwrap();
            s.set_read_timeout(Some(Duration::from_millis(500)))
                .unwrap();
            let mut buf = vec![];
            let _ = s.read_to_end(&mut buf);
            got.extend(buf);
        }
        got
    });
    let (ok, _, err) = start(
        a.path(),
        &["remove", "bob"],
        &[("POTFRAME_WAIT_SECS", "2")],
        None,
    )
    .finish(Duration::from_secs(20));
    assert!(
        !ok && err.contains("its agent could not be reached"),
        "{err}"
    );
    assert!(
        received.join().unwrap().is_empty(),
        "the command sent something to a stranger"
    );
    drop(held);
}

/// Talk to the agent's channel by hand: read its first line, send `line` (if any), and return
/// how long it took the agent to hang up and everything it sent after the first line.
fn by_hand(home: &Path, line: Option<String>) -> (Duration, String, String) {
    let file: potframe_team::wire::AgentFile =
        serde_json::from_slice(&std::fs::read(home.join("agent.json")).unwrap()).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        #[cfg(unix)]
        let stream = tokio::net::UnixStream::connect(&file.address)
            .await
            .unwrap();
        #[cfg(windows)]
        let stream = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(&file.address)
            .unwrap();
        let (r, mut w) = tokio::io::split(stream);
        let mut r = BufReader::new(r);
        let mut first = String::new();
        r.read_line(&mut first).await.unwrap();
        let started = Instant::now();
        if let Some(line) = line {
            w.write_all(format!("{line}\n").as_bytes()).await.unwrap();
        }
        let mut rest = String::new();
        let _ = tokio::time::timeout(Duration::from_secs(10), r.read_to_string(&mut rest)).await;
        (started.elapsed(), first, rest)
    })
}

#[test]
fn a_request_without_the_client_token_is_refused_and_changes_nothing() {
    let (a, _b, _alice, _bob) = studio_of_two();
    let file: potframe_team::wire::AgentFile =
        serde_json::from_slice(&std::fs::read(a.path().join("agent.json")).unwrap()).unwrap();
    // Sending back the token the agent sent first is not enough: commands carry a second one.
    let request = |token: &str| {
        serde_json::json!({"token": token, "protocol": 1, "version": "0.4.0",
            "command": "remove", "args": ["bob"]})
        .to_string()
    };
    let (_, first, answer) = by_hand(a.path(), Some(request(&file.agent_token)));
    assert!(first.contains(&file.agent_token), "{first}");
    assert!(
        answer.is_empty(),
        "the agent answered its own token sent back: {answer}"
    );
    let (_, _, answer) = by_hand(a.path(), Some(request("wrong")));
    assert!(
        answer.is_empty(),
        "the agent answered a wrong token: {answer}"
    );
    assert!(!run_ok(a.path(), &["members"]).contains("(removed)"));
}

#[test]
fn a_silent_client_is_dropped_and_a_malformed_request_gets_an_error() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    let (took, _, rest) = by_hand(a.path(), None);
    assert!(
        rest.is_empty() && took < Duration::from_secs(9),
        "{took:?} {rest}"
    );
    assert!(
        took >= Duration::from_secs(4),
        "dropped before its 5 seconds: {took:?}"
    );
    let (_, _, rest) = by_hand(a.path(), Some("{ not a request".into()));
    assert!(
        rest.contains("malformed request") && rest.contains(r#"{"exit":1}"#),
        "{rest}"
    );
}

#[cfg(unix)]
#[test]
fn a_child_process_does_not_keep_the_lock_alive() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let held = Lock::try_take(a.path()).unwrap().expect("free");
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    drop(held);
    let (ok, _, err) = start(a.path(), &["members"], &[("POTFRAME_WAIT_SECS", "3")], None)
        .finish(Duration::from_secs(20));
    let _ = child.kill();
    let _ = child.wait();
    assert!(ok, "the child kept the lock: {err}");
}

#[cfg(unix)]
#[test]
fn an_agent_whose_window_closed_keeps_working_and_stops_cleanly() {
    let (a, b) = (home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    join_ok(b.path(), &alice.first_line(), "bob");
    // Nobody reads alice's output any more (the reader stops and closes the pipe): her online
    // line has nowhere to go.
    alice.lines = std::sync::mpsc::channel().1;
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for("online: alice");
    // Bob goes away, so alice writes her offline line into the closed pipe.
    drop(bob);
    std::thread::sleep(Duration::from_secs(4));
    assert!(
        alice.child.try_wait().unwrap().is_none(),
        "the agent died writing to a closed pipe"
    );
    alice.terminate();
    let status = alice.wait_exit();
    assert!(status.success(), "{status:?}");
}

#[test]
fn a_removal_and_a_list_swap_at_the_same_moment_are_both_saved() {
    let (a, b, c, d) = (home(), home(), home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    // Alice's writer waits 15 s before her remove, so bob's swap is queued during it (and her
    // links may drop meanwhile): both are applied, one after the other, and both are saved.
    let hold = [("POTFRAME_TEST_HOLD_WRITER", "15")];
    let mut alice = Running::start_env(a.path(), &["--invite"], &hold);
    join_ok(d.path(), &alice.first_line(), "dave");
    join_ok(b.path(), &invite(a.path(), None), "bob");
    let mut bob = Running::start(b.path(), &[]);
    alice.wait_for("online: bob");
    let removing = start(a.path(), &["remove", "dave"], &[], None);
    std::thread::sleep(Duration::from_millis(500));
    join_ok(c.path(), &invite(b.path(), None), "carol");
    let (ok, _, err) = removing.finish(Duration::from_secs(30));
    assert!(ok, "{err}");
    bob.wait_for("joined: carol");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let saved = std::fs::read_to_string(a.path().join("teams/studio/team.json")).unwrap();
        let team: potframe_team::Team = serde_json::from_str(&saved).unwrap();
        let dave = team.members.iter().find(|m| m.name == "dave").unwrap().id();
        if team.members.iter().any(|m| m.name == "carol") {
            assert!(!team.is_member(&dave), "the removal was lost: {saved}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "carol never reached alice's file: {saved}"
        );
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[test]
fn a_request_abandoned_while_it_waits_its_turn_is_never_applied() {
    let (a, _b, _alice, _bob) = studio_of_two_env(&[("POTFRAME_TEST_HOLD_WRITER", "6")]);
    let first = start(a.path(), &["teams"], &[], None);
    std::thread::sleep(Duration::from_millis(500));
    let mut second = start(a.path(), &["remove", "bob"], &[], None);
    // Well inside the first request's 6 s, and long enough for the second to have been sent.
    std::thread::sleep(Duration::from_secs(3));
    second.child.kill().unwrap();
    assert!(first.finish(Duration::from_secs(30)).0);
    std::thread::sleep(Duration::from_secs(4));
    assert!(!run_ok(a.path(), &["members"]).contains("(removed)"));
}

#[cfg(unix)]
#[test]
fn a_save_that_fails_changes_nothing_and_says_why() {
    use std::os::unix::fs::PermissionsExt;
    if potframe_team::folder::my_uid() == 0 {
        eprintln!("skipped: root writes into a read-only folder anyway");
        return;
    }
    let (a, _b, _alice, _bob) = studio_of_two();
    let team_dir = a.path().join("teams/studio");
    std::fs::set_permissions(&team_dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let err = run_err(a.path(), &["remove", "bob"]);
    std::fs::set_permissions(&team_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(err.contains("cannot save team"), "{err}");
    let members = run_ok(a.path(), &["members"]);
    assert!(
        members.contains("bob") && !members.contains("(removed)"),
        "{members}"
    );
}

#[test]
fn a_removal_written_by_an_older_program_is_merged_and_kept() {
    let (a, _b, mut alice, mut bob) = studio_of_two();
    // What potframe-team 0.3's `remove bob` does: read the file, add the removal, write it back.
    let path = a.path().join("teams/studio/team.json");
    let mut team: potframe_team::Team =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let alice_id = team
        .members
        .iter()
        .find(|m| m.name == "alice")
        .unwrap()
        .id();
    team.remove("bob", &alice_id, potframe_team::now()).unwrap();
    std::fs::write(&path, serde_json::to_vec_pretty(&team).unwrap()).unwrap();
    alice.wait_for_err("an older potframe-team changed the team file");
    alice.wait_for("offline: bob");
    bob.wait_exit();
    assert!(run_ok(a.path(), &["members"]).contains("(removed)"));
}

#[test]
fn a_team_joined_while_run_is_going_is_served_at_once_even_if_join_is_stopped_after_the_dial() {
    let (a, c) = (home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(c.path(), &["create", "class", "carol"]);
    // Alice's agent holds her join's answer for 3 s: long enough to stop `join` after the dial.
    let mut alice = Running::start_env(a.path(), &[], &[("POTFRAME_TEST_HOLD_WRITER", "3")]);
    alice.wait_ready(a.path());
    let mut carol = Running::start(c.path(), &["--invite"]);
    let mut joining = start(
        a.path(),
        &["join", "alice2"],
        &[],
        Some(&carol.first_line()),
    );
    carol.wait_for("joined: alice2");
    joining.child.kill().unwrap();
    // No restart: alice's agent saves the team and goes online in it.
    carol.wait_for("online: alice2");
    alice.wait_for("online: carol (class)");
    assert!(run_ok(a.path(), &["teams"]).contains("class  you: alice2  2 members"));
}

#[test]
fn a_pc_that_leaves_a_team_and_joins_it_again_goes_online_without_a_restart() {
    let (a, b) = (home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(b.path(), &["create", "class", "bob"]);
    let mut alice = Running::start(a.path(), &["--invite"]);
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start(b.path(), &[]);
    bob.wait_for("online: alice (studio)");
    run_ok(b.path(), &["leave", "--team", "studio"]);
    bob.wait_for("offline: alice (studio)");
    // A fresh code from alice's running agent, and bob's same agent joins again.
    let out = join_ok(b.path(), &invite(a.path(), None), "bob");
    assert!(out.contains("Joined team studio"), "{out}");
    bob.seen.clear();
    bob.wait_for("online: alice (studio)");
    assert!(bob.child.try_wait().unwrap().is_none());
}

#[test]
fn a_removal_reaches_an_online_member_before_the_next_regular_swap() {
    let (a, b, c) = (home(), home(), home());
    // Regular swaps only every 60 s: anything faster came from the wake.
    let slow = [("POTFRAME_SYNC_SECS", "60")];
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut alice = Running::start_env(a.path(), &["--invite"], &slow);
    join_ok(b.path(), &alice.first_line(), "bob");
    let mut bob = Running::start_env(b.path(), &[], &slow);
    alice.wait_for("online: bob");
    // Carol joins once alice knows bob's live address, so she needs no discovery service.
    join_ok(c.path(), &invite(a.path(), None), "carol");
    let mut carol = Running::start_env(c.path(), &[], &slow);
    carol.wait_for("online: bob");
    carol.wait_for("online: alice");
    let started = Instant::now();
    run_ok(a.path(), &["remove", "bob"]);
    carol.wait_for("offline: bob");
    bob.wait_exit();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
    assert!(run_ok(c.path(), &["members"]).contains("(removed)"));
}

#[test]
fn one_agent_hands_out_invites_for_two_teams_and_each_code_works_once() {
    let (a, b, c, d) = (home(), home(), home(), home());
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(a.path(), &["create", "class", "alice"]);
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    let studio = invite(a.path(), Some("studio"));
    let class = invite(a.path(), Some("class"));
    assert!(join_ok(b.path(), &studio, "bob").contains("Joined team studio"));
    assert!(join_ok(c.path(), &class, "carol").contains("Joined team class"));
    assert!(join_err(d.path(), &studio, "dave").contains("already used"));
    // A wrong secret uses up nothing: the real code still works afterwards.
    let real = invite(a.path(), Some("studio"));
    let mut wrong = potframe_team::Invite::decode(&real).unwrap();
    wrong.secret = "not-the-secret".into();
    assert!(join_err(d.path(), &wrong.encode(), "dave").contains("not a valid invite code"));
    assert!(join_ok(d.path(), &real, "dave").contains("Joined team studio"));
    alice.wait_for("joined: dave");
}

#[cfg(unix)]
#[test]
fn sigterm_stops_the_agent_and_teammates_see_it_go_offline_at_once() {
    let (a, _b, mut alice, mut bob) = studio_of_two();
    let started = Instant::now();
    alice.terminate();
    assert!(alice.wait_exit().success());
    bob.wait_for("offline: alice");
    // Well inside the 12 seconds a silent link would take.
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "took {:?}",
        started.elapsed()
    );
    assert!(!a.path().join("agent.json").exists() && !a.path().join("agent.sock").exists());
}

#[cfg(windows)]
#[test]
fn run_from_an_administrator_window_is_refused() {
    if !potframe_team::win::is_elevated().unwrap_or(false) {
        eprintln!("skipped: this test needs an elevated runner");
        return;
    }
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let out = cmd(a.path())
        .env_remove("POTFRAME_TEST_ALLOW_ELEVATED")
        .arg("run")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("administrator"), "{err}");
}

#[cfg(windows)]
#[test]
fn ctrl_break_stops_the_agent_cleanly() {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    let mut child = cmd(a.path())
        .arg("run")
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_ready(a.path());
    // SAFETY: sends Ctrl-Break to the child's own process group.
    if unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) } == 0 {
        let _ = child.kill();
        let _ = child.wait();
        eprintln!("skipped: this runner has no console to send Ctrl-Break with");
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the agent did not stop on Ctrl-Break");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "{status:?}");
    assert!(!a.path().join("agent.json").exists());
}

#[test]
fn the_last_leave_waits_for_a_slow_member_before_the_agent_stops() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    // A member at an address that never answers: telling it takes the full connect limit.
    let path = a.path().join("teams/studio/team.json");
    let mut team: potframe_team::Team =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let ghost = iroh::SecretKey::generate().public();
    let addr = iroh::EndpointAddr::new(ghost).with_ip_addr("192.0.2.1:9".parse().unwrap());
    team.add_joined("ghost".into(), addr, potframe_team::now());
    std::fs::write(&path, serde_json::to_vec(&team).unwrap()).unwrap();
    let mut alice = Running::start(a.path(), &[]);
    alice.wait_ready(a.path());
    let started = Instant::now();
    let out = run_ok(a.path(), &["leave"]);
    assert!(out.contains("Told 0 of 1 members"), "{out}");
    assert!(
        started.elapsed() >= Duration::from_millis(2500),
        "cut short after {:?}",
        started.elapsed()
    );
    assert!(alice.wait_exit().success());
}

#[test]
fn run_invite_for_one_team_says_nothing_about_teams_this_pc_left() {
    let a = home();
    run_ok(a.path(), &["create", "studio", "alice"]);
    run_ok(a.path(), &["create", "class", "alice"]);
    run_ok(a.path(), &["leave", "--team", "studio"]);
    let mut alice = Running::start(a.path(), &["--invite", "--team", "class"]);
    assert!(alice.first_line().starts_with("pf1-"));
    let mut errs = vec![];
    let deadline = Instant::now() + Duration::from_secs(30);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match alice.errs.recv_timeout(left) {
            Ok(l) if l.starts_with("Running.") => break,
            Ok(l) => errs.push(l),
            Err(_) => panic!("run never said it was running; said {errs:?}"),
        }
    }
    assert!(!errs.iter().any(|l| l.contains("studio")), "{errs:?}");
    // Plain `leave` picks class, the one team this PC is still in.
    let out = run_ok(a.path(), &["leave"]);
    assert!(out.contains("Left team class"), "{out}");
    assert!(alice.wait_exit().success());
}
