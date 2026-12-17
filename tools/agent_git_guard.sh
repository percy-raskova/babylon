#!/bin/sh
# PreToolUse hook entry for agent harnesses (Claude Code .claude/settings.json,
# Codex .codex/hooks.json): vet a Bash command before it runs. The logic is in
# agent_git_guard.py; this wrapper needs no jq and still fails closed for git
# commit and push when python3 is missing. Exit 2 blocks the command.
# See docs/agents/wiring-gate.md.
root="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
input="$(cat)"
if command -v python3 >/dev/null 2>&1; then
    printf '%s' "$input" | python3 "$root/tools/agent_git_guard.py"
    exit $?
fi
case "$input" in
    *git*commit* | *git*push*)
        echo "BLOCKED: python3 is not on PATH, so the wiring gate cannot vet this git commit or push. Install the pinned toolchain (mise install --locked) and retry. See docs/agents/wiring-gate.md." >&2
        exit 2
        ;;
esac
exit 0
