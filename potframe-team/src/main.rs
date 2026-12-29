//! potframe-team: create a team, invite PCs with a code, see who is online.
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md (and the
//! later changes to team-membership: add-team-removal, add-multi-team, fix-team-links)

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, QuicTransportConfig, SendStream, VarInt, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use potframe_team::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

// Each protocol has a name (ALPN). Iroh uses it to hand an incoming connection
// to the right handler, a bit like a URL path on a web server.
const JOIN_ALPN: &[u8] = b"potframe/join/0";
const HELLO_ALPN: &[u8] = b"potframe/hello/0";
const MAX_MSG: usize = 64 * 1024;
// A member counts as online while its connection is alive. QUIC sends a tiny keep-alive
// every 4 s; if nothing at all arrives for 12 s the connection is dropped and the member
// is offline. 12 s rides out a short Wi-Fi blip. Only the PotFrame process can answer
// the keep-alives, so a live connection means the program is running, not just the PC.
const KEEP_ALIVE: Duration = Duration::from_secs(4);
const IDLE_TIMEOUT: Duration = Duration::from_secs(12);
// While connected, swap member lists this often, so new members spread.
const SYNC: Duration = Duration::from_secs(5);
// Wait this long before trying again after a connection ends or fails.
const RETRY: Duration = Duration::from_secs(1);
// ...but this long after the other PC answered that it does not count us in: that lasts until
// the member lists agree, which can take days, and needs no redial every second.
const DISAGREE_RETRY: Duration = Duration::from_secs(30);
// A dead address can hang instead of failing, so give up quickly and try the latest address.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long we wait for a relay before handing out our address (invite code, join request).
/// Iroh's first network check alone can take 5 s, then the relay handshake follows.
const ONLINE_WAIT: Duration = Duration::from_secs(8);
// A list swap that gets no answer in this time is treated as a dead connection. QUIC keep-alives
// can keep a connection up while the other side no longer reads, so this is the only way out.
const SWAP_TIMEOUT: Duration = Duration::from_secs(5);
// An incoming connection must send its next request within this time, or it is closed.
// Members swap every SYNC (at most ~11 s apart counting travel), so a live member never gets close.
const REQUEST_GAP: Duration = Duration::from_secs(15);
// Writing an answer, and after a last answer (a refusal, or a join reply) both waiting for the
// other side to receive it and then for it to hang up, each get this long.
const REPLY_GRACE: Duration = Duration::from_secs(5);

// The messages. serde turns these structs into JSON and back.
#[derive(Serialize, Deserialize)]
struct JoinRequest {
    secret: String,
    name: String,
    addr: EndpointAddr,
}

#[derive(Clone, Serialize, Deserialize)]
struct Hello {
    team: String,
    members: Vec<Member>,
    #[serde(default)]
    removed: Vec<Removed>,
}

/// What a member answers to a hello: what it knows.
#[derive(Serialize, Deserialize)]
struct Lists {
    members: Vec<Member>,
    #[serde(default)]
    removed: Vec<Removed>,
}

type Boxed = Box<dyn Error + Send + Sync>;

/// A wrong or missing argument: exit code 2 and a message that names the command.
#[derive(Debug)]
struct Usage(String);
impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl Error for Usage {}

fn usage<T>(why: &str, line: &str) -> Result<T, Boxed> {
    Err(Box::new(Usage(format!("{why}: potframe-team {line}"))))
}

const ALL_USAGE: &str = "usage: potframe-team create <team-name> <your-name>\n       \
    potframe-team join <your-name>   (then paste the invite code)\n       \
    potframe-team teams\n       \
    potframe-team members [--team <name>]\n       \
    potframe-team remove <name> [--team <name>]\n       \
    potframe-team leave [--team <name>]\n       \
    potframe-team run [--invite [--team <name>]]";

/// Pull `--team <name>` out of the arguments, wherever it is.
fn take_team<'a>(args: &[&'a str]) -> Result<(Vec<&'a str>, Option<&'a str>), Boxed> {
    let (mut rest, mut team) = (vec![], None);
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        if a == "--team" {
            match it.next() {
                Some(&name) if team.is_none() => team = Some(name),
                _ => return usage("--team needs one team name", "<command> --team <name>"),
            }
        } else {
            rest.push(a);
        }
    }
    Ok((rest, team))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match prepare(args.first().copied()) {
        Ok(root) => dispatch(&root, &args).await,
        Err(e) => Err(e.into()),
    };
    if let Err(e) = result {
        if let Some(u) = e.downcast_ref::<Usage>() {
            eprintln!("{u}");
            process::exit(2);
        }
        eprintln!("error: {e}");
        process::exit(1);
    }
}

/// Find the data folder and get it ready before any command reads or writes in it: this user's,
/// private, warned about when it is not on this PC's own disk, and on Windows moved once out of
/// the roaming folder.
fn prepare(cmd: Option<&str>) -> Result<PathBuf, String> {
    let root = folder::data_dir()?;
    // The commands `dispatch` runs; anything else is a usage error that touches no folder.
    let known = [
        "create", "join", "teams", "members", "remove", "leave", "run",
    ];
    if !cmd.is_some_and(|c| known.contains(&c)) {
        return Ok(root);
    }
    #[cfg(unix)]
    folder::check_owner(&root)?;
    // Before the privacy walk, which a network drive may refuse: the warning says why.
    if matches!(cmd, Some("run" | "create" | "join"))
        && let Some(warning) = folder::disk_warning(&root)
    {
        warn(&warning);
    }
    secure_tree(&root)?;
    #[cfg(windows)]
    move_roaming_folder(&root)?;
    Ok(root)
}

/// Windows keeps `%APPDATA%` in a roaming profile, which can copy this PC's key to another PC:
/// move an older version's folder from there to `%LOCALAPPDATA%` once.
#[cfg(windows)]
fn move_roaming_folder(root: &Path) -> Result<(), String> {
    if std::env::var_os("POTFRAME_HOME").is_some_and(|h| !h.is_empty()) {
        return Ok(());
    }
    let Some(old) = win::roaming_app_data().map(|d| d.join("potframe")) else {
        return Ok(());
    };
    if old == root {
        return Ok(());
    }
    // Only a label in moved.txt, so another PC with the same roaming login can tell it apart.
    let computer = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown".into());
    for note in folder::move_old_folder(&old, root, &computer, win::is_roaming_profile())? {
        warn(&note);
    }
    Ok(())
}

async fn dispatch(root: &Path, args: &[&str]) -> Result<(), Boxed> {
    let Some((&cmd, rest)) = args.split_first() else {
        eprintln!("{ALL_USAGE}");
        process::exit(2);
    };
    let (rest, team) = take_team(rest)?;
    let takes_team = matches!(cmd, "members" | "remove" | "leave" | "run");
    if team.is_some() && !takes_team {
        return usage(&format!("{cmd} does not take --team"), cmd);
    }
    match (cmd, rest.as_slice()) {
        ("create", [name, me]) => create(root, name, me),
        ("create", _) => usage(
            "create needs a team name and your name",
            "create <team-name> <your-name>",
        ),
        ("join", [code, ..]) if code.starts_with(CODE_PREFIX) => usage(
            "the invite code no longer goes on the command line, where other users of this PC can see it; paste it when asked",
            "join <your-name>",
        ),
        ("join", [me]) => join(root, &read_invite_code()?, me).await,
        ("join", []) => usage("join needs your name", "join <your-name>"),
        ("join", _) => usage(
            "join takes only your name (in quotes if it has spaces); paste the invite code when asked",
            "join <your-name>",
        ),
        ("teams", []) => teams(root),
        ("members", []) => members(root, team),
        ("remove", [name]) => remove(root, name, team),
        ("remove", _) => usage(
            "remove needs the name of one member",
            "remove <name> [--team <name>]",
        ),
        ("leave", []) => leave(root, team).await,
        ("run", []) if team.is_none() => run(root, false, None).await,
        ("run", ["--invite"]) => run(root, true, team).await,
        ("run", _) => usage(
            "run takes no name, and --team only goes with --invite",
            "run [--invite [--team <name>]]",
        ),
        ("teams" | "members" | "leave", _) => usage(&format!("{cmd} takes no other words"), cmd),
        _ => {
            eprintln!("unknown command {cmd}\n{ALL_USAGE}");
            process::exit(2);
        }
    }
}

fn create(root: &Path, name: &str, me: &str) -> Result<(), Boxed> {
    let key = load_or_create_key(root)?;
    migrate_old_layout(root)?;
    let team = Team::new(name, me, key.public());
    save_team(&folder_for(root, name, &team.id)?, &team)?;
    println!(
        "Created team {name}. You are {me} ({}).",
        key.public().fmt_short()
    );
    Ok(())
}

fn teams(root: &Path) -> Result<(), Boxed> {
    let me = load_or_create_key(root)?.public();
    let found = list_teams(root)?;
    if found.is_empty() {
        println!("this PC is not in a team yet");
    }
    for f in &found {
        let t = &f.team;
        let state = if t.is_member(&me) {
            ""
        } else if t.left_by(&me) {
            "  (left)"
        } else {
            "  (removed)"
        };
        let count = t.members.iter().filter(|m| t.is_member(&m.id())).count();
        println!(
            "{}  you: {}  {count} members{state}",
            t.name,
            t.name_of(&me)
        );
    }
    Ok(())
}

fn members(root: &Path, want: Option<&str>) -> Result<(), Boxed> {
    let me = load_or_create_key(root)?.public();
    let found = list_teams(root)?;
    let shown: Vec<&Found> = match want {
        Some(_) => vec![&found[pick_team(&found, want)?]],
        None if found.is_empty() => return Err("this PC is not in a team yet".into()),
        None => found.iter().collect(),
    };
    for f in shown {
        let team = &f.team;
        println!("team: {}", team.name);
        if !team.is_member(&me) {
            println!("{}", removed_notice(team, &me));
        }
        for m in &team.members {
            let you = if m.id() == me { "  (you)" } else { "" };
            let gone = if team.is_member(&m.id()) {
                ""
            } else if team.left_by(&m.id()) {
                "  (left)"
            } else {
                "  (removed)"
            };
            println!("  {}  {}{you}{gone}", m.name, m.id().fmt_short());
        }
    }
    Ok(())
}

fn removed_notice(team: &Team, me: &EndpointId) -> String {
    let how = if team.left_by(me) {
        "left"
    } else {
        "was removed from"
    };
    format!(
        "This PC {how} team {} and is no longer in it. Ask a member for a new invite code, then run: potframe-team join <your-name>",
        team.name
    )
}

/// Take a PC out of the team. Other members find out when they next connect to
/// someone who knows; a running `run` on this PC picks the change up from the file.
fn remove(root: &Path, name: &str, want: Option<&str>) -> Result<(), Boxed> {
    let me = load_or_create_key(root)?.public();
    let found = list_teams(root)?;
    let f = &found[pick_team(&found, want)?];
    let mut team = f.team.clone();
    team.remove(name, &me, now())?;
    save_team(&f.dir, &team)?;
    println!(
        "Removed {name} from {}. They need a new invite code to come back.",
        team.name
    );
    Ok(())
}

/// The invite code comes on standard input, not the command line, where any user of this PC
/// can read it (`ps`) while `join` runs. In a terminal we ask for it; a pipe works too.
fn read_invite_code() -> Result<String, Boxed> {
    use std::io::{BufRead, IsTerminal};
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("Paste the invite code and press Enter: ");
    }
    let mut line = String::new();
    stdin.lock().read_line(&mut line)?;
    // A pasted line may end in \r\n, and Windows tools can put a byte-order mark in front.
    let code = line.trim().trim_start_matches('\u{feff}').trim();
    if code.is_empty() {
        return Err("no invite code given".into());
    }
    Ok(code.to_string())
}

/// Leave a team. The removal is written first, so it holds even if nobody can be reached.
/// Then every member we can reach gets one last list swap that carries it, as a removal does
/// in `run`; the others hear it from those members, and a PC that was offline hears it with
/// its next list swap. The key and the folder stay, so a fresh invite code brings this PC back.
/// shortcut: a member that does not answer within a few seconds is skipped and not retried;
/// upgrade to retrying in the background if a team shows a stale member for too long.
async fn leave(root: &Path, want: Option<&str>) -> Result<(), Boxed> {
    let key = load_or_create_key(root)?;
    let found = list_teams(root)?;
    let f = &found[pick_team(&found, want)?];
    let mut team = f.team.clone();
    team.leave(&key.public(), now())?;
    save_team(&f.dir, &team)?;
    println!("Left team {}. Telling the other members...", team.name);

    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(key)
        .bind()
        .await?;
    let hello = Hello {
        team: team.id.clone(),
        members: team.members.clone(),
        removed: team.removed.clone(),
    };
    let mut tasks = tokio::task::JoinSet::new();
    for m in team.members.iter().filter(|m| team.is_member(&m.id())) {
        let (endpoint, addr, hello) = (endpoint.clone(), m.addr.clone(), hello.clone());
        tasks.spawn(async move {
            let Ok(Ok(conn)) =
                tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(addr, HELLO_ALPN)).await
            else {
                return false;
            };
            let told = tokio::time::timeout(CONNECT_TIMEOUT, exchange::<_, Lists>(&conn, &hello))
                .await
                .is_ok_and(|r| r.is_ok());
            conn.close(0u32.into(), b"left");
            told
        });
    }
    let (mut told, mut tried) = (0, 0);
    while let Some(done) = tasks.join_next().await {
        tried += 1;
        told += usize::from(done.unwrap_or(false));
    }
    endpoint.close().await;
    println!("Told {told} of {tried} members. To come back, ask a member for a new invite code.");
    Ok(())
}

/// Right after `bind()` our address has only this network's IPs, no relay yet, so a PC in
/// another home could not use it. Wait a moment for a relay; without internet none comes,
/// and the address still works on the same network.
async fn wait_online(endpoint: &Endpoint) {
    if tokio::time::timeout(ONLINE_WAIT, endpoint.online())
        .await
        .is_err()
    {
        eprintln!("No relay reached yet, so this address may only work on this network.");
    }
}

/// Send one request and wait for one reply, over a new connection to `addr`.
async fn call<Req: Serialize, Resp: DeserializeOwned>(
    endpoint: &Endpoint,
    addr: EndpointAddr,
    alpn: &[u8],
    req: &Req,
) -> Result<Resp, Boxed> {
    let conn = endpoint.connect(addr, alpn).await?;
    let reply = exchange(&conn, req).await;
    conn.close(0u32.into(), b"done");
    reply
}

/// Send one request on a new stream of an open connection and read the reply.
async fn exchange<Req: Serialize, Resp: DeserializeOwned>(
    conn: &Connection,
    req: &Req,
) -> Result<Resp, Boxed> {
    let (mut send, mut recv) = conn.open_bi().await?;
    send.write_all(&serde_json::to_vec(req)?).await?;
    send.finish()?; // "I am done sending": lets the other side read to the end
    let bytes = recv.read_to_end(MAX_MSG).await?;
    // The other side answers Ok(data) or Err(message). `?` turns the message into our error.
    let reply: Result<Resp, String> = serde_json::from_slice(&bytes)?;
    Ok(reply?)
}

async fn join(root: &Path, code: &str, me: &str) -> Result<(), Boxed> {
    let invite = Invite::decode(code)?;
    let key = load_or_create_key(root)?;
    let found = list_teams(root)?;
    // A PC that was removed or left still has its old team folder; a code for the same team lets it return.
    let old = found.iter().find(|f| f.team.id == invite.team);
    if old.is_some_and(|f| f.team.is_member(&key.public())) {
        let name = &old.expect("checked above").team.name;
        return Err(format!("this PC is already a member of team {name}").into());
    }
    if now() > invite.expires {
        return Err("this invite code expired".into());
    }
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(key)
        .bind()
        .await?;
    wait_online(&endpoint).await;
    let request = JoinRequest {
        secret: invite.secret,
        name: me.into(),
        addr: endpoint.addr(),
    };
    let inviter = invite.addr.id;
    let team: Team = call(&endpoint, invite.addr, JOIN_ALPN, &request).await?;
    // Nothing is saved unless the answer is the team the code was for, with us in it.
    check_joined(&team, &invite.team, &inviter, &endpoint.id())?;
    let dir = match old {
        Some(f) => f.dir.clone(),
        None => folder_for(root, &team.name, &team.id)?,
    };
    save_team(&dir, &team)?;
    endpoint.close().await;
    println!("Joined team {} as {me}.", team.name);
    // Only current members; a removed one is still in the file, with its removal, but is not listed.
    for m in team.members.iter().filter(|m| team.is_member(&m.id())) {
        println!("  {}  {}", m.name, m.id().fmt_short());
    }
    Ok(())
}

// What the two handlers share: the team and, maybe, an open invite.
// Arc = shared ownership across tasks; Mutex = one task at a time may change it.
#[derive(Clone, Debug)]
struct State {
    me: EndpointId,
    dir: PathBuf,
    team_id: String,
    team: Arc<Mutex<Team>>,
    pending: Arc<Mutex<Option<Pending>>>,
}

impl State {
    /// Put this PC's current network address in its own entry, so every team
    /// list it hands out says where to reach it right now.
    fn set_my_addr(&self, me: EndpointId, addr: EndpointAddr) {
        let mut team = self.team.lock().unwrap();
        if let Some(mine) = team.members.iter_mut().find(|m| m.id() == me) {
            mine.addr = addr;
        }
    }

    /// `remove` runs as a separate program and writes the team file; pick up its news.
    /// shortcut: if `remove` and a list swap save in the same instant, one can overwrite
    /// the other; the removal is then simply done again, upgrade to a lock file if it matters.
    fn reload_removals(&self) {
        let Ok(Some(saved)) = load_team(&self.dir) else {
            return;
        };
        let mut team = self.team.lock().unwrap();
        if team.merge_removed(&saved.removed) {
            let _ = save_merged(&self.dir, &mut team);
        }
    }

    /// A PC asks to join. `remote` is who it really is, proven by the connection.
    fn handle_join(&self, remote: EndpointId, bytes: &[u8]) -> Result<Team, String> {
        let req: JoinRequest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        // Check identity first, so a wrong claim does not use up the invite.
        if req.addr.id != remote {
            return Err("the identity in the request does not match the connection".into());
        }
        check_invite(&mut self.pending.lock().unwrap(), &req.secret, now())?;
        let mut team = self.team.lock().unwrap();
        // Not a member yet, or removed earlier: a valid invite makes it one (again).
        if !team.is_member(&remote) {
            println!("joined: {}", req.name);
            team.add_joined(req.name, req.addr, now());
            save_merged(&self.dir, &mut team)?;
        }
        Ok(team.clone())
    }

    /// A member says hello and shares what it knows. Only members get an answer.
    fn handle_hello(&self, remote: EndpointId, hello: &Hello) -> Result<Lists, String> {
        let mut team = self.team.lock().unwrap();
        if hello.team != team.id || !team.is_member(&self.me) {
            return Err("not a member of this team".into());
        }
        if !team.is_member(&remote) {
            // A PC we removed gets told so (the removals, nothing else), so it can step out.
            // Anyone who was never a member gets a plain refusal.
            if team.members.iter().any(|m| m.id() == remote) {
                return Ok(Lists {
                    members: vec![],
                    removed: team.removed.clone(),
                });
            }
            return Err("not a member of this team".into());
        }
        // Removals first, so a PC removed here is not counted when the lists merge.
        let changed = team.merge_removed(&hello.removed) | team.merge(&remote, &hello.members);
        if changed {
            println!("learned: {} members now", team.members.len());
            save_merged(&self.dir, &mut team)?;
        }
        Ok(Lists {
            members: team.members.clone(),
            removed: team.removed.clone(),
        })
    }
}

/// Read one request from the stream, answer it, finish. Shared by both protocols.
async fn serve(
    conn: Connection,
    answer: impl FnOnce(EndpointId, &[u8]) -> Result<Vec<u8>, String>,
) -> Result<(), AcceptError> {
    let remote = conn.remote_id();
    let request = async {
        let (send, mut recv) = conn.accept_bi().await?;
        let bytes = recv
            .read_to_end(MAX_MSG)
            .await
            .map_err(AcceptError::from_err)?;
        Ok::<_, AcceptError>((send, bytes))
    };
    let Ok(request) = tokio::time::timeout(REQUEST_GAP, request).await else {
        conn.close(0u32.into(), b"too slow");
        return Ok(());
    };
    let (mut send, bytes) = request?;
    let reply = match answer(remote, &bytes) {
        Ok(json) => json,
        Err(message) => {
            serde_json::to_vec(&Err::<(), _>(message)).map_err(AcceptError::from_err)?
        }
    };
    let sent = send_reply(&mut send, &reply).await;
    close_after_reply(&conn, sent.then_some(&send)).await;
    Ok(())
}

/// Write an answer and finish the stream, within REPLY_GRACE, so a peer that never reads
/// (its receive window kept at zero) cannot hold us here. True when it went out.
async fn send_reply(send: &mut SendStream, reply: &[u8]) -> bool {
    let sent = async {
        send.write_all(reply).await.ok()?;
        send.finish().ok()
    };
    matches!(tokio::time::timeout(REPLY_GRACE, sent).await, Ok(Some(())))
}

/// End a connection after our last answer: wait until the other side has received all of it,
/// give it a moment to hang up by itself, then close anyway. Each wait is capped, so a peer
/// that never hangs up cannot keep the connection (and a task here) alive; waiting for receipt
/// first keeps a slow link from losing the answer when we close.
async fn close_after_reply(conn: &Connection, last: Option<&SendStream>) {
    if let Some(send) = last {
        let _ = tokio::time::timeout(REPLY_GRACE, send.stopped()).await;
    }
    let _ = tokio::time::timeout(REPLY_GRACE, conn.closed()).await;
    conn.close(0u32.into(), b"done");
}

fn ok_json<T: Serialize>(value: T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&Ok::<T, String>(value)).map_err(|e| e.to_string())
}

#[derive(Clone, Debug)]
struct JoinHandler(State);
// Every team this PC is running, by team id, and the channel that reports connections
// coming and going to `run`.
#[derive(Clone, Debug)]
struct HelloHandler(Arc<HashMap<String, State>>, mpsc::UnboundedSender<Event>);

/// (team id, member, came online or went offline)
type Event = (String, EndpointId, bool);

impl ProtocolHandler for JoinHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        serve(conn, |remote, bytes| {
            self.0.handle_join(remote, bytes).and_then(ok_json)
        })
        .await
    }
}

// A member dialled us and keeps the connection open; every request on it is a
// member-list swap for the team named in it. While it lives, that member counts as
// online in that team too.
impl ProtocolHandler for HelloHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let remote = conn.remote_id();
        let mut announced: Option<String> = None;
        let mut refusal: Option<SendStream> = None;
        loop {
            // Ends when the connection ends, or when no request arrives in time.
            let next = async {
                let (send, mut recv) = conn.accept_bi().await.ok()?;
                let bytes = recv.read_to_end(MAX_MSG).await.ok()?;
                Some((send, bytes))
            };
            let Ok(Some((mut send, bytes))) = tokio::time::timeout(REQUEST_GAP, next).await else {
                break;
            };
            // An unknown team is refused like a stranger.
            let (answer, state) = match serde_json::from_slice::<Hello>(&bytes) {
                Ok(hello) => match self.0.get(&hello.team) {
                    Some(state) => (
                        state.handle_hello(remote, &hello).and_then(ok_json),
                        Some(state),
                    ),
                    None => (Err("not a member of this team".to_string()), None),
                },
                Err(e) => (Err(e.to_string()), None),
            };
            let is_member = state.is_some_and(|s| s.team.lock().unwrap().is_member(&remote));
            let reply = answer.unwrap_or_else(|message| {
                serde_json::to_vec(&Err::<(), _>(message)).expect("a string always serializes")
            });
            if !send_reply(&mut send, &reply).await {
                break;
            }
            if !is_member {
                refusal = Some(send);
                break;
            }
            if announced.is_none() {
                let team_id = state.expect("a member was found in a team").team_id.clone();
                let _ = self.1.send((team_id.clone(), remote, true));
                announced = Some(team_id);
            }
        }
        if let Some(team_id) = announced {
            let _ = self.1.send((team_id, remote, false));
        }
        close_after_reply(&conn, refusal.as_ref()).await;
        Ok(())
    }
}

async fn run(root: &Path, invite: bool, want: Option<&str>) -> Result<(), Boxed> {
    let key: SecretKey = load_or_create_key(root)?;
    let me = key.public();
    let found = list_teams(root)?;
    if found.is_empty() {
        return Err("this PC is not in a team yet".into());
    }
    // The invite is for one team, which must still have this PC in it.
    let invite_idx = if invite {
        Some(pick_team(&found, want)?)
    } else {
        None
    };
    let several = found.len() > 1;
    let mut inactive: HashSet<String> = HashSet::new();
    for f in found.iter().filter(|f| !f.team.is_member(&me)) {
        eprintln!("{}", removed_notice(&f.team, &me));
        inactive.insert(f.team.id.clone());
    }
    if inactive.len() == found.len() {
        return Err("no team to run: this PC is out of all of them".into());
    }
    if invite_idx.is_some_and(|i| inactive.contains(&found[i].team.id)) {
        return Err("this PC is no longer in that team, so it cannot invite anyone to it".into());
    }
    // Our protocols use one stream at a time per connection, each at most MAX_MSG, so the
    // limits stay small: a stranger opening many streams cannot make this PC buffer much.
    let quic = QuicTransportConfig::builder()
        .keep_alive_interval(KEEP_ALIVE)
        .max_idle_timeout(Some(IDLE_TIMEOUT.try_into()?))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .max_concurrent_bidi_streams(VarInt::from_u32(2))
        .stream_receive_window(VarInt::from_u32(2 * MAX_MSG as u32))
        .receive_window(VarInt::from_u32(4 * MAX_MSG as u32))
        .build();
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(key)
        .transport_config(quic)
        .bind()
        .await?;

    let mut states: HashMap<String, State> = HashMap::new();
    for f in &found {
        states.insert(
            f.team.id.clone(),
            State {
                me,
                dir: f.dir.clone(),
                team_id: f.team.id.clone(),
                team: Arc::new(Mutex::new(f.team.clone())),
                pending: Arc::new(Mutex::new(None)),
            },
        );
    }
    let join_state = found[invite_idx.unwrap_or(0)].team.id.clone();
    let join_state = states[&join_state].clone();
    let states = Arc::new(states);
    let (events, mut changes) = mpsc::unbounded_channel::<Event>();
    let router = Router::builder(endpoint.clone())
        .accept(JOIN_ALPN, JoinHandler(join_state.clone()))
        .accept(HELLO_ALPN, HelloHandler(states.clone(), events.clone()))
        .spawn();

    if invite_idx.is_some() {
        wait_online(&endpoint).await;
        let secret = random_hex(16);
        let expires = now() + INVITE_SECS;
        *join_state.pending.lock().unwrap() = Some(Pending {
            secret: secret.clone(),
            expires,
        });
        let code = Invite {
            team: join_state.team_id.clone(),
            secret,
            expires,
            addr: endpoint.addr(),
        }
        .encode();
        eprintln!("Invite code (works once, for 15 minutes, while this program keeps running):");
        println!("{code}");
    }
    eprintln!("Running. Ctrl-C to stop.");

    // Everyone dials everyone, so a pair has two connections; either one keeps the other online.
    // One connection per member and team.
    let mut dialing: HashSet<(String, EndpointId)> = HashSet::new();
    // Connections alive per member and team, ours to them and theirs to us. Online means at least one:
    // if only one direction can get through (a firewall), the member still shows as online.
    let mut links: HashMap<(String, EndpointId), u32> = HashMap::new();
    let mut tick = tokio::time::interval(RETRY);
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = tick.tick() => {
                let mut active = 0;
                for state in states.values() {
                    state.reload_removals();
                    let team_id = &state.team_id;
                    if !state.team.lock().unwrap().is_member(&me) {
                        // A team we left or were removed from is skipped; the others go on.
                        if inactive.insert(team_id.clone()) {
                            eprintln!("{}", removed_notice(&state.team.lock().unwrap(), &me));
                        }
                        continue;
                    }
                    active += 1;
                    state.set_my_addr(me, endpoint.addr());
                    let members = state.team.lock().unwrap().members.clone();
                    for m in members.iter().filter(|m| m.id() != me) {
                        if dialing.insert((team_id.clone(), m.id())) {
                            tokio::spawn(keep_link(endpoint.clone(), state.clone(), m.id(), events.clone()));
                        }
                    }
                }
                if active == 0 {
                    break;
                }
            }
            Some((team_id, id, is_online)) = changes.recv() => {
                let count = links.entry((team_id.clone(), id)).or_insert(0);
                if is_online {
                    *count += 1;
                } else {
                    *count -= 1;
                }
                // Print only when the count goes between 0 and 1.
                if (is_online && *count == 1) || (!is_online && *count == 0) {
                    let team = states[&team_id].team.lock().unwrap();
                    let label = if several { format!(" ({})", team.name) } else { String::new() };
                    println!("{}: {}{label}", if is_online { "online" } else { "offline" }, team.name_of(&id));
                }
            }
        }
    }
    router.shutdown().await?;
    Ok(())
}

/// Stay connected to one member for as long as `run` lives: connect, swap lists
/// now and then, and when the connection ends, wait a moment and connect again.
async fn keep_link(
    endpoint: Endpoint,
    state: State,
    id: EndpointId,
    events: mpsc::UnboundedSender<Event>,
) {
    // Said once for the life of this link, not on every retry.
    let mut told_disagree = false;
    loop {
        let mut wait = RETRY;
        // If we were removed there is nobody left to connect to.
        if !state.team.lock().unwrap().is_member(&state.me) {
            return;
        }
        // Use the latest known address each time; a list swap may have updated it.
        // A removed member is not dialled; if it is let back in, the next round dials it again.
        let addr = {
            let team = state.team.lock().unwrap();
            team.is_member(&id).then(|| team.addr_of(&id)).flatten()
        };
        if let Some(addr) = addr {
            let connecting =
                tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(addr, HELLO_ALPN));
            if let Ok(Ok(conn)) = connecting.await {
                let mut announced = false;
                let mut last_swap: Option<Instant> = None;
                // Ends on a failed swap, a closed connection or when the member is removed.
                loop {
                    let gone = {
                        let team = state.team.lock().unwrap();
                        !team.is_member(&id) || !team.is_member(&state.me)
                    };
                    if gone {
                        // Last words: our removals go with this swap, which is how the removed PC hears of it.
                        // The reply is ignored (swap_lists drops lists from non-members).
                        let _ = tokio::time::timeout(SWAP_TIMEOUT, swap_lists(&conn, &state)).await;
                        conn.close(0u32.into(), b"removed");
                        break;
                    }
                    if last_swap.is_none_or(|t| t.elapsed() >= SYNC) {
                        match tokio::time::timeout(SWAP_TIMEOUT, swap_lists(&conn, &state)).await {
                            Ok(Ok(true)) => {}
                            // Answered as a removed PC: no link. If we still count ourselves in,
                            // the two PCs disagree; say so once instead of showing them online.
                            Ok(Ok(false)) => {
                                let note = {
                                    let team = state.team.lock().unwrap();
                                    (team.is_member(&state.me) && !told_disagree)
                                        .then(|| disagree_notice(&team, &id))
                                };
                                if let Some(note) = note {
                                    told_disagree = true;
                                    eprintln!("{note}");
                                }
                                wait = DISAGREE_RETRY;
                                break;
                            }
                            // An error, or no answer in time: the connection is not usable.
                            _ => break,
                        }
                        last_swap = Some(Instant::now());
                        if !announced {
                            announced = true;
                            let _ = events.send((state.team_id.clone(), id, true));
                        }
                    }
                    tokio::select! {
                        _ = conn.closed() => break,
                        _ = tokio::time::sleep(RETRY) => {}
                    }
                }
                conn.close(0u32.into(), b"bye");
                if announced {
                    let _ = events.send((state.team_id.clone(), id, false));
                }
            }
        }
        tokio::time::sleep(wait).await;
    }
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
async fn swap_lists(conn: &Connection, state: &State) -> Result<bool, Boxed> {
    let hello = {
        let team = state.team.lock().unwrap();
        Hello {
            team: team.id.clone(),
            members: team.members.clone(),
            removed: team.removed.clone(),
        }
    };
    let theirs: Lists = exchange(conn, &hello).await?;
    let as_member = !theirs.members.is_empty();
    let mut team = state.team.lock().unwrap();
    // Only a current member of our team may tell us anything, including that we were removed.
    if !team.is_member(&conn.remote_id()) {
        return Ok(as_member);
    }
    let changed =
        team.merge_removed(&theirs.removed) | team.merge(&conn.remote_id(), &theirs.members);
    if changed {
        println!("learned: {} members now", team.members.len());
        save_merged(&state.dir, &mut team)?;
    }
    Ok(as_member)
}
