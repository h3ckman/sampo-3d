# Rust

**Status:** Current · **Updated:** 2026-12-19

The bar for every Rust change in ViewportKit: the crates in `rust/crates/` (Alex, 2026-12-19). Reviews lean on it, so a change that breaks a rule says why in its PR. Licenses and dependencies stay with `CONV-6` and forge D-23. Cite these rules as `RUST-n`. Numbers never change: a retired rule keeps its number and says so, and a new rule takes the next number. Each rule ends with the check that covers it; "Review" means a person looks in the PR.

## References

| Reference | Read it for |
|---|---|
| [Rust API Guidelines checklist](https://rust-lang.github.io/api-guidelines/checklist.html) | Naming, traits, docs, errors and future-proofing, for every public type |
| [rust-analyzer's style guide](https://rust-analyzer.github.io/book/contributing/style.html) | House style: preconditions, allocations, imports, dependencies |
| [Effective Rust](https://effective-rust.com/), David Drysdale | The why behind types, traits, dependencies and tooling |
| [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html), matklad | A flat `crates/` folder, each folder named exactly like its crate |
| [rust-analyzer's architecture](https://rust-analyzer.github.io/book/contributing/architecture.html) | Parser, then syntax tree, then semantics; each crate an API boundary; parsing never fails |
| [Rhai](https://github.com/rhaiscript/rhai) (MIT or Apache-2.0) | An interpreter embedded in Rust: its engine, syntax tree and resource limits |
| [ripgrep](https://github.com/BurntSushi/ripgrep), BurntSushi | Clean, documented crates and error handling |

### 1. Write to the reference books
When a rule below doesn't settle a question, follow the books above, in their order.
Read them for style only; copying their code still goes through forge D-23.
**Check:** Review.

## Tools

### 2. Format with `cargo fmt` as it is
No `rustfmt.toml` settings and no `#[rustfmt::skip]` without a comment saying why.
**Check:** `cargo fmt --all --check` (CI).

### 3. Clippy finds nothing
Run `cargo clippy --workspace --all-targets --locked -- -D warnings`. Allow a lint in the workspace's `Cargo.toml` or on one item, with a comment saying why.
**Check:** the same command (CI).

## Docs

### 4. Every public item has a doc comment
Each public library crate starts with `#![deny(missing_docs)]`. A doc says what the item is or does, in its units (millimeters, Z up) where that matters.
**Check:** `cargo clippy` (the lint fails the build).

## Errors and panics

### 5. Libraries return typed errors
A library's errors are an `enum` that implements `std::error::Error`, written with `thiserror`. Never `anyhow` in a library; a binary or a test may use it.
**Check:** Review.

### 6. No `unwrap` or `expect` outside tests
Return an error instead. The one exception is an invariant the code guarantees: use `expect`, and its message states the invariant (`"drawing_order lists only filled slots"`).
**Check:** Review.

### 7. Bad input never panics
A reader or builder given any bytes or settings returns an error or a finding, never a panic: parsing never fails.
**Check:** the crates' tests; Review.

## Unsafe

### 8. `unsafe` only in the `-ffi` crates
Every other crate starts with `#![forbid(unsafe_code)]`. The `-ffi` crates hold the C and UniFFI boundary and nothing else.
**Check:** Review.

### 9. Every `unsafe` block says why it's sound
A `// SAFETY:` comment right above each `unsafe` block names what the caller or the code guarantees. An `unsafe fn` has a `# Safety` section in its doc.
**Check:** Review.

## Crates

### 10. One flat `crates/` folder
Each crate sits in `rust/crates/<name>`, the folder named exactly like the crate, and is a member of `rust/Cargo.toml`. Shared dependency versions go in its `[workspace.dependencies]`.
**Check:** Review.

### 11. A crate is an API boundary
Other crates use only what it makes public. Keep the public surface small: `pub(crate)` by default, and nothing public just for a test.
**Check:** Review.
