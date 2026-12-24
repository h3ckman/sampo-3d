#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# The repo check (h3ckman/forge#128, D-64): what a change must pass before it's committed,
# before a Claude Code session finishes, and on demand.
#
# Every Forge repo has a copy at scripts/check.sh. The source is forge's tools/claude/check.sh,
# and tools/claude/sync-check.sh copies it out, so change the source, never a copy. A repo adds
# its own layer in scripts/check.repo.sh (see tools/claude/check.repo.example.sh).
#
# It checks the changed files with the tools that fit them. A check whose tool isn't installed
# is skipped:
#   docs       the docs check from the kit release (scripts/docs-check/; forge runs tools/docs/),
#              in repos with docs/README.md
#   kit        the kit's copies match .claude/kit.json, offline (D-66), and no settings file
#              turns hooks off (disableAllHooks)
#   licenses   third-party.json against what the repo tracks (D-73), from the docs check's
#              folder; it also runs when kit is asked for, warns without a list until kit 2.0.0,
#              and fails, never skips, without python3
#   secrets    gitleaks over the changes
#   json       changed .json and .xcstrings files parse
#   shell      bash -n, then shellcheck (errors only), on changed shell scripts
#   workflows  actionlint on changed GitHub workflows
#   python     changed .py files parse
#   swift      swift build for each Swift package with changed files
#   xcode      each shared scheme named after the app it builds, in a .xcodeproj at the root;
#              inside the sandbox, a failure whose every error line is the sandbox's (a package
#              clone, the Metal toolchain, "Operation not permitted") is a skip, and
#              check-before-stop builds it
#   rust       cargo check for each Cargo workspace with changed files
#   gradle     ./gradlew assembleDebug when Kotlin, Java or Gradle files changed
# plus whatever the repo's layer adds.
#
# Usage: scripts/check.sh [--staged | --all] [--base <ref>] [--only <checks>] [--skip <checks>]
#   (default)  the whole branch: committed, uncommitted and untracked changes since the base,
#              with builds and the layer's checks. The Stop hook runs this.
#   --staged   staged files only, as staged, and only the fast checks: docs, kit, licenses,
#              secrets, json, shell, workflows and python. The git pre-commit hook runs this.
#   --all      every file in the repo, for instance after changing this script
#   --base     compare with this ref instead of the remote's default branch
#   --only     run only these checks, comma-separated, named as above or by the layer
#   --skip     leave out these checks, comma-separated
# Exit status: 0 when every check passes, 1 when one fails, 2 on a usage error.
#
# The layer, scripts/check.repo.sh, is sourced when it exists. It may set:
#   CHECK_SKIP                checks to leave out, comma-separated, as with --skip
#   CHECK_XCODE_DESTINATION   the -destination for xcodebuild (default: generic iOS Simulator)
#   CHECK_XCODE_ARCHS         ARCHS for xcodebuild, such as arm64, to match the session's builds
#   CHECK_XCODE_SCHEMES       the schemes the base builds, space-separated (default: every app scheme)
# and define repo_checks(), which runs last, except with --staged. It can use the helpers below:
#   run <check> <label> <command...>   run a command as a named check
#   note <check> <why>                 report a skipped check
#   changed <regex>                    did a changed path match this extended regex?
#   wanted <check>                     is this check selected by --only and --skip?
#   have <tool>                        is this tool installed?
#   xcode_build <project> <scheme>     build a scheme where the session last built it
# and the variables CHECK_MODE (branch, staged or all), CHECK_ROOT and CHECK_IN_SANDBOX (1 or 0).

set -u

usage() { awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"; }

CHECK_MODE=branch
base_ref=""
only=""
skip=""
while [ $# -gt 0 ]; do
  case "$1" in
    --all) CHECK_MODE=all ;;
    --staged) CHECK_MODE=staged ;;
    --base) [ $# -ge 2 ] || { usage >&2; exit 2; }; base_ref=$2; shift ;;
    --only) [ $# -ge 2 ] || { usage >&2; exit 2; }; only=$2; shift ;;
    --skip) [ $# -ge 2 ] || { usage >&2; exit 2; }; skip=$2; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "check: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

CHECK_ROOT=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "check: not inside a git repository" >&2; exit 2; }
root=$CHECK_ROOT
cd "$root" || exit 2
# A worktree's folder is named after its session, so the repo's name comes from the main checkout.
main_checkout=$(cd "$(git rev-parse --git-common-dir)/.." && pwd)

# Inside Claude Code's sandbox, SwiftPM and the Swift macros can't start sandboxes of their own.
CHECK_IN_SANDBOX=0
[ "${SANDBOX_RUNTIME:-}" = 1 ] && CHECK_IN_SANDBOX=1

CHECK_SKIP=""
CHECK_XCODE_DESTINATION="generic/platform=iOS Simulator"
CHECK_XCODE_ARCHS=""
CHECK_XCODE_SCHEMES=""
if [ -f scripts/check.repo.sh ]; then
  # shellcheck source=/dev/null
  . scripts/check.repo.sh || { echo "check: scripts/check.repo.sh failed to load" >&2; exit 2; }
fi
skip="$skip,$CHECK_SKIP"

work=$(mktemp -d "${TMPDIR:-/tmp}/check.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT

# "1 file", "2 files"
count() { local n; n=$(wc -l < "$1" | tr -d ' '); if [ "$n" = 1 ]; then echo "1 $2"; else echo "$n ${2}s"; fi; }

base=HEAD
case "$CHECK_MODE" in
  all)
    git -c core.quotePath=false ls-files > "$work/changed"
    ;;
  staged)
    git -c core.quotePath=false diff --cached --name-only --diff-filter=ACMR > "$work/changed"
    ;;
  branch)
    if [ -z "$base_ref" ]; then
      base_ref=$(git symbolic-ref -q --short refs/remotes/origin/HEAD 2>/dev/null) || base_ref=origin/main
    fi
    if ! base=$(git merge-base HEAD "$base_ref" 2>/dev/null); then
      echo "check: $base_ref not found, so only uncommitted changes are checked"
      base=HEAD
    fi
    { git -c core.quotePath=false diff --name-only "$base"
      git -c core.quotePath=false ls-files --others --exclude-standard
    } | sort -u > "$work/changed"
    ;;
esac
repo=$(basename "$main_checkout")
if [ ! -s "$work/changed" ]; then
  echo "check: $repo, nothing to check"
  exit 0
fi
case "$CHECK_MODE" in
  all) echo "check: $repo, all $(count "$work/changed" file)" ;;
  staged) echo "check: $repo, $(count "$work/changed" "staged file")" ;;
  branch) echo "check: $repo, $(count "$work/changed" "changed file") against $base_ref" ;;
esac

# The files the parse checks read: the working tree, or with --staged a copy of what's staged.
files=$root
if [ "$CHECK_MODE" = staged ]; then
  files="$work/staged"
  mkdir -p "$files"
  tr '\n' '\0' < "$work/changed" | git checkout-index -z --prefix="$files/" --stdin 2>/dev/null
fi

have() { command -v "$1" >/dev/null 2>&1; }
wanted() {
  case ",$skip," in *",$1,"*) return 1 ;; esac
  [ -z "$only" ] && return 0
  case ",$only," in *",$1,"*) return 0 ;; esac
  return 1
}
changed() { grep -qE "$1" "$work/changed"; }

# The changed paths matching an extended regex; with "files", only those that still exist.
pick() {
  grep -E "$1" "$work/changed" | while IFS= read -r f; do
    if [ "${2:-}" != files ] || [ -f "$files/$f" ]; then printf '%s\n' "$f"; fi
  done
}

# The changed paths other than docs, which every build check starts from.
grep -vE '\.md$|(^|/)docs/' "$work/changed" > "$work/code" || true

failed=""

# run <check> <label> <command...>: run it, print one line, and on failure its errors.
run() {
  local check=$1 label=$2 start=$SECONDS out rc
  shift 2
  wanted "$check" || return 0
  out=$("$@" 2>&1)
  rc=$?
  report "$check" "$label" "$start" "$rc" "$out"
}
# report <check> <label> <start> <exit status> <output>: run's line, for a command already run.
report() {
  local check=$1 label=$2 start=$3 rc=$4 out=$5
  if [ "$rc" -eq 0 ]; then
    printf 'ok    %-9s %s (%ss)\n' "$check" "$label" $((SECONDS - start))
    return 0
  fi
  printf 'FAIL  %-9s %s (%ss)\n' "$check" "$label" $((SECONDS - start))
  if printf '%s\n' "$out" | grep -qE '(^|[[:space:]:])error[:[:space:]]'; then
    printf '%s\n' "$out" | grep -E '(^|[[:space:]:])error[:[:space:]]|FAILED' | head -n 40 | sed 's/^/      /'
  else
    printf '%s\n' "$out" | tail -n 40 | sed 's/^/      /'
  fi
  failed="$failed $check"
  return 1
}

note() { wanted "$1" && printf 'skip  %-9s %s\n' "$1" "$2"; return 0; }

# The folder holding each path's nearest file named $1, one per line, without repeats.
nearest() {
  local f d
  while IFS= read -r f; do
    d=$f
    while :; do
      case "$d" in */*) d=${d%/*} ;; *) d=. ;; esac
      if [ -f "$d/$1" ]; then printf '%s\n' "$d"; break; fi
      [ "$d" = . ] && break
    done
  done | sort -u
}

# A file's modification time in seconds: GNU stat, then BSD's.
mtime() { stat -c %Y "$1" 2>/dev/null || stat -f %m "$1" 2>/dev/null; }

# The DerivedData folder Xcode last built this checkout's project in, so a check reuses the
# session's build instead of starting cold. Each folder's info.plist names its project, also
# for folders a session named with -derivedDataPath; info.plist changes only when the folder is
# made, so the folders are ranked by the log manifest every build rewrites.
derived_data_for() {
  local project_path=$1 dir plist folder newest="" newest_time=0 t
  for dir in ${CHECK_DERIVED_DATA_ROOTS:-"$HOME/Library/Developer/Xcode/DerivedData"}; do
    for plist in "$dir"/*/info.plist; do
      [ -f "$plist" ] || continue
      [ "$(/usr/libexec/PlistBuddy -c 'Print :WorkspacePath' "$plist" 2>/dev/null)" = "$project_path" ] || continue
      folder=${plist%/info.plist}
      t=$(mtime "$folder/Logs/Build/LogStoreManifest.plist") || t=$(mtime "$plist") || continue
      if [ "$t" -gt "$newest_time" ]; then newest_time=$t; newest=$folder; fi
    done
  done
  printf '%s' "$newest"
}

# Is an xcodebuild already running for this checkout: started here, or naming its project or
# DerivedData folder? A second build would wait on the locked build database and fail.
xcode_busy() {
  local project_path=$1 dd=$2 pid args cwd
  for pid in $(pgrep -x xcodebuild 2>/dev/null); do
    args=$(ps -o command= -p "$pid" 2>/dev/null)
    case "$args" in *"$project_path"*) return 0 ;; esac
    if [ -n "$dd" ]; then case "$args" in *"$dd"*) return 0 ;; esac; fi
    cwd=$(lsof -a -p "$pid" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p')
    [ "$cwd" = "$root" ] && return 0
  done
  return 1
}

# xcode_build <project> <scheme>: build one scheme, where and as the session built it.
xcode_build() {
  local project=$1 scheme=$2 dd label
  local -a args=(-quiet -project "$project" -scheme "$scheme" -destination "$CHECK_XCODE_DESTINATION")
  label="$project, $scheme"
  dd=$(derived_data_for "$root/$project")
  if xcode_busy "$root/$project" "$dd"; then
    note xcode "$label: an xcodebuild for this checkout is already running"
    return 0
  fi
  if [ -n "$dd" ]; then
    args+=(-derivedDataPath "$dd")
    label="$label, in DerivedData/${dd##*/}"
  fi
  [ -n "$CHECK_XCODE_ARCHS" ] && args+=("ARCHS=$CHECK_XCODE_ARCHS" ONLY_ACTIVE_ARCH=YES)
  if [ "$CHECK_IN_SANDBOX" = 1 ]; then
    # $(inherited) is for xcodebuild to expand, not the shell.
    # shellcheck disable=SC2016
    args+=(CODE_SIGNING_ALLOWED=NO -IDEPackageSupportDisableManifestSandbox=YES
      -IDEPackageSupportDisablePluginExecutionSandbox=YES 'OTHER_SWIFT_FLAGS=$(inherited) -disable-sandbox')
    # A failure that's the sandbox's, not the code's, is a skip: check-before-stop runs outside it.
    wanted xcode || return 0
    local start=$SECONDS out rc why
    out=$(xcodebuild "${args[@]}" build 2>&1)
    rc=$?
    if [ "$rc" -ne 0 ] && why=$(sandbox_failure "$out"); then
      note xcode "$label: $why in the sandbox; check-before-stop builds it outside"
      return 0
    fi
    report xcode "$label" "$start" "$rc" "$out"
    return
  fi
  run xcode "$label" xcodebuild "${args[@]}" build
}

# sandbox_failure <output>: why an xcodebuild failed inside the sandbox when every error line is
# the sandbox's, not the code's: a package clone or fetch (a dependency resolution counts only
# beside one), the Metal toolchain or its lookup, a write the sandbox refused. Warnings don't
# count. Any other error line (a compile, link or <unknown>:0 error, a missing input) fails it.
sandbox_failure() {
  local out=$1 errors line why=""
  errors=$(printf '%s\n' "$out" | grep -E '(^|[^[:alnum:]])error:' | grep -vE '^[[:space:]]*warning:') || return 1
  while IFS= read -r line; do
    case "$line" in
      *"Operation not permitted"*) [ -n "$why" ] || why='a write the sandbox refused ("Operation not permitted")' ;;
      *"missing Metal Toolchain"*|*"cannot execute tool 'metal'"*|*'unable to find utility "metal"'*)
        [ -n "$why" ] || why="the Metal toolchain failed" ;;
      *"Could not resolve package dependencies"*|*[Ff]"ailed to clone"*)
        printf '%s\n' "$out" | grep -vE '^[[:space:]]*warning:' \
          | grep -qE '[Ff]ailed to clone|unable to access|Could not resolve host|Operation not permitted' || return 1
        [ -n "$why" ] || why="a package clone failed" ;;
      *) return 1 ;;
    esac
  done <<<"$errors"
  echo "$why"
}

# docs: the docs check, in the repos laid out as D-46 says (docs/README.md). It comes with the kit
# release (scripts/docs-check/); forge runs its source, tools/docs/. Nothing reads forge live.
if wanted docs && [ -f docs/README.md ]; then
  docs_check=""
  for c in "$root/tools/docs/check.py" "$root/scripts/docs-check/check.py"; do
    if [ -f "$c" ]; then docs_check=$c; break; fi
  done
  if [ -z "$docs_check" ]; then
    printf 'FAIL  %-9s %s\n' docs "no docs check here: take the latest kit release (scripts/docs-check/, forge's docs/guides/claude-config.md, \"Releases\")"
    failed="$failed docs"
  elif [ "$CHECK_MODE" = staged ]; then
    run docs "docs check, staged" python3 "$docs_check" "$root" --staged
  elif [ "$base" != HEAD ]; then
    run docs "docs check" python3 "$docs_check" "$root" --since "$base"
  else
    run docs "docs check" python3 "$docs_check" "$root"
  fi
fi

# kit: each file .claude/kit.json lists is there with its mode and blob, each link it lists is that
# link (120000, its target) to a file that's there, and settings.json's hooks
# are the release's block (D-66). With --staged it reads what's staged. A repo the first release
# hasn't reached has no kit.json yet, which is a note, not a failure.
kit_matches() {
  local pin=.claude/kit.json settings=.claude/settings.json path mode blob got bad=0 staged
  # With --staged, the pin and the settings are read as staged too.
  if [ "$CHECK_MODE" = staged ]; then
    pin="$work/kit.json" settings="$work/settings.json"
    git show :.claude/kit.json > "$pin" 2>/dev/null || : > "$pin"
    git show :.claude/settings.json > "$settings" 2>/dev/null || : > "$settings"
  fi
  jq -e '.files | type == "object"' "$pin" >/dev/null 2>&1 || { echo ".claude/kit.json: error: doesn't parse, or has no files"; return 1; }
  while IFS=$'\t' read -r path mode blob target; do
    if [ "$CHECK_MODE" != staged ] && [ "$mode" = 120000 ]; then
      # A pinned link (h3ckman/forge#386): that link, to a file that's there. A link checked out as a
      # plain file holds the link's own text, so its blob matches and only its type tells.
      if [ -L "$path" ]; then
        if [ "$(readlink "$path")" != "$target" ]; then
          echo "$path: error: links to $(readlink "$path"), want $target"; bad=1
        elif [ ! -f "$path" ]; then
          echo "$path: error: links to a file that isn't there"; bad=1
        fi
      elif [ -f "$path" ] && [ "$(git hash-object --no-filters -- "$path")" = "$blob" ]; then
        echo "$path: error: is a link checked out as a plain file (core.symlinks is off, as on Windows): turn it on and check out again"; bad=1
      elif [ -e "$path" ]; then
        echo "$path: error: is a file, not a link to $target"; bad=1
      else
        echo "$path: error: is missing"; bad=1
      fi
      continue
    fi
    if [ "$CHECK_MODE" = staged ]; then
      staged=$(git ls-files -s -- "$path")
      got="${staged%% *} $(awk '{print $2}' <<<"$staged")"
    elif [ -L "$path" ] || [ ! -f "$path" ]; then
      got=missing
    else
      got="100644 $(git hash-object --no-filters -- "$path")"
      [ -x "$path" ] && got="100755 ${got#* }"
    fi
    if [ "$got" != "$mode $blob" ]; then
      echo "$path: error: differs from kit $(jq -r .version "$pin") (want $mode $blob, have ${got:-missing})"
      bad=1
    fi
  done < <(jq -r '.files | to_entries[] | [.key, .value.mode, .value.blob, (.value.target // "")] | @tsv' "$pin")
  if jq -e 'has("hooks")' "$pin" >/dev/null && ! jq -e --slurpfile k "$pin" '
       .hooks as $h | all($k[0].hooks | keys[]; $h[.] == $k[0].hooks[.])' "$settings" >/dev/null 2>&1; then
    echo ".claude/settings.json: error: its hooks differ from kit $(jq -r .version "$pin")"
    bad=1
  fi
  [ "$bad" = 0 ] || echo "error: take these files from the kit release, never edit them here (forge's docs/guides/claude-config.md, \"Releases\")"
  return $bad
}
# kit, too: a repo's disableAllHooks: true turns off every hook, the user's guard-bash included
# (only managed hooks survive), and no hook can warn about it. So the committed settings.json (as
# staged, with --staged) and the main checkout's untracked settings.local.json must not set it.
hooks_off() {
  local f name
  for name in .claude/settings.json "$main_checkout/.claude/settings.local.json"; do
    f=$name
    if [ "$name" = .claude/settings.json ] && [ "$CHECK_MODE" = staged ]; then
      f="$work/hooks-settings.json"
      git show :.claude/settings.json > "$f" 2>/dev/null || : > "$f"
    fi
    [ -f "$f" ] && jq -e '.disableAllHooks == true' "$f" >/dev/null 2>&1 && printf '%s\n' "$name"
  done
  return 0
}
if wanted kit && have jq; then
  hooks_off > "$work/hooks-off"
  if [ -s "$work/hooks-off" ]; then
    printf 'FAIL  %-9s %s\n' kit "hooks are turned off"
    while IFS= read -r f; do
      printf '      %s: error: sets disableAllHooks: true, which turns off every hook, guard-bash included; remove the key\n' "$f"
    done < "$work/hooks-off"
    failed="$failed kit"
  fi
fi
if wanted kit; then
  if [ ! -f .claude/kit.json ]; then
    note kit "no .claude/kit.json yet; the first kit release brings it"
  elif ! have jq; then
    printf 'FAIL  %-9s %s\n' kit "jq isn't installed, and the kit check needs it"
    failed="$failed kit"
  else
    run kit "copies match kit $(jq -r .version .claude/kit.json 2>/dev/null)" kit_matches
  fi
fi

# licenses: third-party.json against what the repo tracks (D-73; forge's docs/guides/licenses.md). It comes
# with the docs check (scripts/docs-check/checks/; forge runs tools/docs/checks/), reports under its own name,
# and runs whenever kit is asked for too, so CI's --only docs,kit runs it. --skip licenses leaves it out;
# --skip kit doesn't. Without third-party.json its findings are warn lines until kit 2.0.0; never a skip.
licenses_wanted() {
  case ",$skip," in *",licenses,"*) return 1 ;; esac
  [ -z "$only" ] && return 0
  case ",$only," in *",licenses,"*|*",kit,"*) return 0 ;; esac
  return 1
}
if licenses_wanted; then
  licenses_check=""
  for c in "$root/tools/docs/checks/licenses.py" "$root/scripts/docs-check/checks/licenses.py"; do
    if [ -f "$c" ]; then licenses_check=$c; break; fi
  done
  if [ -z "$licenses_check" ]; then
    printf 'FAIL  %-9s %s\n' licenses "no licenses check here: take the latest kit release (scripts/docs-check/checks/, forge's docs/guides/claude-config.md, \"Releases\")"
    failed="$failed licenses"
  elif ! have python3; then
    printf 'FAIL  %-9s %s\n' licenses "python3 isn't installed, and the licenses check needs it"
    failed="$failed licenses"
  else
    licenses_args=("$root")
    [ "$CHECK_MODE" = staged ] && licenses_args+=(--staged)
    start=$SECONDS
    out=$(python3 "$licenses_check" "${licenses_args[@]}" 2>&1)
    rc=$?
    case "$rc" in
      0) printf 'ok    %-9s %s (%ss)\n' licenses "$(printf '%s\n' "$out" | tail -n 1)" $((SECONDS - start)) ;;
      3) printf '%s\n' "$out" | while IFS= read -r line; do printf 'warn  %-9s %s\n' licenses "$line"; done ;;
      *) report licenses "third-party.json" "$start" "$rc" "$out" ;;
    esac
  fi
fi

# secrets: with --staged, what's staged; otherwise the commits since the base, then what no
# commit holds yet.
if wanted secrets; then
  if ! have gitleaks; then
    note secrets "gitleaks isn't installed"
  elif [ "$CHECK_MODE" = staged ]; then
    run secrets "staged changes" gitleaks git --pre-commit --staged --redact --no-banner --log-level error .
  else
    if [ "$base" != HEAD ] && [ "$(git rev-list --count "$base..HEAD")" -gt 0 ]; then
      run secrets "commits since $base_ref" gitleaks git --log-opts="$base..HEAD" --redact --no-banner --log-level error .
    fi
    git diff HEAD > "$work/uncommitted"
    # Text files up to 2 MB; anything else is skipped.
    # shellcheck disable=SC2015
    git ls-files -z --others --exclude-standard | while IFS= read -r -d '' f; do
      [ -f "$f" ] && [ "$(wc -c < "$f")" -le 2000000 ] && grep -Iq . "$f" || continue
      printf '+++ %s\n' "$f"
      cat "$f"
    done >> "$work/uncommitted"
    if [ -s "$work/uncommitted" ]; then
      run secrets "uncommitted and untracked files" gitleaks stdin --redact --no-banner --log-level error < "$work/uncommitted"
    fi
  fi
fi

# The parse checks read from $files, so with --staged they see what's staged.
in_files() { (cd "$files" && "$@"); }

# json: JSON with comments (tsconfig, VS Code and dev container settings) is left out, and a
# byte order mark is allowed.
pick '\.(json|xcstrings)$' files | grep -vE '(^|/)(tsconfig|jsconfig)[^/]*\.json$|(^|/)\.(vscode|devcontainer)/' > "$work/json"
parse_json() {
  python3 -c '
import json, sys
bad = 0
for name in sys.stdin.read().splitlines():
    try:
        with open(name, encoding="utf-8-sig") as f:
            json.load(f)
    except Exception as e:
        print(f"{name}: error: {e}")
        bad = 1
sys.exit(bad)' < "$work/json"
}
if [ -s "$work/json" ]; then
  run json "$(count "$work/json" file) parse" in_files parse_json
fi

# shell: bash and sh scripts; zsh and fish scripts are left out.
pick '\.(sh|bash)$' files | while IFS= read -r f; do
  head -n 1 "$files/$f" | grep -qE '^#!.*[/ ](zsh|fish)' || printf '%s\n' "$f"
done > "$work/sh"
syntax_sh() {
  local f bad=0
  while IFS= read -r f; do bash -n "$f" || bad=1; done < "$work/sh"
  return $bad
}
lint_sh() { tr '\n' '\0' < "$work/sh" | xargs -0 shellcheck -S error; }
if [ -s "$work/sh" ]; then
  run shell "bash -n on $(count "$work/sh" script)" in_files syntax_sh
  if have shellcheck; then run shell "shellcheck" in_files lint_sh; else note shell "shellcheck isn't installed"; fi
fi

# workflows: actionlint, with shellcheck's errors only in the run steps, as for scripts. The
# repo's .github/actionlint.yaml is named, staged copy first: actionlint finds it only beside a
# .git, which the staged copy lacks.
pick '^\.github/workflows/[^/]+\.ya?ml$' files > "$work/workflows"
lint_workflows() {
  local config=()
  if [ -f "$files/.github/actionlint.yaml" ]; then config=(-config-file "$files/.github/actionlint.yaml")
  elif [ -f "$root/.github/actionlint.yaml" ]; then config=(-config-file "$root/.github/actionlint.yaml"); fi
  tr '\n' '\0' < "$work/workflows" | SHELLCHECK_OPTS='--severity=error' xargs -0 actionlint -no-color -oneline ${config[@]+"${config[@]}"}
}
if [ -s "$work/workflows" ]; then
  if have actionlint; then run workflows "actionlint" in_files lint_workflows; else note workflows "actionlint isn't installed"; fi
fi

# python: parsed without running anything or writing bytecode.
pick '\.py$' files > "$work/py"
parse_py() {
  python3 -c '
import ast, sys
bad = 0
for name in sys.stdin.read().splitlines():
    try:
        with open(name, encoding="utf-8") as f:
            ast.parse(f.read(), name)
    except SyntaxError as e:
        print(f"{name}:{e.lineno}: error: {e.msg}")
        bad = 1
sys.exit(bad)' < "$work/py"
}
if [ -s "$work/py" ]; then
  run python "$(count "$work/py" file) parse" in_files parse_py
fi

# Builds and the layer's checks take minutes, so the pre-commit hook leaves them out.
if [ "$CHECK_MODE" != staged ]; then

  # swift: every package with changed files, built for this Mac.
  if wanted swift && have swift; then
    nearest Package.swift < "$work/code" > "$work/packages"
    while IFS= read -r pkg; do
      if [ "$CHECK_IN_SANDBOX" = 1 ]; then
        run swift "$pkg" swift build --package-path "$pkg" --disable-sandbox
      else
        run swift "$pkg" swift build --package-path "$pkg"
      fi
    done < "$work/packages"
  fi

  # xcode: a root project's shared schemes that each build the app they're named after, when
  # the app's files changed (anything outside the repo's tooling folders).
  if wanted xcode && have xcodebuild && grep -qvE '^(\.github|\.githooks|\.claude|scripts|tools)/' "$work/code"; then
    for project in *.xcodeproj; do
      [ -d "$project" ] || continue
      for scheme_file in "$project"/xcshareddata/xcschemes/*.xcscheme; do
        [ -f "$scheme_file" ] || continue
        scheme=$(basename "$scheme_file" .xcscheme)
        grep -q "BuildableName = \"$scheme.app\"" "$scheme_file" || continue
        if [ -n "$CHECK_XCODE_SCHEMES" ]; then
          case " $CHECK_XCODE_SCHEMES " in *" $scheme "*) ;; *) continue ;; esac
        fi
        xcode_build "$project" "$scheme"
      done
    done
  fi

  # rust: the workspace around each changed crate. Fuzz crates need nightly, so they're left out.
  if wanted rust && have cargo; then
    nearest Cargo.toml < "$work/code" | while IFS= read -r crate; do
      case "/$crate/" in */fuzz/*) continue ;; esac
      workspace=$crate
      d=$crate
      while [ "$d" != . ]; do
        case "$d" in */*) d=${d%/*} ;; *) d=. ;; esac
        if [ -f "$d/Cargo.toml" ] && grep -q '^\[workspace\]' "$d/Cargo.toml"; then workspace=$d; fi
      done
      printf '%s\n' "$workspace"
    done | sort -u > "$work/workspaces"
    while IFS= read -r workspace; do
      run rust "$workspace" cargo check --manifest-path "$workspace/Cargo.toml" --workspace --all-targets --quiet
    done < "$work/workspaces"
  fi

  # gradle
  if wanted gradle && [ -x ./gradlew ] && grep -qE '\.(kt|kts|java|gradle)$|(^|/)gradle\.properties$|AndroidManifest\.xml$' "$work/code"; then
    run gradle "assembleDebug" ./gradlew --quiet assembleDebug
  fi

  # The repo's own checks, from scripts/check.repo.sh.
  if declare -F repo_checks >/dev/null; then
    repo_checks
  fi
fi

if [ -n "$failed" ]; then
  echo "check: failed:$failed"
  exit 1
fi
echo "check: passed"
