# Graph Report - RustFareFileManager  (2026-12-18)

## Corpus Check
- 48 files · ~75,587 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 1091 nodes · 2917 edges · 51 communities (38 shown, 7 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 50 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `0e9b8539`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- fsops.rs
- Gallery
- installer/src/main.rs
- index.rs
- App
- App
- Color32
- win.rs
- shellwatch.rs
- jobs.rs
- tray.rs
- .apply
- run_context_menu
- CloudCache
- IconCache
- App
- app.rs
- Option
- jumplist.rs
- bench.rs
- win_tests.rs
- wide
- .navigate
- .new
- index/tests.rs
- launch.rs
- RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması
- .update
- Review Focus
- PathBuf
- String
- embed_windows_resource
- make_icon.ps1
- Sohbet kaydı
- rustfare
- rustfare-setup
- 2026-12-18-01 Yeniden yapılanma başlangıcı
- 2026-12-18-02 Yeniden yapılanma tamamlandı
- AGENTS.md — RustFare (Gezgin Fare)
- 0001. Ajanların hızlı okuyacağı klasör ve doküman düzeni
- chat_log.py
- CONTEXT.md — alan sözlüğü
- decisions/README.md
- handoff/README.md
- log/README.md

## God Nodes (most connected - your core abstractions)
1. `App` - 106 edges
2. `wide()` - 39 edges
3. `Entry` - 38 edges
4. `App` - 31 edges
5. `Tab` - 26 edges
6. `Progress` - 24 edges
7. `IndexData` - 24 edges
8. `install()` - 21 edges
9. `Settings` - 21 edges
10. `main_hwnd()` - 19 edges

## Surprising Connections (you probably didn't know these)
- `main()` --calls--> `embed_windows_resource()`  [INFERRED]
  build.rs → assets/resource.rs
- `main()` --calls--> `embed_windows_resource()`  [INFERRED]
  installer/build.rs → assets/resource.rs
- `natural_sort()` --calls--> `natural_cmp()`  [INFERRED]
  src/engine/fsops/tests.rs → src/engine/fsops.rs
- `date_groups_like_explorer()` --calls--> `date_category()`  [INFERRED]
  src/engine/fsops/tests.rs → src/engine/fsops.rs
- `frequent_folders_ranked()` --calls--> `frequent_folders()`  [INFERRED]
  src/platform/jumplist.rs → src/gui/app.rs

## Import Cycles
- None detected.

## Communities (51 total, 7 thin omitted)

### Community 0 - "fsops.rs"
Cohesion: 0.06
Nodes (95): Metadata, NaiveDate, Ordering, attr_string(), attrs_of(), batch_rename(), cancelled_err(), clear_readonly() (+87 more)

### Community 1 - "Gallery"
Cohesion: 0.08
Nodes (29): App, DirEntry, IconData, App, Gallery, GalleryItem, GLayout, is_gallery() (+21 more)

### Community 2 - "installer/src/main.rs"
Cohesion: 0.10
Nodes (55): HKEY, Args, blocked_help(), chrono_like_today(), close_running(), create_shortcut(), default_fm_points_into(), dir_size() (+47 more)

### Community 3 - "index.rs"
Cohesion: 0.07
Nodes (68): Duration, Repaint, RwLock, app_query(), ascii_lower_into(), build(), bump(), Config (+60 more)

### Community 4 - "App"
Cohesion: 0.11
Nodes (16): Modifiers, RichText, App, drop_mode(), drop_mode_mods(), home_parse(), home_title(), Context (+8 more)

### Community 5 - "App"
Cohesion: 0.13
Nodes (21): FontId, Range, App, col_sort_key(), galley(), galley_centered(), Lay, Arc (+13 more)

### Community 6 - "Color32"
Cohesion: 0.11
Nodes (25): App, Area, auto_text(), Colors, contrast(), default_area(), lerp(), luminance() (+17 more)

### Community 7 - "win.rs"
Cohesion: 0.08
Nodes (38): apply_frame_and_placement(), clipboard_clear(), clipboard_get_files(), clipboard_set_files(), clipboard_set_text(), cloak(), cloud_state(), cloud_state_from_attrs() (+30 more)

### Community 8 - "shellwatch.rs"
Cohesion: 0.14
Nodes (35): HWINEVENTHOOK, IShellView, Capture, cfg(), class_of(), Config, configure(), dialog_goto() (+27 more)

### Community 9 - "jobs.rs"
Cohesion: 0.17
Nodes (28): Sender, do_compress(), do_delete_permanently(), do_extract(), do_transfer(), do_trash(), do_undo(), extract_dest_for() (+20 more)

### Community 10 - "tray.rs"
Cohesion: 0.14
Nodes (33): HICON, NOTIFYICONDATAW, add_icon(), autostart_enabled_for(), autostart_exe(), autostart_registry_roundtrip_in_test_key(), hide_main(), icon_data() (+25 more)

### Community 12 - "run_context_menu"
Cohesion: 0.15
Nodes (25): IContextMenu, POINT, bring_main_to_front(), ensure_shell_thread(), forward_to_running(), in_rect(), lparam_point(), main_subclass() (+17 more)

### Community 13 - "CloudCache"
Cohesion: 0.10
Nodes (18): Painter, CloudCache, paint_badge(), Queue, Arc, Condvar, Context, HashMap (+10 more)

### Community 14 - "IconCache"
Cohesion: 0.11
Nodes (22): ColorImage, Done, IconCache, IconKey, load(), needs_own_icon(), Queue, Arc (+14 more)

### Community 15 - "App"
Cohesion: 0.12
Nodes (14): BTreeMap, Config, App, Arc, AtomicBool, HashSet, Instant, Mutex (+6 more)

### Community 16 - "app.rs"
Cohesion: 0.11
Nodes (22): Default, PartialEq, GroupBy, TransferMode, Action, apply_style(), Dialog, DialogKind (+14 more)

### Community 17 - "Option"
Cohesion: 0.14
Nodes (27): FILETIME, HBITMAP, SIIGBF, com_init_sta(), describe(), enum_children(), ext_icon(), factory_image() (+19 more)

### Community 18 - "jumplist.rs"
Cohesion: 0.18
Nodes (22): IShellLinkW, delete_list(), err(), folder_icon(), frequent_folders_ranked(), jump_list_written_with_test_app_id(), make_link(), Outcome (+14 more)

### Community 19 - "bench.rs"
Cohesion: 0.22
Nodes (20): main(), make_dataset(), median(), rf_copy(), rf_delete(), rf_list(), rf_search(), Row (+12 more)

### Community 20 - "win_tests.rs"
Cohesion: 0.18
Nodes (13): clipboard_roundtrip(), com_init(), gallery_scans_and_sorts(), icon_fallback_chain_works(), onedrive_state_histogram(), recycle_and_restore(), Drop, PathBuf (+5 more)

### Community 21 - "wide"
Cohesion: 0.16
Nodes (17): default_file_manager_exe(), DriveInfo, DriveKind, drives(), exit_message_id(), from_wide(), mark_main_window(), notify_assoc_changed() (+9 more)

### Community 22 - ".navigate"
Cohesion: 0.21
Nodes (7): BinItem, folder_key(), is_wsl_server(), Option, Path, unc_parts(), TrashItem

### Community 23 - ".new"
Cohesion: 0.22
Nodes (3): CreationContext, normalize_path(), Self

### Community 24 - "index/tests.rs"
Cohesion: 0.17
Nodes (10): index_builds_and_queries_like_everything(), index_excludes_and_cache_roundtrip(), make_tree(), names(), Drop, PathBuf, Self, String (+2 more)

### Community 25 - "launch.rs"
Cohesion: 0.27
Nodes (9): media_group(), open_files(), Option, Path, PathBuf, PROPERTYKEY, Vec, sort_property() (+1 more)

### Community 26 - "RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması"
Cohesion: 0.14
Nodes (12): 1. Kullanıcının gördüğü süre (uçtan uca), 2. Dosya motoru (aynı işlem, arayüz olmadan), 3. Bellek, Kendiniz ölçmek için, Neden fark var?, RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması, Gezgin Fare, Hız (+4 more)

### Community 27 - ".update"
Cohesion: 0.11
Nodes (7): RawInput, Backdrop, Context, Frame, Visuals, style_visuals(), Storage

### Community 28 - "Review Focus"
Cohesion: 0.20
Nodes (9): Agent-Readable Restructure Implementation Plan, Global Constraints, Review Focus, Task 0: Baseline and branch, Task 1: Doc skeleton, Task 2: Chat-log hook, Task 3: `src/engine/`, Task 4: `src/platform/` (+1 more)

### Community 29 - "PathBuf"
Cohesion: 0.29
Nodes (10): known_folder(), NavItem, NavKind, pick_folder(), pictures_library_folders(), recent_folder(), GUID, PathBuf (+2 more)

### Community 30 - "String"
Cohesion: 0.27
Nodes (20): IShellItemArray, create_shortcut(), drag_out(), launch(), open(), open_powershell(), open_terminal(), open_verb() (+12 more)

### Community 31 - "embed_windows_resource"
Cohesion: 0.29
Nodes (4): embed_windows_resource(), Path, main(), main()

### Community 32 - "make_icon.ps1"
Cohesion: 0.70
Nodes (3): Col(), Glow(), New-Icon()

### Community 33 - "Sohbet kaydı"
Cohesion: 0.22
Nodes (8): 2026-12-18 09:34 · claude, 2026-12-18 09:36 · claude, 2026-12-18 09:36 · user, 2026-12-18 09:37 · claude, 2026-12-18 09:37 · claude, 2026-12-18 09:37 · user, 2026-12-18 09:37 · user, Sohbet kaydı

### Community 38 - "2026-12-18-01 Yeniden yapılanma başlangıcı"
Cohesion: 0.29
Nodes (6): 2026-12-18-01 Yeniden yapılanma başlangıcı, Açık sorular, Devam eden, Dokunulan dosyalar, Sıradaki adım, Yapılan

### Community 39 - "2026-12-18-02 Yeniden yapılanma tamamlandı"
Cohesion: 0.29
Nodes (6): 2026-12-18-02 Yeniden yapılanma tamamlandı, Açık sorular, Devam eden, Dokunulan dosyalar, Sıradaki adım, Yapılan

### Community 40 - "AGENTS.md — RustFare (Gezgin Fare)"
Cohesion: 0.33
Nodes (5): AGENTS.md — RustFare (Gezgin Fare), Klasör haritası, Komutlar, Çalışma kuralları, Önce bunları oku (bu sırayla, gerektiği kadar)

### Community 41 - "0001. Ajanların hızlı okuyacağı klasör ve doküman düzeni"
Cohesion: 0.40
Nodes (4): 0001. Ajanların hızlı okuyacağı klasör ve doküman düzeni, Consequences, Context, Decision

### Community 42 - "chat_log.py"
Cohesion: 0.67
Nodes (3): last_assistant_text(), main(), Append each chat turn to docs/log/chat.md (Claude Code hook). UserPromptSubmit…

## Knowledge Gaps
- **48 isolated node(s):** `rustfare`, `Row`, `rustfare-setup`, `Önce bunları oku (bu sırayla, gerektiği kadar)`, `Klasör haritası` (+43 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 238 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **7 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `App` connect `App` to `fsops.rs`, `Gallery`, `jobs.rs`, `.apply`, `CloudCache`, `IconCache`, `app.rs`, `wide`, `.navigate`, `.new`, `.update`, `PathBuf`?**
  _High betweenness centrality (0.186) - this node is a cross-community bridge._
- **Why does `Entry` connect `fsops.rs` to `Gallery`, `index.rs`, `App`, `App`, `CloudCache`, `IconCache`, `App`, `app.rs`?**
  _High betweenness centrality (0.106) - this node is a cross-community bridge._
- **Why does `SetupApp` connect `installer/src/main.rs` to `Gallery`?**
  _High betweenness centrality (0.103) - this node is a cross-community bridge._
- **Are the 10 inferred relationships involving `wide()` (e.g. with `delete_list()` and `make_link()`) actually correct?**
  _`wide()` has 10 INFERRED edges - model-reasoned connections that need verification._
- **What connects `rustfare`, `Row`, `rustfare-setup` to the rest of the system?**
  _48 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `fsops.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05736079328756674 - nodes in this community are weakly interconnected._
- **Should `Gallery` be split into smaller, more focused modules?**
  _Cohesion score 0.07973421926910298 - nodes in this community are weakly interconnected._