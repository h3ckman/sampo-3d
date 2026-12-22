#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# PreToolUse hook for the role agents in tools/claude/agents/, each of which runs in a worktree
# of its own. Usage, from an agent's frontmatter: agent-guard.sh <architect|engineer|reviewer|verifier>
# Every role: no git push and no gh; the parent pushes and opens PRs. gh is read by the leading
# words of each simple command (h3ckman/forge#189), so a commit message or a search pattern that
# names gh passes.
#   architect  writes only docs/plans/ and docs/decisions/ in its worktree; runs only git fetch
#              origin <branch>, status, diff, log, add, commit and switch -c, and the searches below
#   engineer   writes only in its worktree, never the repo's checks or Claude settings
#   reviewer   writes nothing; runs only git fetch, switch --detach <sha>, status, diff, log, show,
#              and the searches below
#   verifier   writes (Write and Edit) only in $TMPDIR or the sandbox's /tmp/claude-<uid>; changes
#              no history: no commit, add, merge, rebase, reset, cherry-pick, revert or stash, and
#              no switch except --detach <sha>
# Searches, for the architect and reviewer (this Claude Code build has no Grep tool): rg and git
# grep, one command, with | $ < > ; & allowed only inside a quoted pattern, never $( or a
# backquote inside double quotes; never the options that run a program: rg --pre, --pre-glob and
# --hostname-bin, git grep -O/--open-files-in-pager and --textconv (any unique prefix).
# Harness tools that write nothing pass for every role:
#   SubagentHandback  delivers the agent's report to its parent; it writes no file
#   ToolSearch        loads a deferred tool's schema; calling that tool still comes through here
#   Skill             loads a skill's instructions as text; any Bash, Write or Edit a skill leads
#                     to comes through here and through guard-bash like any other call
#   TodoWrite         keeps the agent's own task list
# Every other tool not named below is denied to the architect and reviewer.
# It guards against accidents, not deliberate evasion: commands are matched as text, and write
# paths are checked as text too, so a symlink inside an allowed folder can still point outside it.
# Input: the hook's JSON on stdin. Output: a deny decision as JSON, or nothing (no decision).

set -u
export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

role=${1:-}
input=$(cat)

command -v jq >/dev/null 2>&1 || { echo "agent-guard: jq is missing, so the call is denied" >&2; exit 2; }
command -v perl >/dev/null 2>&1 || { echo "agent-guard: perl is missing, so the call is denied" >&2; exit 2; }

deny() {
  jq -nc --arg r "$role agent: $1 No push, no PR: return the branch or the report to your parent." \
    '{hookSpecificOutput: {hookEventName: "PreToolUse", permissionDecision: "deny", permissionDecisionReason: $r}}'
  exit 0
}

case "$role" in architect|engineer|reviewer|verifier) ;; *) role=unknown; deny "agent-guard.sh needs a role." ;; esac

tool=$(jq -r '.tool_name // ""' <<<"$input")
cwd=$(jq -r '.cwd // ""' <<<"$input")
top=$(git -C "$cwd" rev-parse --show-toplevel 2>/dev/null) || top=""

# A file path, absolute, with no . or .. segments; empty if it can't be made so.
target() {
  local p
  p=$(jq -r '.tool_input.file_path // .tool_input.notebook_path // ""' <<<"$input")
  [ -n "$p" ] || return 0
  case "$p" in /*) ;; *) p="$cwd/$p" ;; esac
  case "/$p/" in */../*|*/./*) return 0 ;; esac
  printf '%s' "$p"
}

# Whether the command runs `git <sub>` anywhere in it, options before <sub> included.
runs_git() {
  grep -qE "(^|[^[:alnum:]_.-])[\"']?git[\"']?([[:space:]]+(-[Cc][[:space:]]+[^[:space:]]+|--[^[:space:]]+))*[[:space:]]+($1)([[:space:]]|\$)" <<<"$cmd"
}

# One simple command per line: split at ; & | ( ) ` and newlines outside quotes, heredoc bodies
# skipped, quotes dropped; a blank inside quotes is written as \x1f, so a quoted word stays one
# word. The & or | of a redirection (2>&1, >&2, &>file, 2>|file) stays in its word. guard-bash's split_cmd reads
# the same way but for that; the hooks are installed apart, so each has its own.
# shellcheck disable=SC2016
split_cmd() {
  printf '%s' "$1" | perl -e '
    my $s = do { local $/; <STDIN> }; my ($o, $q, @hd) = ("", "");
    sub kept { my $c = shift; $c =~ /[ \t\n]/ ? "\x1f" : $c }
    for (my $i = 0; $i < length $s; $i++) {
      my $c = substr($s, $i, 1);
      if ($q) { if ($c eq $q) { $q = "" } elsif ($c eq "\\" && $q eq "\"") { $o .= kept(substr($s, ++$i, 1)) } else { $o .= kept($c) } next }
      if ($c eq "\x27" || $c eq "\"") { $q = $c; next }
      if ($c eq "\\") { my $d = substr($s, ++$i, 1); $o .= $d eq "\n" ? " " : kept($d); next }
      if (substr($s, $i, 3) ne "<<<" && substr($s, $i) =~ /^<<-?[ \t]*([\x27"]?)([^\s\x27"<>;&|()]+)\1/) { push @hd, $2; $o .= " "; $i += length($&) - 1; next }
      if ($c eq "\n") {
        $o .= "\n";
        for my $d (@hd) { while ($i + 1 < length $s) { my $e = index($s, "\n", $i + 1); $e = length $s if $e < 0; (my $l = substr($s, $i + 1, $e - $i - 1)) =~ s/^\t+//; $i = $e; last if $l eq $d } }
        @hd = (); next;
      }
      if ($c eq "&" && (($i > 0 && substr($s, $i - 1, 1) =~ /[<>]/) || substr($s, $i + 1, 1) eq ">")) { $o .= $c; next }
      if ($c eq "|" && $i > 0 && substr($s, $i - 1, 1) eq ">") { $o .= $c; next }
      $o .= $c =~ /[;&|()`]/ ? "\n" : $c;
    }
    print $o;'
}

# Whether a wrapper's option takes the next word as its value: wrapper_value <wrapper> <option>.
wrapper_value() {
  case "$1:$2" in
    xargs:-[ILnPsEdaJRS]|parallel:-[jSadEILnP]|nice:-n|nice:--adjustment|watch:-n|watch:--interval) return 0 ;;
    timeout:-s|timeout:-k|timeout:--signal|timeout:--kill-after|sudo:-[ugChpUrtD]|caffeinate:-[tw]) return 0 ;;
    stdbuf:-[ioe]|exec:-a) return 0 ;;
  esac
  return 1
}

# env's option word $1, with the next word $2: sets env_split to the text -S (--split-string, by
# any prefix: --s, --split=) splits into a command line, and env_next to 1 when the option's value
# is the next word. A short cluster reads to its first option that takes a value (-iS 'gh ...',
# -iu X); -u, -C, -P and -a take one, as do --unset, --chdir and --argv0 by any prefix.
env_split='' env_next=0
env_opt() {
  local o=$1 name rest c long
  env_split='' env_next=0
  case "$o" in
    --) return 0 ;;
    --*)
      name=${o#--}
      name=${name%%=*}
      case "split-string" in
        "$name"*) if [[ "$o" == *=* ]]; then env_split=${o#*=}; else env_split=${2:-}; env_next=1; fi; return 0 ;;
      esac
      for long in unset chdir argv0; do
        case "$long" in "$name"*) [[ "$o" == *=* ]] || env_next=1; return 0 ;; esac
      done
      return 0 ;;
  esac
  rest=${o#-}
  while [ -n "$rest" ]; do
    c=${rest:0:1}
    rest=${rest:1}
    case "$c" in
      S) if [ -n "$rest" ]; then env_split=$rest; else env_split=${2:-}; env_next=1; fi; return 0 ;;
      u|C|P|a) [ -n "$rest" ] || env_next=1; return 0 ;;
    esac
  done
}

# Whether any simple command in $1 starts gh, by any path, after assignments, redirections
# (>/dev/null, 2>&1, 2> file), shell keywords (if, then, do, {, ! and the like) and wrappers by any
# path (env, xargs, sudo, watch, parallel...) with their options and option values; or runs it from
# find's -exec, -execdir, -ok or -okdir. The bodies of sh -c, bash -c, eval, env -S and find's
# -exec are read the same way. A $( or backquote naming gh counts even inside double quotes,
# where the split doesn't look.
runs_gh() {
  local seg w k wr i sp nx
  grep -qE '(\$\(|`)[[:space:]]*["'\'']?([^[:space:]"'\'']*/)?gh["'\'']?([[:space:]]|$|\))' <<<"$1" && return 0
  while IFS= read -r seg; do
    set -f
    # shellcheck disable=SC2206
    w=($seg)
    set +f
    [ "${#w[@]}" -gt 0 ] || continue
    w=("${w[@]//$'\x1f'/ }")
    k=0 wr=''
    while [ "$k" -lt "${#w[@]}" ]; do
      case "${w[$k]}" in
        [A-Za-z_]*=*) ;;
        if|then|else|elif|fi|do|done|while|until|\{|\}|!) wr='' ;;
        # A redirection: its target is in the word (>/dev/null, 2>&1, 2>|err) or the next one (2> err.log).
        [0-9]*[\<\>]*|[\<\>]*|\&[\<\>]*) case "${w[$k]}" in *[\<\>]|*\>\|) k=$((k + 1)) ;; esac ;;
        -*) [ -n "$wr" ] || break
            if [ "$wr" = env ]; then
              # env -S splits its value into more of env's own arguments, options included.
              env_opt "${w[$k]}" "${w[$((k + 1))]:-}"
              sp=$env_split nx=$env_next
              [ -n "$sp" ] && runs_gh "env $sp" && return 0
              [ "$nx" = 1 ] && k=$((k + 1))
            else
              wrapper_value "$wr" "${w[$k]}" && k=$((k + 1))
            fi ;;
        [0-9]*) [ -n "$wr" ] || break ;;
        *) case "${w[$k]##*/}" in
             env|command|builtin|time|nice|nohup|timeout|exec|noglob|xargs|sudo|watch|parallel|caffeinate|stdbuf) wr=${w[$k]##*/} ;;
             *) break ;;
           esac ;;
      esac
      k=$((k + 1))
    done
    [ "$k" -lt "${#w[@]}" ] || continue
    # find runs the words after -exec, -execdir, -ok or -okdir as a command.
    for ((i = k + 1; i < ${#w[@]} - 1; i++)); do
      case "${w[$i]}" in -exec|-execdir|-ok|-okdir) runs_gh "${w[*]:$((i + 1))}" && return 0 ;; esac
    done
    case "${w[$k]##*/}" in
      gh) return 0 ;;
      eval) runs_gh "${w[*]:$((k + 1))}" && return 0 ;;
      bash|sh|zsh|dash|ksh)
        for ((i = k + 1; i < ${#w[@]}; i++)); do
          [[ "${w[$i]}" =~ ^-[A-Za-z]*c[A-Za-z]*$ ]] && { runs_gh "${w[*]:$((i + 1))}" && return 0; break; }
          [[ "${w[$i]}" == -* ]] || break
        done ;;
    esac
  done < <(split_cmd "$1"; echo)
  return 1
}

# The architect's and reviewer's searches: rg or git grep, one command. Shell metacharacters
# only inside quotes; inside double quotes, no $( or backquote, which still run there.
check_search() {
  local unq a words=()
  unq=$(printf '%s' "$cmd" | perl -e '
    my $s = do { local $/; <STDIN> }; my ($o, $q, $bad) = ("", "", 0);
    for (my $i = 0; $i < length $s; $i++) {
      my $c = substr($s, $i, 1);
      if ($q eq "\x27") { $q = "" if $c eq "\x27"; next }
      if ($q eq "\"") {
        if ($c eq "\\") { $i++ } elsif ($c eq "\"") { $q = "" } elsif ($c eq "`" || substr($s, $i, 2) eq "\$(") { $bad = 1 }
        next;
      }
      if ($c eq "\x27" || $c eq "\"") { $q = $c; next }
      if ($c eq "\\") { $i++; next }
      $o .= $c;
    }
    print $bad || $q ? "\$" : $o;') || deny "That search can't be read."
  case "$unq" in *[\;\&\|\`\$\<\>\(\)]*|*$'\n'*) deny "One plain search at a time: | \$ < > ; & only inside a quoted pattern, and no \$( or backquote even there." ;; esac
  set -f
  # shellcheck disable=SC2207
  words=($(split_cmd "$cmd"))
  set +f
  for a in ${words[@]+"${words[@]}"}; do
    case "${words[0]}" in
      rg) case "$a" in --pre|--pre=*|--pre-glob*|--hostname-bin*) deny "rg $a runs a program; search without it." ;; esac ;;
      git) case "$a" in --op*|--textc*|-O*|-[!-]*O*) deny "git grep $a runs a program; search without it." ;; esac ;;
    esac
  done
  exit 0
}

check_write() {
  local p
  p=$(target)
  [ -n "$p" ] || deny "That path can't be checked (missing, or with . or ..)."
  case "$role" in
    architect)
      [ -n "$top" ] || deny "Not in a git worktree."
      case "$p" in "$top"/docs/plans/?*|"$top"/docs/decisions/?*) exit 0 ;; esac
      deny "It writes only under docs/plans/ and docs/decisions/ of its worktree, not $p."
      ;;
    engineer)
      [ -n "$top" ] || deny "Not in a git worktree."
      case "$p" in "$top"/?*) ;; *) deny "It writes only inside its worktree, not $p." ;; esac
      case "${p#"$top"/}" in
        scripts/check.sh|scripts/check.repo.sh|.githooks/*|.claude/settings*)
          deny "The repo's checks and Claude settings are Alex's: ${p#"$top"/}." ;;
      esac
      exit 0
      ;;
    verifier)
      # The hook sees the user's $TMPDIR (/var/folders/...), and the verifier's sandboxed Bash its
      # own, /tmp/claude-<uid>: both are its temp folder. The harness keeps its own files in the
      # second (claude-settings-*.json, tasks/), which stay off limits. AGENT_GUARD_SANDBOX_TMP
      # stands in for it in tools/claude/test.sh, whose fixtures sit under it when it runs
      # sandboxed; it counts only as an existing folder under /tmp, /private/tmp or /var/folders.
      local t=${TMPDIR:-/tmp} s
      t=${t%/}
      s=/tmp/claude-$(id -u)
      if [ -n "${AGENT_GUARD_SANDBOX_TMP:-}" ] && [ -d "$AGENT_GUARD_SANDBOX_TMP" ]; then
        case "${AGENT_GUARD_SANDBOX_TMP%/}/" in
          /tmp/?*/|/private/tmp/?*/|/var/folders/?*/|/private/var/folders/?*/) s=${AGENT_GUARD_SANDBOX_TMP%/} ;;
        esac
      fi
      case "$p" in
        "$s"/*claude-settings-*.json|/private"$s"/*claude-settings-*.json|"$s"/tasks/*|"$s"/*/tasks/*|/private"$s"/tasks/*|/private"$s"/*/tasks/*)
          deny "$p is the harness's own file, not the verifier's: write elsewhere in \$TMPDIR." ;;
      esac
      case "$p" in "$t"/?*|/private"$t"/?*|"$s"/?*|/private"$s"/?*) exit 0 ;; esac
      deny "It writes files only in \$TMPDIR ($t, or $s inside the sandbox), not $p. It fixes nothing."
      ;;
    reviewer) deny "It never edits." ;;
  esac
}

check_bash() {
  cmd=$(jq -r '.tool_input.command // ""' <<<"$input")
  if runs_git push || runs_gh "$cmd"; then
    deny "git push and gh are the parent's."
  fi
  case "$role" in
    architect|reviewer)
      grep -qE '^(rg|git grep)( |$)' <<<"$cmd" && check_search
      case "$cmd" in *[\;\&\|\`\$\<\>]*|*$'\n'*) deny "One plain command at a time: no chaining, pipes, redirects or substitution." ;; esac
      if grep -qE '(^| )(--output|--no-verify|--ext-diff|--exec)(=| |$)' <<<"$cmd" || grep -qE '^git commit( .*)? -n( |$)' <<<"$cmd"; then
        deny "That option isn't allowed."
      fi
      if [ "$role" = architect ]; then
        grep -qE '^git (status|diff|log|add|commit|switch -c)( |$)' <<<"$cmd" && exit 0
        grep -qE '^git fetch origin [A-Za-z0-9._/-]+$' <<<"$cmd" && exit 0
        deny "It runs only git fetch origin <branch>, status, diff, log, add, commit and switch -c."
      fi
      grep -qE '^git (status|diff|log|show)( |$)' <<<"$cmd" && exit 0
      grep -qE '^git fetch( origin( [A-Za-z0-9._/-]+)*)?$' <<<"$cmd" && exit 0
      grep -qE '^git switch --detach [0-9a-f]{7,40}$' <<<"$cmd" && exit 0
      deny "It runs only git fetch, switch --detach <sha>, status, diff, log and show."
      ;;
    verifier)
      if runs_git 'commit|add|merge|rebase|reset|cherry-pick|revert|stash|am|apply|restore|rm|mv'; then
        deny "It changes no history and no tracked files."
      fi
      # Any switch or checkout must be exactly --detach <sha>.
      local s
      while IFS= read -r s; do
        [ -n "$s" ] || continue
        grep -qE '^git (switch|checkout) --detach [0-9a-f]{7,40}[[:space:]]*$' <<<"$s" \
          || deny "It moves only to the SHA it checks: git switch --detach <sha>."
      done < <(grep -oE "git([[:space:]]+(-[Cc][[:space:]]+[^[:space:]]+|--[^[:space:]]+))*[[:space:]]+(switch|checkout)[^;&|)]*" <<<"$cmd")
      exit 0
      ;;
    engineer) exit 0 ;;
  esac
}

case "$tool" in
  Read|Grep|Glob|WebFetch|WebSearch|LSP) exit 0 ;;
  SubagentHandback|ToolSearch|Skill|TodoWrite) exit 0 ;;
  Write|Edit|NotebookEdit) check_write ;;
  Bash) check_bash ;;
  *)
    case "$role" in engineer|verifier) exit 0 ;; esac
    deny "$tool isn't one of its tools."
    ;;
esac
