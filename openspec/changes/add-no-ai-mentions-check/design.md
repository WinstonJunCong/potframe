# Design

- **What it matches.** Case-insensitive: the names of the AI tool and its maker, and `Co-Authored-By`. The pattern is written with a bracket in each name (`[c]laude`) so the workflow file itself does not contain the words it forbids.
- **What it reads.** The pull request title and description (passed in through environment variables, never pasted into the script, so text in a pull request cannot run as a command) and every commit message from the base to the head of the pull request (`git log base..head`, full history fetched).
- **When.** `pull_request` opened, edited, synchronize and reopened. Editing the description re-runs it, so fixing the text turns the check green.
- **Output.** On failure it prints which place matched (title, description, or a commit's short id) and the matching line, then exits non-zero.
- **Not done.** It does not look at files in the repository, and it cannot stop text that something adds to a pull request description automatically after the check ran. `shortcut: only checks when the pull request changes, add a schedule if descriptions can change without an event.`
