//! potframe-team: the data side of a team. Who is in it, invite codes, and the
//! files kept on this PC. Networking and the agent live in the program (`main.rs`).
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use data_encoding::{BASE32_NOPAD, HEXLOWER};
use iroh::{EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};

pub mod folder;
#[cfg(windows)]
pub mod win;
pub mod wire;

pub const INVITE_SECS: u64 = 15 * 60;
pub const CODE_PREFIX: &str = "pf1-";

/// One PC in the team: a name you chose, and how to reach it. The address holds
/// the PC's public key (its identity) and its last known network addresses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
    pub addr: EndpointAddr,
    /// When this PC last joined through an invite (0 = the creator, or an old file).
    /// A removal only counts if it is not older than this.
    #[serde(default)]
    pub joined: u64,
}

/// A note that a PC was removed, and when. It spreads between members like the member list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Removed {
    pub id: EndpointId,
    pub at: u64,
    /// The PC took itself out (`leave`) rather than being removed by someone else.
    #[serde(default)]
    pub left: bool,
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
    #[serde(default)]
    pub removed: Vec<Removed>,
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
                joined: 0,
            }],
            removed: vec![],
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

    /// In the team and not removed since it last joined.
    pub fn is_member(&self, id: &EndpointId) -> bool {
        let Some(m) = self.members.iter().find(|m| m.id() == *id) else {
            return false;
        };
        // A tie goes to the removal.
        self.removed_at(id).is_none_or(|at| m.joined > at)
    }

    /// Is this PC out because it left on its own (not because someone removed it)?
    pub fn left_by(&self, id: &EndpointId) -> bool {
        !self.is_member(id) && self.removed.iter().any(|r| r.id == *id && r.left)
    }

    fn removed_at(&self, id: &EndpointId) -> Option<u64> {
        self.removed.iter().find(|r| r.id == *id).map(|r| r.at)
    }

    /// Mark a member removed now. Fails for yourself and for names nobody has.
    pub fn remove(&mut self, name: &str, me: &EndpointId, at: u64) -> Result<(), String> {
        let found = self
            .members
            .iter()
            .find(|m| m.name == name && self.is_member(&m.id()));
        let id = found.ok_or(format!("no member called {name}"))?.id();
        if id == *me {
            return Err("you cannot remove yourself; to leave, run: potframe-team leave".into());
        }
        self.note_removed(Removed {
            id,
            at,
            left: false,
        });
        Ok(())
    }

    /// This PC leaves: its own removal, which spreads like any other. Fails if it is already out.
    pub fn leave(&mut self, me: &EndpointId, at: u64) -> Result<(), String> {
        if !self.is_member(me) {
            return Err(format!("this PC is not in team {}", self.name));
        }
        self.note_removed(Removed {
            id: *me,
            at,
            left: true,
        });
        Ok(())
    }

    /// Keep the newest removal per PC. Returns true if it changed anything.
    fn note_removed(&mut self, r: Removed) -> bool {
        match self.removed.iter_mut().find(|mine| mine.id == r.id) {
            Some(mine) if mine.at >= r.at => false,
            Some(mine) => {
                *mine = r; // the newer record decides whether it reads as left or removed
                true
            }
            None => {
                self.removed.push(r);
                true
            }
        }
    }

    /// Take over removals another member (or our own file) knows about.
    pub fn merge_removed(&mut self, theirs: &[Removed]) -> bool {
        let mut changed = false;
        for r in theirs {
            changed |= self.note_removed(r.clone());
        }
        changed
    }

    /// A PC joins with a valid invite, or comes back after a removal.
    pub fn add_joined(&mut self, name: String, addr: EndpointAddr, at: u64) {
        match self.members.iter_mut().find(|m| m.id() == addr.id) {
            Some(m) => {
                m.name = name;
                m.addr = addr;
                m.joined = at;
            }
            None => self.members.push(Member {
                name,
                addr,
                joined: at,
            }),
        }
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
                    // A newer join (a return after removal) overrides the older removal.
                    if m.joined > mine.joined {
                        mine.joined = m.joined;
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

/// Check the team an inviter sent back to a joining PC before anything is saved: it must be the
/// team the code was for, the inviter must be in it, and so must this PC.
pub fn check_joined(
    team: &Team,
    invited_to: &str,
    inviter: &EndpointId,
    me: &EndpointId,
) -> Result<(), String> {
    if team.id != invited_to
        || team.id.is_empty()
        || !team.id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(
            "the inviter answered with a different team than the invite code is for".into(),
        );
    }
    if !team.is_member(inviter) {
        return Err("the inviter is not a member of the team it sent".into());
    }
    if !team.is_member(me) {
        return Err("the inviter did not add this PC to the team (their clock may be behind); ask another member for a new invite code".into());
    }
    Ok(())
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

/// An invite this PC is willing to accept. Kept only in memory, so stopping `run` cancels it.
#[derive(Clone, Debug)]
pub struct Pending {
    pub secret: String,
    pub expires: u64,
}

/// The open invites of a running agent: at most one per team, a new one replacing the old.
/// A used secret is remembered until it would have expired, so a second try is told it was
/// already used; a wrong secret uses up nothing.
#[derive(Debug, Default)]
pub struct Invites {
    open: Vec<(String, Pending)>,
    used: Vec<Pending>,
}

impl Invites {
    pub fn open(&mut self, team: &str, pending: Pending) {
        self.open.retain(|(t, _)| t != team);
        self.open.push((team.to_string(), pending));
    }

    /// Which team a joiner's secret is for. Changes nothing: `use_up` does, once the join is saved.
    /// `now` is passed in so tests can control the clock.
    pub fn check(&mut self, given: &str, now: u64) -> Result<String, String> {
        self.open
            .retain(|(_, p)| now <= p.expires || p.secret == given);
        self.used.retain(|p| now <= p.expires);
        if let Some((team, p)) = self.open.iter().find(|(_, p)| p.secret == given) {
            if now > p.expires {
                let team = team.clone();
                self.open.retain(|(t, _)| *t != team);
                return Err("this invite code expired".to_string());
            }
            return Ok(team.clone());
        }
        if self.used.iter().any(|p| p.secret == given) {
            return Err("this invite was already used".to_string());
        }
        Err("that is not a valid invite code".to_string())
    }

    pub fn use_up(&mut self, given: &str) {
        if let Some(i) = self.open.iter().position(|(_, p)| p.secret == given) {
            let (_, p) = self.open.remove(i);
            self.used.push(p);
        }
    }

    /// Forget the open invite of a team this PC is no longer in.
    pub fn close(&mut self, team: &str) {
        self.open.retain(|(t, _)| t != team);
    }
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

/// Make the folder and everything in it readable by this user only. Only the program that
/// holds the lock runs this; before the lock, `folder::secure_top` looks at the top folder alone.
pub fn secure_tree(dir: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| format!("cannot make {} private: {e}", dir.display());
    folder::make_private_dir(dir).map_err(err)?;
    lock_down(dir, true).map_err(err)
}

/// Linux: folders 0700, files 0600, fixing anything made too open by hand. Nothing is changed
/// that is already right, so a look at a private folder leaves every file as it was.
/// `deep`: also the folders and files inside (`teams/`, each team folder, their files).
#[cfg(unix)]
pub fn lock_down(dir: &Path, deep: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fn walk(path: &Path, depth: u32, top: bool) -> std::io::Result<()> {
        // The data folder itself may be a link the user made; inside it, links are never followed.
        let meta = match if top {
            fs::metadata(path)
        } else {
            fs::symlink_metadata(path)
        } {
            Ok(m) => m,
            // Gone since the folder was listed: a save that another program just finished.
            Err(e) if !top && e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let want = if meta.is_dir() {
            0o700
        } else if meta.is_file() {
            0o600
        } else {
            return Ok(());
        };
        if meta.permissions().mode() & 0o777 != want {
            match fs::set_permissions(path, fs::Permissions::from_mode(want)) {
                Err(e) if !top && e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                other => other?,
            }
        }
        if meta.is_dir() && depth > 0 {
            for entry in fs::read_dir(path)? {
                walk(&entry?.path(), depth - 1, false)?;
            }
        }
        Ok(())
    }
    walk(dir, if deep { 3 } else { 0 }, true)
}

/// Windows: owner and a protected access list for this account's SID, which everything inside
/// inherits; `deep` also puts it on what is already inside.
#[cfg(windows)]
pub fn lock_down(dir: &Path, deep: bool) -> std::io::Result<()> {
    win::lock_down(dir, deep)
}

/// This PC's own key: read it, or make it the first time. It never leaves the PC.
pub fn load_or_create_key(dir: &Path) -> Result<SecretKey, String> {
    let path = dir.join("key");
    let err = |e: std::io::Error| format!("key file {}: {e}", path.display());
    match fs::read(&path) {
        Ok(bytes) => {
            let bytes: [u8; 32] = bytes
                .try_into()
                .map_err(|_| format!("key file {} is damaged", path.display()))?;
            return Ok(SecretKey::from_bytes(&bytes));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(err(e)),
    }
    folder::make_private_dir(dir).map_err(err)?;
    let key = SecretKey::generate();
    match write_new(&path, &key.to_bytes()) {
        Ok(()) => Ok(key),
        // Another program made the key at the same moment: theirs is the one, use it.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => load_or_create_key(dir),
        Err(e) => Err(err(e)),
    }
}

/// A new file that only this user can read: 0600 on Linux; on Windows it inherits the folder's
/// access list (see `lock_down`).
fn create_private(path: &Path) -> std::io::Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)
}

/// Replace `path` so that a crash or a power cut leaves the old file or the new one, never an
/// empty or half one: write a temporary file next to it, force it to disk, rename it over
/// `path`, and on Linux force the folder to disk too. Each save has its own temporary name, so
/// two programs saving at once (an older potframe-team uses `team.json.tmp`) never mix.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_atomic_meta(path, bytes).map(drop)
}

/// `write_atomic`, giving back the new file's metadata as it was written (a rename keeps it),
/// so nothing another program writes right after the rename is taken for ours.
fn write_atomic_meta(path: &Path, bytes: &[u8]) -> std::io::Result<fs::Metadata> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}{TMP_SUFFIX}", random_hex(4)));
    let result = (|| {
        let mut f = create_private(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        let meta = f.metadata()?;
        drop(f);
        rename_over(&tmp, path)?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Like `write_atomic`, but never replaces a file that is there: `AlreadyExists` instead. Used
/// for the key and the Windows move, where the file already there is the one to keep.
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}{TMP_SUFFIX}", random_hex(4)));
    let result = (|| {
        let mut f = create_private(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        // A hard link fails when the name is taken, so two programs never both win. A disk
        // without hard links gets a plain create-new write.
        match fs::hard_link(&tmp, path) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                let mut f = create_private(path)?;
                f.write_all(bytes)?;
                f.sync_all()?;
            }
            other => other?,
        }
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    result
}

/// How a save's temporary file name ends; leftovers from a crash are deleted by `clean_temp`.
pub const TMP_SUFFIX: &str = ".pftmp";

/// Antivirus and the search indexer briefly hold new files open on Windows, which refuses the
/// rename (access denied, 5, or a sharing violation, 32): try again a few times.
fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) && tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            other => return other,
        }
    }
}

/// Delete temporary files left by saves that a crash interrupted (ours, and an older
/// program's `team.json.tmp`). Only the lock holder runs this, so no save is in progress.
pub fn clean_temp(root: &Path) {
    let mut dirs = vec![root.to_path_buf()];
    if let Ok(entries) = fs::read_dir(root.join("teams")) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(e.path());
            }
        }
    }
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = name.starts_with('.') && name.ends_with(TMP_SUFFIX);
            if (ours || name == "team.json.tmp") && e.file_type().is_ok_and(|t| t.is_file()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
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

/// Take in what another program wrote to a team file: its members and removals, merged as a
/// list swap would, except that no member's address is taken from a file. True if `team` changed.
pub fn merge_saved(team: &mut Team, saved: &Team) -> bool {
    // A sender that is nobody in the team: the merge then never changes a known address.
    let nobody = SecretKey::from_bytes(&[0u8; 32]).public();
    // Removals first, so a member removed in the file is not counted back in.
    team.merge_removed(&saved.removed) | team.merge(&nobody, &saved.members)
}

/// Save a team (making its folder, private, when it is new).
pub fn save_team(dir: &Path, team: &Team) -> Result<(), String> {
    save_team_stamped(dir, team).map(drop)
}

/// `save_team`, giving back the saved file's stamp (see `file_stamp`).
pub fn save_team_stamped(dir: &Path, team: &Team) -> Result<Option<(SystemTime, u64)>, String> {
    let err = |e: std::io::Error| format!("cannot save team in {}: {e}", dir.display());
    folder::make_private_dir(dir).map_err(err)?;
    let json = serde_json::to_vec_pretty(team).expect("a team always serializes");
    let m = write_atomic_meta(&dir.join("team.json"), &json).map_err(err)?;
    Ok(m.modified().ok().map(|t| (t, m.len())))
}

/// The modified time and size of a team file, to notice a write by another program.
pub fn file_stamp(dir: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(dir.join("team.json")).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// A setting that exists only for tests (`POTFRAME_WAIT_SECS`, `POTFRAME_SYNC_SECS`,
/// `POTFRAME_TEST_HOLD_WRITER`, `POTFRAME_TEST_ALLOW_ELEVATED`). Read only in debug builds or
/// with the `test-hooks` feature: a release build ignores them, so nothing can turn off the
/// administrator check or stall the agent by putting them in the user's environment.
pub fn test_setting(name: &str) -> Option<String> {
    if cfg!(debug_assertions) || cfg!(feature = "test-hooks") {
        std::env::var(name).ok()
    } else {
        None
    }
}

/// Something other than the agent's own window should not stop it: write a warning to
/// standard error and ignore a closed window or pipe.
pub fn warn(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// A team on this PC: the folder it lives in and what is in its file.
#[derive(Clone, Debug)]
pub struct Found {
    pub dir: PathBuf,
    pub team: Team,
}

/// The folder for a new team under `root/teams`: its name, or the name with `-` and the
/// first 6 characters of its id when another team already uses that name.
pub fn folder_for(root: &Path, name: &str, id: &str) -> Result<PathBuf, String> {
    let mut safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if safe.is_empty() {
        safe = "team".into();
    }
    let plain = root.join("teams").join(&safe);
    // A folder holding another team, or a damaged file we must not overwrite, is taken.
    match load_team(&plain) {
        Ok(Some(t)) if t.id == id => Ok(plain),
        Ok(None) => Ok(plain),
        _ => Ok(root.join("teams").join(format!("{safe}-{}", short_id(id)))),
    }
}

/// The first 6 characters of a team id. Counts characters, not bytes, so an id from an edited
/// file or the network that is not plain hex cannot make this panic.
pub fn short_id(id: &str) -> &str {
    id.char_indices().nth(6).map_or(id, |(end, _)| &id[..end])
}

/// Every team on this PC, by folder name. Warnings about skipped folders go to standard error.
pub fn list_teams(root: &Path) -> Result<Vec<Found>, String> {
    let teams = root.join("teams");
    let Ok(entries) = fs::read_dir(&teams) else {
        return Ok(vec![]);
    };
    // Only real folders are teams: Explorer's desktop.ini, macOS's .DS_Store or a stray file is skipped.
    let mut dirs = vec![];
    for entry in entries.filter_map(|e| e.ok()) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // Links are not followed out of the private folder; say so, as a team may hide behind one.
        if kind.is_symlink() {
            warn(&format!(
                "warning: skipping {}: a team folder cannot be a link",
                entry.path().display()
            ));
        } else if kind.is_dir() {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    let mut found = vec![];
    for dir in dirs {
        let path = dir.join("team.json");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("team file {}: {e}", path.display())),
        };
        // One damaged team file must not stop the others. It is reported and left as it is.
        match serde_json::from_slice(&bytes) {
            Ok(team) => found.push(Found { dir, team }),
            Err(e) => warn(&format!(
                "warning: skipping team file {}, it is damaged: {e}",
                path.display()
            )),
        }
    }
    Ok(found)
}

/// An older program kept one team in `root/team.json`. Move it to its team folder once
/// (a rename, so it is all or nothing); the key stays where it is. Nothing to do afterwards.
/// Only the lock holder runs this.
pub fn migrate_old_layout(root: &Path) -> Result<(), String> {
    let old = root.join("team.json");
    if !old.exists() {
        return Ok(());
    }
    let bytes = fs::read(&old).map_err(|e| format!("team file {}: {e}", old.display()))?;
    let team: Team = serde_json::from_slice(&bytes)
        .map_err(|e| format!("team file {} is damaged: {e}", old.display()))?;
    let dir = folder_for(root, &team.name, &team.id)?;
    let err =
        |e: std::io::Error| format!("cannot move {} into {}: {e}", old.display(), dir.display());
    folder::make_private_dir(&dir).map_err(err)?;
    fs::rename(&old, dir.join("team.json")).map_err(err)
}

/// What this PC is told about a team it is no longer in.
pub fn removed_notice(team: &Team, me: &EndpointId) -> String {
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

/// Choose one team: by `--team` (a name, or the start of an id), or the only one there is.
/// Every team on this PC counts, those it is out of included (for `members`).
pub fn pick_team(found: &[Found], want: Option<&str>) -> Result<usize, String> {
    pick_among(found, &(0..found.len()).collect::<Vec<_>>(), want)
}

/// Choose one of the teams this PC is still in, for `leave`, `remove` and `run --invite`: the
/// only one, or the one `--team` names. A name that fits only a team this PC left or was
/// removed from says so.
pub fn pick_my_team(found: &[Found], me: &EndpointId, want: Option<&str>) -> Result<usize, String> {
    let mine: Vec<usize> = (0..found.len())
        .filter(|&i| found[i].team.is_member(me))
        .collect();
    const OUT_OF_ALL: &str = "this PC is no longer in any team (potframe-team teams shows them). Ask a member for a new invite code, then run: potframe-team join <your-name>";
    let Some(want) = want else {
        return match (mine.as_slice(), found) {
            ([], [only]) => Err(removed_notice(&only.team, me)),
            ([], [_, _, ..]) => Err(OUT_OF_ALL.into()),
            _ => pick_among(found, &mine, None),
        };
    };
    // A name wins over the start of an id across every team, those this PC is out of included,
    // so an old team's name never lands on another team whose id happens to start with it.
    let named: Vec<usize> = (0..found.len())
        .filter(|&i| found[i].team.name == want)
        .collect();
    let hits = if named.is_empty() {
        (0..found.len())
            .filter(|&i| found[i].team.id.starts_with(want))
            .collect()
    } else {
        named.clone()
    };
    let in_hits: Vec<usize> = hits.iter().copied().filter(|i| mine.contains(i)).collect();
    match (hits.as_slice(), in_hits.as_slice()) {
        // Nothing has that name or id: say which teams can be chosen.
        ([], _) if mine.is_empty() && !found.is_empty() => Err(OUT_OF_ALL.into()),
        ([], _) => pick_among(found, &mine, Some(want)),
        // Only teams this PC is out of: say so.
        ([first, ..], []) => Err(removed_notice(&found[*first].team, me)),
        // A shared name picks the team this PC is in; two of them still need telling apart.
        (_, [one]) if !named.is_empty() => Ok(*one),
        (_, _) if !named.is_empty() => pick_among(found, &in_hits, Some(want)),
        // The start of an id: it has to point at one team, whichever.
        ([one], _) => Ok(*one),
        _ => pick_among(found, &hits, Some(want)),
    }
}

fn pick_among(found: &[Found], among: &[usize], want: Option<&str>) -> Result<usize, String> {
    let describe = |hits: &[usize]| {
        hits.iter()
            .map(|&i| format!("{} ({})", found[i].team.name, short_id(&found[i].team.id)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(want) = want else {
        return match among {
            [] => Err("this PC is not in a team yet".into()),
            [only] => Ok(*only),
            _ => Err(format!(
                "this PC is in several teams, choose one with --team <name>: {}",
                describe(among)
            )),
        };
    };
    let by_name: Vec<usize> = among
        .iter()
        .copied()
        .filter(|&i| found[i].team.name == want)
        .collect();
    let hits = if by_name.is_empty() {
        among
            .iter()
            .copied()
            .filter(|&i| found[i].team.id.starts_with(want))
            .collect()
    } else {
        by_name
    };
    match hits.len() {
        0 if among.is_empty() => Err("this PC is not in a team yet".into()),
        0 => Err(format!(
            "no team matches {want}; this PC is in: {}",
            describe(among)
        )),
        1 => Ok(hits[0]),
        _ => Err(format!(
            "several teams match {want}, use the start of an id: {}",
            describe(&hits)
        )),
    }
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
            joined: 0,
        }
    }

    fn invites(expires: u64) -> Invites {
        let mut i = Invites::default();
        i.open(
            "team1",
            Pending {
                secret: "s3cret".into(),
                expires,
            },
        );
        i
    }

    #[test]
    fn short_id_counts_characters_not_bytes() {
        assert_eq!(short_id("0123456789abcdef"), "012345");
        assert_eq!(short_id("abc"), "abc");
        assert_eq!(short_id(""), "");
        assert_eq!(short_id("ééééééé"), "éééééé"); // 2-byte characters: no panic
    }

    #[test]
    fn a_join_answer_is_only_kept_for_the_right_team_with_both_pcs_in_it() {
        let (alice, bob) = (id(), id());
        let mut team = Team::new("studio", "alice", alice);
        team.add_joined("bob".into(), EndpointAddr::new(bob), 100);
        let tid = team.id.clone();
        assert_eq!(check_joined(&team, &tid, &alice, &bob), Ok(()));
        // Another team than the code was for.
        assert!(
            check_joined(&team, "0123ab", &alice, &bob)
                .unwrap_err()
                .contains("different team")
        );
        // Not a hex id, even if code and answer agree.
        let mut odd = team.clone();
        odd.id = "é".repeat(8);
        let oid = odd.id.clone();
        assert!(
            check_joined(&odd, &oid, &alice, &bob)
                .unwrap_err()
                .contains("different team")
        );
        // The inviter is not in the team it sent.
        assert!(
            check_joined(&team, &tid, &id(), &bob)
                .unwrap_err()
                .contains("inviter is not")
        );
        // We are not in it: never added, or a removal that is not older than the join (a tie).
        assert!(
            check_joined(&team, &tid, &alice, &id())
                .unwrap_err()
                .contains("did not add")
        );
        team.remove("bob", &alice, 100).unwrap();
        assert!(
            check_joined(&team, &tid, &alice, &bob)
                .unwrap_err()
                .contains("did not add")
        );
    }

    #[test]
    fn stray_files_and_a_damaged_team_do_not_hide_the_other_teams() {
        let root = tempdir().unwrap();
        let me = id();
        for name in ["class", "studio"] {
            let team = Team::new(name, "alice", me);
            save_team(&folder_for(root.path(), name, &team.id).unwrap(), &team).unwrap();
        }
        let teams = root.path().join("teams");
        fs::write(teams.join(".DS_Store"), b"x").unwrap();
        fs::write(teams.join("desktop.ini"), b"x").unwrap();
        fs::create_dir(teams.join("empty")).unwrap();
        assert_eq!(list_teams(root.path()).unwrap().len(), 2);
        // A broken team file: that team is skipped and left as it is, the other still loads.
        fs::write(teams.join("class/team.json"), b"{ not json").unwrap();
        let found = list_teams(root.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].team.name, "studio");
        assert_eq!(
            fs::read(teams.join("class/team.json")).unwrap(),
            b"{ not json"
        );
        // A new team named like the damaged one goes next to it, never over it.
        assert_eq!(
            folder_for(root.path(), "class", "abcdef0123").unwrap(),
            teams.join("class-abcdef")
        );
    }

    #[test]
    fn fresh_code_works_once_and_stays_used_until_it_would_expire() {
        let mut i = invites(1000);
        assert_eq!(i.check("s3cret", 500), Ok("team1".into()));
        i.use_up("s3cret");
        assert!(i.check("s3cret", 500).unwrap_err().contains("already used"));
        assert!(i.check("s3cret", 999).unwrap_err().contains("already used"));
        assert!(i.check("s3cret", 1001).unwrap_err().contains("not a valid"));
    }

    #[test]
    fn a_checked_code_is_not_used_up_until_the_join_is_saved() {
        let mut i = invites(1000);
        assert!(i.check("s3cret", 500).is_ok());
        assert!(
            i.check("s3cret", 500).is_ok(),
            "a failed save keeps the code"
        );
    }

    #[test]
    fn expired_code_is_refused() {
        let mut i = invites(1000);
        assert!(i.check("s3cret", 1001).unwrap_err().contains("expired"));
    }

    #[test]
    fn wrong_secret_is_refused_and_does_not_use_up_the_invite() {
        let mut i = invites(1000);
        assert!(i.check("nope", 500).unwrap_err().contains("not a valid"));
        assert_eq!(i.check("s3cret", 500), Ok("team1".into()));
    }

    #[test]
    fn one_open_invite_per_team_and_joins_are_matched_by_secret() {
        let mut i = invites(1000);
        let p = |s: &str| Pending {
            secret: s.into(),
            expires: 1000,
        };
        i.open("team2", p("other"));
        assert_eq!(i.check("other", 1), Ok("team2".into()));
        assert_eq!(i.check("s3cret", 1), Ok("team1".into()));
        // A new invite for team1 replaces the old one.
        i.open("team1", p("newer"));
        assert!(i.check("s3cret", 1).unwrap_err().contains("not a valid"));
        assert_eq!(i.check("newer", 1), Ok("team1".into()));
        i.close("team1");
        assert!(i.check("newer", 1).is_err());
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
            joined: 0,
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

    fn team_of_three() -> (Team, EndpointId, EndpointId, EndpointId) {
        let (a, b, c) = (id(), id(), id());
        let mut team = Team::new("t", "alice", a);
        team.merge(&b, &[member("bob", b), member("carol", c)]);
        (team, a, b, c)
    }

    #[test]
    fn removed_member_is_no_longer_a_member() {
        let (mut team, a, b, c) = team_of_three();
        team.remove("bob", &a, 100).unwrap();
        assert!(!team.is_member(&b));
        assert!(team.is_member(&c) && team.is_member(&a));
    }

    #[test]
    fn cannot_remove_yourself_or_a_stranger() {
        let (mut team, a, _, _) = team_of_three();
        assert!(
            team.remove("alice", &a, 100)
                .unwrap_err()
                .contains("yourself")
        );
        assert!(
            team.remove("dave", &a, 100)
                .unwrap_err()
                .contains("no member")
        );
        assert!(team.removed.is_empty());
    }

    #[test]
    fn leaving_is_a_removal_of_yourself_and_spreads_like_one() {
        let (mut team, a, b, c) = team_of_three();
        let mut bobs = team.clone();
        bobs.leave(&b, 100).unwrap();
        assert!(!bobs.is_member(&b));
        assert!(team.merge_removed(&bobs.removed));
        assert!(!team.is_member(&b) && team.is_member(&a) && team.is_member(&c));
        // Leaving twice, or after being removed, is refused.
        assert!(bobs.leave(&b, 200).unwrap_err().contains("not in team"));
        assert!(team.leave(&b, 200).is_err());
    }

    #[test]
    fn joining_again_after_leaving_makes_a_member_again() {
        let (mut team, _, b, _) = team_of_three();
        team.leave(&b, 100).unwrap();
        team.add_joined("bob".into(), EndpointAddr::new(b), 150);
        assert!(team.is_member(&b));
    }

    #[test]
    fn removal_spreads_and_the_newest_wins() {
        let (mut team, a, b, _) = team_of_three();
        let mut other = team.clone();
        other.remove("bob", &a, 100).unwrap();
        assert!(team.merge_removed(&other.removed));
        assert!(!team.is_member(&b));
        assert!(!team.merge_removed(&other.removed)); // nothing new the second time
        assert!(team.merge_removed(&[Removed {
            id: b,
            at: 200,
            left: false,
        }]));
        assert_eq!(team.removed[0].at, 200);
    }

    #[test]
    fn rejoining_after_removal_beats_the_removal() {
        let (mut team, a, b, _) = team_of_three();
        team.remove("bob", &a, 100).unwrap();
        team.add_joined("bob".into(), EndpointAddr::new(b), 150);
        assert!(team.is_member(&b));
        // another PC that only knows the removal learns of the rejoin
        let (mut stale, _, _, _) = (team.clone(), 0, 0, 0);
        stale.members[1].joined = 0;
        assert!(!stale.is_member(&b));
        assert!(stale.merge(&a, &team.members));
        assert!(stale.is_member(&b));
    }

    #[test]
    fn old_team_files_without_removals_still_load() {
        let (team, ..) = team_of_three();
        let mut json: serde_json::Value = serde_json::to_value(&team).unwrap();
        json.as_object_mut().unwrap().remove("removed");
        for m in json["members"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("joined");
        }
        let old: Team = serde_json::from_value(json).unwrap();
        assert!(old.removed.is_empty() && old.members.len() == 3);
    }

    #[test]
    fn a_file_written_by_another_program_is_merged_without_taking_addresses() {
        let (mut running, a, b, c) = team_of_three();
        // An older program removed bob, added dave and wrote a new address for carol.
        let mut on_disk = running.clone();
        on_disk.remove("bob", &a, 100).unwrap();
        let d = id();
        on_disk.add_joined("dave".into(), EndpointAddr::new(d), 100);
        on_disk.members[2].addr = EndpointAddr::new(c).with_ip_addr("10.0.0.9:1".parse().unwrap());
        assert!(merge_saved(&mut running, &on_disk));
        assert!(!running.is_member(&b) && running.is_member(&d));
        assert_eq!(running.addr_of(&c).unwrap().ip_addrs().count(), 0);
        assert!(
            !merge_saved(&mut running, &on_disk),
            "nothing new the second time"
        );
    }

    #[test]
    fn a_save_leaves_no_temporary_file_and_a_leftover_one_is_ignored() {
        let dir = tempdir().unwrap();
        let team = Team::new("studio", "alice", id());
        save_team(dir.path(), &team).unwrap();
        let names = || -> Vec<String> {
            fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(), ["team.json"]);
        // An interrupted save, by us or by an older program.
        fs::write(dir.path().join("team.json.tmp"), b"{ half").unwrap();
        fs::write(dir.path().join(format!(".team.json.ab{TMP_SUFFIX}")), b"").unwrap();
        assert_eq!(load_team(dir.path()).unwrap().unwrap().id, team.id);
        save_team(dir.path(), &team).unwrap();
        clean_temp(dir.path());
        assert_eq!(names(), ["team.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn folder_and_files_are_private_and_fixed_when_too_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let home = dir.path().join("potframe");
        load_or_create_key(&home).unwrap();
        save_team(&home, &Team::new("t", "alice", id())).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home), 0o700);
        assert_eq!(mode(&home.join("key")), 0o600);
        assert_eq!(mode(&home.join("team.json")), 0o600);
        // someone loosens them; the lock holder's walk puts it right
        fs::set_permissions(home.join("key"), fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o755)).unwrap();
        secure_tree(&home).unwrap();
        assert_eq!(mode(&home.join("key")), 0o600);
        assert_eq!(mode(&home), 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn the_whole_tree_of_team_folders_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let home = dir.path().join("potframe");
        load_or_create_key(&home).unwrap();
        let team = Team::new("studio", "alice", id());
        let folder = folder_for(&home, "studio", &team.id).unwrap();
        save_team(&folder, &team).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        for p in [&home, &home.join("teams"), &folder] {
            assert_eq!(mode(p), 0o700, "{}", p.display());
        }
        assert_eq!(mode(&folder.join("team.json")), 0o600);
        // loosened by hand, fixed by the lock holder's walk
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(folder.join("team.json"), fs::Permissions::from_mode(0o644)).unwrap();
        secure_tree(&home).unwrap();
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&folder.join("team.json")), 0o600);
        // Only the top folder: what is inside is not touched.
        fs::set_permissions(folder.join("team.json"), fs::Permissions::from_mode(0o644)).unwrap();
        folder::secure_top(&home).unwrap();
        assert_eq!(mode(&folder.join("team.json")), 0o644);
    }

    #[test]
    fn a_new_file_never_replaces_one_that_is_there() {
        let dir = tempdir().unwrap();
        let key = dir.path().join("key");
        write_new(&key, b"first").unwrap();
        let e = write_new(&key, b"second").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&key).unwrap(), b"first");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temporary file left"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_data_folder_that_is_a_link_is_made_private_through_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let real = dir.path().join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("key"), [1u8; 32]).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(real.join("key"), fs::Permissions::from_mode(0o644)).unwrap();
        let link = dir.path().join("pf");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        secure_tree(&link).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&real), mode(&real.join("key"))), (0o700, 0o600));
    }

    #[cfg(unix)]
    #[test]
    fn a_private_folder_is_looked_at_without_changing_any_file() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempdir().unwrap();
        let home = dir.path().join("potframe");
        load_or_create_key(&home).unwrap();
        secure_tree(&home).unwrap();
        let ctime = || fs::metadata(home.join("key")).unwrap().ctime_nsec();
        let before = (ctime(), fs::metadata(&home).unwrap().ctime_nsec());
        std::thread::sleep(std::time::Duration::from_millis(20));
        secure_tree(&home).unwrap();
        assert_eq!(before, (ctime(), fs::metadata(&home).unwrap().ctime_nsec()));
    }

    #[test]
    fn folder_names_use_the_team_name_and_an_id_suffix_on_a_clash() {
        let dir = tempdir().unwrap();
        let (first, second) = (
            Team::new("studio", "a", id()),
            Team::new("studio", "a", id()),
        );
        let one = folder_for(dir.path(), "studio", &first.id).unwrap();
        assert_eq!(one, dir.path().join("teams").join("studio"));
        save_team(&one, &first).unwrap();
        // The same team keeps its folder; another with the same name gets the suffix.
        assert_eq!(folder_for(dir.path(), "studio", &first.id).unwrap(), one);
        let two = folder_for(dir.path(), "studio", &second.id).unwrap();
        assert_eq!(
            two.file_name().unwrap().to_string_lossy(),
            format!("studio-{}", &second.id[..6])
        );
        // Characters that do not belong in a folder name are replaced.
        let odd = folder_for(dir.path(), "a/b c", "0123456789").unwrap();
        assert_eq!(odd.file_name().unwrap().to_string_lossy(), "a-b-c");
    }

    #[test]
    fn an_old_team_file_moves_once_and_the_key_stays() {
        let dir = tempdir().unwrap();
        let key = load_or_create_key(dir.path()).unwrap().to_bytes();
        let team = Team::new("studio", "alice", id());
        fs::write(
            dir.path().join("team.json"),
            serde_json::to_vec(&team).unwrap(),
        )
        .unwrap();
        migrate_old_layout(dir.path()).unwrap();
        let found = list_teams(dir.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].team.id, team.id);
        assert!(!dir.path().join("team.json").exists());
        assert_eq!(fs::read(dir.path().join("key")).unwrap(), key);
        // A second start finds nothing to move.
        migrate_old_layout(dir.path()).unwrap();
        assert_eq!(list_teams(dir.path()).unwrap().len(), 1);
    }

    fn found(name: &str, id: &str) -> Found {
        let mut team = Team::new(name, "me", self::id());
        team.id = id.into();
        Found {
            dir: PathBuf::from(name),
            team,
        }
    }

    #[test]
    fn picking_a_team_by_name_by_id_start_or_the_only_one() {
        assert!(pick_team(&[], None).unwrap_err().contains("not in a team"));
        let one = [found("studio", "aaaaaa1")];
        assert_eq!(pick_team(&one, None), Ok(0));
        assert_eq!(pick_team(&one, Some("studio")), Ok(0));
        assert!(
            pick_team(&one, Some("nope"))
                .unwrap_err()
                .contains("no team matches")
        );
        let teams = [
            found("studio", "aaaaaa1"),
            found("studio", "bbbbbb2"),
            found("class", "cccccc3"),
        ];
        assert!(
            pick_team(&teams, None)
                .unwrap_err()
                .contains("several teams")
        );
        assert_eq!(pick_team(&teams, Some("class")), Ok(2));
        assert_eq!(pick_team(&teams, Some("bbb")), Ok(1));
        let err = pick_team(&teams, Some("studio")).unwrap_err();
        assert!(err.contains("aaaaaa") && err.contains("bbbbbb"), "{err}");
    }

    #[test]
    fn only_teams_this_pc_is_still_in_are_picked_for_leave_remove_and_invite() {
        let me = id();
        let mine = |name: &str, team_id: &str| {
            let mut team = Team::new(name, "me", me);
            team.id = team_id.into();
            Found {
                dir: PathBuf::from(name),
                team,
            }
        };
        let mut teams = vec![mine("test", "b6479d1"), mine("test-01", "9949831")];
        teams[0].team.leave(&me, 100).unwrap();
        // Without --team: the one team still this PC's, not a list with the one it left.
        assert_eq!(pick_my_team(&teams, &me, None), Ok(1));
        assert_eq!(pick_my_team(&teams, &me, Some("test-01")), Ok(1));
        // Naming the team it left says so, by name or by id.
        for want in ["test", "b64"] {
            let err = pick_my_team(&teams, &me, Some(want)).unwrap_err();
            assert!(err.contains("This PC left team test "), "{want}: {err}");
        }
        // `members` still reaches every team.
        assert_eq!(pick_team(&teams, Some("test")), Ok(0));
        // Out of every team: the only one, or the one named, is told apart.
        teams[1].team.leave(&me, 100).unwrap();
        let err = pick_my_team(&teams, &me, None).unwrap_err();
        assert!(err.contains("no longer in any team"), "{err}");
        let err = pick_my_team(&teams, &me, Some("test-01")).unwrap_err();
        assert!(err.contains("left team test-01"), "{err}");
        let err = pick_my_team(&teams[1..], &me, None).unwrap_err();
        assert!(err.contains("left team test-01"), "{err}");
        // A name shared by a team it is in and one it left picks the one it is in.
        let mut same = vec![mine("studio", "aaaaaa1"), mine("studio", "bbbbbb2")];
        same[0].team.leave(&me, 100).unwrap();
        assert_eq!(pick_my_team(&same, &me, Some("studio")), Ok(1));
        // A name of a team it was removed from wins over the start of another team's id.
        let mut hexes = vec![mine("01", "f00f001"), mine("render", "01a3b4c")];
        hexes[0].team.remove("me", &id(), 100).unwrap();
        let err = pick_my_team(&hexes, &me, Some("01")).unwrap_err();
        assert!(err.contains("was removed from team 01"), "{err}");
        assert_eq!(pick_my_team(&hexes, &me, Some("01a")), Ok(1));
        // The start of an id that fits an old team and a current one needs more of the id.
        let mut ids = vec![mine("old", "b64aaaa"), mine("new", "b12bbbb")];
        ids[0].team.leave(&me, 100).unwrap();
        let err = pick_my_team(&ids, &me, Some("b")).unwrap_err();
        assert!(err.contains("several teams match"), "{err}");
        assert_eq!(pick_my_team(&ids, &me, Some("b1")), Ok(1));
        assert!(
            pick_my_team(&[], &me, None)
                .unwrap_err()
                .contains("not in a team yet")
        );
    }

    #[test]
    fn left_and_removed_are_told_apart_and_a_later_removal_replaces_a_leave() {
        let (mut team, a, b, _) = team_of_three();
        team.leave(&b, 100).unwrap();
        assert!(team.left_by(&b) && !team.left_by(&a));
        // Someone removes him after he rejoined: now he was removed, not left.
        team.add_joined("bob".into(), EndpointAddr::new(b), 150);
        assert!(!team.left_by(&b));
        team.remove("bob", &a, 200).unwrap();
        assert!(!team.is_member(&b) && !team.left_by(&b));
    }
}
