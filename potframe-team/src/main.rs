//! potframe-team: create a team, invite PCs with a code, see who is online.
//!
//! `run` is the agent (agent.rs). Every other command first tries to take the data folder's
//! lock: with it, no agent is running and the command works on the files itself; without it,
//! the command asks the running agent and prints its answer.
//!
//! Behaviour: openspec/changes/add-team-invites/specs/team-membership/spec.md and the later
//! changes to it (add-team-removal, add-multi-team, fix-team-links, add-team-agent)

mod agent;
mod commands;
mod net;

use std::path::Path;
use std::time::{Duration, Instant};

use potframe_team::folder::{self, Lock};
use potframe_team::wire::{self, AgentFile, Answer, Request, TokenLine};
use potframe_team::*;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use commands::say;
use net::Boxed;

/// A command, its words already checked.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Create {
        name: String,
        me: String,
    },
    Join {
        me: String,
        code: String,
    },
    Teams,
    Members {
        team: Option<String>,
    },
    Remove {
        name: String,
        team: Option<String>,
    },
    Leave {
        team: Option<String>,
    },
    Run,
    Invite {
        team: Option<String>,
    },
    /// Hidden: is an agent running and ready? Never typed by users; tests use it.
    Ping,
}

/// Wrong or missing words: printed as they are, exit code 2, nobody asked.
#[derive(Debug, PartialEq)]
pub struct Usage(String);

fn usage<T>(why: &str, line: &str) -> Result<T, Usage> {
    Err(Usage(format!("{why}: potframe-team {line}")))
}

const ALL_USAGE: &str = "usage: potframe-team create <team-name> <your-name>\n       \
    potframe-team join <your-name>   (then paste the invite code)\n       \
    potframe-team teams\n       \
    potframe-team members [--team <name>]\n       \
    potframe-team remove <name> [--team <name>]\n       \
    potframe-team leave [--team <name>]\n       \
    potframe-team run [--invite [--team <name>]]";

/// Pull `--team <name>` out of the arguments, wherever it is.
fn take_team<'a>(args: &[&'a str]) -> Result<(Vec<&'a str>, Option<&'a str>), Usage> {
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

/// Check a command's words. A join's code is read from standard input afterwards.
pub fn parse(args: &[&str]) -> Result<Cmd, Usage> {
    let Some((&cmd, rest)) = args.split_first() else {
        return Err(Usage(ALL_USAGE.into()));
    };
    let (rest, team) = take_team(rest)?;
    let takes_team = matches!(cmd, "members" | "remove" | "leave" | "run");
    if team.is_some() && !takes_team {
        return usage(&format!("{cmd} does not take --team"), cmd);
    }
    let team = team.map(String::from);
    match (cmd, rest.as_slice()) {
        ("create", [name, me]) => Ok(Cmd::Create {
            name: name.to_string(),
            me: me.to_string(),
        }),
        ("create", _) => usage(
            "create needs a team name and your name",
            "create <team-name> <your-name>",
        ),
        ("join", [code, ..]) if code.starts_with(CODE_PREFIX) => usage(
            "the invite code no longer goes on the command line, where other users of this PC can see it; paste it when asked",
            "join <your-name>",
        ),
        ("join", [me]) => Ok(Cmd::Join {
            me: me.to_string(),
            code: String::new(),
        }),
        ("join", []) => usage("join needs your name", "join <your-name>"),
        ("join", _) => usage(
            "join takes only your name (in quotes if it has spaces); paste the invite code when asked",
            "join <your-name>",
        ),
        ("teams", []) => Ok(Cmd::Teams),
        ("members", []) => Ok(Cmd::Members { team }),
        ("remove", [name]) => Ok(Cmd::Remove {
            name: name.to_string(),
            team,
        }),
        ("remove", _) => usage(
            "remove needs the name of one member",
            "remove <name> [--team <name>]",
        ),
        ("leave", []) => Ok(Cmd::Leave { team }),
        ("run", []) if team.is_none() => Ok(Cmd::Run),
        ("run", ["--invite"]) => Ok(Cmd::Invite { team }),
        ("run", _) => usage(
            "run takes no name, and --team only goes with --invite",
            "run [--invite [--team <name>]]",
        ),
        ("ping", []) => Ok(Cmd::Ping),
        ("teams" | "members" | "leave" | "ping", _) => {
            usage(&format!("{cmd} takes no other words"), cmd)
        }
        _ => Err(Usage(format!("unknown command {cmd}\n{ALL_USAGE}"))),
    }
}

impl Cmd {
    /// The command name and words sent to the agent.
    fn wire(&self) -> (String, Vec<String>) {
        let with_team = |mut words: Vec<String>, team: &Option<String>| {
            if let Some(t) = team {
                words.extend(["--team".to_string(), t.clone()]);
            }
            words
        };
        let (cmd, words) = match self {
            Cmd::Create { name, me } => ("create", vec![name.clone(), me.clone()]),
            // The code goes to the agent over the private channel, never on a command line.
            Cmd::Join { me, code } => ("join", vec![me.clone(), code.clone()]),
            Cmd::Teams => ("teams", vec![]),
            Cmd::Members { team } => ("members", with_team(vec![], team)),
            Cmd::Remove { name, team } => ("remove", with_team(vec![name.clone()], team)),
            Cmd::Leave { team } => ("leave", with_team(vec![], team)),
            Cmd::Run => ("run", vec![]),
            Cmd::Invite { team } => ("run", with_team(vec!["--invite".into()], team)),
            Cmd::Ping => ("ping", vec![]),
        };
        (cmd.to_string(), words)
    }
}

/// The agent's side of `Cmd::wire`.
pub fn from_wire(command: &str, args: &[String]) -> Result<Cmd, String> {
    if command == "join" {
        return match args {
            [me, code] => Ok(Cmd::Join {
                me: me.clone(),
                code: code.clone(),
            }),
            _ => Err("join needs your name and the invite code".into()),
        };
    }
    let mut words = vec![command];
    words.extend(args.iter().map(String::as_str));
    match parse(&words) {
        Ok(cmd) => Ok(cmd),
        Err(Usage(u)) if u.starts_with("unknown command") => Err(wire::unknown_command(command)),
        Err(Usage(u)) => Err(u),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = match parse(&args) {
        Ok(cmd) => cmd,
        Err(Usage(u)) => {
            warn(&u);
            std::process::exit(2);
        }
    };
    // Read before the lock or the agent is touched, so pasting slowly holds up nobody.
    if let Cmd::Join { code, .. } = &mut cmd {
        match read_invite_code() {
            Ok(c) => *code = c,
            Err(e) => {
                warn(&format!("error: {e}"));
                std::process::exit(1);
            }
        }
    }
    let code = match go(cmd).await {
        Ok(code) => code,
        Err(e) => {
            warn(&format!("error: {e}"));
            1
        }
    };
    std::process::exit(code);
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

/// Find the data folder, then do the command on the files under the lock, or ask the agent.
/// While another program holds the lock and no agent answers, wait, trying both ways.
async fn go(cmd: Cmd) -> Result<i32, Boxed> {
    let root = folder::data_dir()?;
    // Before anything is changed in the folder: is it ours, and only the folder itself private.
    #[cfg(unix)]
    folder::check_owner(&root)?;
    let starts_or_keys = matches!(
        cmd,
        Cmd::Run | Cmd::Invite { .. } | Cmd::Create { .. } | Cmd::Join { .. }
    );
    // Before anything is made private, which a network drive may refuse: the warning says why.
    if starts_or_keys && let Some(warning) = folder::disk_warning(&root) {
        warn(&warning);
    }
    folder::secure_top(&root)?;
    let wait = std::env::var("POTFRAME_WAIT_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(Duration::from_secs(60), Duration::from_secs);
    let started = Instant::now();
    let (mut said, mut saw_agent) = (false, false);
    loop {
        if cmd != Cmd::Ping {
            let taken = Lock::try_take(&root).map_err(|e| {
                format!("cannot use {}: {e}", root.join(folder::LOCK_FILE).display())
            })?;
            if let Some(lock) = taken {
                return on_files(&root, cmd, lock).await.map(|()| 0);
            }
        }
        match ask(&root, &cmd).await {
            Asked::Answered(code) => return Ok(code),
            // The agent was stopping and did nothing: soon the lock is free.
            Asked::Stopping => saw_agent = true,
            Asked::Nobody { agent_file } => saw_agent |= agent_file,
        }
        if cmd == Cmd::Ping {
            return Err(format!("no agent is running for {}", root.display()).into());
        }
        if !said {
            warn("waiting for another potframe-team program...");
            said = true;
        }
        if started.elapsed() >= wait {
            let why = if saw_agent {
                "another potframe-team program is using this folder, and its agent could not be reached"
            } else {
                "another potframe-team program is using this folder"
            };
            return Err(why.into());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// No agent is running and this command holds the lock: work on the files, as before agents.
async fn on_files(root: &Path, cmd: Cmd, lock: Lock) -> Result<(), Boxed> {
    // The pipe lets in any process of this user, elevated or not, so an elevated agent would let
    // normal programs drive an administrator one (and, later, the Blender it starts).
    #[cfg(windows)]
    if matches!(cmd, Cmd::Run | Cmd::Invite { .. })
        && std::env::var_os("POTFRAME_TEST_ALLOW_ELEVATED").is_none()
    {
        match win::is_elevated() {
            Ok(false) => {}
            Ok(true) => {
                return Err(
                    "run must not start from an administrator window; start it from a normal one"
                        .into(),
                );
            }
            Err(e) => {
                return Err(format!("cannot tell whether this window runs as administrator ({e}), so run does not start").into());
            }
        }
    }
    // Whoever takes the lock deletes what a dead agent left: nobody else holds it.
    let _ = std::fs::remove_file(root.join(wire::AGENT_FILE));
    #[cfg(unix)]
    let _ = std::fs::remove_file(root.join(wire::SOCKET_FILE));
    // Only the lock holder changes files: permissions, leftovers, moves.
    secure_tree(root)?;
    clean_temp(root);
    // The roaming move first: it can bring an old-layout team.json along.
    #[cfg(windows)]
    move_roaming_folder(root)?;
    migrate_old_layout(root)?;
    let out = &mut std::io::stdout();
    let result = match cmd {
        Cmd::Run => return agent::run(root, lock, None).await,
        Cmd::Invite { team } => return agent::run(root, lock, Some(team)).await,
        Cmd::Create { name, me } => (|| {
            let key = load_or_create_key(root)?;
            let (f, said) = commands::create(root, &name, &me, &key.public())?;
            save_team(&f.dir, &f.team)?;
            say!(out, "{said}");
            Ok::<_, String>(())
        })()
        .map_err(Boxed::from),
        Cmd::Teams => (|| {
            let me = load_or_create_key(root)?.public();
            commands::teams(&list_teams(root)?, &me, out);
            Ok::<_, String>(())
        })()
        .map_err(Boxed::from),
        Cmd::Members { team } => (|| {
            let me = load_or_create_key(root)?.public();
            commands::members(&list_teams(root)?, &me, team.as_deref(), out)
        })()
        .map_err(Boxed::from),
        Cmd::Remove { name, team } => (|| {
            let me = load_or_create_key(root)?.public();
            let found = list_teams(root)?;
            let (i, changed, said) = commands::remove(&found, &me, &name, team.as_deref())?;
            save_team(&found[i].dir, &changed)?;
            say!(out, "{said}");
            Ok::<_, String>(())
        })()
        .map_err(Boxed::from),
        // Safe to start an endpoint with the PC's key: the lock is held, so no agent is online.
        Cmd::Leave { team } => commands::leave_alone(root, team.as_deref()).await,
        Cmd::Join { me, code } => commands::join_alone(root, &code, &me).await,
        Cmd::Ping => Err("no agent is running".into()),
    };
    drop(lock);
    result
}

/// Windows: move the data from the roaming `%APPDATA%\potframe` once (see folder::move_old_folder).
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

enum Asked {
    Answered(i32),
    Stopping,
    /// No agent answered; `agent_file` when there was an `agent.json` to try.
    Nobody {
        agent_file: bool,
    },
}

/// Ask the agent named in `agent.json`, if one answers and proves itself with the token.
async fn ask(root: &Path, cmd: &Cmd) -> Asked {
    let Ok(bytes) = std::fs::read(root.join(wire::AGENT_FILE)) else {
        return Asked::Nobody { agent_file: false };
    };
    let Ok(file) = serde_json::from_slice::<AgentFile>(&bytes) else {
        return Asked::Nobody { agent_file: true };
    };
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(&file.address).await;
    // tokio's client asks for identification-only security, so a fake server cannot act as us.
    #[cfg(windows)]
    let stream = tokio::net::windows::named_pipe::ClientOptions::new().open(&file.address);
    match stream {
        Ok(stream) => talk(stream, &file, cmd).await,
        Err(_) => Asked::Nobody { agent_file: true },
    }
}

/// How long the agent has to prove itself, and to send each next line of its answer.
const TOKEN_WAIT: Duration = Duration::from_secs(5);
const ANSWER_WAIT: Duration = Duration::from_secs(60);

async fn talk<S: AsyncRead + AsyncWrite + Unpin>(stream: S, file: &AgentFile, cmd: &Cmd) -> Asked {
    let (r, mut w) = tokio::io::split(stream);
    let mut r = BufReader::new(r);
    // The agent speaks first. A stale address now served by someone else gets nothing from us.
    let first = tokio::time::timeout(TOKEN_WAIT, wire::read_line(&mut r)).await;
    let Ok(Ok(Some(line))) = first else {
        return Asked::Nobody { agent_file: true };
    };
    match serde_json::from_str::<TokenLine>(&line) {
        Ok(t) if wire::same_token(&t.token, &file.agent_token) => {}
        _ => return Asked::Nobody { agent_file: true },
    }
    let (command, args) = cmd.wire();
    let req = Request {
        token: file.client_token.clone(),
        protocol: wire::PROTOCOL,
        version: wire::VERSION.into(),
        command,
        args,
        cwd: std::env::current_dir()
            .ok()
            .and_then(|d| d.to_str().map(String::from)),
    };
    let mut line = serde_json::to_string(&req).expect("a request always serializes");
    line.push('\n');
    if w.write_all(line.as_bytes()).await.is_err() || w.flush().await.is_err() {
        return Asked::Nobody { agent_file: true };
    }
    let mut out = std::io::stdout();
    loop {
        let next = tokio::time::timeout(ANSWER_WAIT, wire::read_line(&mut r)).await;
        let answer = match next {
            Err(_) => {
                warn(
                    "error: the agent did not answer for 60 seconds; check with potframe-team teams",
                );
                return Asked::Answered(1);
            }
            Ok(Ok(Some(line))) => Answer::parse(&line),
            Ok(_) => Err(String::new()),
        };
        match answer {
            Ok(Answer::Out(s)) => {
                say!(out, "{s}");
                let _ = std::io::Write::flush(&mut out);
            }
            Ok(Answer::Err(s)) => warn(&s),
            Ok(Answer::Busy | Answer::Unknown) => {}
            Ok(Answer::Exit(code)) => return Asked::Answered(code),
            Ok(Answer::Stopping) => return Asked::Stopping,
            Err(e) if !e.is_empty() => {
                warn(&format!("error: {e}; check with potframe-team teams"));
                return Asked::Answered(1);
            }
            Err(_) => {
                warn("error: the agent stopped before answering; check with potframe-team teams");
                return Asked::Answered(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_go_to_the_agent_and_come_back_as_the_same_command() {
        let team = Some("studio".to_string());
        for cmd in [
            Cmd::Create {
                name: "studio".into(),
                me: "alice".into(),
            },
            Cmd::Join {
                me: "bob".into(),
                code: "pf1-abc".into(),
            },
            Cmd::Teams,
            Cmd::Members { team: None },
            Cmd::Members { team: team.clone() },
            Cmd::Remove {
                name: "bob".into(),
                team: team.clone(),
            },
            Cmd::Leave { team: team.clone() },
            Cmd::Run,
            Cmd::Invite { team },
            Cmd::Ping,
        ] {
            let (command, args) = cmd.wire();
            assert_eq!(from_wire(&command, &args), Ok(cmd));
        }
    }

    #[test]
    fn an_unknown_command_tells_which_side_to_restart() {
        let err = from_wire("render", &[]).unwrap_err();
        assert!(err.contains("does not know render"), "{err}");
        assert!(
            from_wire("remove", &[])
                .unwrap_err()
                .contains("needs the name")
        );
    }
}
