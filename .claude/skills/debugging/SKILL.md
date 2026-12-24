---
name: debugging
description: Find and fix a bug in four steps - reproduce it, narrow it to one place, fix it test first, confirm it's gone - and stop to report after 3 failed fixes. Use when a test, build or app behaves wrongly and the cause isn't obvious, when a first fix didn't work, or when a session keeps retrying the same thing.
---

# Debugging

A bug fixed by guessing comes back. Work through the four steps in order, and write down what each one shows: the report at the end is built from those notes. Every command runs as `sandbox-and-commands.md` says: builds and tests as plain one-line commands (`xcodebuild -project <path>/…`, `swift test --package-path <path>`, `cargo test --manifest-path <path>`), long ones in the background, on a simulator of your own.

## 1. Reproduce
- Make the bug happen on demand, with the smallest input that shows it: one test, one command, one tap sequence. Write the exact command and what it printed.
- Say what should happen and what happens instead, in a sentence each. If you can't say what should happen, ask before going on (`NEEDS_CONTEXT`).
- If it won't happen on demand, it's timing, state or the environment. Note what differs between a good run and a bad one (the device, the data, the order, the disk) before you change any code.
- No reproduction, no fix: a change you can't check is a guess.

## 2. Isolate
- Narrow it to one place: halve the input, the commits (`git bisect` between a good and a bad SHA), or the code path, until one step turns right into wrong.
- **Log at the boundary,** where data crosses from one part to another: a function's inputs and outputs, a file read or written, a request and its reply, a value handed to an engine. Log what crosses, not the code around it. One line on each side of a boundary says which side is wrong.
- The sandbox is a boundary too. A command that works in your terminal and fails here may be refused, not broken: read the error for "Operation not permitted", a missing login or a path outside your folders before you touch code, and say which limit it hit (`sandbox-and-commands.md`). Logs from a sandboxed run go in `$TMPDIR`.
- For the simulator or a device, read its log for your app's lines alone, and match them to the step that failed.
- Stop narrowing when you can name the line, the value and why it's wrong. Write that sentence down: it's the cause.

## 3. Fix, test first
- First the test (`engineering.md`, "Test first"): one that fails because of the cause you named, run and seen failing for that reason. Commit it before the fix.
- Then the smallest change that makes it pass. Fix the cause, not the symptom: a guard that hides a wrong value is not a fix.
- Take the temporary logging out before you commit.

## 4. Confirm
- The new test passes, and so does the reproduction from step 1, run the same way.
- The rest of the suite and the repo's `./scripts/check.sh` still pass: a fix that breaks something else isn't done.
- Look for the same cause elsewhere (`rg` for the pattern). Fix it there too, or name it in your report.

## When to stop
- **After 3 failed fixes, stop.** A fix failed when its test or the reproduction still fails, or when it breaks something else. Don't try a fourth: report instead.
- **The report:** status `BLOCKED` (or `DONE_WITH_CONCERNS` if a partial fix landed), then the reproduction, the cause as far as you narrowed it, each fix you tried and why it failed, and what you'd try next or who could answer it. Leave the failing test committed on your branch, so the next session starts from it.
- **Never weaken a check to get past a bug:** no skipped test, no loosened assertion, no `--no-verify`. If a test is wrong rather than the code, say so and why, and change it as its own commit.
