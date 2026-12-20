# potframe-team

Make a small team of PCs: one PC creates the team, others join with an invite code, and every member can see who is in the team and who is online.

**Early development.** Not ready for production work. By default it uses Iroh's public relay and discovery servers to find peers on the internet.

## Use

```
cargo build --release          # program: target/release/potframe-team

potframe-team create studio alice     # PC 1: new team "studio", you are "alice"
potframe-team run --invite            # PC 1: stays running, prints an invite code
potframe-team join pf1-... bob        # PC 2: join with that code, you are "bob"
potframe-team run                     # any member: show who is online (Ctrl-C to stop)
potframe-team members                 # list the team (works offline)
potframe-team remove bob              # take a PC out of the team
```

`run` prints `online: NAME` / `offline: NAME` as members come and go, and `joined: NAME` when someone uses your invite.

## How it works

- **Your key:** each PC makes its own secret key the first time it is needed and keeps it in its data folder (`key`, readable only by you on Linux/macOS). It is never printed or sent. Its public half is your identity in the team.
- **Invite code:** `pf1-...` holds the team id, a one-time secret, an expiry (15 minutes) and where to reach the PC that made it. The secret lives only in memory of the `run --invite` process, so it works once and dies when that program stops. The code does not contain the member list or any private key.
- **Joining:** the new PC connects to the inviter and shows the secret. The inviter takes the new PC's identity from the connection itself (not from what it claims), checks the secret, then sends the team list. Wrong, used or expired codes are refused and nothing is stored.
- **Finding each other:** `run` keeps one open connection to every member (members only; others are refused). Members dial each other, and a member is online while a connection in either direction lives. If nothing arrives for 12 seconds (QUIC sends a keep-alive every 4 seconds) it is dropped and the member shows offline; a shorter Wi-Fi blip changes nothing. When the member returns, the connection is rebuilt by itself within a few seconds. Over the open connection members swap team lists every 5 seconds, which is merged into yours, so a member invited by someone else shows up for everyone. A member can only update its own address.

## Your files

Everything lives in one folder: `%APPDATA%\potframe` on Windows, `~/.local/share/potframe` on Linux (`$XDG_DATA_HOME/potframe` if that is set; `POTFRAME_HOME` overrides both).

- `key` is this PC's secret key, its identity in the team. **Never share it or copy it to another PC**: whoever has it can pretend to be this PC. Each PC makes its own.
- `team.json` is the team: its name, the members and who was removed. It has no secrets.
- Only your own account can read the folder and both files (Linux: `0700` and `0600`; Windows: only your user is in the folder's access list). The program sets this every time it starts and refuses to carry on if it cannot.
- Deleting the folder removes this PC from the team. To get back in, someone must send you a new invite code.

## Removing a PC

`potframe-team remove bob` takes bob out of your team (any member can do this). It works whether or not `run` is active. Everyone who hears of it closes their connection to bob and refuses him from then on, even though he still has his old key. The news travels from member to member with the team lists, so a PC that was offline hears it when it reconnects. Bob is told straight away if he is connected (the removal rides along with a last list swap before the connection is closed), or the next time he contacts any member (they answer with the removals and nothing else). He only believes it from a member of his own team, so nobody else can kick him out. Then his `run` stops, `members` says he is out, and he keeps his key and folder. Bob needs a fresh invite code to return (`join <code> bob`); codes stay single-use. You cannot remove yourself; to leave, delete your folder.

## Manual test on two PCs

1. PC 1: `potframe-team create studio alice`, then `potframe-team run --invite`. Copy the `pf1-...` line it prints.
2. PC 2: `potframe-team join <code> bob`. It should print `Joined team studio` and list both names. PC 1 prints `joined: bob`.
3. PC 2: `potframe-team run`. Both sides should print `online:` for the other within a few seconds.
4. Stop PC 2 with Ctrl-C. PC 1 should print `offline: bob`.
5. Offline and back: on PC 2 unplug the network (or kill the program, or put it to sleep). Within about 12 seconds PC 1 prints `offline: bob`. Plug back in or restart `run`; PC 1 prints `online: bob` again within a few seconds. A drop of a few seconds (Wi-Fi blip) should print nothing.
6. On PC 2 (or a third PC) try the same code again: it must be refused ("already used").
7. Removal: with both PCs running, run `potframe-team remove bob` on PC 1. Within a few seconds both PCs show the other `offline:` and stay that way. `potframe-team members` on PC 1 shows `(removed)` next to bob.
8. Told, not just cut off: right after the removal, `run` on the removed PC (PC 2) prints that it was removed and stops by itself. `potframe-team members` on PC 2 says "no longer in it" and shows `(removed)` next to its own name, and `potframe-team run` there refuses to start and asks for a new invite code. The key and folder are kept.
9. Removed while offline: stop `run` on PC 2 first, run `remove bob` on PC 1 (PC 1 keeps running), then start `run` on PC 2. It should stop within a few seconds with the same message.
10. Coming back: stop `run` on both, start `run --invite` on PC 1, and on PC 2 run `potframe-team join <new code> bob`, then `run`. Both show `online:` again.

## Not done yet

More than one team per PC, and running without Iroh's public servers.
