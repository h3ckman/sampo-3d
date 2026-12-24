#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# Claude Code SessionStart hook (h3ckman/forge#128; guide docs/guides/claude-config.md). Each
# Forge repo carries it in .claude/hooks/session-start.sh, a copy of forge's tools/claude/hooks/.
#
# It delays the session's start, so it stays fast, and what it prints reaches Claude as
# context, so each warning is one line that says what to do. It only reads the repo's files:
# nothing from a repo runs here, so a session can't change what runs when the next one starts.
#
# After a compaction (source "compact"; it's registered without a matcher, so it fires then too)
# it skips everything below and says one line: re-read the brief and the issue's latest note.
#
# On this Mac:
#   - a warning when the disk has under 25 GB free (guard-bash stops builds at 20);
#   - guard-bash (D-65): a warning when the installed script is missing or not executable, or
#     differs from the one install.sh recorded in ~/.claude/kit-install.json.
# In h3ckman repos:
#   - sets core.hooksPath to .githooks where the repo has that folder and nothing is set;
#   - fetches origin in the background, with git hooks off;
#   - says when the main checkout's kit copies differ from its pin, .claude/kit.json (D-66), and
#     in one line when a kit repo has no pin yet;
#   - kit repos: warns, to the person as well as to Claude, when the checkout has no AGENTS.md, no
#     CLAUDE.md, or a CLAUDE.md that doesn't import AGENTS.md (forge DOC-14, h3ckman/forge#386);
#   - iOS (a .xcodeproj at the root): warns when the simulator named in scripts/check.repo.sh
#     isn't there, or the Metal toolchain the repo's shaders need can't compile;
#   - Rust: warns when a rust-toolchain.toml's toolchain isn't installed;
#   - Android (a gradlew at the root): warns when there's no JDK or Android SDK.
# Claude Code copies .worktreeinclude's files into the worktrees it creates, so this doesn't.
# Tests: tools/claude/test.sh. These variables are for them: CLAUDE_SESSION_START_MIN_FREE_GB,
# CLAUDE_SESSION_START_NO_FETCH=1.
set -u
export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

min_free_gb=${CLAUDE_SESSION_START_MIN_FREE_GB:-25}
input=$(cat)

warnings=()
loud=()
warn() { warnings+=("$1"); }
# A warning the person sees too (systemMessage), for what leaves a session without its instructions.
warn_loud() { warnings+=("$1"); loud+=("$1"); }
finish() {
  [ ${#warnings[@]} -eq 0 ] && exit 0
  printf '%s\n' "${warnings[@]}" | jq -Rsc --arg loud "$(printf '%s\n' ${loud[@]+"${loud[@]}"})" '
    {hookSpecificOutput: {hookEventName: "SessionStart", additionalContext: rtrimstr("\n")}}
    + (if $loud == "" then {} else {systemMessage: ($loud | rtrimstr("\n"))} end)'
  exit 0
}

# What a session knew before a compaction is a summary now; its brief and issue hold the details.
if [ "$(jq -r '.source // empty' <<<"$input" 2>/dev/null)" = compact ]; then
  warn "Context was compacted: re-read your brief (its path is in your first message) and your issue's latest note before the next step."
  finish
fi

cwd=$(jq -r '.cwd // empty' <<<"$input" 2>/dev/null)
[ -n "$cwd" ] && cd "$cwd" 2>/dev/null || cd "$HOME" || exit 0

free_kb=$(df -k . 2>/dev/null | awk 'NR==2 {print $4}')
if [ -n "$free_kb" ] && [ "$free_kb" -lt $((min_free_gb * 1024 * 1024)) ]; then
  warn "Disk: only $((free_kb / 1024 / 1024)) GB free; guard-bash refuses builds under 20 GB. Tell the director, which archives merged worktrees; don't delete anything yourself."
fi

# guard-bash, which runs for every Bash command in every folder (D-65): install.sh records where
# it put it and its blob. Without the script, every command is refused.
record="$HOME/.claude/kit-install.json"
if [ -f "$record" ]; then
  g=$(jq -r '.guard.path // empty' "$record" 2>/dev/null)
  want=$(jq -r '.guard.blob // empty' "$record" 2>/dev/null)
  release=$(jq -r 'if .version then "kit-v\(.version)" else "a checkout" end' "$record" 2>/dev/null)
  if [ -z "$g" ] || [ ! -f "$g" ] || [ ! -x "$g" ]; then
    warn "guard-bash: the script install.sh recorded (${g:-none}) is missing or not executable, so every Bash command is refused. Tell Alex: tools/claude/install.sh --check, then install it again."
  elif [ "$(git hash-object --no-filters "$g" 2>/dev/null)" != "$want" ]; then
    warn "guard-bash: $g differs from the one install.sh put there ($release); something replaced it. Tell Alex: tools/claude/install.sh --check."
  fi
elif [ ! -x "$HOME/.claude/hooks/guard-bash.sh" ] && [ ! -x "${CLAUDE_MANAGED_DIR:-/Library/Application Support/ClaudeCode}/hooks/guard-bash.sh" ]; then
  warn "guard-bash isn't installed for this user (D-65). Tell Alex: tools/claude/install.sh --release <the latest kit-v tag>."
fi

root=$(git rev-parse --show-toplevel 2>/dev/null) || finish
git -C "$root" remote get-url origin 2>/dev/null | grep -qE 'github\.com[:/]h3ckman/' || finish
cd "$root" || finish
main=$(cd "$(git rev-parse --path-format=absolute --git-common-dir)/.." && pwd)

# Git hooks: commits run .githooks/pre-commit, the repo check's fast mode.
if [ -d .githooks ] && [ -z "$(git config core.hooksPath)" ]; then
  git config core.hooksPath .githooks 2>/dev/null \
    || warn "Git hooks are off here: run git config core.hooksPath .githooks from a terminal."
fi

# A background fetch keeps "behind origin" answers current. Hooks, gc and maintenance are off,
# so nothing from the repo runs.
if [ "${CLAUDE_SESSION_START_NO_FETCH:-}" != 1 ]; then
  ( git -c core.hooksPath=/dev/null -c gc.auto=0 -c maintenance.auto=false fetch --quiet origin </dev/null >/dev/null 2>&1 & )
fi

# The pin (D-66): the main checkout, which sessions load hooks, agents and skills from, holds the
# files its .claude/kit.json lists, by mode and blob, and settings.json the release's hooks block.
# One git call for every file.
name=$(basename "$(git remote get-url origin)" .git)
case "$name" in
  # sampo-3d's clones may still name it ViewportKit or forge-core.
  forge|forge-ios|forge-android|SlicerKit|sampo-3d|ViewportKit|forge-core|forge-business|OrcaCore) has_kit=1 ;;
  *) has_kit=0 ;;
esac
pin="$main/.claude/kit.json"
if [ "$has_kit" = 1 ] && [ ! -f "$pin" ]; then
  warn "Kit: $name has no .claude/kit.json yet, so its kit copies aren't pinned; the first kit release brings it (h3ckman/forge#220)."
elif [ "$has_kit" = 1 ]; then
  drift=()
  rels=()
  shas=()
  if ! jq -e '.files | type == "object"' "$pin" >/dev/null 2>&1; then
    drift+=(".claude/kit.json")
  else
    while IFS=$'\t' read -r rel mode sha target; do
      copy="$main/$rel"
      # A pinned link (h3ckman/forge#386) matches only as that link.
      if [ "$mode" = 120000 ]; then
        [ -L "$copy" ] && [ "$(readlink "$copy")" = "$target" ] || drift+=("$rel")
        continue
      fi
      if [ -L "$copy" ] || [ ! -f "$copy" ] || { [ "$mode" = 100755 ] && [ ! -x "$copy" ]; } || { [ "$mode" != 100755 ] && [ -x "$copy" ]; }; then
        drift+=("$rel")
      else
        rels+=("$rel")
        shas+=("$sha")
      fi
    done < <(jq -r '.files | to_entries[] | [.key, .value.mode, .value.blob, (.value.target // "")] | @tsv' "$pin")
  fi
  if [ ${#rels[@]} -gt 0 ]; then
    i=0
    while IFS= read -r got; do
      [ "$got" = "${shas[$i]}" ] || drift+=("${rels[$i]}")
      i=$((i + 1))
    done < <(for rel in "${rels[@]}"; do printf '%s\n' "$main/$rel"; done | git hash-object --no-filters --stdin-paths 2>/dev/null)
    # hash-object stops at a file it can't read: what it didn't hash counts as differing.
    while [ "$i" -lt ${#rels[@]} ]; do drift+=("${rels[$i]}"); i=$((i + 1)); done
  fi
  if jq -e 'has("hooks")' "$pin" >/dev/null 2>&1 \
     && ! jq -e --slurpfile k "$pin" '.hooks as $h | all($k[0].hooks | keys[]; $h[.] == $k[0].hooks[.])' "$main/.claude/settings.json" >/dev/null 2>&1; then
    drift+=("settings.json hooks")
  fi
  if [ ${#drift[@]} -gt 0 ]; then
    warn "Kit: $name's main checkout differs from its pin, kit $(jq -r '.version // "?"' "$pin" 2>/dev/null) (${drift[*]}). If it's behind origin, pull it; otherwise tell the director: these files come only from a kit release."
  fi
fi

# The instructions (forge DOC-14): AGENTS.md, and CLAUDE.md as the line @AGENTS.md, which loads it in
# every Claude Code version and session. Read in this session's own checkout, the files Claude loads.
if [ "$has_kit" = 1 ]; then
  if [ ! -f "$root/AGENTS.md" ] && [ ! -f "$root/CLAUDE.md" ]; then
    warn_loud "Instructions: this repo has neither AGENTS.md nor CLAUDE.md, so no project instructions loaded. Tell the director."
  elif [ ! -f "$root/AGENTS.md" ]; then
    warn_loud "Instructions: this repo has no AGENTS.md, the one instructions file (forge DOC-14); its instructions are still in CLAUDE.md, which loaded. Move them into AGENTS.md and leave CLAUDE.md as the one line @AGENTS.md."
  elif [ ! -f "$root/CLAUDE.md" ]; then
    warn_loud "Instructions: this repo has no CLAUDE.md, so Claude Code reads AGENTS.md only where its built-in reader works. Add CLAUDE.md as the one line @AGENTS.md (forge DOC-14)."
  elif [ "$(grep -v -e '^[[:space:]]*$' -e '^#' "$root/CLAUDE.md" | head -1 | tr -d '[:space:]')" != "@AGENTS.md" ]; then
    warn_loud "Instructions: CLAUDE.md doesn't import AGENTS.md, so AGENTS.md didn't load. Make CLAUDE.md the one line @AGENTS.md (forge DOC-14); until then, read AGENTS.md now."
  fi
fi

# iOS: the simulator the repo's layer builds for, and the Metal toolchain for its shaders.
if ls -d ./*.xcodeproj >/dev/null 2>&1 && command -v xcrun >/dev/null 2>&1; then
  if [ -f scripts/check.repo.sh ]; then
    sim=$(sed -nE 's/^[[:space:]]*CHECK_XCODE_DESTINATION=.*name=([^,"'"'"']+).*/\1/p' scripts/check.repo.sh | head -1)
    if [ -n "$sim" ] && ! xcrun simctl list devices available 2>/dev/null | grep -qF "    $sim ("; then
      warn "iOS: the simulator \"$sim\" that scripts/check.repo.sh builds for isn't installed. Create it with xcrun simctl create \"$sim\" \"$sim\", or tell Alex its runtime is missing."
    fi
  fi
  # The same one-line compile as forge-ios's scripts/check.repo.sh: xcrun metal --version can
  # succeed while compiling fails. A stale xcrun cache can hide a toolchain that's installed, so
  # it's cleared first.
  metal_compiles() {
    local dir rc
    dir=$(mktemp -d "${TMPDIR:-/tmp}/session-start-metal.XXXXXX") || return 1
    printf 'kernel void probe() {}\n' > "$dir/probe.metal"
    xcrun -sdk iphonesimulator metal -c "$dir/probe.metal" -o "$dir/probe.air" >/dev/null 2>&1
    rc=$?
    rm -rf "$dir"
    return $rc
  }
  if [ -n "$(git ls-files -- '*.metal' | head -1)" ] && { xcrun --kill-cache >/dev/null 2>&1; ! metal_compiles; }; then
    warn "iOS: the Metal toolchain can't compile, so the check skips the xcode build in the sandbox. Ask Alex to run xcodebuild -downloadComponent MetalToolchain."
  fi
fi

# Rust: each pinned toolchain.
while IFS= read -r channel; do
  [ -n "$channel" ] || continue
  if ! command -v rustup >/dev/null 2>&1; then
    warn "Rust: rustup isn't installed, and this repo pins toolchain $channel. Tell Alex."
  elif ! rustup toolchain list 2>/dev/null | grep -qE "^$channel(-|[[:space:]]|$)"; then
    warn "Rust: toolchain $channel (rust-toolchain.toml) isn't installed. Run rustup toolchain install $channel."
  fi
done < <(git ls-files -- 'rust-toolchain.toml' '*/rust-toolchain.toml' | while IFS= read -r f; do
  sed -nE 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$f" | head -1
done | sort -u)

# Android: a JDK and the SDK, once the repo has a Gradle build.
if [ -f gradlew ]; then
  if [ -z "${JAVA_HOME:-}" ] && ! /usr/libexec/java_home >/dev/null 2>&1; then
    warn "Android: no JDK found (JAVA_HOME or /usr/libexec/java_home). Tell Alex."
  fi
  if [ -z "${ANDROID_HOME:-}${ANDROID_SDK_ROOT:-}" ] && [ ! -d "$HOME/Library/Android/sdk" ]; then
    warn "Android: no Android SDK found (ANDROID_HOME or ~/Library/Android/sdk). Tell Alex."
  fi
fi

finish
