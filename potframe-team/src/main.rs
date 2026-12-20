//! potframe-team: create a team, invite PCs with a code, see who is online.
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, QuicTransportConfig, presets};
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
// A dead address can hang instead of failing, so give up quickly and try the latest address.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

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

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dir = data_dir();
    let result = match args.as_slice() {
        ["create", team, me] => create(&dir, team, me),
        ["members"] => members(&dir),
        ["remove", name] => remove(&dir, name),
        ["leave"] => leave(&dir).await,
        ["join", code, me] => join(&dir, code, me).await,
        ["run"] => run(&dir, false).await,
        ["run", "--invite"] => run(&dir, true).await,
        _ => {
            eprintln!(
                "usage: potframe-team create <team-name> <your-name>\n       \
                 potframe-team run [--invite]\n       \
                 potframe-team join <invite-code> <your-name>\n       \
                 potframe-team members\n       \
                 potframe-team remove <name>\n       \
                 potframe-team leave"
            );
            process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        process::exit(1);
    }
}

fn create(dir: &Path, team: &str, me: &str) -> Result<(), Boxed> {
    if load_team(dir)?.is_some() {
        return Err("this PC is already in a team".into());
    }
    let key = load_or_create_key(dir)?;
    save_team(dir, &Team::new(team, me, key.public()))?;
    println!(
        "Created team {team}. You are {me} ({}).",
        key.public().fmt_short()
    );
    Ok(())
}

fn members(dir: &Path) -> Result<(), Boxed> {
    let team = load_team(dir)?.ok_or("this PC is not in a team yet")?;
    let me = load_or_create_key(dir)?.public();
    println!("team: {}", team.name);
    if !team.is_member(&me) {
        println!("{}", removed_notice(&team));
    }
    for m in &team.members {
        let you = if m.id() == me { "  (you)" } else { "" };
        let gone = if team.is_member(&m.id()) {
            ""
        } else {
            "  (removed)"
        };
        println!("  {}  {}{you}{gone}", m.name, m.id().fmt_short());
    }
    Ok(())
}

fn removed_notice(team: &Team) -> String {
    format!(
        "This PC was removed from team {} and is no longer in it. Ask a member for a new invite code, then run: potframe-team join <code> <your-name>",
        team.name
    )
}

/// Take a PC out of the team. Other members find out when they next connect to
/// someone who knows; a running `run` on this PC picks the change up from the file.
fn remove(dir: &Path, name: &str) -> Result<(), Boxed> {
    let mut team = load_team(dir)?.ok_or("this PC is not in a team yet")?;
    let me = load_or_create_key(dir)?.public();
    team.remove(name, &me, now())?;
    save_team(dir, &team)?;
    println!("Removed {name}. They need a new invite code to come back.");
    Ok(())
}

/// Leave the team. The removal is written first, so it holds even if nobody can be reached.
/// Then every member we can reach gets one last list swap that carries it, as a removal does
/// in `run`; the others hear it from those members, and a PC that was offline hears it with
/// its next list swap. The key and the folder stay, so a fresh invite code brings this PC back.
/// shortcut: a member that does not answer within a few seconds is skipped and not retried;
/// upgrade to retrying in the background if a team shows a stale member for too long.
async fn leave(dir: &Path) -> Result<(), Boxed> {
    let mut team = load_team(dir)?.ok_or("this PC is not in a team yet")?;
    let key = load_or_create_key(dir)?;
    team.leave(&key.public(), now())?;
    save_team(dir, &team)?;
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

async fn join(dir: &Path, code: &str, me: &str) -> Result<(), Boxed> {
    let invite = Invite::decode(code)?;
    // A PC that was removed still has its old team file; a code for the same team lets it return.
    if load_team(dir)?.is_some_and(|t| t.id != invite.team) {
        return Err("this PC is already in a team".into());
    }
    if now() > invite.expires {
        return Err("this invite code expired".into());
    }
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(load_or_create_key(dir)?)
        .bind()
        .await?;
    let request = JoinRequest {
        secret: invite.secret,
        name: me.into(),
        addr: endpoint.addr(),
    };
    let team: Team = call(&endpoint, invite.addr, JOIN_ALPN, &request).await?;
    save_team(dir, &team)?;
    endpoint.close().await;
    println!("Joined team {} as {me}.", team.name);
    for m in &team.members {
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
    fn handle_hello(&self, remote: EndpointId, bytes: &[u8]) -> Result<Lists, String> {
        let hello: Hello = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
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
    let (mut send, mut recv) = conn.accept_bi().await?;
    let bytes = recv
        .read_to_end(MAX_MSG)
        .await
        .map_err(AcceptError::from_err)?;
    let reply = match answer(remote, &bytes) {
        Ok(json) => json,
        Err(message) => {
            serde_json::to_vec(&Err::<(), _>(message)).map_err(AcceptError::from_err)?
        }
    };
    send.write_all(&reply)
        .await
        .map_err(AcceptError::from_err)?;
    send.finish()?;
    conn.closed().await;
    Ok(())
}

fn ok_json<T: Serialize>(value: T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&Ok::<T, String>(value)).map_err(|e| e.to_string())
}

#[derive(Clone, Debug)]
struct JoinHandler(State);
// Also carries the channel that reports connections coming and going, to `run`.
#[derive(Clone, Debug)]
struct HelloHandler(State, mpsc::UnboundedSender<(EndpointId, bool)>);

impl ProtocolHandler for JoinHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        serve(conn, |remote, bytes| {
            self.0.handle_join(remote, bytes).and_then(ok_json)
        })
        .await
    }
}

// A member dialled us and keeps the connection open; every request on it is a
// member-list swap. While it lives, that member counts as online too.
impl ProtocolHandler for HelloHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let remote = conn.remote_id();
        let mut announced = false;
        // accept_bi fails when the connection ends, which ends the loop.
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let Ok(bytes) = recv.read_to_end(MAX_MSG).await else {
                break;
            };
            let answer = self.0.handle_hello(remote, &bytes).and_then(ok_json);
            let is_member = self.0.team.lock().unwrap().is_member(&remote);
            let reply = answer.unwrap_or_else(|message| {
                serde_json::to_vec(&Err::<(), _>(message)).expect("a string always serializes")
            });
            if send.write_all(&reply).await.is_err() || send.finish().is_err() {
                break;
            }
            if !is_member {
                conn.closed().await; // let the stranger read the refusal first
                break;
            }
            if !announced {
                announced = true;
                let _ = self.1.send((remote, true));
            }
        }
        if announced {
            let _ = self.1.send((remote, false));
        }
        Ok(())
    }
}

async fn run(dir: &Path, invite: bool) -> Result<(), Boxed> {
    let team = load_team(dir)?.ok_or("this PC is not in a team yet")?;
    let key: SecretKey = load_or_create_key(dir)?;
    let me = key.public();
    if !team.is_member(&me) {
        return Err(removed_notice(&team).into());
    }
    let quic = QuicTransportConfig::builder()
        .keep_alive_interval(KEEP_ALIVE)
        .max_idle_timeout(Some(IDLE_TIMEOUT.try_into()?))
        .build();
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(key)
        .transport_config(quic)
        .bind()
        .await?;

    let state = State {
        me,
        dir: dir.to_path_buf(),
        team: Arc::new(Mutex::new(team)),
        pending: Arc::new(Mutex::new(None)),
    };
    let (events, mut changes) = mpsc::unbounded_channel();
    let router = Router::builder(endpoint.clone())
        .accept(JOIN_ALPN, JoinHandler(state.clone()))
        .accept(HELLO_ALPN, HelloHandler(state.clone(), events.clone()))
        .spawn();

    state.set_my_addr(me, endpoint.addr());

    if invite {
        let secret = random_hex(16);
        let expires = now() + INVITE_SECS;
        *state.pending.lock().unwrap() = Some(Pending {
            secret: secret.clone(),
            expires,
        });
        let team_id = state.team.lock().unwrap().id.clone();
        let code = Invite {
            team: team_id,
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
    let mut dialing: HashSet<EndpointId> = HashSet::new();
    // Connections alive per member, ours to them and theirs to us. Online means at least one:
    // if only one direction can get through (a firewall), the member still shows as online.
    let mut links: HashMap<EndpointId, u32> = HashMap::new();
    let mut tick = tokio::time::interval(RETRY);
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = tick.tick() => {
                state.reload_removals();
                if !state.team.lock().unwrap().is_member(&me) {
                    eprintln!("{}", removed_notice(&state.team.lock().unwrap()));
                    break;
                }
                state.set_my_addr(me, endpoint.addr());
                let members = state.team.lock().unwrap().members.clone();
                for m in members.iter().filter(|m| m.id() != me && dialing.insert(m.id())) {
                    tokio::spawn(keep_link(endpoint.clone(), state.clone(), m.id(), events.clone()));
                }
            }
            Some((id, is_online)) = changes.recv() => {
                let count = links.entry(id).or_insert(0);
                if is_online {
                    *count += 1;
                } else {
                    *count -= 1;
                }
                // Print only when the count goes between 0 and 1.
                if (is_online && *count == 1) || (!is_online && *count == 0) {
                    let name = state.team.lock().unwrap().name_of(&id);
                    println!("{}: {name}", if is_online { "online" } else { "offline" });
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
    events: mpsc::UnboundedSender<(EndpointId, bool)>,
) {
    loop {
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
                        let _ =
                            tokio::time::timeout(CONNECT_TIMEOUT, swap_lists(&conn, &state)).await;
                        conn.close(0u32.into(), b"removed");
                        break;
                    }
                    if last_swap.is_none_or(|t| t.elapsed() >= SYNC) {
                        if swap_lists(&conn, &state).await.is_err() {
                            break;
                        }
                        last_swap = Some(Instant::now());
                        if !announced {
                            announced = true;
                            let _ = events.send((id, true));
                        }
                    }
                    tokio::select! {
                        _ = conn.closed() => break,
                        _ = tokio::time::sleep(RETRY) => {}
                    }
                }
                if announced {
                    let _ = events.send((id, false));
                }
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// Send what we know, merge what they know.
async fn swap_lists(conn: &Connection, state: &State) -> Result<(), Boxed> {
    let hello = {
        let team = state.team.lock().unwrap();
        Hello {
            team: team.id.clone(),
            members: team.members.clone(),
            removed: team.removed.clone(),
        }
    };
    let theirs: Lists = exchange(conn, &hello).await?;
    let mut team = state.team.lock().unwrap();
    // Only a current member of our team may tell us anything, including that we were removed.
    if !team.is_member(&conn.remote_id()) {
        return Ok(());
    }
    let changed =
        team.merge_removed(&theirs.removed) | team.merge(&conn.remote_id(), &theirs.members);
    if changed {
        println!("learned: {} members now", team.members.len());
        save_merged(&state.dir, &mut team)?;
    }
    Ok(())
}
