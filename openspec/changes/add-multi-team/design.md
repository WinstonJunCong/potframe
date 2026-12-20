# Design

## Layout

```
potframe/                 (same place as today)
  key                     one key for this PC, shared by all teams (decided, see Identity)
  teams/
    studio/team.json
    class-2027/team.json
```

- A team's folder is its name. If a second team has the same name (different id), the folder gets `-` and the first 6 characters of the team id. A team is told apart by its id everywhere inside; the name is a label.
- **Moving old data.** If `potframe/team.json` exists, the first start moves it to `teams/<name>/team.json` (rename, so it is atomic) and leaves `key` where it is. Running it twice does nothing. A PC with no team has no `teams/` folder.
- Permissions from the removal change apply to the whole tree: `potframe/`, `teams/` and every team folder, `0700`/`0600` on Linux and the user-only access list on Windows.

## Identity (decided: one key per PC for all teams)

**Decision: one key per PC for all teams.** It is simple (one network address, one connection per peer, `key` is made once) and the owner has one thing to protect.
**The alternative was a key per team.** Two teams cannot tell that the same PC is in both, and losing one key affects one team. It costs a separate network endpoint (port, discovery record) per team, so `run` holds several, and it makes "this PC is busy" harder to tell across teams. The owner chose the shared key. Moving to separate keys later would mean re-inviting.

## Commands

- `join <code> <name>` adds the team. If the PC already has that team (same id) and was removed, it returns, as now. If it is in that team and not removed, it says so.
- `teams` prints one line per team: name, your name in it, number of members, and `(left)` or `(removed)` where it applies.
- `leave [--team <name>]` records the PC's own removal in that team and does the last list swap with every member it can reach, so they treat it like any removal (same notice and merge rules as `add-team-removal`). The PC keeps its key and the team folder, marked out. A fresh invite brings it back. It replaces the advice "delete your folder to leave".
- `members`, `remove`, `run --invite` take `--team <name>`; with one team it is optional. `members` without `--team` and with several teams lists all of them, grouped by team. `remove` and `run --invite` without `--team` and with several teams stop and list the team names. `--team` also accepts the start of a team id; if a name or prefix matches two teams, it stops and lists them.
- **Suggested split.** `leave` is useful on its own now (one team) and is small. It could be a separate change before this one. This spec keeps it here so the commands are described together; say if you prefer them apart.

## Running

- One `run` process, one endpoint, all teams. Incoming connections carry the team id in the first message, and the handler looks that team up. Unknown team id: refused like a stranger.
- Connections are per peer and team (a PC that is in two of your teams has two connections). `shortcut: one connection per peer and team is fine for a handful of teams, share one connection per peer past a few dozen.`
- Online lines say which team when there is more than one: `online: bob (studio)`.
- A team that is `left` or `removed` is skipped; the others keep running. `run` stops only when no active team is left.

## Busy PC

A PC is one machine. While it renders for one team it should report itself busy in the others. That needs a "busy" field on the presence exchange, which belongs with the job messages; this change only keeps room for it. Who goes first when two teams ask at once is a phase 3 decision.

## Errors

A command with a missing or wrong argument names the command and what is missing, then prints that command's own usage line, for example: `join needs an invite code and your name: potframe-team join <code> <your-name>`. Only a command that does not exist at all lists the commands, on one line.

## Decisions

1. One shared key for all teams (above).
2. Two teams on one PC may have the same name. The folder gets `-` and the first 6 characters of the team id, and `--team` accepts the start of the id to tell them apart.
3. Your display name is chosen per team at `join`, so it can differ between teams.

No open questions remain.

## Shortcuts

- `shortcut: the one-time move of an old team.json is not undone by going back to an older version of the program.`
