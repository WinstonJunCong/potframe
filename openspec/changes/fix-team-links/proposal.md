# Proposal

## Why

A review of what is merged up to v0.3.0 found five gaps in `potframe-team` that are worth fixing before the team agent (`add-team-agent`) is built on top:

1. **The known reconnect bug.** When two PCs disagree on whether one of them is still in the team (the removal and join times come from each PC's own clock), the member that counts the other as removed answers a list swap with only the removals and then stops reading that connection, without closing it. The other side takes that answer as a normal swap and shows the member online. Its next swap waits for an answer that never comes, while QUIC keep-alives keep the connection up, so it shows "online" forever and the first side shows "offline" forever.
2. **No time limits on incoming connections.** A connection that sends nothing, or that is refused and never hangs up, keeps a task on the member's PC for as long as it likes. A removed PC that does not hang up keeps showing as online.
3. **One bad entry stops every team.** A stray file in `teams/` (Explorer's `desktop.ini`, macOS's `.DS_Store`) or one damaged `team.json` makes every command fail for every team.
4. **`join` trusts the inviter's answer.** It saves whatever team comes back, even one that is not the team in the invite code, and a team id that is not plain text can make it crash.
5. **The invite code is on the command line.** On Linux any user of the PC can read a running program's arguments (`ps`), so the one-time secret can be copied while `join` runs.

## What Changes

- A list swap that gets no answer within 5 seconds ends the connection. A member is shown online only after a swap answered as to a member; an answer as to a removed PC closes the link, and if this PC still counts itself in, `run` says once that the other PC does not count it as a member.
- Every incoming connection must send its next request within 15 seconds. Writing an answer is capped at 5 seconds. After a refusal or a join answer, the other side gets up to 5 seconds to receive it and 5 more to hang up, then the connection is closed. `run` also caps QUIC streams and buffers, so one stranger cannot make it hold hundreds of MB.
- While two PCs disagree on membership, that link retries every 30 seconds instead of every second.
- `teams/` entries that are not folders are skipped (links with a warning). A team whose file is damaged is reported on standard error and skipped; the other teams work, nothing is changed on disk, and a new team never goes into that folder.
- `join` saves the answer only if it is the team in the code (a hex id), the inviter is a member of it, and this PC is a member of it.
- `join <your-name>` reads the invite code from standard input (asking for it in a terminal). The old form with the code on the command line is refused with a usage error that says why.

Out of scope here, because `add-team-agent` already rewrites them: printing while a team lock is held, and unique temporary file names for saves. Also out of scope: ordering membership changes without wall clocks, signed membership records, and a protocol version in the hello message.

## Capabilities

### New Capabilities

### Modified Capabilities
- `team-membership`: "Join a team" (code on standard input, checked answer) and "Online status and list sharing" (time limits, member-only online status) change; "A bad team folder does not stop the others" is new.
- `multi-team`: "Clear errors for missing words" gets the new `join` messages.

## Impact

- `potframe-team` only. No change to the team file or to the messages between PCs, so 0.3 PCs keep working with 0.4 PCs. A 0.3 PC that disagrees with a 0.4 PC on membership shows it going online and offline every few seconds instead of stuck online; every PC should be updated (see design.md).
- **Breaking CLI change:** `join <invite-code> <your-name>` becomes `join <your-name>` with the code pasted when asked (or piped in).
