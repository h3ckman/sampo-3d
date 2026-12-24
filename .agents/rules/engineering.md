---
paths:
  - "**/*.swift"
  - "**/*.rs"
  - "**/*.kt"
  - "**/*.kts"
  - "**/*.py"
  - "**/*.sh"
  - "**/Package.swift"
  - "**/Cargo.toml"
  - "**/build.gradle*"
---

# How we build code

The family's engineering rules, for every Forge repo. A repo's own conventions win over them.

- **Conventional first:** follow the platform's and language's own conventions and the repo's existing patterns. The boring, standard way beats a clever one. Judge style against the official guides: Swift API Design Guidelines, Rust API Guidelines, Kotlin coding conventions.
- **Reuse before build:** look for an existing implementation (this repo, sibling repos, the standard library, the platform) before writing one. If you write a new one, say why reuse didn't fit.
- **Abstract on evidence:** no protocol, trait or generic for a single caller. When two real callers share a shape, extract it; never copy the same logic a third time.
- **Contract first at every boundary** (packages, processes, repos, files, the network): write the types or protocol, plus a JSON Schema (data) or OpenAPI (HTTP) spec with a valid example, before the code. Tests check the code against the spec. Generate code from the spec where tools allow, and never hand-edit generated code.
- **Test first:** a fix starts with a test that shows the bug, run and seen failing; a feature starts with the tests for its done-when list. The failing tests are committed before the code that makes them pass, with their failing output in the PR. A review checks the order.
- **Version what's saved or sent:** every file format and payload carries a version. Readers accept older versions; changes are additive; a breaking change gets a new version and a migration.
- **Small, deliberate public API:** internal by default, names that read as plain English where they're called, semver for anything published, and a changelog line for every breaking change.
- **The outside world sits behind a seam:** network, disk, clock, hardware, devices and third-party engines each go behind one interface, so tests fake them there and never touch the real thing.
- **Types carry meaning:** units, IDs, coordinates and states are named types or enums, not bare numbers, strings or bools. Make invalid states impossible to write.
- **No silent fallbacks:** fail loudly with a specific error that says what was expected. No catch-all handlers, and no defaults that hide missing data, unless Alex asks.
- **One way to do a thing:** when you replace code, remove the old path in the same change, or open an issue that says when it goes.
- **Dependencies:** prefer the platform and standard library. A new one needs a reason, an active maintainer and a license that fits the repo; its version follows `dependencies.md`.
- **A spec before big work:** anything bigger than about a day starts with a short written spec (goal, interface, examples, non-goals) that the work is checked against.
- **Keep the door open to selling** (forge D-38): Forge apps may be sold later, more likely as features behind a paid subscription native to the platform. Build nothing that rules that out.
