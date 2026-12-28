# Helpers for team-net.yml, sourced by its steps (bash on Linux and Git Bash on Windows).

# fetch_artifact <name> <dir> <minutes>: wait until this run has the artifact, then unpack it into <dir>.
# The two jobs run at the same time and hand files to each other this way.
fetch_artifact() {
  local name=$1 dir=$2 deadline=$((SECONDS + $3 * 60))
  until gh run download "$GITHUB_RUN_ID" -R "$GITHUB_REPOSITORY" -n "$name" -D "$dir" 2>/dev/null; do
    if [ "$SECONDS" -ge "$deadline" ]; then
      echo "::error::the other job did not hand over $name within $3 minutes"
      return 1
    fi
    sleep 5
  done
}

# wait_for <file> <pattern> <seconds> <what>: wait until a line of <file> matches <pattern>.
wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS + $3))
  until grep -q -- "$pattern" "$file" 2>/dev/null; do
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
  local out
  out=$(timeout 30 "$TEAM" members)
  printf '%s\n' "$out"
  local listed
  listed=$(printf '%s\n' "$out" | grep '^  ' | grep -Ecv '\((removed|left)\)$' || true)
  if [ "$listed" != "$#" ]; then
    echo "::error::expected $# members ($*), the list has $listed"
    return 1
  fi
  for n in "$@"; do
    printf '%s\n' "$out" | grep '^  ' | grep -Ev '\((removed|left)\)$' | grep -q "^  $n  " || { echo "::error::$n is not a current member"; return 1; }
  done
}
