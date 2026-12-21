#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# Claude Code SubagentStop hook (kit 1.4, S19): a role agent that stops without delivering its
# report is sent back, once, to deliver it with SubagentHandback. Reports used to be lost
# silently when an agent finished without the tool (h3ckman/forge#287).
# It acts only on the kit's role agents (agent_type architect, engineer, researcher, reviewer or
# verifier); the settings' matcher names them too. It reads the agent's own transcript
# (agent_transcript_path) for a delivered report: a SubagentHandback tool_use that no error
# tool_result (the same tool_use_id) answers. A hand-back a hook refused is written too, with a
# tool_result whose is_error is true, so it doesn't count. A delivered hand-back's success result
# is the transcript's very last record and may not be on disk yet when SubagentStop fires, so a
# hand-back with no result yet counts as delivered.
#   - a delivered report is there: the agent stops;
#   - none, and no stop hook has sent it back yet (stop_hook_active false): it blocks the stop
#     with the reason "Deliver your report with SubagentHandback, then stop.";
#   - none, but it was already sent back once (stop_hook_active true), or the input has no
#     stop_hook_active at all, so it can't tell: the agent stops, and it can never loop;
#   - the transcript can't be read: the agent stops, and the user sees why it wasn't checked.
# Input: the hook's JSON on stdin (code.claude.com/docs/en/hooks, SubagentStop). Output: a block
# decision or a systemMessage as JSON, or nothing. Tests: tools/claude/test.sh.
set -u
export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

command -v jq >/dev/null 2>&1 || { echo "subagent-handback: jq is missing, so the report wasn't checked" >&2; exit 0; }
input=$(cat)
agent=$(jq -r '.agent_type // ""' <<<"$input" 2>/dev/null) || agent=''
case "$agent" in architect|engineer|researcher|reviewer|verifier) ;; *) exit 0 ;; esac
[ "$(jq -r 'if has("stop_hook_active") then .stop_hook_active else true end' <<<"$input" 2>/dev/null)" = false ] || exit 0

transcript=$(jq -r '.agent_transcript_path // ""' <<<"$input")
case "$transcript" in "~/"*) transcript=$HOME/${transcript#"~/"} ;; esac
if [ -z "$transcript" ] || [ ! -r "$transcript" ]; then
  jq -nc --arg m "subagent-handback: couldn't read the $agent agent's transcript (${transcript:-none given}), so it didn't check that the agent delivered its report." \
    '{systemMessage: $m}'
  exit 0
fi

# The ids of SubagentHandback tool_use blocks anywhere in the transcript's lines, and one of them
# that no error tool_result answers; a line that isn't JSON is skipped. grep first keeps a long
# transcript cheap.
if grep -q '"SubagentHandback"' "$transcript" \
   && jq -enR '[inputs | fromjson? | .. | objects] as $o
       | [$o[] | select(.type? == "tool_use" and .name? == "SubagentHandback") | .id] as $ids
       | [$o[] | select(.type? == "tool_result" and .is_error? == true) | .tool_use_id?] as $refused
       | any($ids[]; . != null and (. as $id | $refused | any(. == $id) | not))' \
      "$transcript" >/dev/null 2>&1; then
  exit 0
fi
jq -nc '{decision: "block", reason: "Deliver your report with SubagentHandback, then stop."}'
