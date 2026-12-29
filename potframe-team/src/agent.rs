//! The agent: `potframe-team run`. The one program per data folder that holds the key, writes
//! the team files and keeps the Iroh links. Other commands on this PC ask it over a local
//! channel (a Unix socket in the private data folder, a named pipe on Windows) that only this
//! account can open, and never over a network port.
//!
//! Inside, one writer task applies every change to a team, from commands and from teammates,
//! in the order it arrived, and never waits on the network.
//!
//! Behaviour: openspec/changes/add-team-agent/specs/team-agent/spec.md

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use iroh::endpoint::{Connection, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointId};
use potframe_team::folder::Lock;
use potframe_team::wire::{self, AgentFile, Answer, Request, TokenLine};
use potframe_team::*;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

use crate::Cmd;
use crate::commands::{self, say};
use crate::net::{self, Boxed, HELLO_ALPN, Hello, JOIN_ALPN, JoinRequest, Lists};

/// A command must send its whole request within this time after connecting.
const REQUEST_TIME: Duration = Duration::from_secs(5);
/// While a request waits its turn or works, its command hears this often that it still does.
const BUSY_EVERY: Duration = Duration::from_secs(10);
/// Stopping gives up after this long, so Ctrl-C always ends the program.
const STOP_TIME: Duration = Duration::from_secs(2);
const INVITE_LINE: &str =
    "Invite code (works once, for 15 minutes, while run keeps going on this PC):";

/// What the agent's parts share. Only the writer changes `teams`.
#[derive(Debug)]
struct Agent {
    me: EndpointId,
    root: PathBuf,
    endpoint: Endpoint,
    teams: RwLock<Vec<Found>>,
    /// Per team: bumped on every change, so its links swap lists at once instead of within SYNC.
    wakes: Mutex<HashMap<String, watch::Sender<u64>>>,
    /// The links being kept, one per team and member.
    dialing: Mutex<HashSet<(String, EndpointId)>>,
    writer: mpsc::UnboundedSender<Change>,
    events: mpsc::UnboundedSender<Event>,
    /// Leaves and joins whose network part is still going: the agent does not stop by itself
    /// while one is, so a last leave tells its members and a join gets saved.
    in_flight: AtomicUsize,
    /// Set once the agent is stopping: new and queued requests get "stopping" and change nothing.
    stopping: AtomicBool,
}

/// (team id, member, came online or went offline)
type Event = (String, EndpointId, bool);

impl Agent {
    fn snapshot(&self) -> Vec<Found> {
        self.teams.read().unwrap().clone()
    }

    fn team(&self, id: &str) -> Option<Team> {
        let teams = self.teams.read().unwrap();
        teams
            .iter()
            .find(|f| f.team.id == id)
            .map(|f| f.team.clone())
    }

    fn wake(&self, team: &str) {
        let mut wakes = self.wakes.lock().unwrap();
        let tx = wakes
            .entry(team.to_string())
            .or_insert_with(|| watch::channel(0).0);
        tx.send_modify(|n| *n += 1);
    }

    fn wakes_of(&self, team: &str) -> watch::Receiver<u64> {
        let mut wakes = self.wakes.lock().unwrap();
        let tx = wakes
            .entry(team.to_string())
            .or_insert_with(|| watch::channel(0).0);
        tx.subscribe()
    }

    /// What this PC knows of a team, with its own current address, to hand to a member.
    fn lists(&self, team: &Team) -> Lists {
        Lists {
            members: net::with_my_addr(&team.members, &self.me, &self.endpoint.addr()),
            removed: team.removed.clone(),
        }
    }

    fn hello(&self, team: &Team) -> Hello {
        let Lists { members, removed } = self.lists(team);
        Hello {
            team: team.id.clone(),
            members,
            removed,
        }
    }
}

// ---- the writer ----

enum Change {
    /// A command's request. Skipped if its command has gone away before its turn.
    Command {
        cmd: Cmd,
        out: LineOut,
        err: LineOut,
        done: oneshot::Sender<Reply>,
    },
    /// This PC's join came back from the inviter. Always applied: the inviter already counts us in.
    Joined {
        team: Team,
        name: String,
        out: LineOut,
        err: LineOut,
        done: oneshot::Sender<Reply>,
    },
    /// A member's hello on a link it opened: merge, then answer with what we know. The team id
    /// comes back when the sender is a member.
    Hello {
        remote: EndpointId,
        hello: Hello,
        done: oneshot::Sender<(Result<Lists, String>, Option<String>)>,
    },
    /// A member's answer to our own hello.
    Swapped {
        team: String,
        remote: EndpointId,
        lists: Lists,
        done: oneshot::Sender<()>,
    },
    /// Another PC joins with one of our invite codes.
    IncomingJoin {
        remote: EndpointId,
        req: JoinRequest,
        done: oneshot::Sender<Result<Team, String>>,
    },
    /// Look for team files changed by an older potframe-team.
    Tick,
    /// A leave has told its members and answered: stop if no team is left.
    CheckStop,
    /// The agent is stopping: queued and later requests get "stopping" and change nothing, and
    /// no team file is written any more. Answered once the writer is idle, so the lock can go.
    Stop { done: oneshot::Sender<()> },
}

enum Reply {
    Exit(i32),
    Stopping,
}

struct Writer {
    agent: Arc<Agent>,
    invites: Invites,
    /// Each team file's modified time and size after our own last write.
    stamps: HashMap<String, Option<(SystemTime, u64)>>,
    stopping: bool,
    /// After Stop: nothing is saved any more, because the lock is about to be released.
    frozen: bool,
    stop: watch::Sender<bool>,
    /// POTFRAME_TEST_HOLD_WRITER: pause before each command's change, so a test can queue a
    /// request behind it.
    hold: Option<Duration>,
}

impl Writer {
    async fn run(mut self, mut changes: mpsc::UnboundedReceiver<Change>) {
        while let Some(change) = changes.recv().await {
            self.apply(change).await;
        }
    }

    async fn apply(&mut self, change: Change) {
        match change {
            Change::Command {
                cmd,
                out,
                err,
                done,
            } => {
                if self.stopping || self.agent.stopping.load(Ordering::SeqCst) {
                    let _ = done.send(Reply::Stopping);
                    return;
                }
                self.pause().await;
                // The command gave up (Ctrl-C) before its turn: never applied.
                if done.is_closed() {
                    return;
                }
                self.command(cmd, out, err, done);
            }
            Change::Joined {
                team,
                name,
                mut out,
                mut err,
                done,
            } => {
                self.pause().await;
                let code = match self.joined(team) {
                    Ok(team) => {
                        commands::joined_lines(&team, &name, &mut out);
                        0
                    }
                    Err(e) => {
                        say!(err, "error: {e}");
                        1
                    }
                };
                finish(out, err, done, Reply::Exit(code));
                self.agent.in_flight.fetch_sub(1, Ordering::SeqCst);
                self.stop_if_no_team();
            }
            Change::Hello {
                remote,
                hello,
                done,
            } => {
                let _ = done.send(self.hello(remote, &hello));
                self.stop_if_no_team();
            }
            Change::Swapped {
                team,
                remote,
                lists,
                done,
            } => {
                self.swapped(&team, remote, &lists);
                let _ = done.send(());
                self.stop_if_no_team();
            }
            Change::IncomingJoin { remote, req, done } => {
                let answer = if self.stopping {
                    Err("this PC is stopping; try again in a moment".to_string())
                } else {
                    self.incoming_join(remote, req)
                };
                let _ = done.send(answer);
            }
            Change::Tick => {
                for f in self.agent.snapshot() {
                    let mut team = f.team.clone();
                    // A file that cannot be read yet is looked at again on the next tick.
                    if matches!(self.take_outside_write(&f.dir, &mut team), Ok(true))
                        && let Err(e) = self.commit(&f.dir, team)
                    {
                        warn(&format!("warning: {e}"));
                    }
                }
                self.stop_if_no_team();
            }
            Change::CheckStop => self.stop_if_no_team(),
            Change::Stop { done } => {
                self.stopping = true;
                self.frozen = true;
                let _ = done.send(());
            }
        }
    }

    async fn pause(&self) {
        if let Some(hold) = self.hold {
            tokio::time::sleep(hold).await;
        }
    }

    fn command(
        &mut self,
        cmd: Cmd,
        mut out: LineOut,
        mut err: LineOut,
        done: oneshot::Sender<Reply>,
    ) {
        let me = self.agent.me;
        let found = self.agent.snapshot();
        let result = match cmd {
            Cmd::Teams => {
                commands::teams(&found, &me, &mut out);
                Ok(())
            }
            Cmd::Members { team } => commands::members(&found, &me, team.as_deref(), &mut out),
            Cmd::Create { name, me: my_name } => {
                commands::create(&self.agent.root, &name, &my_name, &me).and_then(|(f, said)| {
                    self.commit(&f.dir, f.team)?;
                    say!(out, "{said}");
                    Ok(())
                })
            }
            Cmd::Remove { name, team } => commands::remove(&found, &me, &name, team.as_deref())
                .and_then(|(i, team, said)| {
                    self.commit(&found[i].dir, team)?;
                    say!(out, "{said}");
                    Ok(())
                }),
            Cmd::Invite { team } => self.invite(&found, team.as_deref(), &mut out, &mut err),
            Cmd::Leave { team } => {
                let left = commands::leave(&found, &me, team.as_deref())
                    .and_then(|(i, team)| self.commit(&found[i].dir, team));
                match left {
                    Ok(team) => {
                        say!(out, "{}", commands::left_line(&team));
                        self.agent.in_flight.fetch_add(1, Ordering::SeqCst);
                        // Telling the members is network work: it happens outside the writer,
                        // which hears back (CheckStop) once the command has its answer.
                        tokio::spawn(tell_members(self.agent.clone(), team, out, err, done));
                        return;
                    }
                    Err(e) => Err(e),
                }
            }
            _ => Err("the agent does not take this request".into()),
        };
        let code = match result {
            Ok(()) => 0,
            Err(e) => {
                say!(err, "error: {e}");
                1
            }
        };
        finish(out, err, done, Reply::Exit(code));
    }

    fn invite(
        &mut self,
        found: &[Found],
        want: Option<&str>,
        out: &mut LineOut,
        err: &mut LineOut,
    ) -> Result<(), String> {
        let i = pick_team(found, want)?;
        let team = &found[i].team;
        if !team.is_member(&self.agent.me) {
            return Err(
                "this PC is no longer in that team, so it cannot invite anyone to it".into(),
            );
        }
        let code = open_invite(&mut self.invites, team, &self.agent.endpoint);
        say!(err, "{INVITE_LINE}");
        say!(out, "{code}");
        Ok(())
    }

    /// Apply this PC's own join. The answer was checked before it was queued; here it is
    /// checked against the teams as they are now.
    fn joined(&mut self, mut team: Team) -> Result<Team, String> {
        let existing = self
            .agent
            .snapshot()
            .into_iter()
            .find(|f| f.team.id == team.id);
        let dir = match &existing {
            Some(f) if f.team.is_member(&self.agent.me) => {
                return Err(format!(
                    "this PC is already a member of team {}",
                    f.team.name
                ));
            }
            // What this PC knew of the team before it left or was removed still counts.
            Some(f) => {
                team.merge_removed(&f.team.removed);
                if !team.is_member(&self.agent.me) {
                    return Err("this PC left or was removed from this team later than the inviter added it back (their clock may be behind); ask another member for a new invite code".into());
                }
                f.dir.clone()
            }
            None => folder_for(&self.agent.root, &team.name, &team.id)?,
        };
        self.commit(&dir, team)
    }

    fn incoming_join(&mut self, remote: EndpointId, req: JoinRequest) -> Result<Team, String> {
        // Check identity first, so a wrong claim does not use up the invite.
        if req.addr.id != remote {
            return Err("the identity in the request does not match the connection".into());
        }
        let team_id = self.invites.check(&req.secret, now())?;
        let found = self.agent.snapshot();
        let f = found
            .iter()
            .find(|f| f.team.id == team_id && f.team.is_member(&self.agent.me))
            .ok_or("not a member of this team")?;
        let mut team = f.team.clone();
        // A valid invite always makes it a member as of now, even one this PC still counts in:
        // the joiner may have left or been removed since, and a fresh join time beats that.
        let new = !team.is_member(&remote);
        team.add_joined(req.name.clone(), req.addr, now());
        team = self.commit(&f.dir, team)?;
        if new {
            say!(std::io::stdout(), "joined: {}", req.name);
        }
        // Used up only now: a failed save leaves the code working.
        self.invites.use_up(&req.secret);
        let Lists { members, removed } = self.agent.lists(&team);
        Ok(Team {
            members,
            removed,
            ..team
        })
    }

    /// A member's hello: merge what it knows, answer with what we know.
    fn hello(
        &mut self,
        remote: EndpointId,
        hello: &Hello,
    ) -> (Result<Lists, String>, Option<String>) {
        let me = self.agent.me;
        let refuse = || (Err("not a member of this team".to_string()), None);
        let Some(f) = self
            .agent
            .snapshot()
            .into_iter()
            .find(|f| f.team.id == hello.team)
        else {
            return refuse();
        };
        if !f.team.is_member(&me) {
            return refuse();
        }
        if !f.team.is_member(&remote) {
            // A PC we removed gets told so (the removals, nothing else), so it can step out.
            // Anyone who was never a member gets a plain refusal.
            if f.team.members.iter().any(|m| m.id() == remote) {
                let lists = Lists {
                    members: vec![],
                    removed: f.team.removed.clone(),
                };
                return (Ok(lists), None);
            }
            return refuse();
        }
        let team = self.merge_from(&f, remote, &hello.members, &hello.removed);
        let member = team.is_member(&remote) && team.is_member(&me);
        (Ok(self.agent.lists(&team)), member.then(|| team.id.clone()))
    }

    fn swapped(&mut self, team_id: &str, remote: EndpointId, lists: &Lists) {
        let Some(f) = self
            .agent
            .snapshot()
            .into_iter()
            .find(|f| f.team.id == team_id)
        else {
            return;
        };
        // Only a current member of our team may tell us anything, including that we were removed.
        if f.team.is_member(&remote) {
            self.merge_from(&f, remote, &lists.members, &lists.removed);
        }
    }

    /// Merge what a member sent. A save that fails drops the change; it comes again with the
    /// next swap. Returns the team as it now is.
    fn merge_from(
        &mut self,
        f: &Found,
        remote: EndpointId,
        members: &[Member],
        removed: &[Removed],
    ) -> Team {
        let mut team = f.team.clone();
        // Removals first, so a PC removed here is not counted when the lists merge.
        if !(team.merge_removed(removed) | team.merge(&remote, members)) {
            return team;
        }
        match self.commit(&f.dir, team) {
            Ok(team) => {
                say!(
                    std::io::stdout(),
                    "learned: {} members now",
                    team.members.len()
                );
                team
            }
            Err(e) => {
                warn(&format!("warning: {e}"));
                f.team.clone()
            }
        }
    }

    /// Save a changed copy of a team, and only then put it in memory and wake its links, so
    /// memory and disk never disagree. A write by an older program since our last save is
    /// merged in first.
    fn commit(&mut self, dir: &Path, mut team: Team) -> Result<Team, String> {
        if self.frozen {
            return Err("this PC is stopping; nothing was saved".into());
        }
        let me = self.agent.me;
        self.take_outside_write(dir, &mut team)?;
        let stamp = save_team_stamped(dir, &team)?;
        self.stamps.insert(team.id.clone(), stamp);
        let was_in = {
            let mut teams = self.agent.teams.write().unwrap();
            let found = Found {
                dir: dir.to_path_buf(),
                team: team.clone(),
            };
            match teams.iter().position(|f| f.team.id == team.id) {
                Some(i) => Some(std::mem::replace(&mut teams[i], found).team.is_member(&me)),
                None => {
                    teams.push(found);
                    teams.sort_by(|a, b| a.dir.cmp(&b.dir));
                    None
                }
            }
        };
        if was_in == Some(true) && !team.is_member(&me) {
            warn(&commands::removed_notice(&team, &me));
            self.invites.close(&team.id);
        }
        self.agent.wake(&team.id);
        Ok(team)
    }

    /// Merge a team file that another program changed since our last save into `team`.
    /// True if `team` changed; its new stamp is then recorded by `commit` once the merge is
    /// saved. A file that cannot be read (an older program halfway through writing it) is an
    /// error, so the change is tried again rather than saved over it.
    fn take_outside_write(&mut self, dir: &Path, team: &mut Team) -> Result<bool, String> {
        let now = file_stamp(dir);
        // A new team has no stamp yet, and no file anyone else could have written.
        match self.stamps.get(&team.id) {
            None => return Ok(false),
            Some(ours) if *ours == now => return Ok(false),
            Some(_) => {}
        }
        let saved = match load_team(dir)? {
            Some(saved) => saved,
            None => return Ok(false),
        };
        let changed = merge_saved(team, &saved);
        if changed {
            warn(&format!(
                "warning: an older potframe-team changed the team file of {}; its changes were merged. Update every copy of potframe-team.",
                team.name
            ));
        } else {
            self.stamps.insert(team.id.clone(), now);
        }
        Ok(changed)
    }

    fn stop_if_no_team(&mut self) {
        if self.stopping || self.agent.in_flight.load(Ordering::SeqCst) > 0 {
            return;
        }
        let me = self.agent.me;
        if !self.agent.snapshot().iter().any(|f| f.team.is_member(&me)) {
            self.stopping = true;
            self.agent.stopping.store(true, Ordering::SeqCst);
            let _ = self.stop.send(true);
        }
    }
}

/// Send the last lines, then the reply. The output goes first: dropping the writers flushes them.
fn finish(out: LineOut, err: LineOut, done: oneshot::Sender<Reply>, reply: Reply) {
    drop(out);
    drop(err);
    let _ = done.send(reply);
}

fn open_invite(invites: &mut Invites, team: &Team, endpoint: &Endpoint) -> String {
    let secret = random_hex(16);
    let expires = now() + INVITE_SECS;
    invites.open(
        &team.id,
        Pending {
            secret: secret.clone(),
            expires,
        },
    );
    Invite {
        team: team.id.clone(),
        secret,
        expires,
        addr: endpoint.addr(),
    }
    .encode()
}

/// The network half of a leave: one last list swap with every member, then the answer, then
/// the writer may stop the agent if that was the last team.
async fn tell_members(
    agent: Arc<Agent>,
    team: Team,
    mut out: LineOut,
    err: LineOut,
    done: oneshot::Sender<Reply>,
) {
    let (addrs, _) = commands::leave_message(&team, &agent.me);
    let (told, tried) = net::tell_all(&agent.endpoint, addrs, agent.hello(&team)).await;
    say!(out, "{}", commands::told_line(told, tried));
    finish(out, err, done, Reply::Exit(0));
    agent.in_flight.fetch_sub(1, Ordering::SeqCst);
    let _ = agent.writer.send(Change::CheckStop);
}

// ---- output of a request, line by line ----

/// Where a request's output goes: each finished line becomes one answer line to its command.
struct LineOut {
    tx: mpsc::UnboundedSender<Answer>,
    err: bool,
    buf: Vec<u8>,
}

impl LineOut {
    fn pair(tx: mpsc::UnboundedSender<Answer>) -> (LineOut, LineOut) {
        let one = |err| LineOut {
            tx: tx.clone(),
            err,
            buf: vec![],
        };
        (one(false), one(true))
    }
}

impl Write for LineOut {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        while let Some(end) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line[..end]).into_owned();
            let _ = self.tx.send(if self.err {
                Answer::Err(text)
            } else {
                Answer::Out(text)
            });
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for LineOut {
    fn drop(&mut self) {
        if !self.buf.is_empty() {
            let _ = self.write(b"\n");
        }
    }
}

// ---- the local channel ----

/// This start's secrets, also kept in `agent.json` (see wire.rs).
#[derive(Debug)]
struct Tokens {
    agent: String,
    client: String,
}

/// Answer one command: our token first, then its request, then its output.
async fn handle<S>(agent: Arc<Agent>, tokens: Arc<Tokens>, stream: S, _alive: mpsc::Sender<()>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (r, mut w) = tokio::io::split(stream);
    let mut r = BufReader::new(r);
    let first = serde_json::to_string(&TokenLine {
        token: tokens.agent.clone(),
    })
    .expect("a token always serializes");
    if w.write_all(format!("{first}\n").as_bytes()).await.is_err() {
        return;
    }
    let Ok(Ok(Some(line))) = tokio::time::timeout(REQUEST_TIME, wire::read_line(&mut r)).await
    else {
        return;
    };
    let Ok(req) = serde_json::from_str::<Request>(&line) else {
        let _ = send_all(
            &mut w,
            &[
                Answer::Err("error: a malformed request".into()),
                Answer::Exit(1),
            ],
        )
        .await;
        return;
    };
    // Only a process that can read the private folder knows the client token.
    if !wire::same_token(&req.token, &tokens.client) {
        return;
    }
    let refuse = |why: String| [Answer::Err(format!("error: {why}")), Answer::Exit(1)];
    if let Err(e) = wire::check_range(req.protocol, &req.version) {
        let _ = send_all(&mut w, &refuse(e)).await;
        return;
    }
    let cmd = match crate::from_wire(&req.command, &req.args) {
        Ok(cmd) => cmd,
        Err(e) => {
            let _ = send_all(&mut w, &refuse(e)).await;
            return;
        }
    };
    if agent.stopping.load(Ordering::SeqCst) {
        let _ = send_all(&mut w, &[Answer::Stopping]).await;
        return;
    }
    let (tx, lines) = mpsc::unbounded_channel();
    let (out, err) = LineOut::pair(tx);
    let (done, reply) = oneshot::channel();
    let watch_client = match cmd {
        Cmd::Ping => {
            // One `out` line of JSON, so another client can read it without parsing words.
            let pong = serde_json::json!({
                "pid": std::process::id(),
                "protocol": [wire::MIN_PROTOCOL, wire::PROTOCOL],
                "version": wire::VERSION,
            })
            .to_string();
            let _ = send_all(&mut w, &[Answer::Out(pong), Answer::Exit(0)]).await;
            return;
        }
        Cmd::Run => {
            let why = format!("an agent is already running for {}", agent.root.display());
            let _ = send_all(&mut w, &refuse(why)).await;
            return;
        }
        // Once the join is sent it finishes even if the command goes away: the inviter
        // already counts this PC in.
        Cmd::Join { me, code } => {
            // Counted first, then the stop checked: the agent never stops between the two.
            agent.in_flight.fetch_add(1, Ordering::SeqCst);
            if agent.stopping.load(Ordering::SeqCst) {
                agent.in_flight.fetch_sub(1, Ordering::SeqCst);
                let _ = send_all(&mut w, &[Answer::Stopping]).await;
                return;
            }
            tokio::spawn(join(agent, me, code, out, err, done));
            false
        }
        Cmd::Invite { .. } => {
            tokio::spawn(async move {
                let mut err = err;
                if let Some(note) = net::wait_online(&agent.endpoint).await {
                    say!(err, "{note}");
                }
                let _ = agent.writer.send(Change::Command {
                    cmd,
                    out,
                    err,
                    done,
                });
            });
            true
        }
        cmd => {
            let _ = agent.writer.send(Change::Command {
                cmd,
                out,
                err,
                done,
            });
            true
        }
    };
    pump(r, w, lines, reply, watch_client).await;
}

/// Pass a request's output to its command as it comes, with a `busy` line every 10 seconds,
/// until the reply. A command that hangs up while its request waits its turn drops `reply`,
/// so the writer skips the request.
async fn pump<R, W>(
    mut r: R,
    mut w: W,
    mut lines: mpsc::UnboundedReceiver<Answer>,
    mut reply: oneshot::Receiver<Reply>,
    watch_client: bool,
) where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let start = tokio::time::Instant::now() + BUSY_EVERY;
    let mut busy = tokio::time::interval_at(start, BUSY_EVERY);
    let mut scratch = [0u8; 256];
    loop {
        tokio::select! {
            Some(line) = lines.recv() => {
                if send_all(&mut w, &[line]).await.is_err() {
                    return;
                }
            }
            got = &mut reply => {
                let mut last = vec![];
                while let Ok(line) = lines.try_recv() {
                    last.push(line);
                }
                last.extend(match got {
                    Ok(Reply::Exit(code)) => vec![Answer::Exit(code)],
                    Ok(Reply::Stopping) => vec![Answer::Stopping],
                    Err(_) => vec![Answer::Err("error: the agent dropped this request".into()), Answer::Exit(1)],
                });
                let _ = send_all(&mut w, &last).await;
                return;
            }
            _ = busy.tick() => {
                if send_all(&mut w, &[Answer::Busy]).await.is_err() {
                    return;
                }
            }
            n = r.read(&mut scratch), if watch_client => {
                if matches!(n, Ok(0) | Err(_)) {
                    return;
                }
            }
        }
    }
}

async fn send_all<W: AsyncWrite + Unpin>(w: &mut W, answers: &[Answer]) -> std::io::Result<()> {
    for a in answers {
        w.write_all(a.to_line().as_bytes()).await?;
    }
    w.flush().await
}

/// This PC's join, made with the agent's own endpoint (one identity on the network). The dial
/// happens here, outside the writer; the writer only saves the answer.
async fn join(
    agent: Arc<Agent>,
    my_name: String,
    code: String,
    out: LineOut,
    mut err: LineOut,
    done: oneshot::Sender<Reply>,
) {
    let asked = async {
        let invite = Invite::decode(&code).map_err(Some)?;
        commands::join_check(&agent.snapshot(), &invite, &agent.me).map_err(Some)?;
        if let Some(note) = net::wait_online(&agent.endpoint).await {
            say!(err, "{note}");
        }
        // Nothing sent yet: a stop now hands the join back to the command, which does it on
        // the files. Once sent, the inviter counts this PC in, so it is saved before the stop.
        if agent.stopping.load(Ordering::SeqCst) {
            return Err(None);
        }
        let request = JoinRequest {
            secret: invite.secret,
            name: my_name.clone(),
            addr: agent.endpoint.addr(),
        };
        let team: Team = net::ask_to_join(&agent.endpoint, invite.addr.clone(), &request)
            .await
            .map_err(|e| Some(e.to_string()))?;
        // Nothing is saved unless the answer is the team the code was for, with us in it.
        check_joined(&team, &invite.team, &invite.addr.id, &agent.me).map_err(Some)?;
        Ok::<_, Option<String>>(team)
    }
    .await;
    match asked {
        Ok(team) => {
            let _ = agent.writer.send(Change::Joined {
                team,
                name: my_name,
                out,
                err,
                done,
            });
        }
        Err(None) => {
            finish(out, err, done, Reply::Stopping);
            agent.in_flight.fetch_sub(1, Ordering::SeqCst);
            let _ = agent.writer.send(Change::CheckStop);
        }
        Err(Some(e)) => {
            say!(err, "error: {e}");
            finish(out, err, done, Reply::Exit(1));
            agent.in_flight.fetch_sub(1, Ordering::SeqCst);
            let _ = agent.writer.send(Change::CheckStop);
        }
    }
}

/// Start listening for commands. Returns the address for `agent.json` and the task.
#[cfg(unix)]
fn listen(
    agent: Arc<Agent>,
    tokens: Arc<Tokens>,
    alive: mpsc::Sender<()>,
) -> Result<(String, tokio::task::JoinHandle<()>), Boxed> {
    let path = socket_path(&agent.root)?;
    let listener = tokio::net::UnixListener::bind(&path)
        .map_err(|e| format!("cannot open the agent's socket {}: {e}", path.display()))?;
    let me = potframe_team::folder::my_uid();
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            // The folder is 0700, so others cannot reach the socket; root can, and is refused here.
            if !same_user(stream.peer_cred().ok().map(|c| c.uid()), me) {
                continue;
            }
            tokio::spawn(handle(agent.clone(), tokens.clone(), stream, alive.clone()));
        }
    });
    Ok((path.to_string_lossy().into_owned(), task))
}

/// A client may use the socket only when the system says it runs as this agent's user.
#[cfg(unix)]
fn same_user(peer: Option<u32>, me: u32) -> bool {
    peer == Some(me)
}

/// Unix socket paths are limited to about 100 bytes.
/// shortcut: no second socket location (like $XDG_RUNTIME_DIR); add one if real data folders hit the limit.
#[cfg(unix)]
pub fn socket_path(root: &Path) -> Result<PathBuf, String> {
    let path = root.join(wire::SOCKET_FILE);
    let len = path.as_os_str().len();
    if len > 100 {
        return Err(format!(
            "the agent's socket {} would be {len} bytes long, and Unix allows about 100; set POTFRAME_HOME to a shorter folder",
            path.display()
        ));
    }
    Ok(path)
}

/// A named pipe with a new random name each start, open only to this account's SID, refusing
/// remote clients. The next instance is always made before the current one goes to a client,
/// so the name is never free for anyone else to take.
#[cfg(windows)]
fn listen(
    agent: Arc<Agent>,
    tokens: Arc<Tokens>,
    alive: mpsc::Sender<()>,
) -> Result<(String, tokio::task::JoinHandle<()>), Boxed> {
    let name = format!(r"\\.\pipe\potframe-{}", random_hex(8));
    let mut security = potframe_team::win::PipeSecurity::new()?;
    // A pipe that already exists under this name is an error, never shared.
    let mut server = pipe_instance(&name, true, &mut security)
        .map_err(|e| format!("cannot open the agent's pipe {name}: {e}"))?;
    let address = name.clone();
    let task = tokio::spawn(async move {
        loop {
            let connected = server.connect().await;
            let next = loop {
                match pipe_instance(&name, false, &mut security) {
                    Ok(next) => break next,
                    Err(e) => {
                        warn(&format!(
                            "warning: cannot open another instance of the agent's pipe: {e}"
                        ));
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
            };
            let client = std::mem::replace(&mut server, next);
            if connected.is_ok() {
                tokio::spawn(handle(agent.clone(), tokens.clone(), client, alive.clone()));
            }
        }
    });
    Ok((address, task))
}

#[cfg(windows)]
fn pipe_instance(
    name: &str,
    first: bool,
    security: &mut potframe_team::win::PipeSecurity,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    // SAFETY: the security attributes live in `security` for the whole call; the system copies them.
    unsafe {
        tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, security.as_ptr())
    }
}

// ---- links to teammates ----

#[derive(Clone, Debug)]
struct JoinHandler(Arc<Agent>);

impl ProtocolHandler for JoinHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let agent = self.0.clone();
        net::serve(conn, |remote, bytes| async move {
            let req: JoinRequest = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let (done, answer) = oneshot::channel();
            let change = Change::IncomingJoin { remote, req, done };
            agent
                .writer
                .send(change)
                .map_err(|_| "this PC is stopping")?;
            let team = answer.await.map_err(|_| "this PC is stopping")??;
            net::ok_json(team)
        })
        .await
    }
}

// A member dialled us and keeps the connection open; every request on it is a member-list swap
// for the team named in it. While it lives, that member counts as online in that team too.
#[derive(Clone, Debug)]
struct HelloHandler(Arc<Agent>);

impl ProtocolHandler for HelloHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let agent = &self.0;
        let remote = conn.remote_id();
        let mut announced: Option<String> = None;
        let mut refusal: Option<SendStream> = None;
        loop {
            // Ends when the connection ends, or when no request arrives in time.
            let next = async {
                let (send, mut recv) = conn.accept_bi().await.ok()?;
                let bytes = recv.read_to_end(net::MAX_MSG).await.ok()?;
                Some((send, bytes))
            };
            let Ok(Some((mut send, bytes))) = tokio::time::timeout(net::REQUEST_GAP, next).await
            else {
                break;
            };
            let (answer, member_of) = match serde_json::from_slice::<Hello>(&bytes) {
                Ok(hello) => {
                    let (done, got) = oneshot::channel();
                    let _ = agent.writer.send(Change::Hello {
                        remote,
                        hello,
                        done,
                    });
                    got.await
                        .unwrap_or_else(|_| (Err("this PC is stopping".into()), None))
                }
                Err(e) => (Err(e.to_string()), None),
            };
            let reply = answer.and_then(net::ok_json).unwrap_or_else(net::err_json);
            if !net::send_reply(&mut send, &reply).await {
                break;
            }
            let Some(team) = member_of else {
                refusal = Some(send);
                break;
            };
            if announced.is_none() {
                let _ = agent.events.send((team.clone(), remote, true));
                announced = Some(team);
            }
        }
        if let Some(team) = announced {
            let _ = agent.events.send((team, remote, false));
        }
        net::close_after_reply(&conn, refusal.as_ref()).await;
        Ok(())
    }
}

/// Stay connected to one member of one team: connect, swap lists every SYNC and whenever the
/// team changes, and when the connection ends, wait a moment and connect again. Ends when this
/// PC is out of the team; joining it again starts a fresh link.
async fn keep_link(agent: Arc<Agent>, team_id: String, id: EndpointId) {
    let mut wake = agent.wakes_of(&team_id);
    // Said once for the life of this link, not on every retry.
    let mut told_disagree = false;
    loop {
        let mut wait = net::RETRY;
        let Some(team) = agent.team(&team_id).filter(|t| t.is_member(&agent.me)) else {
            break;
        };
        // Use the latest known address each time; a list swap may have updated it.
        // A removed member is not dialled; if it is let back in, it is dialled again.
        let addr = team.is_member(&id).then(|| team.addr_of(&id)).flatten();
        if let Some(addr) = addr {
            let connecting = tokio::time::timeout(
                net::CONNECT_TIMEOUT,
                agent.endpoint.connect(addr, HELLO_ALPN),
            );
            if let Ok(Ok(conn)) = connecting.await {
                let mut announced = false;
                let mut last_swap: Option<Instant> = None;
                let mut woken = false;
                // Ends on a failed swap, a closed connection or when the member is removed.
                loop {
                    let gone = agent
                        .team(&team_id)
                        .is_none_or(|t| !t.is_member(&id) || !t.is_member(&agent.me));
                    if gone {
                        // Last words: our removals go with this swap, which is how the removed PC hears of it.
                        let _ = tokio::time::timeout(
                            net::SWAP_TIMEOUT,
                            swap_lists(&agent, &conn, &team_id),
                        )
                        .await;
                        conn.close(0u32.into(), b"removed");
                        break;
                    }
                    if woken || last_swap.is_none_or(|t| t.elapsed() >= net::sync_every()) {
                        woken = false;
                        match tokio::time::timeout(
                            net::SWAP_TIMEOUT,
                            swap_lists(&agent, &conn, &team_id),
                        )
                        .await
                        {
                            Ok(Ok(true)) => {}
                            // Answered as a removed PC: no link. If we still count ourselves in,
                            // the two PCs disagree; say so once instead of showing them online.
                            Ok(Ok(false)) => {
                                let note = agent
                                    .team(&team_id)
                                    .filter(|t| t.is_member(&agent.me) && !told_disagree)
                                    .map(|t| disagree_notice(&t, &id));
                                if let Some(note) = note {
                                    told_disagree = true;
                                    warn(&note);
                                }
                                wait = net::DISAGREE_RETRY;
                                break;
                            }
                            // An error, or no answer in time: the connection is not usable.
                            _ => break,
                        }
                        last_swap = Some(Instant::now());
                        if !announced {
                            announced = true;
                            let _ = agent.events.send((team_id.clone(), id, true));
                        }
                    }
                    tokio::select! {
                        _ = conn.closed() => break,
                        _ = tokio::time::sleep(net::RETRY) => {}
                        _ = wake.changed() => woken = true,
                    }
                }
                conn.close(0u32.into(), b"bye");
                if announced {
                    let _ = agent.events.send((team_id.clone(), id, false));
                }
            }
        }
        // A change to the team (this PC back in, the member let back in) is a reason to look now.
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = wake.changed() => {}
        }
    }
    agent.dialing.lock().unwrap().remove(&(team_id, id));
}

fn disagree_notice(team: &Team, other: &EndpointId) -> String {
    let name = team.name_of(other);
    format!(
        "{name} does not count this PC as a member of team {}, so this link stays down. \
         If `potframe-team members` on {name} shows this PC as removed, a fresh invite code from any member brings it back.",
        team.name
    )
}

/// Send what we know, merge what they know. Ok(false) means they answered as to a removed
/// PC: a member always gets the full list (itself in it), a removed PC only the removals.
async fn swap_lists(agent: &Arc<Agent>, conn: &Connection, team_id: &str) -> Result<bool, Boxed> {
    let team = agent
        .team(team_id)
        .ok_or("this PC no longer has that team")?;
    let lists: Lists = net::exchange(conn, &agent.hello(&team)).await?;
    let as_member = !lists.members.is_empty();
    let (done, merged) = oneshot::channel();
    let change = Change::Swapped {
        team: team_id.to_string(),
        remote: conn.remote_id(),
        lists,
        done,
    };
    if agent.writer.send(change).is_ok() {
        let _ = merged.await;
    }
    Ok(as_member)
}

// ---- start and stop ----

/// The stop requests the agent obeys: Ctrl-C everywhere; SIGTERM and SIGHUP on Linux;
/// Ctrl-Break, closing the window, logoff and shutdown on Windows (the last three best effort:
/// Windows gives a closing window about 5 seconds and may not tell a console program at all).
struct Signals {
    #[cfg(unix)]
    unix: [tokio::signal::unix::Signal; 3],
    #[cfg(windows)]
    c: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    brk: tokio::signal::windows::CtrlBreak,
    #[cfg(windows)]
    close: tokio::signal::windows::CtrlClose,
    #[cfg(windows)]
    logoff: tokio::signal::windows::CtrlLogoff,
    #[cfg(windows)]
    shutdown: tokio::signal::windows::CtrlShutdown,
}

impl Signals {
    fn new() -> std::io::Result<Signals> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Signals {
                unix: [
                    signal(SignalKind::interrupt())?,
                    signal(SignalKind::terminate())?,
                    signal(SignalKind::hangup())?,
                ],
            })
        }
        #[cfg(windows)]
        {
            use tokio::signal::windows::*;
            Ok(Signals {
                c: ctrl_c()?,
                brk: ctrl_break()?,
                close: ctrl_close()?,
                logoff: ctrl_logoff()?,
                shutdown: ctrl_shutdown()?,
            })
        }
    }

    async fn recv(&mut self) {
        #[cfg(unix)]
        {
            let [a, b, c] = &mut self.unix;
            tokio::select! {
                _ = a.recv() => {}
                _ = b.recv() => {}
                _ = c.recv() => {}
            }
        }
        #[cfg(windows)]
        tokio::select! {
            _ = self.c.recv() => {}
            _ = self.brk.recv() => {}
            _ = self.close.recv() => {}
            _ = self.logoff.recv() => {}
            _ = self.shutdown.recv() => {}
        }
    }
}

/// `run`: this program becomes the agent. `lock` is already held and the folder made private.
/// `invite`: `run --invite`, with the team chosen by `--team`.
pub async fn run(root: &Path, lock: Lock, invite: Option<Option<String>>) -> Result<(), Boxed> {
    let key = load_or_create_key(root)?;
    let me = key.public();
    let found = list_teams(root)?;
    if found.is_empty() {
        return Err("this PC is not in a team yet".into());
    }
    // The invite is for one team, which must still have this PC in it.
    let invite_idx = match &invite {
        Some(want) => Some(pick_team(&found, want.as_deref())?),
        None => None,
    };
    for f in found.iter().filter(|f| !f.team.is_member(&me)) {
        warn(&commands::removed_notice(&f.team, &me));
    }
    if found.iter().all(|f| !f.team.is_member(&me)) {
        return Err("no team to run: this PC is out of all of them".into());
    }
    if invite_idx.is_some_and(|i| !found[i].team.is_member(&me)) {
        return Err("this PC is no longer in that team, so it cannot invite anyone to it".into());
    }
    #[cfg(unix)]
    socket_path(root)?;
    let endpoint = net::bind_agent(key).await?;
    let (writer, changes) = mpsc::unbounded_channel();
    let (events, mut event_rx) = mpsc::unbounded_channel::<Event>();
    let stamps = found
        .iter()
        .map(|f| (f.team.id.clone(), file_stamp(&f.dir)))
        .collect();
    let agent = Arc::new(Agent {
        me,
        root: root.to_path_buf(),
        endpoint: endpoint.clone(),
        teams: RwLock::new(found.clone()),
        wakes: Mutex::new(HashMap::new()),
        dialing: Mutex::new(HashSet::new()),
        writer,
        events,
        in_flight: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
    });
    let mut invites = Invites::default();
    let code = match invite_idx {
        Some(i) => {
            if let Some(note) = net::wait_online(&endpoint).await {
                warn(note);
            }
            Some(open_invite(&mut invites, &found[i].team, &endpoint))
        }
        None => None,
    };
    let (stop, mut stopped) = watch::channel(false);
    let hold = test_setting("POTFRAME_TEST_HOLD_WRITER")
        .and_then(|s| s.parse::<f64>().ok())
        .map(Duration::from_secs_f64);
    tokio::spawn(
        Writer {
            agent: agent.clone(),
            invites,
            stamps,
            stopping: false,
            frozen: false,
            stop,
            hold,
        }
        .run(changes),
    );

    let tokens = Arc::new(Tokens {
        agent: random_hex(16),
        client: random_hex(16),
    });
    let (alive, mut all_done) = mpsc::channel::<()>(1);
    let (address, listener) = listen(agent.clone(), tokens.clone(), alive.clone())?;
    let file = AgentFile {
        address,
        agent_token: tokens.agent.clone(),
        client_token: tokens.client.clone(),
        pid: std::process::id(),
        protocol: [wire::MIN_PROTOCOL, wire::PROTOCOL],
        version: wire::VERSION.into(),
    };
    let agent_file = root.join(wire::AGENT_FILE);
    let json = serde_json::to_vec(&file).expect("agent.json always serializes");
    write_atomic(&agent_file, &json)
        .map_err(|e| format!("cannot write {}: {e}", agent_file.display()))?;

    let router = Router::builder(endpoint.clone())
        .accept(JOIN_ALPN, JoinHandler(agent.clone()))
        .accept(HELLO_ALPN, HelloHandler(agent.clone()))
        .spawn();
    if let Some(code) = code {
        warn(INVITE_LINE);
        say!(std::io::stdout(), "{code}");
    }
    warn("Running. Ctrl-C to stop.");

    let mut signals = Signals::new()?;
    let mut lost: Option<Boxed> = None;
    // Connections alive per member and team, ours to them and theirs to us. Online means at least one:
    // if only one direction can get through (a firewall), the member still shows as online.
    let mut links: HashMap<(String, EndpointId), u32> = HashMap::new();
    let mut tick = tokio::time::interval(net::RETRY);
    loop {
        tokio::select! {
            _ = signals.recv() => break,
            _ = stopped.changed() => break,
            _ = tick.tick() => {
                // Linux: someone deleted agent.lock. Another program may already hold a new one and
                // be writing, so the safe way out is to stop, leaving its files alone.
                if !lock.still_at_path() {
                    lost = Some("agent.lock was deleted or replaced, so another program may be writing here; stopping. Start run again.".into());
                    break;
                }
                let _ = agent.writer.send(Change::Tick);
                // Everyone dials everyone, so a pair has two connections; either one keeps the other online.
                for f in agent.snapshot().iter().filter(|f| f.team.is_member(&me)) {
                    for m in f.team.members.iter().filter(|m| m.id() != me) {
                        let key = (f.team.id.clone(), m.id());
                        if agent.dialing.lock().unwrap().insert(key) {
                            tokio::spawn(keep_link(agent.clone(), f.team.id.clone(), m.id()));
                        }
                    }
                }
            }
            Some((team_id, id, is_online)) = event_rx.recv() => {
                let count = links.entry((team_id.clone(), id)).or_insert(0);
                if is_online {
                    *count += 1;
                } else {
                    *count = count.saturating_sub(1);
                }
                // Print only when the count goes between 0 and 1.
                if (is_online && *count == 1) || (!is_online && *count == 0) {
                    let line = {
                        let teams = agent.teams.read().unwrap();
                        teams.iter().find(|f| f.team.id == team_id).map(|f| {
                            let label = if teams.len() > 1 { format!(" ({})", f.team.name) } else { String::new() };
                            format!("{}: {}{label}", if is_online { "online" } else { "offline" }, f.team.name_of(&id))
                        })
                    };
                    if let Some(line) = line {
                        say!(std::io::stdout(), "{line}");
                    }
                }
            }
        }
    }

    // Stop taking requests, let the ones in flight answer, wait until the writer has saved its
    // last change, close every link so teammates see this PC go offline at once, then clean up.
    // The lock goes last (and with the process at worst).
    agent.stopping.store(true, Ordering::SeqCst);
    // A join or leave already on the network gets a moment to be saved and told before the
    // writer freezes (no new one starts now).
    let settle = Instant::now() + STOP_TIME / 2;
    while agent.in_flight.load(Ordering::SeqCst) > 0 && Instant::now() < settle {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (done, writer_idle) = oneshot::channel();
    let _ = agent.writer.send(Change::Stop { done });
    // agent.json goes before the channel closes, so no command reads a pipe name that another
    // program could take in between. After a lost lock these files may be another program's now.
    if lost.is_none() {
        let _ = std::fs::remove_file(&agent_file);
    }
    listener.abort();
    let _ = listener.await;
    drop(alive);
    let _ = tokio::time::timeout(STOP_TIME, async {
        let _ = tokio::time::timeout(STOP_TIME / 2, all_done.recv()).await;
        let _ = writer_idle.await;
        let _ = router.shutdown().await;
    })
    .await;
    #[cfg(unix)]
    if lost.is_none() {
        let _ = std::fs::remove_file(root.join(wire::SOCKET_FILE));
    }
    drop(lock);
    lost.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn only_a_client_of_the_same_user_is_let_in() {
        assert!(super::same_user(Some(1000), 1000));
        assert!(!super::same_user(Some(0), 1000), "root is refused too");
        assert!(!super::same_user(None, 1000), "no credentials, no entry");
    }

    #[cfg(unix)]
    #[test]
    fn a_socket_path_too_long_for_unix_is_refused_with_a_way_out() {
        let short = std::path::Path::new("/home/winst/.local/share/potframe");
        assert!(super::socket_path(short).is_ok());
        let long = std::path::PathBuf::from(format!("/{}", "x".repeat(95)));
        let err = super::socket_path(&long).unwrap_err();
        assert!(
            err.contains("about 100") && err.contains("POTFRAME_HOME"),
            "{err}"
        );
    }
}
