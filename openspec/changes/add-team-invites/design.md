# Design

## Context

Follows `add-job-security` (membership, per-PC keys, invite expiry, only members are served) and builds on the Iroh setup of `add-potframe-send`. Iroh identifies a PC by the public half of an Ed25519 key, and a connection authenticates that key during its handshake, so the identity of the PC on the other end of a connection is known without any extra login step.

## Goals / Non-Goals

**Goals:** a team of a few PCs that can be created, joined, listed and watched; small enough to read in one sitting.

**Non-Goals:** removing members, signed jobs, serving files to members only, a team relay, changing names, more than one team per PC, running in the background as a service, invites that outlive the issuing PC's `run`.

## Decisions

- **Everything on one PC lives in one folder:** `POTFRAME_HOME` if that variable is set, else `%APPDATA%\potframe` on Windows and `$XDG_DATA_HOME/potframe` or `~/.local/share/potframe` elsewhere. It holds `key` (32 raw bytes, mode 0600 on Unix) and `team.json`. `shortcut: on Windows the key file relies on the user profile's own permissions, add an explicit access list if profiles are shared.` Alternative: the `dirs` crate, rejected for a dozen lines.
- **Identity is the Iroh key.** The team file stores each member as a name plus an Iroh address (public key and last known network addresses). Alternative: separate team-level signing keys, deferred to the signing change.
- **An invite code is the issuing PC's address plus a one-time secret, expiry and team id, as JSON in base32** with the prefix `pf1-`. The secret is 16 random bytes. It is kept only in the memory of the running `run` process, so stopping `run` cancels the invite. Alternative: store invites on disk, rejected because it lets an invite outlive its process unnoticed.
- **Single use and 15 minutes, fixed.** `shortcut: the expiry is a constant, make it an option when someone needs a longer one.`
- **Two small protocols over Iroh,** each with its own protocol name: `potframe/join/0` (joiner sends the secret, name and address; the issuer replies with the team) and `potframe/hello/0` (a member sends its member list; the receiver replies with its own). Messages are JSON on one stream each, read with a size limit.
- **`hello` doubles as presence and as sync.** Contact succeeded means online. Each side merges the other's list: unknown members are added; an existing member's address is only updated when that member sent it about itself. Added members are only ever added, never removed (removal comes later). Alternatives: a central member list on the creator (a single point of failure, contradicting "no permanent server"), or a gossip library (more than this project needs).
- **Any member can create an invite,** not only the creator. It matches the plan's "any member can remove a PC": a flat team of trusted friends. The joiner is added by the PC that issued the code and learned by the rest through `hello`.
- **Only members are answered.** Each incoming request is checked against the member list using the identity of the connection, never a name or claim inside the message.
- **Online means "my connection to them is alive".** Each PC keeps one open Iroh (QUIC) connection to every other member and reconnects after 2 s when it ends. QUIC sends a keep-alive every 4 s and drops the connection after 12 s of silence, so a Wi-Fi blip under 12 s changes nothing. This is a fair sign the PotFrame process is alive: the keep-alive replies come from the program's own network stack, so a crashed program, a powered-off PC or a dead network all go silent, and a PC that merely sleeps the program does too. It is not proof the program is healthy or free to work; that is for job messages later. Member lists are swapped over the open connection every 5 s. Everyone dials everyone, so a pair has two connections, and a member is online while either one lives (so a firewall that blocks only one direction does not hide a member); `shortcut: two connections per pair is fine for a handful of PCs, pick one dialer per pair past a few dozen.`
- **Errors are plain `String` messages shown to the user,** as in the earlier mini projects.

## Risks / Trade-offs

- [An invite code leaks within its 15 minutes] → it works once, so the intended person finds it used; the issuer sees who joined. Treat codes like passwords until they are used.
- [A member could add a made-up member through `hello`] → members are trusted by design in this change; nobody can join without an invite, and removal and signed jobs come later.
- [Addresses go stale when a PC's network changes] → each `run` refreshes its own address with every contact, and Iroh's discovery can still find a PC by key.
- [Both PCs must be running to see each other online] → by design for now; a service mode comes later.
- [Uses Iroh's default public relay and discovery] → same as `potframe-send`; the plan's team-run relay replaces it later.

## Open Questions

- Should the team name be unique across the world (a random id exists already) or just a label? Treated as a label.
