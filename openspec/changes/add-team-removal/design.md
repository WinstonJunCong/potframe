# Design

## Context

Everything about a member is its public key. A removed PC still has a valid key, so removal has to be a fact the other members remember and enforce, not something the removed PC cooperates with.

## Decisions

- **Removal is a record, not a deletion.** The team file gains `removed`: a list of `{id, at}` where `at` is the removal time. A member in this list is not a member: it is refused on every protocol (join included), and existing connections to it are closed within a few seconds.
- **Spreading.** Member lists already merge when members connect. The `removed` list merges too (union; for the same id the newest `at` wins). A member that was offline during the removal learns it from the next member it connects to. Members only accept lists from current members, so a removed PC cannot push its view.
- **Coming back.** A fresh invite code is the only way. When a removed id joins with a valid code, the inviter records the join with the time `joined_at`; for one id, whichever of `at` (removal) and `joined_at` is newer wins, so the rejoin spreads like the removal did.
- **Command.** `potframe-team remove <name>` marks the member removed in the team file and prints who was removed. It works without `run` being active. A running `run` re-reads the team file every second and merges it, so it needs no restart. Removing yourself is refused (to leave, delete your folder, as the README says).
- **Any member may remove any member.** The team is small and trusted (the plan), so there are no roles. A removal cannot be undone except by a fresh invite.
- **Permissions.** Linux: folder `0700`, key and team file `0600`, set when created and re-applied when loaded, so a file made too open by hand is fixed on next start. Windows: the folder lives in `%APPDATA%\potframe`, and on creation its inherited permissions are replaced with full control for the current user only (the `icacls` tool that ships with Windows; no new dependency). A failure to lock down is an error, not a warning, so the key is never used while open.
- **README.** Says where the folder is for each system, what the files are, "never share or copy the key file", "deleting the folder leaves the team (you would need a new invite)".

## Telling the removed PC

- **No new message type.** A removal is already carried in the `removed` list that members swap. So the notice is just that list, delivered on purpose: (1) the remover does one last list swap with the removed PC before it closes the connection; (2) a member that is contacted by a removed PC answers with its `removed` list only (no members), instead of a bare "refused". The removed PC merges it like any other removal and finds its own id in it.
- **Who may tell.** The removed PC merges removals only from a PC that is a member of its own team and is the other end of the authenticated connection (the connection is tied to the key, which is why no extra signature is needed). A stranger gets no hearing. A removed PC's own lists are never merged by others.
- **What the removed PC does.** It keeps its key and its folder (so a fresh invite works and nothing is lost by mistake), saves the removal, `members` shows it is out, `run` stops with a message and refuses to start again. `join <code> <name>` with a fresh invite brings it back, as before.
- **Saving must not undo a removal.** `remove` is a separate program writing the same file as `run`. Before `run` saves, it takes in any removal already in the file, so a list swap that lands right after a `remove` cannot wipe it (found in testing).
- **Why not delete the folder.** Deleting on someone's say-so is destructive, and the owner may want to read the old team file; the key alone is not a risk once the others refuse it.

## Open points / shortcuts

- `shortcut: removal times come from each PC's own clock, so a clock that is days wrong can win or lose a rejoin race; use a counter per member if that happens.`
- `shortcut: a PC removed while it is the only link between two members can leave them unaware of each other for a short time; they converge on the next contact.`
- Nothing here stops a removed person from keeping a copy of the team member list they already had. Removal ends their access to the farm, not their memory.
