# The SCAD clean room ([h3ckman/sampo-3d#44](https://github.com/h3ckman/sampo-3d/issues/44))

**Status:** Current · **Updated:** 2026-12-21

How we write our own engine for the OpenSCAD language without copying OpenSCAD, which is GPL-2.0 and can't ship in a store build (forge D-38). The decision is forge D-69; the legal reasoning is forge `docs/research/scad-engine.md` §6, and the plan is forge `docs/plans/scad-engine.md`. The rules below bind every author of SCAD work in Sampo3D: people, Claude sessions and any other AI. Every source an author uses goes in the [log](clean-room-log.md).

## In short
- **A language and its behaviour are free to implement; someone's code and wording aren't.** We build from what OpenSCAD *does*, never from how it's written.
- **We learn what it does from two places only:** the user manual, read for behaviour and restated in our own words, and OpenSCAD's outputs, observed as a black box in CI.
- **OpenSCAD runs in one place:** the oracle job (`scad-oracle` in [`ci.yml`](../../.github/workflows/ci.yml)) on a Linux runner. Never on a developer's machine, never in an app.
- **Every author signs the log** before their first SCAD change, and every source they use is logged with its date.

## What we may use
| Source | For | How |
|---|---|---|
| [The OpenSCAD User Manual](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual) (CC BY-SA) | What each statement, built-in and special variable does | Read it, then write the rule in our own words. Its sentences and its examples never go into our files |
| [The cheat sheet](https://openscad.org/cheatsheet/) (CC BY) | The names of the built-ins and their parameters | Names and signatures are facts; its layout and text aren't copied |
| OpenSCAD's outputs, run by the oracle job | Behaviour the manual leaves out or leaves vague | Meshes, `ECHO`, `WARNING` and `ERROR` lines, render times and its `--summary` output, kept in `expectations.json` |
| OpenSCAD's release pages and checksums | Pinning the oracle's build | Metadata only: names, dates, digests |
| Permissively licensed `.scad` files ([`spec/scad/corpus.toml`](../../spec/scad/corpus.toml)) | Test input, and how real files use the language | Fetched by the manifest, never committed; each licence read and recorded |
| OpenSCAD's `examples/` folder | Test input | Only files whose own text dedicates them under CC0, fetched one by one; nothing else in that repository |
| The manual's examples | Test input | Only as separate files under their own licence, credited, and only if a later phase needs them |
| Other engines under permissive licences (OpenRSCAD, BelfrySCAD) | Second oracles | Their outputs, run as black boxes. Reading their code is the S0 review's job and is logged |
| Our own code and docs, manifold-rust (Apache-2.0), forge's plans and research | Everything else | As usual |

## What we never touch
- **OpenSCAD's source code:** its repository's `src/` and every other file in it except `examples/`, and source packages of any release.
- **OpenSCAD's tests:** `tests/`, their data and their expected outputs (GPL). The same goes for projects that copy them, such as openscad-rs.
- **Code quoted from either,** in issues, forums, answers, blog posts or patches.
- **Memory of either:** an author who has seen OpenSCAD's code doesn't reach for it. AI models have very likely seen it; they must not recall it, and when unsure how something behaves, they write a probe and let the oracle answer.
- **The manual's wording:** never pasted into code, comments, docs or test names.
- **Engines under GPL, AGPL or NonCommercial licences** (NeoSCAD, RapCAD, ImplicitCAD, Partwright and the like), and their tests.
- **`marble-run.scad`:** ScadBox's sample has no licence, so it stays out of git and out of CI. [`spec/scad/fixtures/45-marble-run-lookalike.scad`](../../spec/scad/fixtures/45-marble-run-lookalike.scad) is ours, written from the plan's description of what that file needs.

If a forbidden source turns up in a search result or a pasted snippet, stop reading, log it as a contact (below), and don't use what was seen.

## OpenSCAD as a black box
- **Where it runs:** only in the `scad-oracle` job of [`ci.yml`](../../.github/workflows/ci.yml), on `ubuntu-latest`, from OpenSCAD's official release, pinned by file name and SHA-256.
- **What we look at:** what any user sees. The meshes it exports, its console lines, its timings, and its `--summary` output.
- **What we write from it:**
  - expectations (numbers, lines and counts) in `spec/scad/`;
  - rules in our own words in the engine's docs, each citing the probe or fixture that showed it.
- **When the manual and the oracle disagree,** the oracle's output is the behaviour to match, and the doc says so.
- **Asking OpenSCAD a question means adding a file:** a probe under `spec/scad/probe/` or a fixture under `spec/scad/fixtures/`, MPL-2.0, written from scratch. The oracle answers on its next run.

## The log
[`clean-room-log.md`](clean-room-log.md) is the record a court or a reviewer would ask for. It's append-only.
- **Sources:** one row per source used, with the date, the author, the URL or path (with the commit or release where one exists), and what it was used for. Pages read only to choose test files count too.
- **Contacts:** one row whenever a forbidden source was seen by accident: what, when, by whom, and what was done (stopped, nothing used, the author moved off the affected code).
- **Attestations:** each author attests once, before their first SCAD change, and again in every pull request that changes engine code (below).

## Attestation
Each author, human or AI, adds this to the log under their name, with the date:

> I have not read OpenSCAD's source code or its tests, or code quoted from them, and I didn't use my memory of them for this work. What I know of OpenSCAD's behaviour comes from its user manual, its cheat sheet and its observed outputs, as logged here. I didn't copy the manual's wording.

An AI session attests in the log in its own name (its role and model), with the session or the brief that ran it, and adds this, since a model's general knowledge of the language comes from training it can't trace:

> My general knowledge of the OpenSCAD language comes from training. For this work I checked behaviour against the sources logged here, and I didn't knowingly recall OpenSCAD's source or tests. Where I wasn't sure how OpenSCAD behaves, I wrote a probe or a fixture instead of relying on memory.

A person reviewing that work attests for the review.

## Reviewing SCAD code, AI-written code most of all
Every pull request that touches the SCAD crates, `spec/scad/` or `docs/scad/`:
- **States its sources** in its body: the manual pages, probes and fixtures each behaviour comes from, and a link to the log rows.
- **Carries the author's attestation line,** or links the log row that holds it.
- **Is reviewed for provenance,** not only correctness. The reviewer looks for:
  - behaviour no logged source explains: a magic number, an odd special case, an order of operations. Each gets a probe, a fixture or a manual citation, or it goes;
  - names, comments or structure the author can't trace to the manual, a probe or our own design, which suggests recall;
  - text close to the manual's wording;
  - tests whose expected values didn't come from the oracle or from first principles.
- **Has a second reviewer when AI wrote most of it:** the session's manager or the director, never the author's own session.

## If something slips through
- **Stop:** the author or reviewer who finds it stops work on the affected code and logs a contact row.
- **Remove:** the change that used the source is reverted, not edited.
- **Rewrite:** another author rewrites the behaviour from the spec, probes and fixtures alone, and says so in the log.
- **Escalate:** Alex hears about it through the director the same day.

## Where things are
- The log: [`clean-room-log.md`](clean-room-log.md).
- The oracle, the corpus and the numbers probe: [`oracle.md`](oracle.md).
- What the geometry core still needs: [`geometry-additions.md`](geometry-additions.md).
