#!/usr/bin/env bash
# Checks on the data folder that need another account (add-team-agent task 1.9), run by
# build.yml on the Linux runner, which has passwordless sudo.
# Usage: folder-checks.sh <path to potframe-team>
set -euo pipefail
TEAM=$(realpath "$1")
work=$(mktemp -d)
export POTFRAME_HOME="$work/pf"
cd "$work"
fail() { echo "::error::$*"; exit 1; }

"$TEAM" create ci alice

# Root, with this user's data folder: refused before anything in it changes.
before=$(find "$POTFRAME_HOME" -printf '%p %C@ %m %U\n' | sort)
if sudo env POTFRAME_HOME="$POTFRAME_HOME" "$TEAM" members > /dev/null 2> root.err; then
  fail "a command as root ran on another user's data folder"
fi
grep -q 'belongs to another user' root.err || { cat root.err; fail "root was not told the folder belongs to another user"; }
after=$(find "$POTFRAME_HOME" -printf '%p %C@ %m %U\n' | sort)
[ "$before" = "$after" ] || fail "a refused command changed the data folder"
echo "root on this user's folder: refused, nothing changed"
