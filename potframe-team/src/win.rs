//! Windows calls: who this program runs as, folder and pipe access lists, elevation, the
//! system's folders, and the drive type. "This user" is always the token user's security id
//! (SID), never a user name from the environment.
//!
//! Behaviour: openspec/changes/add-team-agent/design.md ("Who this user is", "Folder privacy",
//! "The local channel")

use std::ffi::{OsStr, OsString, c_void};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SetFileSecurityW, TOKEN_ELEVATION,
    TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser, UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::GroupPolicy::{PT_ROAMING, PT_ROAMING_PREEXISTING};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_RoamingAppData, GetProfileType, SHGetKnownFolderPath,
};
use windows_sys::core::{GUID, PWSTR};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Read a zero-terminated UTF-16 string the system handed us.
unsafe fn from_wide(p: *const u16) -> OsString {
    let mut len = 0;
    // SAFETY: the system gave us a zero-terminated string.
    while unsafe { *p.add(len) } != 0 {
        len += 1;
    }
    OsString::from_wide(unsafe { std::slice::from_raw_parts(p, len) })
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Our process token, closed when dropped.
struct Token(HANDLE);
impl Token {
    fn open() -> io::Result<Token> {
        let mut h: HANDLE = null_mut();
        // SAFETY: GetCurrentProcess is a pseudo handle; h is written on success.
        check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h) })?;
        Ok(Token(h))
    }

    /// The raw bytes of one kind of token information.
    fn info(&self, class: i32) -> io::Result<Vec<u64>> {
        let mut len = 0u32;
        // SAFETY: a first call with no buffer only reports the size needed.
        unsafe { GetTokenInformation(self.0, class, null_mut(), 0, &mut len) };
        // u64s keep the buffer aligned for the structs read out of it.
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        // SAFETY: buf holds at least len bytes.
        check(unsafe {
            GetTokenInformation(self.0, class, buf.as_mut_ptr().cast(), len, &mut len)
        })?;
        Ok(buf)
    }
}
impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcessToken.
        unsafe { CloseHandle(self.0) };
    }
}

/// The account this program runs as, as a SID string like `S-1-5-21-...`.
pub fn token_user_sid() -> io::Result<String> {
    let buf = Token::open()?.info(TokenUser)?;
    // SAFETY: GetTokenInformation(TokenUser) filled buf with a TOKEN_USER.
    let user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut s: PWSTR = null_mut();
    // SAFETY: the SID points into buf, which is alive; s is freed below.
    check(unsafe { ConvertSidToStringSidW(user.User.Sid, &mut s) })?;
    let sid = unsafe { from_wide(s) };
    unsafe { LocalFree(s.cast()) };
    sid.into_string()
        .map_err(|_| io::Error::other("the account's SID is not text"))
}

/// Started from an elevated (administrator) window. An error when Windows cannot say, so the
/// caller can refuse rather than guess.
pub fn is_elevated() -> io::Result<bool> {
    let buf = Token::open()?.info(TokenElevation)?;
    // SAFETY: GetTokenInformation(TokenElevation) filled buf with a TOKEN_ELEVATION.
    Ok(unsafe { (*(buf.as_ptr() as *const TOKEN_ELEVATION)).TokenIsElevated != 0 })
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut p: PWSTR = null_mut();
    // SAFETY: p is written on success and freed with CoTaskMemFree in every case.
    let hr = unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut p) };
    let path = (hr >= 0 && !p.is_null()).then(|| PathBuf::from(unsafe { from_wide(p) }));
    unsafe { CoTaskMemFree(p as *const c_void) };
    path.filter(|p| p.is_absolute())
}

/// `%LOCALAPPDATA%`, from the system rather than the environment.
pub fn local_app_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_LocalAppData)
}

/// `%APPDATA%` (the roaming part of the profile), from the system.
pub fn roaming_app_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_RoamingAppData)
}

/// The user's profile is copied between PCs at logon and logoff.
pub fn is_roaming_profile() -> bool {
    let mut kind = 0u32;
    // SAFETY: kind is written on success.
    let ok = unsafe { GetProfileType(&mut kind) } != 0;
    ok && kind & (PT_ROAMING | PT_ROAMING_PREEXISTING) != 0
}

/// A drive letter (`C`) that Windows reports as a network drive.
pub fn drive_is_remote(letter: char) -> bool {
    let root = wide(OsStr::new(&format!("{letter}:\\")));
    // SAFETY: root is zero-terminated.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

/// A security descriptor made from SDDL text, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);
impl Descriptor {
    fn from_sddl(sddl: &str) -> io::Result<Descriptor> {
        let text = wide(OsStr::new(sddl));
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: text is zero-terminated; sd is freed in Drop.
        check(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            )
        })?;
        Ok(Descriptor(sd))
    }

    fn to_sddl(&self) -> io::Result<String> {
        to_sddl(self.0)
    }
}
impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by the system with LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

fn to_sddl(sd: PSECURITY_DESCRIPTOR) -> io::Result<String> {
    let mut s: PWSTR = null_mut();
    // SAFETY: sd is a valid descriptor; s is freed below.
    check(unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut s,
            null_mut(),
        )
    })?;
    let text = unsafe { from_wide(s) };
    unsafe { LocalFree(s.cast()) };
    Ok(text.to_string_lossy().into_owned())
}

/// SDDL text as the system writes it back, with well-known accounts by their short names
/// (the built-in Administrator is `LA`, for example), so it can be compared with a read-back.
pub fn normalized_sddl(sddl: &str) -> io::Result<String> {
    Descriptor::from_sddl(sddl)?.to_sddl()
}

/// The owner and access list of a file or folder, as SDDL text (read back, for checks and tests).
pub fn folder_sddl(path: &Path) -> io::Result<String> {
    let name = wide(path.as_os_str());
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: name is zero-terminated; sd is freed below. Owner and DACL pointers point into sd.
    let err = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut sd,
        )
    };
    if err != 0 {
        return Err(io::Error::from_raw_os_error(err as i32));
    }
    let text = to_sddl(sd);
    unsafe { LocalFree(sd) };
    text
}

/// The owner, the access list's flags and its entries of SDDL text like `O:..D:P(A;..)`.
fn parts(sddl: &str) -> Option<(&str, &str, &str)> {
    let rest = sddl.strip_prefix("O:")?;
    let (owner, dacl) = rest.split_at(rest.find("D:")?);
    let dacl = &dacl[2..];
    let (flags, aces) = dacl.split_at(dacl.find('(').unwrap_or(dacl.len()));
    Some((owner, flags, aces))
}

/// The same owner and entries as `wanted`, with the list protected (nothing inherited from
/// above). Both are system-written text, so well-known accounts use the same short names.
fn is_locked_to(current: &str, wanted: &str) -> bool {
    match (parts(current), parts(wanted)) {
        (Some((owner, flags, aces)), Some((w_owner, _, w_aces))) => {
            owner == w_owner && flags.contains('P') && aces == w_aces
        }
        _ => false,
    }
}

/// The folder's owner is this account, its access list is protected and its only entry gives
/// this account full control (read back from the system).
pub fn is_locked_to_me(dir: &Path) -> io::Result<bool> {
    let sid = token_user_sid()?;
    let wanted = normalized_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})"))?;
    Ok(is_locked_to(&folder_sddl(dir)?, &wanted))
}

/// Make a folder this user's alone: owner the token user, and a protected access list that
/// grants that SID full control, inherited by everything inside. Nothing that is already right
/// is changed. `deep` also gives everything inside, three levels down, only what it inherits
/// from the folder, dropping entries of its own; otherwise only the folder itself is changed.
pub fn lock_down(dir: &Path, deep: bool) -> io::Result<()> {
    let sid = token_user_sid()?;
    let sd = Descriptor::from_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})"))?;
    let wanted = sd.to_sddl()?;
    if !folder_sddl(dir).is_ok_and(|s| is_locked_to(&s, &wanted)) {
        let what = OWNER_SECURITY_INFORMATION
            | DACL_SECURITY_INFORMATION
            | PROTECTED_DACL_SECURITY_INFORMATION;
        let name = wide(dir.as_os_str());
        // SAFETY: name is zero-terminated and sd is valid. This call sets the folder alone and
        // does not pass the list down to what is inside.
        check(unsafe { SetFileSecurityW(name.as_ptr(), what, sd.0) })?;
    }
    if deep {
        // An empty list that is not protected: what the folder passes down, and nothing else.
        let inherit = Descriptor::from_sddl(&format!("O:{sid}D:"))?;
        let who = parts(&wanted).map(|p| p.0.to_string()).unwrap_or(sid);
        inherit_only(dir, &who, &inherit, 3)?;
    }
    Ok(())
}

/// Give everything inside `dir` only the entries it inherits (full control for `who`). Links are
/// never followed out of the folder.
fn inherit_only(dir: &Path, who: &str, inherit: &Descriptor, depth: u32) -> io::Result<()> {
    let gone = |e: &io::Error| e.kind() == io::ErrorKind::NotFound;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        // Gone since the folder was listed (a save another program just finished): skip it.
        let kind = match entry.file_type() {
            Err(e) if gone(&e) => continue,
            other => other?,
        };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        let file = format!("(A;ID;FA;;;{who})");
        let folder = format!("(A;OICIID;FA;;;{who})");
        let right = folder_sddl(&path).is_ok_and(|s| {
            parts(&s).is_some_and(|(owner, flags, aces)| {
                owner == who && !flags.contains('P') && (aces == file || aces == folder)
            })
        });
        if !right {
            let (mut owner, mut dacl): (PSID, *mut ACL) = (null_mut(), null_mut());
            let (mut defaulted, mut present) = (0, 0);
            // SAFETY: the descriptor is valid; owner and dacl point into it.
            check(unsafe { GetSecurityDescriptorOwner(inherit.0, &mut owner, &mut defaulted) })?;
            check(unsafe {
                GetSecurityDescriptorDacl(inherit.0, &mut present, &mut dacl, &mut defaulted)
            })?;
            let name = wide(path.as_os_str());
            // SAFETY: name is zero-terminated; owner and dacl stay valid for the call.
            let err = unsafe {
                SetNamedSecurityInfoW(
                    name.as_ptr(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION
                        | DACL_SECURITY_INFORMATION
                        | UNPROTECTED_DACL_SECURITY_INFORMATION,
                    owner,
                    null_mut(),
                    dacl,
                    null_mut(),
                )
            };
            let e = io::Error::from_raw_os_error(err as i32);
            if err != 0 && !gone(&e) {
                return Err(e);
            }
        }
        if kind.is_dir() && depth > 0 {
            inherit_only(&path, who, inherit, depth - 1)?;
        }
    }
    Ok(())
}

/// Security for the agent's named pipe: only the token user's SID, nothing for Everyone or
/// anonymous, and a handle no child process inherits.
pub struct PipeSecurity {
    sd: Descriptor,
    attrs: SECURITY_ATTRIBUTES,
}

impl PipeSecurity {
    pub fn new() -> io::Result<PipeSecurity> {
        let sid = token_user_sid()?;
        let sd = Descriptor::from_sddl(&format!("D:P(A;;FA;;;{sid})"))?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        Ok(PipeSecurity { sd, attrs })
    }

    /// For `ServerOptions::create_with_security_attributes_raw`. Valid while `self` lives.
    pub fn as_ptr(&mut self) -> *mut c_void {
        (&mut self.attrs as *mut SECURITY_ATTRIBUTES).cast()
    }

    pub fn inherits(&self) -> bool {
        self.attrs.bInheritHandle != 0
    }

    pub fn sddl(&self) -> io::Result<String> {
        self.sd.to_sddl()
    }
}

// SAFETY: the descriptor is only read after it is made, and it is owned by this value.
unsafe impl Send for PipeSecurity {}
unsafe impl Sync for PipeSecurity {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_security_is_not_inherited_and_names_only_this_user() {
        let sid = token_user_sid().unwrap();
        let sec = PipeSecurity::new().unwrap();
        assert!(!sec.inherits());
        let wanted = normalized_sddl(&format!("D:P(A;;FA;;;{sid})")).unwrap();
        assert_eq!(sec.sddl().unwrap(), wanted);
    }

    #[test]
    fn locked_folder_is_recognised_and_others_are_not() {
        let s = "S-1-5-21-1-2-3-1001";
        let wanted = format!("O:{s}D:P(A;OICI;FA;;;{s})");
        assert!(is_locked_to(
            &format!("O:{s}D:PAI(A;OICI;FA;;;{s})"),
            &wanted
        ));
        assert!(is_locked_to(&wanted, &wanted));
        // Not protected, a second entry, or another owner.
        assert!(!is_locked_to(
            &format!("O:{s}D:AI(A;OICI;FA;;;{s})"),
            &wanted
        ));
        assert!(!is_locked_to(
            &format!("O:{s}D:P(A;OICI;FA;;;{s})(A;OICI;FA;;;WD)"),
            &wanted
        ));
        assert!(!is_locked_to(&format!("O:BAD:P(A;OICI;FA;;;{s})"), &wanted));
        // The built-in Administrator is written with its short name on both sides.
        assert!(is_locked_to(
            "O:LAD:PAI(A;OICI;FA;;;LA)",
            "O:LAD:P(A;OICI;FA;;;LA)"
        ));
    }

    #[test]
    fn a_folder_locked_down_has_only_this_user() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("inside"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("teams")).unwrap();
        std::fs::write(dir.path().join("teams").join("team.json"), b"x").unwrap();
        lock_down(dir.path(), false).unwrap();
        let sid = token_user_sid().unwrap();
        let wanted = normalized_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})")).unwrap();
        let sddl = folder_sddl(dir.path()).unwrap();
        assert!(is_locked_to(&sddl, &wanted), "{sddl}");
        assert!(is_locked_to_me(dir.path()).unwrap());
        lock_down(dir.path(), true).unwrap();
        // This account as the system writes it (a SID, or a short name like LA).
        let who = parts(&wanted).unwrap().0;
        let inside = folder_sddl(&dir.path().join("inside")).unwrap();
        assert!(
            inside.ends_with(&format!("D:AI(A;ID;FA;;;{who})"))
                || inside.ends_with(&format!("D:(A;ID;FA;;;{who})")),
            "{inside}"
        );
        let deeper = folder_sddl(&dir.path().join("teams").join("team.json")).unwrap();
        assert!(
            deeper.contains(&format!("(A;ID;FA;;;{who})")) && deeper.matches("(A;").count() == 1,
            "{deeper}"
        );
        // A second call finds nothing to change.
        lock_down(dir.path(), true).unwrap();
    }
}
