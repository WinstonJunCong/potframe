# potframe-team

Make a small team of PCs: one PC creates the team, others join with an invite code, and every member can see who is in the team and who is online.

**Early development.** Not ready for production work. By default it uses Iroh's public relay and discovery servers to find peers on the internet.

## Use

```
cargo build --release          # program: target/release/potframe-team

potframe-team create studio alice     # PC 1: new team "studio", you are "alice"
potframe-team run --invite            # PC 1: stays running, prints an invite code
potframe-team join bob                # PC 2: join as "bob", then paste that code
potframe-team run                     # any member: show who is online, in all your teams (Ctrl-C to stop)
potframe-team teams                   # the teams this PC is in (works offline)
potframe-team members                 # list the members of every team (works offline)
potframe-team remove bob              # take a PC out of a team
potframe-team leave                   # take this PC out of a team yourself
potframe-team members --team studio   # with several teams: say which one (also remove, leave, run --invite)
```

`run` prints `online: NAME` / `offline: NAME` as members come and go, and `joined: NAME` when someone uses your invite. A PC can be in several teams (`create` or `join` again); `run` then covers all of them and ends each line with the team, like `online: bob (studio)`.

`--team` takes a team name or the start of its id. It is optional while the PC is in one team. With several, `members` lists them all, while `remove`, `leave` and `run --invite` stop and list the team names if you do not say which. A command with a missing word says what is missing and shows only its own usage line.

## How it works

- **Your key:** each PC makes its own secret key the first time it is needed and keeps it in its data folder (`key`, readable only by you on Linux/macOS). It is never printed or sent. Its public half is your identity in the team.
- **Invite code:** `pf1-...` holds the team id, a one-time secret, an expiry (15 minutes) and where to reach the PC that made it. The secret lives only in memory of the `run --invite` process, so it works once and dies when that program stops. The code does not contain the member list or any private key.
- **Joining:** `join` asks you to paste the code instead of taking it on the command line, where other users of the PC could see it in the process list. It also reads a pipe, for example `Get-Clipboard | potframe-team join bob` in PowerShell. Avoid saving the code in a file: on Linux other users can usually read it. The new PC connects to the inviter and shows the secret. The inviter takes the new PC's identity from the connection itself (not from what it claims), checks the secret, then sends the team list. The joining PC keeps it only if it is the team the code was for, with the inviter and itself in it. Wrong, used or expired codes are refused and nothing is stored.
- **Finding each other:** `run` keeps one open connection to every member (members only; others are refused). Members dial each other, and a member is online while a connection in either direction lives. If nothing arrives for 12 seconds (QUIC sends a keep-alive every 4 seconds) it is dropped and the member shows offline; a shorter Wi-Fi blip changes nothing. When the member returns, the connection is rebuilt by itself within a few seconds. Over the open connection members swap team lists every 5 seconds, which is merged into yours, so a member invited by someone else shows up for everyone. A member can only update its own address. A swap with no answer within 5 seconds ends the connection, and a member shows online only once it has answered as a member. If two PCs disagree on whether one of them is still in the team, neither shows the other online, and `run` on the PC that still counts itself in says so once. A connection that sends nothing for 15 seconds, or that was refused, is closed by the member within seconds.

## Your files

Everything lives in one folder: `%LOCALAPPDATA%\potframe` on Windows, `~/.local/share/potframe` on Linux (`$XDG_DATA_HOME/potframe` if that is set; `POTFRAME_HOME` overrides both).

```
potframe/
  key                      this PC's key, one for all its teams
  teams/studio/team.json   one folder per team
  teams/class/team.json
```

- `key` is this PC's secret key, its identity in the team. **Never share it or copy it to another PC**: whoever has it can pretend to be this PC. Each PC makes its own.
- `teams/<name>/team.json` is one team: its name, the members and who left or was removed. It has no secrets. If two teams have the same name, the second folder ends in `-` and the first 6 characters of its id. A team file from an older program (`team.json` directly in the folder) is moved into its team folder the first time the new program starts; the key stays.
- Only your own account can read the folder, every team folder and their files (Linux: `0700` and `0600`; Windows: your account is the owner and the only entry in the folder's access list). Every command puts this right when it starts, changing only what is wrong, and refuses to carry on if it cannot. On Linux a command refuses to run on a data folder that belongs to another account (for example with `sudo`).
- **Keep the data folder on this PC's own disk.** Do not put it in OneDrive, Dropbox, Google Drive or on a network drive: two PCs using one folder would run with the same key and overwrite each other's team files. `run`, `create` and `join` warn if the folder is on a network drive (or, under WSL, on the Windows disk). Your scenes, textures and renders can be anywhere, a shared project drive included; this is only about PotFrame's own folder.
- Saves never leave a half-written file: each one goes to a temporary file of its own that is forced to disk and then renamed over the old one.
- **Windows, moved folder:** this version keeps the folder in `%LOCALAPPDATA%`, which Windows never copies between PCs (`%APPDATA%` is copied on school and office PCs with roaming profiles, which would put the same key on several PCs). The first start moves your teams and key from `%APPDATA%\potframe` once, the key last, and says so; `moved.txt` with the computer's name stays behind in the old folder. A second PC with the same roaming login that finds another computer's `moved.txt` moves nothing and needs fresh invite codes. If the move note says your account has a roaming profile, any other PC that used it may still hold a copy of the key: on that PC, move its `%LOCALAPPDATA%\potframe` aside and join the teams again with fresh codes. Going back to an older version: copy the folder back to `%APPDATA%\potframe` by hand. Stop `run` before the first start of this version, so an older `run` is not still writing to the old folder.
- Only folders in `teams/` are teams; other files there (like `desktop.ini`) are ignored. If one team file is damaged, commands print a warning naming it and carry on with the other teams; the damaged file is left as it is, and a new team with that name gets its own folder. A team folder that is a link is skipped with a warning.
- To leave a team, run `potframe-team leave` (see below). Deleting a team folder also gets rid of this PC there, but nobody is told, so the others keep showing it as a member.

## Removing a PC

`potframe-team remove bob` takes bob out of your team (any member can do this). It works whether or not `run` is active. Everyone who hears of it closes their connection to bob and refuses him from then on, even though he still has his old key. The news travels from member to member with the team lists, so a PC that was offline hears it when it reconnects. Bob is told straight away if he is connected (the removal rides along with a last list swap before the connection is closed), or the next time he contacts any member (they answer with the removals and nothing else). He only believes it from a member of his own team, so nobody else can kick him out. Then his `run` stops, `members` says he is out, and he keeps his key and folder. Bob needs a fresh invite code to return (`join bob`, then paste it); codes stay single-use. You cannot remove yourself; to leave, use `leave`.

## Leaving a team

`potframe-team leave [--team NAME]` takes this PC out of one team. Its other teams are not touched. It writes your own removal first, then tells every member it can reach with one last list swap, so they treat it like any removal: they close their connection to you, and they pass the news on to members you could not reach. A PC that was offline hears it with its next list swap. If `run` is going on this PC it stops by itself. You keep your key and your folder; `teams` shows `(left)` next to it, `members` says this PC is no longer in the team, and a fresh invite code (`join <your-name>`, then paste it) brings you back. Members that do not answer within a few seconds are skipped, and `leave` says how many it told.

## Manual test on two PCs

The `team-net` CI workflow runs steps 1 to 3, 7 and 8 between a Linux and a Windows machine over the internet, with Iroh's public relay. It is not a required check (it depends on that relay). The other steps, and two PCs on the same network, are still tried by hand.

1. PC 1: `potframe-team create studio alice`, then `potframe-team run --invite`. Copy the `pf1-...` line it prints.
2. PC 2: `potframe-team join bob` and paste the code when asked. It should print `Joined team studio` and list both names. PC 1 prints `joined: bob`.
3. PC 2: `potframe-team run`. Both sides should print `online:` for the other within a few seconds.
4. Stop PC 2 with Ctrl-C. PC 1 should print `offline: bob`.
5. Offline and back: on PC 2 unplug the network (or kill the program, or put it to sleep). Within about 12 seconds PC 1 prints `offline: bob`. Plug back in or restart `run`; PC 1 prints `online: bob` again within a few seconds. A drop of a few seconds (Wi-Fi blip) should print nothing.
6. On PC 2 (or a third PC) try the same code again: it must be refused ("already used").
7. Removal: with both PCs running, run `potframe-team remove bob` on PC 1. Within a few seconds both PCs show the other `offline:` and stay that way. `potframe-team members` on PC 1 shows `(removed)` next to bob.
8. Told, not just cut off: right after the removal, `run` on the removed PC (PC 2) prints that it was removed and stops by itself. `potframe-team members` on PC 2 says "no longer in it" and shows `(removed)` next to its own name, and `potframe-team run` there refuses to start and asks for a new invite code. The key and folder are kept.
9. Removed while offline: stop `run` on PC 2 first, run `remove bob` on PC 1 (PC 1 keeps running), then start `run` on PC 2. It should stop within a few seconds with the same message.
10. Coming back: stop `run` on both, start `run --invite` on PC 1, and on PC 2 run `potframe-team join bob` with the new code, then `run`. Both show `online:` again.
11. Leaving: with both PCs running, run `potframe-team leave` on PC 2. It prints `Told 1 of 1 members`, PC 1 prints `offline: bob` and `members` there shows `(left)` next to bob, and `run` on PC 2 stops by itself. Join again with a fresh code as in step 10.
12. Two teams: on PC 2 also `create class carol`, and on PC 1 `join alice2` with the code from PC 2's `run --invite --team class` (so PC 1 is in studio and class under two names). `potframe-team teams` on PC 1 lists both. `potframe-team run` on both shows `online: ... (studio)` and `online: ... (class)`. Run `potframe-team leave --team studio` on PC 1: `teams` shows `(left)` on studio only, and `run` keeps PC 1 online in class. `remove bob` or `leave` without `--team` stops and lists the team names.

## Not done yet

Running without Iroh's public servers, and telling a team that a PC is busy rendering.
