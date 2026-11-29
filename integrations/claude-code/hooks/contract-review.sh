#!/usr/bin/env bash
# PreToolUse hook for Edit|Write|MultiEdit. Opt-in: it stops the agent from editing the contract
# directly and tells it to propose the change for the user to review instead.
set -uo pipefail
input=$(cat)
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
contract="${DRIFTWALL_CONTRACT:-architecture.mmd}"
target=$(printf '%s' "$input" | sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)
[ -n "$target" ] || exit 0
# why: the same file can be named relatively, absolutely or through a symlinked directory.
resolve() {
  local dir base
  case "$1" in /*) ;; *) set -- "$PWD/$1" ;; esac
  dir=$(dirname -- "$1")
  base=$(basename -- "$1")
  if dir=$(cd "$dir" 2>/dev/null && pwd -P); then printf '%s/%s' "$dir" "$base"; else printf '%s' "$1"; fi
}
[ "$(resolve "$target")" = "$(resolve "$contract")" ] || exit 0
cat >&2 <<EOF
driftwall: $contract is the architecture contract and is not edited directly.
Write the whole proposed contract to a new file (for example new.mmd), then run
  driftwall studio --propose new.mmd --message "why this change" --contract $contract
It blocks until the user accepts, edits or rejects the proposal and prints one JSON line:
act on "decision" and "note". Run it in the background and tell the user the URL it prints on
stderr if no browser opened.
EOF
exit 2
