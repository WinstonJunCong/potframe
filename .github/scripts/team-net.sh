# Helpers for team-net.yml, sourced by its steps (bash on Linux and Git Bash on Windows).
# PARTNER (set per job) names the other job, so a wait stops as soon as that job has failed.

# fetch_artifact <name> <dir> <minutes>: wait until this run has the artifact, then unpack it
# into <dir>. The two jobs run at the same time and hand files to each other this way.
# Polls every 15 s: every run of the repo shares GITHUB_TOKEN's API limit.
fetch_artifact() {
  local name=$1 dir=$2 deadline=$((SECONDS + $3 * 60)) err
  until rm -rf "$dir" && err=$(gh run download "$GITHUB_RUN_ID" -R "$GITHUB_REPOSITORY" -n "$name" -D "$dir" 2>&1); do
    if gh run download "$GITHUB_RUN_ID" -R "$GITHUB_REPOSITORY" -n "team-net-failed-$PARTNER-$GITHUB_RUN_ATTEMPT" -D "$RUNNER_TEMP/partner" >/dev/null 2>&1; then
      echo "::error::the $PARTNER job failed, see its log"
      return 1
    fi
    if [ "$SECONDS" -ge "$deadline" ]; then
      echo "::error::the $PARTNER job did not hand over $name within $3 minutes. Last answer: $err"
      return 1
    fi
    sleep 15
  done
}

# count <file> <pattern>: how many lines of <file> match now.
count() {
  local n
  n=$(grep -c -- "$2" "$1" 2>/dev/null) || true
  echo "${n:-0}"
}

# wait_last <file> <name> <state> <seconds> <what>: wait until the newest online/offline line
# about <name> says <state>, so a link that came and went earlier can't stand in for it.
wait_last() {
  local deadline=$((SECONDS + $4))
  until [ "$(grep -E "^(online|offline): $2\$" "$1" 2>/dev/null | tail -n 1)" = "$3: $2" ]; do
    if [ "$SECONDS" -ge "$deadline" ]; then
      echo "::error::$5 did not happen within $4 seconds"
      return 1
    fi
    sleep 1
  done
}

# wait_for <file> <pattern> <seconds> <what> [<count>]: wait until more than <count> (default 0)
# lines of <file> match <pattern>. Pass the count from before an action, so an older line
# can't stand in for a new one.
wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS + $3)) before=${5:-0}
  until [ "$(count "$file" "$pattern")" -gt "$before" ]; do
    if [ "$SECONDS" -ge "$deadline" ]; then
      echo "::error::$4 did not happen within $3 seconds"
      return 1
    fi
    sleep 1
  done
}

# expect_members <names...>: this PC's team has exactly these current members (removed or
# left ones are listed with a mark and do not count). A stranger who got in fails this.
expect_members() {
  local out current
  out=$(timeout 30 "$TEAM" members)
  printf '%s\n' "$out"
  current=$(printf '%s\n' "$out" | grep '^  ' | grep -Ev '\((removed|left)\)$' || true)
  if [ "$(printf '%s' "$current" | grep -c '^  ' || true)" != "$#" ]; then
    echo "::error::expected exactly $# members ($*)"
    return 1
  fi
  for n in "$@"; do
    printf '%s\n' "$current" | grep -q "^  $n  " || { echo "::error::$n is not a current member"; return 1; }
  done
}

# wait_members <text> <seconds>: wait until `members` on this PC shows <text>.
wait_members() {
  local deadline=$((SECONDS + $2))
  until timeout 30 "$TEAM" members | grep -qF -- "$1"; do
    if [ "$SECONDS" -ge "$deadline" ]; then
      timeout 30 "$TEAM" members || true
      echo "::error::members did not show $1 within $2 seconds"
      return 1
    fi
    sleep 2
  done
}
