//! potframe-team: create a team, invite PCs with a code, see who is online.
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh::endpoint::{Connection, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use potframe_team::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

// Each protocol has a name (ALPN). Iroh uses it to hand an incoming connection
// to the right handler, a bit like a URL path on a web server.
const JOIN_ALPN: &[u8] = b"potframe/join/0";
const HELLO_ALPN: &[u8] = b"potframe/hello/0";
const MAX_MSG: usize = 64 * 1024;
// shortcut: polling every 2 seconds is fine for a handful of PCs, use long-lived connections or events past a few dozen.
const ROUND: Duration = Duration::from_secs(2);
const HELLO_TIMEOUT: Duration = Duration::from_secs(3);

// The messages. serde turns these structs into JSON and back.
#[derive(Serialize, Deserialize)]
struct JoinRequest {
    secret: String,
    name: String,
    addr: EndpointAddr,
}

#[derive(Serialize, Deserialize)]
struct Hello {
    team: String,
    members: Vec<Member>,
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
        ["join", code, me] => join(&dir, code, me).await,
        ["run"] => run(&dir, false).await,
        ["run", "--invite"] => run(&dir, true).await,
        _ => {
            eprintln!(
                "usage: potframe-team create <team-name> <your-name>\n       \
                 potframe-team run [--invite]\n       \
                 potframe-team join <invite-code> <your-name>\n       \
                 potframe-team members"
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
    for m in &team.members {
        let you = if m.id() == me { "  (you)" } else { "" };
        println!("  {}  {}{you}", m.name, m.id().fmt_short());
    }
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
    let (mut send, mut recv) = conn.open_bi().await?;
    send.write_all(&serde_json::to_vec(req)?).await?;
    send.finish()?; // "I am done sending": lets the other side read to the end
    let bytes = recv.read_to_end(MAX_MSG).await?;
    conn.close(0u32.into(), b"done");
    // The other side answers Ok(data) or Err(message). `?` turns the message into our error.
    let reply: Result<Resp, String> = serde_json::from_slice(&bytes)?;
    Ok(reply?)
}

async fn join(dir: &Path, code: &str, me: &str) -> Result<(), Boxed> {
    if load_team(dir)?.is_some() {
        return Err("this PC is already in a team".into());
    }
    let invite = Invite::decode(code)?;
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

    /// A PC asks to join. `remote` is who it really is, proven by the connection.
    fn handle_join(&self, remote: EndpointId, bytes: &[u8]) -> Result<Team, String> {
        let req: JoinRequest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        // Check identity first, so a wrong claim does not use up the invite.
        if req.addr.id != remote {
            return Err("the identity in the request does not match the connection".into());
        }
        check_invite(&mut self.pending.lock().unwrap(), &req.secret, now())?;
        let mut team = self.team.lock().unwrap();
        if !team.is_member(&remote) {
            println!("joined: {}", req.name);
            team.members.push(Member {
                name: req.name,
                addr: req.addr,
            });
            save_team(&self.dir, &team)?;
        }
        Ok(team.clone())
    }

    /// A member says hello and shares what it knows. Only members get an answer.
    fn handle_hello(&self, remote: EndpointId, bytes: &[u8]) -> Result<Vec<Member>, String> {
        let hello: Hello = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut team = self.team.lock().unwrap();
        if hello.team != team.id || !team.is_member(&remote) {
            return Err("not a member of this team".into());
        }
        if team.merge(&remote, &hello.members) {
            println!("learned: {} members now", team.members.len());
            save_team(&self.dir, &team)?;
        }
        Ok(team.members.clone())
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
#[derive(Clone, Debug)]
struct HelloHandler(State);

impl ProtocolHandler for JoinHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        serve(conn, |remote, bytes| {
            self.0.handle_join(remote, bytes).and_then(ok_json)
        })
        .await
    }
}

impl ProtocolHandler for HelloHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        serve(conn, |remote, bytes| {
            self.0.handle_hello(remote, bytes).and_then(ok_json)
        })
        .await
    }
}

async fn run(dir: &Path, invite: bool) -> Result<(), Boxed> {
    let team = load_team(dir)?.ok_or("this PC is not in a team yet")?;
    let key: SecretKey = load_or_create_key(dir)?;
    let me = key.public();
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(key)
        .bind()
        .await?;

    let state = State {
        dir: dir.to_path_buf(),
        team: Arc::new(Mutex::new(team)),
        pending: Arc::new(Mutex::new(None)),
    };
    let router = Router::builder(endpoint.clone())
        .accept(JOIN_ALPN, JoinHandler(state.clone()))
        .accept(HELLO_ALPN, HelloHandler(state.clone()))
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

    let mut online: HashMap<EndpointId, bool> = HashMap::new();
    let mut tick = tokio::time::interval(ROUND);
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = tick.tick() => round(&endpoint, &state, me, &mut online).await,
        }
    }
    router.shutdown().await?;
    Ok(())
}

/// One round: say hello to every other member, in parallel, and note who answered.
async fn round(
    endpoint: &Endpoint,
    state: &State,
    me: EndpointId,
    online: &mut HashMap<EndpointId, bool>,
) {
    // Refresh our own address (it can change), then take a snapshot to send.
    state.set_my_addr(me, endpoint.addr());
    let (team_id, snapshot) = {
        let team = state.team.lock().unwrap();
        (team.id.clone(), team.members.clone())
    };

    let mut calls = JoinSet::new();
    for m in snapshot.iter().filter(|m| m.id() != me) {
        let (endpoint, m) = (endpoint.clone(), m.clone());
        let hello = Hello {
            team: team_id.clone(),
            members: snapshot.clone(),
        };
        calls.spawn(async move {
            let reply = tokio::time::timeout(
                HELLO_TIMEOUT,
                call::<_, Vec<Member>>(&endpoint, m.addr.clone(), HELLO_ALPN, &hello),
            )
            .await;
            (m, reply.ok().and_then(Result::ok))
        });
    }
    while let Some(Ok((member, reply))) = calls.join_next().await {
        let is_online = reply.is_some();
        if let Some(theirs) = reply {
            let mut team = state.team.lock().unwrap();
            if team.merge(&member.id(), &theirs) {
                println!("learned: {} members now", team.members.len());
                let _ = save_team(&state.dir, &team);
            }
        }
        if online.insert(member.id(), is_online) != Some(is_online) {
            println!(
                "{}: {}",
                if is_online { "online" } else { "offline" },
                member.name
            );
        }
    }
}
