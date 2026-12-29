#!/usr/bin/env bash
# Checks on the team agent that need another account or the process list (add-team-agent
# tasks 2.1 and 2.6), run by build.yml on the Linux runner, which has passwordless sudo.
# Usage: agent-checks.sh <path to potframe-team>
set -euo pipefail
TEAM=$(realpath "$1")
work=$(mktemp -d)
chmod 755 "$work" # so only the data folder's own permissions can keep another account out
export POTFRAME_HOME="$work/pf"
cd "$work"
fail() { echo "::error::$*"; exit 1; }

"$TEAM" create ci alice
"$TEAM" run < /dev/null > run.out 2> run.err &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in $(seq 100); do "$TEAM" ping > /dev/null 2>&1 && break; sleep 0.2; done
"$TEAM" ping || fail "the agent never answered"

# Root gets past the 0700 folder, so its connection reaches the agent's user id check: closed
# before the agent sends a single byte (not even its token).
connect='import socket,sys
s=socket.socket(socket.AF_UNIX); s.settimeout(5); s.connect(sys.argv[1])
print(len(s.recv(100)))'
got=$(sudo python3 -c "$connect" "$POTFRAME_HOME/agent.sock")
[ "$got" = 0 ] || fail "the agent sent $got bytes to a client running as root"
echo "root connecting to the socket: closed with nothing sent"

# Any other account cannot even open the socket: the folder is this user's alone.
if sudo -u nobody python3 -c "$connect" "$POTFRAME_HOME/agent.sock" > /dev/null 2> nobody.err; then
  fail "the user nobody could connect to the agent's socket"
fi
grep -q 'Permission denied' nobody.err || { cat nobody.err; fail "nobody failed for another reason than permissions"; }
echo "nobody connecting to the socket: refused"

# No port for commands: the agent listens on no TCP port at all, and its UDP sockets are Iroh's.
tcp=$(ss -ltnpH)
udp=$(ss -lunpH)
if grep -q "pid=$pid," <<< "$tcp"; then
  grep "pid=$pid," <<< "$tcp"
  fail "the agent listens on a TCP port"
fi
echo "TCP listeners of the agent: none. Its UDP sockets (Iroh's):"
grep "pid=$pid," <<< "$udp" || fail "the agent has no UDP socket, so ss did not see it at all"
