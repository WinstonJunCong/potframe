//! potframe-team: the data side of a team. Who is in it, invite codes, and the
//! files kept on this PC. Networking lives in `main.rs`.
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use data_encoding::{BASE32_NOPAD, HEXLOWER};
use iroh::{EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};

pub const INVITE_SECS: u64 = 15 * 60;
const CODE_PREFIX: &str = "pf1-";

/// One PC in the team: a name you chose, and how to reach it. The address holds
/// the PC's public key (its identity) and its last known network addresses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
    pub addr: EndpointAddr,
}

impl Member {
    pub fn id(&self) -> EndpointId {
        self.addr.id
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub members: Vec<Member>,
}

impl Team {
    /// A brand new team with just this PC in it.
    pub fn new(name: &str, my_name: &str, me: EndpointId) -> Team {
        Team {
            id: random_hex(16),
            name: name.to_string(),
            members: vec![Member {
                name: my_name.to_string(),
                addr: EndpointAddr::new(me),
            }],
        }
    }

    pub fn name_of(&self, id: &EndpointId) -> String {
        let found = self.members.iter().find(|m| m.id() == *id);
        found.map_or_else(|| id.fmt_short().to_string(), |m| m.name.clone())
    }

    pub fn addr_of(&self, id: &EndpointId) -> Option<EndpointAddr> {
        let found = self.members.iter().find(|m| m.id() == *id);
        found.map(|m| m.addr.clone())
    }

    pub fn is_member(&self, id: &EndpointId) -> bool {
        self.members.iter().any(|m| m.id() == *id)
    }

    /// Add what another member told us. Unknown members are added. A known
    /// member's address changes only when that member sent it about itself, so
    /// nobody can redirect traffic meant for someone else. Returns true if
    /// anything changed.
    pub fn merge(&mut self, sender: &EndpointId, theirs: &[Member]) -> bool {
        let mut changed = false;
        for m in theirs {
            match self.members.iter_mut().find(|mine| mine.id() == m.id()) {
                Some(mine) => {
                    if m.id() == *sender && mine.addr != m.addr {
                        mine.addr = m.addr.clone();
                        changed = true;
                    }
                }
                None => {
                    self.members.push(m.clone());
                    changed = true;
                }
            }
        }
        changed
    }
}

/// What an invite code carries. No member list and no private key.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Invite {
    pub team: String,
    pub secret: String,
    pub expires: u64,
    pub addr: EndpointAddr,
}

impl Invite {
    /// Text to paste on the other PC: "pf1-" plus the JSON in base32.
    pub fn encode(&self) -> String {
        let json = serde_json::to_vec(self).expect("an invite always serializes");
        format!("{CODE_PREFIX}{}", BASE32_NOPAD.encode(&json).to_lowercase())
    }

    pub fn decode(code: &str) -> Result<Invite, String> {
        let not_valid = || "that is not a valid invite code".to_string();
        let body = code
            .trim()
            .strip_prefix(CODE_PREFIX)
            .ok_or_else(not_valid)?;
        let json = BASE32_NOPAD
            .decode(body.to_uppercase().as_bytes())
            .map_err(|_| not_valid())?;
        serde_json::from_slice(&json).map_err(|_| not_valid())
    }
}

/// The invite a running PC is willing to accept. Kept only in memory, so
/// stopping `run` cancels it.
#[derive(Debug)]
pub struct Pending {
    pub secret: String,
    pub expires: u64,
}

/// Check a joiner's secret. On success the invite is used up (single use).
/// `now` is passed in so tests can control the clock.
pub fn check_invite(pending: &mut Option<Pending>, given: &str, now: u64) -> Result<(), String> {
    let Some(p) = pending.as_ref() else {
        return Err("this invite was already used".to_string());
    };
    if p.secret != given {
        return Err("that is not a valid invite code".to_string());
    }
    if now > p.expires {
        *pending = None;
        return Err("this invite code expired".to_string());
    }
    *pending = None;
    Ok(())
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the system has a random number source");
    HEXLOWER.encode(&buf)
}

// ---- files kept on this PC ----

/// Where this PC keeps its key and team file.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("POTFRAME_HOME") {
        return PathBuf::from(dir);
    }
    if cfg!(windows) {
        return PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("potframe");
    }
    match std::env::var_os("XDG_DATA_HOME") {
        Some(x) => PathBuf::from(x).join("potframe"),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
            .join(".local/share/potframe"),
    }
}

/// This PC's own key: read it, or make it the first time. It never leaves the PC.
/// shortcut: on Windows the file relies on the user profile's own permissions, add an explicit access list if profiles are shared.
pub fn load_or_create_key(dir: &Path) -> Result<SecretKey, String> {
    let path = dir.join("key");
    let err = |e: std::io::Error| format!("key file {}: {e}", path.display());
    if path.exists() {
        let bytes: [u8; 32] = fs::read(&path)
            .map_err(err)?
            .try_into()
            .map_err(|_| format!("key file {} is damaged", path.display()))?;
        return Ok(SecretKey::from_bytes(&bytes));
    }
    fs::create_dir_all(dir).map_err(err)?;
    let key = SecretKey::generate();
    write_private(&path, &key.to_bytes()).map_err(err)?;
    Ok(key)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    // mode 0600: only the owner can read or write the file
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::write(path, bytes)
}

pub fn load_team(dir: &Path) -> Result<Option<Team>, String> {
    let path = dir.join("team.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("team file {} is damaged: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("team file {}: {e}", path.display())),
    }
}

/// Write to a temporary file and rename it, so a crash never leaves half a file.
pub fn save_team(dir: &Path, team: &Team) -> Result<(), String> {
    let err = |e: std::io::Error| format!("cannot save team in {}: {e}", dir.display());
    fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join("team.json.tmp");
    let json = serde_json::to_vec_pretty(team).expect("a team always serializes");
    fs::write(&tmp, json).map_err(err)?;
    fs::rename(&tmp, dir.join("team.json")).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn id() -> EndpointId {
        SecretKey::generate().public()
    }

    fn member(name: &str, id: EndpointId) -> Member {
        Member {
            name: name.into(),
            addr: EndpointAddr::new(id),
        }
    }

    fn pending(expires: u64) -> Option<Pending> {
        Some(Pending {
            secret: "s3cret".into(),
            expires,
        })
    }

    #[test]
    fn fresh_code_works_once() {
        let mut p = pending(1000);
        assert_eq!(check_invite(&mut p, "s3cret", 500), Ok(()));
        assert!(
            check_invite(&mut p, "s3cret", 500)
                .unwrap_err()
                .contains("already used")
        );
    }

    #[test]
    fn expired_code_is_refused() {
        let mut p = pending(1000);
        assert!(
            check_invite(&mut p, "s3cret", 1001)
                .unwrap_err()
                .contains("expired")
        );
    }

    #[test]
    fn wrong_secret_is_refused_and_does_not_use_up_the_invite() {
        let mut p = pending(1000);
        assert!(
            check_invite(&mut p, "nope", 500)
                .unwrap_err()
                .contains("not a valid")
        );
        assert_eq!(check_invite(&mut p, "s3cret", 500), Ok(()));
    }

    #[test]
    fn code_round_trips_and_garbage_is_rejected() {
        let invite = Invite {
            team: "t1".into(),
            secret: "abc".into(),
            expires: 42,
            addr: EndpointAddr::new(id()),
        };
        let code = invite.encode();
        assert!(code.starts_with("pf1-"));
        assert_eq!(Invite::decode(&code).unwrap(), invite);
        assert_eq!(
            Invite::decode(&code.to_uppercase().replace("PF1-", "pf1-")).unwrap(),
            invite
        );
        for bad in ["", "hello", "pf1-", "pf1-!!!", "pf1-mzxw6"] {
            assert!(
                Invite::decode(bad).unwrap_err().contains("not a valid"),
                "{bad}"
            );
        }
    }

    #[test]
    fn merge_adds_unknown_members() {
        let (a, b, c) = (id(), id(), id());
        let mut team = Team::new("t", "alice", a);
        assert!(team.merge(&b, &[member("bob", b), member("carol", c)]));
        assert_eq!(team.members.len(), 3);
        assert!(
            !team.merge(&b, &[member("bob", b)]),
            "nothing new the second time"
        );
    }

    #[test]
    fn merge_updates_a_members_own_address_only() {
        let (a, b, c) = (id(), id(), id());
        let mut team = Team::new("t", "alice", a);
        team.merge(&b, &[member("bob", b), member("carol", c)]);
        let moved = |who: EndpointId| Member {
            name: "x".into(),
            addr: EndpointAddr::new(who).with_ip_addr("10.0.0.9:1234".parse().unwrap()),
        };
        // bob says carol moved: ignored. bob says he moved: accepted.
        assert!(!team.merge(&b, &[moved(c)]));
        assert!(team.merge(&b, &[moved(b)]));
        let bob = team.members.iter().find(|m| m.id() == b).unwrap();
        assert_eq!(bob.addr.ip_addrs().count(), 1);
        let carol = team.members.iter().find(|m| m.id() == c).unwrap();
        assert_eq!(carol.addr.ip_addrs().count(), 0);
    }

    #[test]
    fn key_is_created_once_and_stays_the_same() {
        let dir = tempdir().unwrap();
        let first = load_or_create_key(dir.path()).unwrap().public();
        let second = load_or_create_key(dir.path()).unwrap().public();
        assert_eq!(first, second);
    }

    #[cfg(unix)]
    #[test]
    fn key_file_is_private_to_the_owner() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        load_or_create_key(dir.path()).unwrap();
        let mode = fs::metadata(dir.path().join("key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn team_file_round_trips_and_missing_means_none() {
        let dir = tempdir().unwrap();
        assert!(load_team(dir.path()).unwrap().is_none());
        let team = Team::new("studio", "alice", id());
        save_team(dir.path(), &team).unwrap();
        let back = load_team(dir.path()).unwrap().unwrap();
        assert_eq!(
            (back.id, back.name, back.members),
            (team.id, team.name, team.members)
        );
    }
}
