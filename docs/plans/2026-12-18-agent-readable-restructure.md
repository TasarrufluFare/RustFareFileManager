# Agent-Readable Restructure Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Tick boxes in this file as you go; it is the progress record other agents resume from.

**Goal:** Group the 18 flat `src/*.rs` files into three folders and add an append-only doc system (decisions, handoffs, chat log) so any AI agent finds code and context in one read.

**Architecture:** Pure moves, no behaviour change. `src/engine/` = file operations with no UI (fsops, index, jobs). `src/platform/` = Windows shell integration (win, tray, shellwatch, jumplist, launch). `src/gui/` = egui screens and caches (app, ui, views, gallery, settings_ui, colors, icons, cloud). `src/main.rs` stays at the root. Paths `crate::X` become `crate::<folder>::X`.

**Tech Stack:** Rust 2021, eframe 0.32, windows 0.62, PowerShell, Python 3 (chat-log hook).

**Spec:** user request of 2026-12-18 (quoted in `docs/decisions/0001-agent-readable-layout.md`, created in Task 1).

## Global Constraints

- No behaviour change: `cargo build` and `cargo test` results after every task equal the Task 0 baseline.
- Module folder names: `engine`, `platform`, `gui` (not `core`: it clashes with Rust's `core` crate).
- Root stays as is for user-facing entry points: `build_setup.ps1`, `README.md`, `Cargo.toml`, `build.rs`, `assets/`, `installer/`, `examples/`, `bench/`, `testfiles/`.
- All docs are Markdown; logs, decisions and handoffs are append-only, one dated entry or file each, newest last (log) or highest number/date (files).
- `graphify` is run by the user only (`/graphify` or `graphify update .`); agents read `graphify-out/GRAPH_REPORT.md` and query the graph.
- One commit per task, on branch `restructure/agent-readable`.

## Review Focus

1. Tests that build paths from `CARGO_MANIFEST_DIR` (`testfiles/`) keep working after their file moves — covered by running the full `cargo test` in Tasks 3–5.
2. `include_bytes!("../assets/icon_64.rgba")` in `src/main.rs` — main.rs does not move; Task 5 greps for any other `include_*!` with relative paths.
3. The one grouped import `use crate::{fsops, jobs, win};` in `src/win_tests.rs` — the sed in Task 3/4 does not match it; Task 4 rewrites it by hand.
4. The chat-log hook must never block or fail a turn (bad JSON, missing transcript) — Task 2 tests it with empty input.
5. `installer/` is a separate crate and must still build — Task 5 runs `cargo build --manifest-path installer/Cargo.toml`.

---

### Task 0: Baseline and branch

- [x] `git switch -c restructure/agent-readable`
- [x] Run `cargo build` and `cargo test`; write the `test result:` lines into `docs/handoff/` in Task 1's first handoff file. Expected: build OK; record pass/fail/ignored counts as the baseline.

### Task 1: Doc skeleton

**Files:**
- Create: `AGENTS.md` (≤60 lines: what the app is, folder map, where each doc lives, how to resume work, token rules)
- Create: `CLAUDE.md` containing only `@AGENTS.md`
- Create: `CONTEXT.md` (glossary of domain terms: Entry, Tab, Job/Progress, IndexData, CloudCache, IconCache, Gallery, Settings, shell watch, jump list — one line each, from GRAPH_REPORT god nodes)
- Create: `docs/decisions/README.md` (ADR format: `NNNN-title.md` with Date / Status / Context / Decision / Consequences)
- Create: `docs/decisions/0001-agent-readable-layout.md` (this restructure: folders, doc system, graphify-by-user rule)
- Create: `docs/handoff/README.md` (template: Date, Agent, Done, In progress, Next step, Open questions, Files touched) and `docs/handoff/2026-12-18-01-restructure-start.md` (baseline from Task 0)
- Create: `docs/log/README.md` (explains `chat.md` is written by the hook)
- Move: `BENCHMARK.md` → `docs/BENCHMARK.md`; Modify `README.md:92` link to `docs/BENCHMARK.md`
- Modify: `.gitignore` — add `/graphify-out/*` and `!/graphify-out/GRAPH_REPORT.md`
- Move: this plan stays in `docs/plans/`

- [x] Create files above.
- [x] Verify: `git status` shows only these paths; README link resolves (`test -f docs/BENCHMARK.md`).
- [x] Commit: `docs: add agent index, glossary, ADR, handoff and log folders`

### Task 2: Chat-log hook

**Files:**
- Create: `.claude/hooks/chat_log.py` — reads hook JSON from stdin. On `UserPromptSubmit`: append `\n## YYYY-MM-DD HH:MM · user\n\n<prompt>\n` to `docs/log/chat.md`. On `Stop`: read `transcript_path` (JSONL), take the last `assistant` message's text blocks, append `## ... · claude` entry. Any exception → exit 0 silently. Uses `CLAUDE_PROJECT_DIR` for the repo root.
- Create: `.claude/settings.json` — hooks `UserPromptSubmit` and `Stop`, each `python "$CLAUDE_PROJECT_DIR/.claude/hooks/chat_log.py"`.

- [x] Test: `echo '{"hook_event_name":"UserPromptSubmit","prompt":"deneme"}' | python .claude/hooks/chat_log.py` → `docs/log/chat.md` ends with the `deneme` entry; `echo '' | python .claude/hooks/chat_log.py` → exit 0, file unchanged.
- [x] Remove the test entry from `docs/log/chat.md`.
- [x] Commit: `chore: log every chat turn to docs/log/chat.md`

### Task 3: `src/engine/`

**Files:**
- Move: `src/fsops.rs` → `src/engine/fsops.rs`, `src/fsops/tests.rs` → `src/engine/fsops/tests.rs`
- Move: `src/index.rs` → `src/engine/index.rs`, `src/index_tests.rs` → `src/engine/index/tests.rs` (declare `#[cfg(test)] mod tests;` at the end of index.rs; remove `mod index_tests;` from main.rs)
- Move: `src/jobs.rs` → `src/engine/jobs.rs`
- Create: `src/engine/mod.rs` with `pub mod fsops; pub mod index; pub mod jobs;` and a 3-line `//!` doc
- Modify: `src/main.rs` (`mod engine;` replaces the three `mod` lines); every `src/**/*.rs`: `crate::fsops\b` → `crate::engine::fsops`, same for `index`, `jobs`; in the moved index tests `crate::index` → `super`

- [x] `git mv` each file (keeps history).
- [x] Rewrite paths with `sed -i -E 's/crate::(fsops|index|jobs)\b/crate::engine::\1/g' $(git ls-files 'src/*.rs')`.
- [x] Verify: `cargo build` OK, `cargo test` counts = baseline.
- [x] Commit: `refactor: move fsops, index, jobs into src/engine`

### Task 4: `src/platform/`

**Files:**
- Move: `win.rs`, `tray.rs`, `shellwatch.rs`, `jumplist.rs`, `launch.rs` → `src/platform/`; `src/win_tests.rs` → `src/platform/win_tests.rs`
- Create: `src/platform/mod.rs` (`pub mod win; pub mod tray; pub mod shellwatch; pub mod jumplist; pub mod launch; #[cfg(test)] mod win_tests;` — copy the existing `#[cfg(...)]` attributes from main.rs for each)
- Modify: `src/win_tests.rs` line 10 `use crate::{fsops, jobs, win};` → `use crate::engine::{fsops, jobs}; use crate::platform::win;`
- Modify: paths `crate::(win|tray|shellwatch|jumplist|launch)\b` → `crate::platform::\1`

- [ ] `git mv`, sed, hand-fix the grouped import.
- [ ] Verify: `cargo build`, `cargo test` = baseline.
- [ ] Commit: `refactor: move Windows shell integration into src/platform`

### Task 5: `src/gui/` and final checks

**Files:**
- Move: `app.rs`, `ui.rs`, `views.rs`, `gallery.rs`, `settings_ui.rs`, `colors.rs`, `icons.rs`, `cloud.rs` → `src/gui/`
- Create: `src/gui/mod.rs`
- Modify: paths `crate::(app|ui|views|gallery|settings_ui|colors|icons|cloud)\b` → `crate::gui::\1`

- [ ] `git mv`, sed.
- [ ] `grep -rn 'include_\(bytes\|str\)!' src` → only `src/main.rs` (else fix the relative path).
- [ ] Verify: `cargo build`, `cargo test` = baseline, `cargo build --manifest-path installer/Cargo.toml` OK, `cargo build --example bench` OK.
- [ ] Update `AGENTS.md` folder map; append handoff `docs/handoff/2026-12-18-02-restructure-done.md`.
- [ ] Commit: `refactor: move egui screens into src/gui`
- [ ] Ask the user to run `graphify update .` so the map matches the new paths.
