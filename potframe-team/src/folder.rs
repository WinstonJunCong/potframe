//! The data folder itself: where it is, that it is private and this user's, that it sits on
//! this PC's own disk, the lock that decides who writes, and the one-time Windows move.
//!
//! Behaviour: openspec/changes/add-team-agent/specs/team-agent/spec.md

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// Where this PC keeps its key and teams: `POTFRAME_HOME`, else the system's place.
pub fn data_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("POTFRAME_HOME").filter(|h| !h.is_empty());
    choose_dir(home.map(PathBuf::from), system_dir())
}

/// `POTFRAME_HOME` wins; without it the system's place, and an error rather than a
/// `potframe` folder made wherever the command was run.
pub fn choose_dir(home: Option<PathBuf>, system: Option<PathBuf>) -> Result<PathBuf, String> {
    match (home, system) {
        (Some(home), _) => Ok(home),
        (None, Some(dir)) => Ok(dir),
        (None, None) if cfg!(windows) => Err(
            "cannot find this account's local application data folder; set POTFRAME_HOME to a folder on this PC".into(),
        ),
        (None, None) => {
            Err("cannot find your home folder; set POTFRAME_HOME to a folder on this PC".into())
        }
    }
}

#[cfg(windows)]
fn system_dir() -> Option<PathBuf> {
    crate::win::local_app_data().map(|d| d.join("potframe"))
}

#[cfg(not(windows))]
fn system_dir() -> Option<PathBuf> {
    let set = |v: &str| {
        std::env::var_os(v)
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
    };
    match set("XDG_DATA_HOME") {
        Some(x) if x.is_absolute() => Some(x.join("potframe")),
        _ => set("HOME")
            .filter(|h| h.is_absolute())
            .map(|h| h.join(".local/share/potframe")),
    }
}

/// Make the data folder and only the folder itself private: no file inside is touched, and
/// nothing changes when it already is. Runs before the lock, so a command that only asks
/// the agent changes nothing in the folder.
pub fn secure_top(dir: &Path) -> Result<(), String> {
    let err = |e: io::Error| format!("cannot make {} private: {e}", dir.display());
    make_private_dir(dir).map_err(err)?;
    crate::lock_down(dir, false).map_err(err)
}

/// `mkdir -p`, and on Linux a new folder is 0700 from the start.
pub fn make_private_dir(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Linux: a data folder that belongs to another account (for example after `sudo -E`) is
/// refused before anything is changed in it.
#[cfg(unix)]
pub fn check_owner(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    match fs::metadata(dir) {
        Ok(m) => owner_ok(m.uid(), my_uid(), dir),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("data folder {}: {e}", dir.display())),
    }
}

#[cfg(unix)]
pub fn my_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

#[cfg(unix)]
fn owner_ok(owner: u32, me: u32, dir: &Path) -> Result<(), String> {
    if owner == me {
        return Ok(());
    }
    Err(format!(
        "the data folder {} belongs to another user (uid {owner}, you are {me}); run potframe-team as that user, without sudo",
        dir.display()
    ))
}

// ---- the data folder belongs on this PC's own disk ----

/// A warning when the data folder is on a network drive or, under WSL, on the Windows disk.
/// Scenes and renders may be anywhere; this is only about PotFrame's own folder.
pub fn disk_warning(dir: &Path) -> Option<String> {
    let path = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let kind = place_of(&path)?;
    Some(match kind {
        Place::Network => format!(
            "warning: the data folder {} is on a network drive. Keep it on this PC's own disk: two PCs using one folder run with the same key and overwrite each other's team files. Set POTFRAME_HOME to a local folder (project files on a shared drive are fine).",
            dir.display()
        ),
        Place::WindowsDisk => format!(
            "warning: the data folder {} is on the Windows disk. A Windows copy of potframe-team could use the same folder at the same time without seeing this one's lock; keep it inside WSL, for example in ~/.local/share/potframe.",
            dir.display()
        ),
    })
}

#[derive(Debug, PartialEq)]
pub enum Place {
    Network,
    WindowsDisk,
}

#[cfg(windows)]
fn place_of(path: &Path) -> Option<Place> {
    match windows_root(&path.to_string_lossy())? {
        Root::Network => Some(Place::Network),
        Root::Drive(letter) => crate::win::drive_is_remote(letter).then_some(Place::Network),
    }
}

#[cfg(not(windows))]
fn place_of(path: &Path) -> Option<Place> {
    // Lossy: one mount point anywhere with a name that is not UTF-8 must not hide the rest.
    let info = String::from_utf8_lossy(&fs::read("/proc/self/mountinfo").ok()?).into_owned();
    mount_place(&info, &path.to_string_lossy())
}

#[derive(Debug, PartialEq)]
pub enum Root {
    Network,
    Drive(char),
}

/// What a Windows path starts with: a network share (`\\server\share`, `\\?\UNC\...`) or a
/// drive letter (`C:\`, `\\?\C:\`).
pub fn windows_root(path: &str) -> Option<Root> {
    let p = path.replace('/', "\\");
    let rest = p.strip_prefix(r"\\?\").or_else(|| p.strip_prefix(r"\\.\"));
    let p = match rest {
        Some(r) if r.len() >= 4 && r[..4].eq_ignore_ascii_case(r"UNC\") => {
            return Some(Root::Network);
        }
        Some(r) => r,
        None if p.starts_with(r"\\") => return Some(Root::Network),
        None => &p,
    };
    let mut chars = p.chars();
    match (chars.next(), chars.next()) {
        (Some(c), Some(':')) if c.is_ascii_alphabetic() => {
            Some(Root::Drive(c.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// File system types that live on another machine.
const NETWORK_FS: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "fuse.sshfs",
    "fuse.gvfsd-fuse",
    "fuse.rclone",
    "fuse.s3fs",
    "davfs",
    "ceph",
    "glusterfs",
    "afs",
    "lustre",
];

/// Where `path` lives, from `/proc/self/mountinfo` text: the mount with the longest mount
/// point that contains it decides.
/// shortcut: only known network file system types are detected; extend NETWORK_FS if someone hits one that is missing.
pub fn mount_place(mountinfo: &str, path: &str) -> Option<Place> {
    let mut best: Option<(usize, String, String, String)> = None;
    for line in mountinfo.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let Some(dash) = fields.iter().position(|f| *f == "-") else {
            continue;
        };
        let (Some(point), Some(fstype)) = (fields.get(4), fields.get(dash + 1)) else {
            continue;
        };
        let source = fields.get(dash + 2).copied().unwrap_or("");
        let point = unescape(point);
        let inside = path == point
            || point == "/"
            || path
                .strip_prefix(&point)
                .is_some_and(|rest| rest.starts_with('/'));
        if inside && best.as_ref().is_none_or(|(len, ..)| point.len() >= *len) {
            best = Some((point.len(), point, fstype.to_string(), source.to_string()));
        }
    }
    let (_, point, fstype, source) = best?;
    if NETWORK_FS.contains(&fstype.as_str()) {
        return Some(Place::Network);
    }
    let wsl_drive = point
        .strip_prefix("/mnt/")
        .is_some_and(|d| d.len() == 1 && d.chars().all(|c| c.is_ascii_alphabetic()));
    // WSL mounts Windows drives as drvfs (shown as type 9p with source drvfs, or type drvfs),
    // under /mnt/<letter> unless wsl.conf moves them.
    if fstype == "drvfs" || (fstype == "9p" && (wsl_drive || source == "drvfs")) {
        return Some(Place::WindowsDisk);
    }
    None
}

/// mountinfo writes a space as `\040` (and tab, newline and backslash the same way).
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let code = b.get(i + 1..i + 4).and_then(|d| {
            std::str::from_utf8(d)
                .ok()
                .and_then(|d| u8::from_str_radix(d, 8).ok())
        });
        match code {
            Some(c) if b[i] == b'\\' => {
                out.push(c);
                i += 4;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- the lock ----

pub const LOCK_FILE: &str = "agent.lock";

/// An exclusive lock on `agent.lock`, held while this value lives (and by nobody else: the
/// handle is not passed on to child processes). The file is never deleted or replaced.
#[derive(Debug)]
pub struct Lock {
    // Held, not read: closing it releases the lock.
    #[cfg_attr(not(unix), allow(dead_code))]
    file: File,
    #[cfg(unix)]
    path: PathBuf,
}

impl Lock {
    /// Take the lock if nobody holds it. `Ok(None)` means another program has it.
    pub fn try_take(root: &Path) -> io::Result<Option<Lock>> {
        let path = root.join(LOCK_FILE);
        // A file deleted and made again between our open and our lock is a different file:
        // start over until the one we locked is the one at the path.
        for _ in 0..5 {
            let file = open_lock_file(&path)?;
            match file.try_lock() {
                Ok(()) => {}
                Err(fs::TryLockError::WouldBlock) => return Ok(None),
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
            let lock = Lock {
                file,
                #[cfg(unix)]
                path: path.clone(),
            };
            if lock.still_at_path() {
                return Ok(Some(lock));
            }
        }
        Err(io::Error::other(format!(
            "{} keeps being replaced",
            path.display()
        )))
    }

    /// The file we hold is still the one at `agent.lock` (Linux: someone may delete it and
    /// make a new one; Windows: it cannot be deleted while it is open).
    pub fn still_at_path(&self) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            match (self.file.metadata(), fs::metadata(&self.path)) {
                (Ok(held), Ok(now)) => held.dev() == now.dev() && held.ino() == now.ino(),
                _ => false,
            }
        }
        #[cfg(not(unix))]
        true
    }
}

#[cfg(unix)]
fn open_lock_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
}

// No delete sharing: nobody can delete or rename the file while a program has it open.
#[cfg(windows)]
fn open_lock_file(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(path)
}

// ---- the one-time move from the roaming %APPDATA% folder (Windows) ----

/// Move the data from the old roaming folder `old` into `new`, which this program already
/// made private and holds the lock of. Teams first, the key last, each through a temporary
/// file forced to disk, so a key in `new` means the move finished; a crash anywhere is
/// finished on the next start. Returns what to tell the user. The paths are passed in so
/// tests can use temporary folders; only Windows calls it for real.
pub fn move_old_folder(
    old: &Path,
    new: &Path,
    computer: &str,
    roaming: bool,
) -> Result<Vec<String>, String> {
    let err = |e: io::Error| format!("cannot move {} to {}: {e}", old.display(), new.display());
    // Only a missing file counts as missing: a key that cannot be read just now (antivirus, a
    // sharing violation) stops the move rather than leave the teams without it.
    let read = |p: PathBuf| match fs::read(&p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let old_key = read(old.join("key")).map_err(err)?;
    let new_key = read(new.join("key")).map_err(err)?;
    let left = old_key.is_some()
        || old.join("teams").try_exists().map_err(err)?
        || old.join("team.json").try_exists().map_err(err)?;
    if !left {
        return Ok(vec![]);
    }
    // This PC already has a key of its own: the old folder belongs to another identity.
    if new_key.is_some() && new_key != old_key {
        return Ok(vec![]);
    }
    // A copy that roamed in before another computer's move reached the server (with or without
    // its key, if that computer stopped half way through deleting): not ours to take.
    let moved_by = fs::read_to_string(old.join("moved.txt")).unwrap_or_default();
    let moved_by = moved_by.trim();
    if !moved_by.is_empty() && !moved_by.eq_ignore_ascii_case(computer) {
        if new_key.is_some() || old_key.is_none() {
            return Ok(vec![]);
        }
        return Ok(vec![format!(
            "The teams in {} belong to the computer {moved_by}, which already moved them. This PC needs its own key: ask a member for a fresh invite code, then run: potframe-team join <your-name>",
            old.display()
        )]);
    }
    copy_missing(&old.join("teams"), &new.join("teams")).map_err(err)?;
    if old.join("team.json").try_exists().map_err(err)? {
        copy_file(&old.join("team.json"), &new.join("team.json")).map_err(err)?;
    }
    if old_key.is_some() {
        copy_file(&old.join("key"), &new.join("key")).map_err(err)?;
    }
    crate::write_atomic(&old.join("moved.txt"), computer.as_bytes()).map_err(err)?;
    // Everything is in place: only now does the old copy go, the key last, so a crash here
    // leaves the old key with moved.txt next to it and never teams without their key.
    match fs::remove_dir_all(old.join("teams")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(err(e)),
        _ => {}
    }
    for gone in ["team.json", "key"] {
        match fs::remove_file(old.join(gone)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(err(e)),
            _ => {}
        }
    }
    let mut notes = vec![format!(
        "Moved PotFrame's data folder from {} to {}, which Windows does not copy between PCs.",
        old.display(),
        new.display()
    )];
    if roaming {
        notes.push(
            "This account has a roaming profile, so another PC may still hold a copy of this PC's key. On any other PC that uses this account, move its %LOCALAPPDATA%\\potframe folder aside and join the teams again with fresh invite codes."
                .into(),
        );
    }
    Ok(notes)
}

/// Copy every file under `from` that `to` lacks; never overwrite. Links are not followed.
fn copy_missing(from: &Path, to: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(from) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    make_private_dir(to)?;
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_missing(&entry.path(), &target)?;
        } else if kind.is_file() {
            copy_file(&entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Copy unless `to` is there: what is already in the new folder (from an earlier, cut-short move
/// or another program moving at the same moment) is never replaced.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    match crate::write_new(to, &fs::read(from)?) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn potframe_home_wins_and_no_folder_means_an_error() {
        let home = PathBuf::from("/data/pf");
        let sys = PathBuf::from("/sys/pf");
        assert_eq!(choose_dir(Some(home.clone()), Some(sys.clone())), Ok(home));
        assert_eq!(choose_dir(None, Some(sys.clone())), Ok(sys));
        assert!(choose_dir(None, None).is_err());
    }

    const MOUNTS: &str = "\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
30 22 0:40 / /home/winst/net rw shared:5 - nfs4 server:/export rw
31 30 8:2 / /home/winst/net/local rw - ext4 /dev/sdb1 rw
32 22 0:41 / /mnt/c rw - 9p drvfs rw
36 22 0:45 / /d rw - 9p drvfs rw
33 22 0:42 / /run/user/1000/gvfs rw - fuse.gvfsd-fuse gvfsd-fuse rw
34 22 0:43 / /srv/smb\\040share rw - cifs //nas/share rw
35 22 0:44 / /mnt/wsl rw - 9p none rw
";

    #[test]
    fn mount_types_decide_the_place() {
        let at = |p| mount_place(MOUNTS, p);
        assert_eq!(at("/home/winst/.local/share/potframe"), None);
        assert_eq!(at("/home/winst/net/pf"), Some(Place::Network));
        // A local disk mounted inside the network one is local.
        assert_eq!(at("/home/winst/net/local/pf"), None);
        assert_eq!(at("/home/winst/netx"), None, "a name prefix is not inside");
        assert_eq!(at("/mnt/c/Users/winst/pf"), Some(Place::WindowsDisk));
        assert_eq!(
            at("/mnt/wsl/pf"),
            None,
            "WSL's own 9p mount is not the Windows disk"
        );
        assert_eq!(
            at("/d/pf"),
            Some(Place::WindowsDisk),
            "a drive moved by wsl.conf"
        );
        assert_eq!(at("/run/user/1000/gvfs/smb/pf"), Some(Place::Network));
        assert_eq!(at("/srv/smb share/pf"), Some(Place::Network));
    }

    #[test]
    fn windows_paths_tell_shares_from_drives() {
        assert_eq!(windows_root(r"\\server\share\pf"), Some(Root::Network));
        assert_eq!(
            windows_root(r"\\?\UNC\server\share\pf"),
            Some(Root::Network)
        );
        assert_eq!(windows_root(r"\\?\unc\server\share"), Some(Root::Network));
        assert_eq!(windows_root(r"\\localhost\C$\pf"), Some(Root::Network));
        assert_eq!(windows_root(r"\\?\C:\Users\pf"), Some(Root::Drive('C')));
        assert_eq!(windows_root(r"d:\pf"), Some(Root::Drive('D')));
        assert_eq!(windows_root("relative"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_of_another_user_is_refused() {
        let dir = Path::new("/x");
        assert!(owner_ok(1000, 1000, dir).is_ok());
        let err = owner_ok(1000, 0, dir).unwrap_err();
        assert!(err.contains("belongs to another user"), "{err}");
    }

    #[test]
    fn the_lock_is_held_once_and_its_file_stays() {
        let dir = tempdir().unwrap();
        let first = Lock::try_take(dir.path()).unwrap().expect("free");
        assert!(Lock::try_take(dir.path()).unwrap().is_none());
        drop(first);
        assert!(dir.path().join(LOCK_FILE).exists());
        assert!(Lock::try_take(dir.path()).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn the_lock_is_not_passed_on_to_child_processes() {
        use std::os::fd::AsRawFd;
        let dir = tempdir().unwrap();
        let held = Lock::try_take(dir.path()).unwrap().unwrap();
        // SAFETY: F_GETFD only reads the flags of a descriptor we own.
        let flags = unsafe { libc::fcntl(held.file.as_raw_fd(), libc::F_GETFD) };
        assert_ne!(flags & libc::FD_CLOEXEC, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_file_deleted_and_made_again_is_noticed() {
        let dir = tempdir().unwrap();
        let held = Lock::try_take(dir.path()).unwrap().unwrap();
        fs::remove_file(dir.path().join(LOCK_FILE)).unwrap();
        assert!(!held.still_at_path(), "deleted");
        fs::write(dir.path().join(LOCK_FILE), b"").unwrap();
        assert!(!held.still_at_path(), "made again: another file");
    }

    fn old_folder(old: &Path) {
        fs::create_dir_all(old.join("teams/studio")).unwrap();
        fs::write(old.join("teams/studio/team.json"), b"{studio}").unwrap();
        fs::create_dir_all(old.join("teams/class")).unwrap();
        fs::write(old.join("teams/class/team.json"), b"{class}").unwrap();
        fs::write(old.join("key"), [7u8; 32]).unwrap();
    }

    #[test]
    fn a_full_move_puts_everything_in_the_new_folder_once() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        let notes = move_old_folder(o.path(), n.path(), "PC-1", false).unwrap();
        assert!(notes[0].contains("Moved"), "{notes:?}");
        assert_eq!(fs::read(n.path().join("key")).unwrap(), [7u8; 32]);
        assert_eq!(
            fs::read(n.path().join("teams/class/team.json")).unwrap(),
            b"{class}"
        );
        assert!(!o.path().join("key").exists() && !o.path().join("teams").exists());
        assert_eq!(
            fs::read_to_string(o.path().join("moved.txt")).unwrap(),
            "PC-1"
        );
        // A second start moves nothing.
        assert!(
            move_old_folder(o.path(), n.path(), "PC-1", false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_move_stopped_after_the_teams_is_finished_next_time() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        // As if the last run stopped after copying studio, before class and the key.
        fs::create_dir_all(n.path().join("teams/studio")).unwrap();
        fs::write(n.path().join("teams/studio/team.json"), b"{studio}").unwrap();
        move_old_folder(o.path(), n.path(), "PC-1", false).unwrap();
        assert_eq!(
            fs::read(n.path().join("teams/class/team.json")).unwrap(),
            b"{class}"
        );
        assert_eq!(fs::read(n.path().join("key")).unwrap(), [7u8; 32]);
    }

    #[test]
    fn a_move_never_replaces_what_the_new_folder_already_has() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        // Another program finished this file first, and saved a change to it since.
        fs::create_dir_all(n.path().join("teams/studio")).unwrap();
        fs::write(n.path().join("teams/studio/team.json"), b"{newer}").unwrap();
        move_old_folder(o.path(), n.path(), "PC-1", false).unwrap();
        assert_eq!(
            fs::read(n.path().join("teams/studio/team.json")).unwrap(),
            b"{newer}"
        );
        assert_eq!(fs::read(n.path().join("key")).unwrap(), [7u8; 32]);
    }

    #[test]
    fn a_key_another_computer_moved_is_left_alone() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        fs::write(o.path().join("moved.txt"), "PC-1").unwrap();
        let notes = move_old_folder(o.path(), n.path(), "PC-2", true).unwrap();
        assert!(
            notes[0].contains("PC-1") && notes[0].contains("fresh invite"),
            "{notes:?}"
        );
        assert!(!n.path().join("key").exists() && !n.path().join("teams").exists());
        assert!(o.path().join("key").exists());
        // Once this PC has its own key, the old folder is simply not its business.
        fs::write(n.path().join("key"), [9u8; 32]).unwrap();
        assert!(
            move_old_folder(o.path(), n.path(), "PC-2", true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn teams_left_behind_by_another_computer_without_a_key_are_not_taken() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        // PC-1 stopped half way through deleting: its key is gone, its teams are still there.
        fs::remove_file(o.path().join("key")).unwrap();
        fs::write(o.path().join("moved.txt"), "PC-1").unwrap();
        assert!(
            move_old_folder(o.path(), n.path(), "PC-2", false)
                .unwrap()
                .is_empty()
        );
        assert!(!n.path().join("teams").exists());
        assert_eq!(
            fs::read_to_string(o.path().join("moved.txt")).unwrap(),
            "PC-1"
        );
    }

    #[test]
    fn a_roaming_profile_gets_a_note_with_the_move() {
        let (o, n) = (tempdir().unwrap(), tempdir().unwrap());
        old_folder(o.path());
        let notes = move_old_folder(o.path(), n.path(), "PC-1", true).unwrap();
        assert!(
            notes.iter().any(|n| n.contains("roaming profile")),
            "{notes:?}"
        );
    }
}
