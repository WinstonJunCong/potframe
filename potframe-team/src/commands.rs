//! What each command does to the teams and what it prints. The agent runs these on the teams
//! it keeps in memory; a command with no agent running runs them on the files. Either way the
//! wording is the same, because it is the same code.

use std::io::Write;
use std::path::Path;

use iroh::EndpointId;
use potframe_team::*;

use crate::net::{self, Boxed, Hello, JoinRequest};

pub type Out<'a> = &'a mut dyn Write;

/// Write a line; a closed window or pipe is not this command's problem.
macro_rules! say {
    ($out:expr, $($arg:tt)*) => {{
        #[allow(unused_imports)]
        use std::io::Write as _;
        let _ = writeln!($out, $($arg)*);
    }};
}
pub(crate) use say;

pub fn teams(found: &[Found], me: &EndpointId, out: Out) {
    if found.is_empty() {
        say!(out, "this PC is not in a team yet");
    }
    for f in found {
        let t = &f.team;
        let state = if t.is_member(me) {
            ""
        } else if t.left_by(me) {
            "  (left)"
        } else {
            "  (removed)"
        };
        let count = t.members.iter().filter(|m| t.is_member(&m.id())).count();
        say!(
            out,
            "{}  you: {}  {count} members{state}",
            t.name,
            t.name_of(me)
        );
    }
}

pub fn members(
    found: &[Found],
    me: &EndpointId,
    want: Option<&str>,
    out: Out,
) -> Result<(), String> {
    let shown: Vec<&Found> = match want {
        Some(_) => vec![&found[pick_team(found, want)?]],
        None if found.is_empty() => return Err("this PC is not in a team yet".into()),
        None => found.iter().collect(),
    };
    for f in shown {
        let team = &f.team;
        say!(out, "team: {}", team.name);
        if !team.is_member(me) {
            say!(out, "{}", removed_notice(team, me));
        }
        for m in &team.members {
            let you = if m.id() == *me { "  (you)" } else { "" };
            let gone = if team.is_member(&m.id()) {
                ""
            } else if team.left_by(&m.id()) {
                "  (left)"
            } else {
                "  (removed)"
            };
            say!(out, "  {}  {}{you}{gone}", m.name, m.id().fmt_short());
        }
    }
    Ok(())
}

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

/// A new team with just this PC in it, and where it goes. Nothing is saved yet.
pub fn create(
    root: &Path,
    name: &str,
    my_name: &str,
    me: &EndpointId,
) -> Result<(Found, String), String> {
    let team = Team::new(name, my_name, *me);
    let dir = folder_for(root, name, &team.id)?;
    let said = format!(
        "Created team {name}. You are {my_name} ({}).",
        me.fmt_short()
    );
    Ok((Found { dir, team }, said))
}

/// Take a PC out of a team: which team, the changed copy, and what to say. Nothing is saved yet.
pub fn remove(
    found: &[Found],
    me: &EndpointId,
    name: &str,
    want: Option<&str>,
) -> Result<(usize, Team, String), String> {
    let i = pick_team(found, want)?;
    let mut team = found[i].team.clone();
    team.remove(name, me, now())?;
    let said = format!(
        "Removed {name} from {}. They need a new invite code to come back.",
        team.name
    );
    Ok((i, team, said))
}

/// This PC leaves a team: which team and the changed copy. Nothing is saved yet.
pub fn leave(
    found: &[Found],
    me: &EndpointId,
    want: Option<&str>,
) -> Result<(usize, Team), String> {
    let i = pick_team(found, want)?;
    let mut team = found[i].team.clone();
    team.leave(me, now())?;
    Ok((i, team))
}

pub fn left_line(team: &Team) -> String {
    format!("Left team {}. Telling the other members...", team.name)
}

pub fn told_line(told: usize, tried: usize) -> String {
    format!("Told {told} of {tried} members. To come back, ask a member for a new invite code.")
}

/// Before a join is sent: this PC is not in that team already and the code has not expired.
pub fn join_check(found: &[Found], invite: &Invite, me: &EndpointId) -> Result<(), String> {
    // A PC that was removed or left still has its old team folder; a code for the same team lets it return.
    if let Some(f) = found
        .iter()
        .find(|f| f.team.id == invite.team && f.team.is_member(me))
    {
        return Err(format!(
            "this PC is already a member of team {}",
            f.team.name
        ));
    }
    if now() > invite.expires {
        return Err("this invite code expired".into());
    }
    Ok(())
}

pub fn joined_lines(team: &Team, my_name: &str, out: Out) {
    say!(out, "Joined team {} as {my_name}.", team.name);
    // Only current members; a removed one is still in the file, with its removal, but is not listed.
    for m in team.members.iter().filter(|m| team.is_member(&m.id())) {
        say!(out, "  {}  {}", m.name, m.id().fmt_short());
    }
}

/// The member addresses a leave tells, and the hello that carries the leave.
pub fn leave_message(team: &Team, me: &EndpointId) -> (Vec<iroh::EndpointAddr>, Hello) {
    let addrs = team
        .members
        .iter()
        .filter(|m| team.is_member(&m.id()) && m.id() != *me)
        .map(|m| m.addr.clone())
        .collect();
    let hello = Hello {
        team: team.id.clone(),
        members: team.members.clone(),
        removed: team.removed.clone(),
    };
    (addrs, hello)
}

// ---- with no agent running: the same work, on the files, under the lock ----

/// Leave a team. The removal is written first, so it holds even if nobody can be reached.
/// Then every member we can reach gets one last list swap that carries it; the others hear it
/// from those members, and a PC that was offline hears it with its next list swap. The key and
/// the folder stay, so a fresh invite code brings this PC back. Safe to start an endpoint
/// here: the lock is held, so no agent is online with the same key.
pub async fn leave_alone(root: &Path, want: Option<&str>) -> Result<(), Boxed> {
    let key = load_or_create_key(root)?;
    let found = list_teams(root)?;
    let (i, team) = leave(&found, &key.public(), want)?;
    save_team(&found[i].dir, &team)?;
    say!(std::io::stdout(), "{}", left_line(&team));
    let (addrs, hello) = leave_message(&team, &key.public());
    let endpoint = net::bind(key).await?;
    let (told, tried) = net::tell_all(&endpoint, addrs, hello).await;
    endpoint.close().await;
    say!(std::io::stdout(), "{}", told_line(told, tried));
    Ok(())
}

pub async fn join_alone(root: &Path, code: &str, my_name: &str) -> Result<(), Boxed> {
    let invite = Invite::decode(code)?;
    let key = load_or_create_key(root)?;
    let me = key.public();
    let found = list_teams(root)?;
    join_check(&found, &invite, &me)?;
    let endpoint = net::bind(key).await?;
    if let Some(note) = net::wait_online(&endpoint).await {
        say!(std::io::stderr(), "{note}");
    }
    let request = JoinRequest {
        secret: invite.secret,
        name: my_name.into(),
        addr: endpoint.addr(),
    };
    let answer = net::ask_to_join(&endpoint, invite.addr.clone(), &request).await;
    endpoint.close().await;
    let team: Team = answer?;
    // Nothing is saved unless the answer is the team the code was for, with us in it.
    check_joined(&team, &invite.team, &invite.addr.id, &me)?;
    let mut team = team;
    let dir = match found.iter().find(|f| f.team.id == team.id) {
        // What this PC knew of the team before it left or was removed still counts (as in the agent).
        Some(f) => {
            team.merge_removed(&f.team.removed);
            if !team.is_member(&me) {
                return Err("this PC left or was removed from this team later than the inviter added it back (their clock may be behind); ask another member for a new invite code".into());
            }
            f.dir.clone()
        }
        None => folder_for(root, &team.name, &team.id)?,
    };
    save_team(&dir, &team)?;
    joined_lines(&team, my_name, &mut std::io::stdout());
    Ok(())
}
