# Search Popup + Dialog Pick Implementation Plan

> Execute inline (superpowers:executing-plans). Spec: docs/decisions/0004-search-popup-and-dialog-pick.md.

**Goal:** Opt-in Gezgin Fare search window replacing Windows Search, opt-in "pick in Gezgin Fare" for Open/Save dialogs, taskbar search icon mode — without AV-triggering techniques.

## Global Constraints
- No `WH_KEYBOARD_LL`, no injection, no process killing, no new crates.
- New settings default off; existing behaviour unchanged when off.
- `///` doc comments on every new item (Turkish, like the codebase).
- Baseline: `cargo test` 33 passed / 1 failed (speed test) / 4 ignored (flake may add 1).

## Review Focus
1. Dialog pick when GF is hidden in tray: must show main, then re-hide after sending.
2. SearchHost foreground firing repeatedly (debounce) — must not loop open/close.
3. Popup losing focus right after opening (foreground lock) — must still get focus.
4. Multi-file pick in a single-select dialog — dialog shows its own error; no crash.
5. Registry value absent (fresh Windows) when toggling icon mode — restore must delete/keep sane.

## Tasks
- [ ] **1 Settings + shellwatch:** `Settings.{search_replace, search_popup_top, dialog_pick, taskbar_search_prev: Option<u32>}`; `Config.{search_replace, dialog_pick}`; `Capture::{Search(String), Pick(isize)}`; `process_name(hwnd)`, `uia_focused_text()`, debounce; `pick_send(dlg, files)`, `pick_goto(dlg, dir)` queued to the watch thread; `restore` gains `press_ok`. Unit test: `dialog_names(&[..]) -> String`.
- [ ] **2 Search popup:** `gui/search_popup.rs` — `SearchPopup` state + `show(&mut App, ctx)` via `show_viewport_immediate`; `popup_pos(work_area, size, top) -> Pos2` with unit test; `win::bring_to_front(hwnd)` extracted from `bring_main_to_front`; `win::work_area()`.
- [ ] **3 Dialog pick:** `App.pick: Option<isize>` + banner; `open_entry` sends files in pick mode; Esc cancels; re-hide if it was in tray.
- [ ] **4 Taskbar icon mode:** `win::taskbar_search_mode() / set_taskbar_search_mode(Option<u32>)` + `WM_SETTINGCHANGE "TraySettings"`; applied when `search_replace` toggles.
- [ ] **5 Settings UI + docs:** checkboxes + radio in "Diğer uygulamalarla tümleşme"; AGENTS.md/CONTEXT.md entries; handoff.
Each task: `cargo build`, `cargo test` = baseline, commit.
