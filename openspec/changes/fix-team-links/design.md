# Design

## Context

Follows `add-team-invites`, `add-team-removal` and `add-multi-team` (all merged) and comes before the code for `add-team-agent`, which keeps this logic and moves it into the agent. Printing while a team lock is held and unique temporary file names for saves are left to `add-team-agent` (tasks 3.1 and 1.8), which rewrites both.

## Decisions

**How a dialler tells a member answer from a removed-PC answer.** `handle_hello` answers a member only after checking that the answering PC is itself a member, so a member answer always holds at least the answering PC. A removed PC gets `members: []` and the removals. So an empty member list means "you are not counted in", with no change to the messages. Alternative: a new field in `Lists`, rejected because 0.3 PCs would not send it and the empty list already says it.

**The limits, next to the existing ones.** Keep-alive 4 s, idle 12 s and the 5 s swap stay. A swap gets 5 s to be answered (`SWAP_TIMEOUT`): longer than any real round trip, and the only way out when keep-alives keep a connection up that the other side no longer reads. An accepted connection gets 15 s for its next request (`REQUEST_GAP`): a member's next swap comes at most about 11 s after our answer (5 to 6 s of waiting plus two trips, each under 5 s or the dialler's own limit fires). After a last answer: up to 5 s to write it, up to 5 s for the other side to receive all of it (`stopped()`), up to 5 s for it to hang up (`REPLY_GRACE`). Waiting for receipt before closing matters because QUIC may drop data the other side has received but not yet read when the connection closes.

**QUIC limits in `run`.** One stream at a time per connection is all the protocols use, each message at most 64 KiB. `run` now allows 2 open bidirectional streams, no unidirectional ones, 128 KiB per stream and 256 KiB per connection, so a stranger cannot make a PC buffer hundreds of MB by opening many streams. `join` and `leave` dial out with the defaults; they accept nothing.

**Slower retries while two PCs disagree.** A disagreement lasts until the member lists agree, which can take days (the refusing PC never takes in the other's list, so only a third member can settle it). Redialling every second for that long is waste, so that link waits 30 s between tries, and says what is wrong once.

**Spotting the old `join` form.** A first word that starts with `pf1-` (the code prefix) is a code; the command fails with a usage error before reading standard input, so an old script fails at once instead of waiting for input. A name that starts with `pf1-` is not allowed in practice.

**Reading the code before anything else.** The code is read in `dispatch`, before `join` opens files or the network. `add-team-agent` keeps this order: the code is read before the command takes the lock or opens the channel, so a person pasting slowly never holds the lock or hits the agent's 5 s request limit.

**Damaged team files.** `list_teams` reports and skips a team whose file is not valid JSON, but a folder that cannot be made private still stops the command (`add-team-removal`). `folder_for` treats a damaged folder as taken, so a new team or a join with that name goes into `<name>-<short id>` and never overwrites it.

## Mixed versions

No message or file format changes, so 0.3 and 0.4 PCs still work together. A 0.3 PC that disagrees with a 0.4 PC on membership now shows it going online and offline every few seconds (the 0.4 PC closes the link after 5 s instead of leaving it open). That is visible and harmless; keeping the link open would bring back the stuck task this change removes. Every PC should be updated.

## Not in this change

Ordering membership changes without wall clocks, signed membership records and capping a `joined` time far in the future (a separate spec), a protocol version in the hello message, and a limit on how many connections a PC accepts at once.
