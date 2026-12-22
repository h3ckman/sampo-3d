# Docs

A map of Sampo3D's docs. The plan for every Forge repo and the decisions (D-nn) live in [forge](https://github.com/h3ckman/forge/blob/main/docs/README.md); the doc rules are forge's [shared ones](https://github.com/h3ckman/forge/blob/main/docs/conventions/docs.md), and the repo's rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md).

## Where to start

| To find | Read |
|---|---|
| How to build and test, and how agents work here | [`../AGENTS.md`](../AGENTS.md) |
| The rules | [`../CONVENTIONS.md`](../CONVENTIONS.md) |
| The bar for every Rust change | [`conventions/rust.md`](conventions/rust.md) |
| The interaction rules and camera numbers, with test vectors in `spec/vectors`, shared with a future Kotlin implementation | [`spec.md`](spec.md) |
| This repo's decisions (`VK-n`) | [`decisions.md`](decisions.md) |
| What's in progress | [`plans/first-version.md`](plans/first-version.md): the first version, its products, the interaction rules, Android later |
| What's next | [`roadmap.md`](roadmap.md); the cross-repo gates are in forge's roadmap |

## Folders

| Folder | Holds |
|---|---|
| `plans/` | Plans in progress; finished ones move to `plans/done/` |
| `scad/` | The SCAD engine's [clean room](scad/clean-room.md) and its [log](scad/clean-room-log.md), the [oracle, corpus and numbers probe](scad/oracle.md), and the [geometry it needs](scad/geometry-additions.md) (forge D-69) |
