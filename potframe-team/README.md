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
```

`run` prints `online: NAME` / `offline: NAME` as members come and go, and `joined: NAME` when someone uses your invite.

## How it works

- **Your key:** each PC makes its own secret key the first time it is needed and keeps it in its data folder (`key`, readable only by you on Linux/macOS). It is never printed or sent. Its public half is your identity in the team.
- **Invite code:** `pf1-...` holds the team id, a one-time secret, an expiry (15 minutes) and where to reach the PC that made it. The secret lives only in memory of the `run --invite` process, so it works once and dies when that program stops. The code does not contain the member list or any private key.
- **Joining:** the new PC connects to the inviter and shows the secret. The inviter takes the new PC's identity from the connection itself (not from what it claims), checks the secret, then sends the team list. Wrong, used or expired codes are refused and nothing is stored.
- **Finding each other:** `run` keeps one open connection to every member (members only; others are refused). Members dial each other, and a member is online while a connection in either direction lives. If nothing arrives for 12 seconds (QUIC sends a keep-alive every 4 seconds) it is dropped and the member shows offline; a shorter Wi-Fi blip changes nothing. When the member returns, the connection is rebuilt by itself within a few seconds. Over the open connection members swap team lists every 5 seconds, which is merged into yours, so a member invited by someone else shows up for everyone. A member can only update its own address.

Data folder: `POTFRAME_HOME`, else `%APPDATA%\potframe` (Windows), `$XDG_DATA_HOME/potframe` or `~/.local/share/potframe`.

## Manual test on two PCs

1. PC 1: `potframe-team create studio alice`, then `potframe-team run --invite`. Copy the `pf1-...` line it prints.
2. PC 2: `potframe-team join <code> bob`. It should print `Joined team studio` and list both names. PC 1 prints `joined: bob`.
3. PC 2: `potframe-team run`. Both sides should print `online:` for the other within a few seconds.
4. Stop PC 2 with Ctrl-C. PC 1 should print `offline: bob`.
5. Offline and back: on PC 2 unplug the network (or kill the program, or put it to sleep). Within about 12 seconds PC 1 prints `offline: bob`. Plug back in or restart `run`; PC 1 prints `online: bob` again within a few seconds. A drop of a few seconds (Wi-Fi blip) should print nothing.
6. On PC 2 (or a third PC) try the same code again: it must be refused ("already used").

## Not done yet

Removing members, more than one team per PC, and running without Iroh's public servers.
