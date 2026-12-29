//! What two PCs say to each other over Iroh: the join and hello protocols, their messages,
//! and the helpers both the agent and a command on its own use. The protocols are unchanged
//! since add-team-invites (`potframe/join/0`, `potframe/hello/0`).

use std::error::Error;
use std::sync::OnceLock;
use std::time::Duration;

use iroh::endpoint::{Connection, QuicTransportConfig, SendStream, VarInt, presets};
use iroh::protocol::AcceptError;
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use potframe_team::Member;
use potframe_team::Removed;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

// Each protocol has a name (ALPN). Iroh uses it to hand an incoming connection
// to the right handler, a bit like a URL path on a web server.
pub const JOIN_ALPN: &[u8] = b"potframe/join/0";
pub const HELLO_ALPN: &[u8] = b"potframe/hello/0";
pub const MAX_MSG: usize = 64 * 1024;
// A member counts as online while its connection is alive. QUIC sends a tiny keep-alive
// every 4 s; if nothing at all arrives for 12 s the connection is dropped and the member
// is offline. 12 s rides out a short Wi-Fi blip. Only the PotFrame process can answer
// the keep-alives, so a live connection means the program is running, not just the PC.
const KEEP_ALIVE: Duration = Duration::from_secs(4);
const IDLE_TIMEOUT: Duration = Duration::from_secs(12);
// Wait this long before trying again after a connection ends or fails.
pub const RETRY: Duration = Duration::from_secs(1);
// ...but this long after the other PC answered that it does not count us in: that lasts until
// the member lists agree, which can take days, and needs no redial every second.
pub const DISAGREE_RETRY: Duration = Duration::from_secs(30);
// A dead address can hang instead of failing, so give up quickly and try the latest address.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long we wait for a relay before handing out our address (invite code, join request).
/// Iroh's first network check alone can take 5 s, then the relay handshake follows.
const ONLINE_WAIT: Duration = Duration::from_secs(8);
// A list swap that gets no answer in this time is treated as a dead connection. QUIC keep-alives
// can keep a connection up while the other side no longer reads, so this is the only way out.
pub const SWAP_TIMEOUT: Duration = Duration::from_secs(5);
// An incoming connection must send its next request within this time, or it is closed.
// Members swap every SYNC (at most ~11 s apart counting travel), so a live member never gets close.
pub const REQUEST_GAP: Duration = Duration::from_secs(15);
// Writing an answer, and after a last answer (a refusal, or a join reply) both waiting for the
// other side to receive it and then for it to hang up, each get this long.
const REPLY_GRACE: Duration = Duration::from_secs(5);
/// A join gives up on an inviter that does not answer, so it never holds the lock (or a
/// request to the agent) for longer than other commands wait.
pub const JOIN_TIMEOUT: Duration = Duration::from_secs(20);

/// While connected, swap member lists this often, so new members spread. Tests stretch it
/// with POTFRAME_SYNC_SECS so that what they time does not depend on the runner's speed.
pub fn sync_every() -> Duration {
    static SYNC: OnceLock<Duration> = OnceLock::new();
    *SYNC.get_or_init(|| {
        let secs = potframe_team::test_setting("POTFRAME_SYNC_SECS");
        Duration::from_secs(secs.and_then(|s| s.parse().ok()).unwrap_or(5))
    })
}

// The messages. serde turns these structs into JSON and back.
#[derive(Serialize, Deserialize)]
pub struct JoinRequest {
    pub secret: String,
    pub name: String,
    pub addr: EndpointAddr,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Hello {
    pub team: String,
    pub members: Vec<Member>,
    #[serde(default)]
    pub removed: Vec<Removed>,
}

/// What a member answers to a hello: what it knows.
#[derive(Serialize, Deserialize)]
pub struct Lists {
    pub members: Vec<Member>,
    #[serde(default)]
    pub removed: Vec<Removed>,
}

pub type Boxed = Box<dyn Error + Send + Sync>;

/// A copy of the member list with this PC's entry carrying its current address, so every list
/// it hands out says where to reach it right now.
pub fn with_my_addr(members: &[Member], me: &EndpointId, addr: &EndpointAddr) -> Vec<Member> {
    let mut members = members.to_vec();
    if let Some(mine) = members.iter_mut().find(|m| m.id() == *me) {
        mine.addr = addr.clone();
    }
    members
}

/// An endpoint for a command that works without an agent (`join`, `leave`).
pub async fn bind(key: SecretKey) -> Result<Endpoint, Boxed> {
    Ok(Endpoint::builder(presets::N0)
        .secret_key(key)
        .bind()
        .await?)
}

/// The agent's endpoint. Our protocols use one stream at a time per connection, each at most
/// MAX_MSG, so the limits stay small: a stranger opening many streams cannot make this PC buffer much.
pub async fn bind_agent(key: SecretKey) -> Result<Endpoint, Boxed> {
    let quic = QuicTransportConfig::builder()
        .keep_alive_interval(KEEP_ALIVE)
        .max_idle_timeout(Some(IDLE_TIMEOUT.try_into()?))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .max_concurrent_bidi_streams(VarInt::from_u32(2))
        .stream_receive_window(VarInt::from_u32(2 * MAX_MSG as u32))
        .receive_window(VarInt::from_u32(4 * MAX_MSG as u32))
        .build();
    Ok(Endpoint::builder(presets::N0)
        .secret_key(key)
        .transport_config(quic)
        .bind()
        .await?)
}

/// Right after `bind()` our address has only this network's IPs, no relay yet, so a PC in
/// another home could not use it. Wait a moment for a relay; without internet none comes,
/// and the address still works on the same network. Returns a note to show when none came.
pub async fn wait_online(endpoint: &Endpoint) -> Option<&'static str> {
    let online = tokio::time::timeout(ONLINE_WAIT, endpoint.online()).await;
    online
        .is_err()
        .then_some("No relay reached yet, so this address may only work on this network.")
}

/// Send one request and wait for one reply, over a new connection to `addr`.
pub async fn call<Req: Serialize, Resp: DeserializeOwned>(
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
pub async fn exchange<Req: Serialize, Resp: DeserializeOwned>(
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

/// Ask an inviter to let this PC in, giving up after JOIN_TIMEOUT.
pub async fn ask_to_join<T: DeserializeOwned>(
    endpoint: &Endpoint,
    inviter: EndpointAddr,
    request: &JoinRequest,
) -> Result<T, Boxed> {
    match tokio::time::timeout(JOIN_TIMEOUT, call(endpoint, inviter, JOIN_ALPN, request)).await {
        Ok(answer) => answer,
        Err(_) => Err(format!(
            "the inviter did not answer within {} seconds; is its run still going?",
            JOIN_TIMEOUT.as_secs()
        )
        .into()),
    }
}

/// Tell every member in `addrs` of what `hello` carries (a leave), each tried once with short
/// limits. Returns (told, tried).
/// shortcut: a member that does not answer within a few seconds is skipped and not retried;
/// upgrade to retrying in the background if a team shows a stale member for too long.
pub async fn tell_all(
    endpoint: &Endpoint,
    addrs: Vec<EndpointAddr>,
    hello: Hello,
) -> (usize, usize) {
    let mut tasks = tokio::task::JoinSet::new();
    for addr in addrs {
        let (endpoint, hello) = (endpoint.clone(), hello.clone());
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
    (told, tried)
}

/// Read one request from the stream, answer it, finish. Used for joins.
pub async fn serve<F>(
    conn: Connection,
    answer: impl FnOnce(EndpointId, Vec<u8>) -> F,
) -> Result<(), AcceptError>
where
    F: Future<Output = Result<Vec<u8>, String>>,
{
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
    let reply = match answer(remote, bytes).await {
        Ok(json) => json,
        Err(message) => err_json(message),
    };
    let sent = send_reply(&mut send, &reply).await;
    close_after_reply(&conn, sent.then_some(&send)).await;
    Ok(())
}

/// Write an answer and finish the stream, within REPLY_GRACE, so a peer that never reads
/// (its receive window kept at zero) cannot hold us here. True when it went out.
pub async fn send_reply(send: &mut SendStream, reply: &[u8]) -> bool {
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
pub async fn close_after_reply(conn: &Connection, last: Option<&SendStream>) {
    if let Some(send) = last {
        let _ = tokio::time::timeout(REPLY_GRACE, send.stopped()).await;
    }
    let _ = tokio::time::timeout(REPLY_GRACE, conn.closed()).await;
    conn.close(0u32.into(), b"done");
}

pub fn ok_json<T: Serialize>(value: T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&Ok::<T, String>(value)).map_err(|e| e.to_string())
}

pub fn err_json(message: String) -> Vec<u8> {
    serde_json::to_vec(&Err::<(), _>(message)).expect("a string always serializes")
}
