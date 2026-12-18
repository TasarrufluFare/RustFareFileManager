# Graph Report - RustFareFileManager  (2026-12-18)

## Corpus Check
- 32 files · ~71,925 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 1031 nodes · 2869 edges · 38 communities (33 shown, 3 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 50 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `dae71a91`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- fsops.rs
- index.rs
- installer/src/main.rs
- Color32
- App
- App
- win.rs
- Gallery
- shellwatch.rs
- jobs.rs
- tray.rs
- .apply
- HWND
- CloudCache
- IconCache
- App
- app.rs
- Option
- jumplist.rs
- bench.rs
- String
- win_tests.rs
- .navigate
- .new
- PathBuf
- index_tests.rs
- RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması
- .update
- nav_namespace_items
- launch.rs
- wide
- embed_windows_resource
- make_icon.ps1
- clipboard_set_files
- rustfare
- rustfare-setup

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
  src/fsops/tests.rs → src/fsops.rs
- `date_groups_like_explorer()` --calls--> `date_category()`  [INFERRED]
  src/fsops/tests.rs → src/fsops.rs
- `make_link()` --calls--> `wide()`  [INFERRED]
  src/jumplist.rs → src/win.rs

## Import Cycles
- None detected.

## Communities (38 total, 3 thin omitted)

### Community 0 - "fsops.rs"
Cohesion: 0.06
Nodes (94): Metadata, NaiveDate, Ordering, attr_string(), attrs_of(), batch_rename(), cancelled_err(), clear_readonly() (+86 more)

### Community 1 - "index.rs"
Cohesion: 0.06
Nodes (74): Duration, IconData, Repaint, RwLock, app_query(), ascii_lower_into(), build(), bump() (+66 more)

### Community 2 - "installer/src/main.rs"
Cohesion: 0.10
Nodes (54): HKEY, Args, blocked_help(), chrono_like_today(), close_running(), create_shortcut(), default_fm_points_into(), dir_size() (+46 more)

### Community 3 - "Color32"
Cohesion: 0.11
Nodes (25): App, Area, auto_text(), Colors, contrast(), default_area(), lerp(), luminance() (+17 more)

### Community 4 - "App"
Cohesion: 0.11
Nodes (16): Modifiers, RichText, App, drop_mode(), drop_mode_mods(), home_parse(), home_title(), Context (+8 more)

### Community 5 - "App"
Cohesion: 0.13
Nodes (21): FontId, Range, App, col_sort_key(), galley(), galley_centered(), Lay, Arc (+13 more)

### Community 6 - "win.rs"
Cohesion: 0.08
Nodes (34): cloak(), default_file_manager_exe(), disconnect_network_drive(), DriveInfo, DriveKind, drives(), fade_in(), from_wide() (+26 more)

### Community 7 - "Gallery"
Cohesion: 0.10
Nodes (23): App, DirEntry, App, Gallery, GalleryItem, GLayout, is_gallery(), is_hidden_dir() (+15 more)

### Community 8 - "shellwatch.rs"
Cohesion: 0.14
Nodes (35): HWINEVENTHOOK, IShellView, Capture, cfg(), class_of(), Config, configure(), dialog_goto() (+27 more)

### Community 9 - "jobs.rs"
Cohesion: 0.17
Nodes (28): Sender, do_compress(), do_delete_permanently(), do_extract(), do_transfer(), do_trash(), do_undo(), extract_dest_for() (+20 more)

### Community 10 - "tray.rs"
Cohesion: 0.14
Nodes (33): HICON, NOTIFYICONDATAW, add_icon(), autostart_enabled_for(), autostart_exe(), autostart_registry_roundtrip_in_test_key(), hide_main(), icon_data() (+25 more)

### Community 12 - "HWND"
Cohesion: 0.13
Nodes (31): IContextMenu, POINT, apply_frame_and_placement(), bring_main_to_front(), ensure_shell_thread(), forward_to_running(), in_rect(), install_key_hook() (+23 more)

### Community 13 - "CloudCache"
Cohesion: 0.09
Nodes (21): Painter, CloudCache, paint_badge(), Queue, Arc, Condvar, Context, HashMap (+13 more)

### Community 14 - "IconCache"
Cohesion: 0.11
Nodes (22): ColorImage, Done, IconCache, IconKey, load(), needs_own_icon(), Queue, Arc (+14 more)

### Community 15 - "App"
Cohesion: 0.14
Nodes (14): BTreeMap, Config, App, Arc, AtomicBool, HashSet, Instant, Mutex (+6 more)

### Community 16 - "app.rs"
Cohesion: 0.13
Nodes (16): Default, Action, apply_style(), Backdrop, DialogKind, FolderPrefs, FolderVisit, frequent_folders() (+8 more)

### Community 17 - "Option"
Cohesion: 0.15
Nodes (27): HBITMAP, PWSTR, SIIGBF, clipboard_get_files(), ext_icon(), factory_image(), hbitmap_ex(), hicon_to_rgba() (+19 more)

### Community 18 - "jumplist.rs"
Cohesion: 0.20
Nodes (21): IShellLinkW, delete_list(), err(), folder_icon(), jump_list_written_with_test_app_id(), make_link(), Outcome, quote() (+13 more)

### Community 19 - "bench.rs"
Cohesion: 0.22
Nodes (20): main(), make_dataset(), median(), rf_copy(), rf_delete(), rf_list(), rf_search(), Row (+12 more)

### Community 20 - "String"
Cohesion: 0.30
Nodes (18): clipboard_set_text(), create_shortcut(), drag_out(), launch(), open(), open_powershell(), open_terminal(), open_verb() (+10 more)

### Community 21 - "win_tests.rs"
Cohesion: 0.18
Nodes (13): clipboard_roundtrip(), com_init(), gallery_scans_and_sorts(), icon_fallback_chain_works(), onedrive_state_histogram(), recycle_and_restore(), Drop, PathBuf (+5 more)

### Community 22 - ".navigate"
Cohesion: 0.20
Nodes (7): BinItem, folder_key(), is_wsl_server(), Option, Path, unc_parts(), TrashItem

### Community 23 - ".new"
Cohesion: 0.16
Nodes (3): CreationContext, normalize_path(), Self

### Community 24 - "PathBuf"
Cohesion: 0.21
Nodes (9): PartialEq, Dialog, DragPaths, Loc, RenameState, PathBuf, String, Vec (+1 more)

### Community 25 - "index_tests.rs"
Cohesion: 0.17
Nodes (10): index_builds_and_queries_like_everything(), index_excludes_and_cache_roundtrip(), make_tree(), names(), Drop, PathBuf, Self, String (+2 more)

### Community 26 - "RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması"
Cohesion: 0.14
Nodes (12): 1. Kullanıcının gördüğü süre (uçtan uca), 2. Dosya motoru (aynı işlem, arayüz olmadan), 3. Bellek, Kendiniz ölçmek için, Neden fark var?, RustFare ve Windows 11 Dosya Gezgini: hız karşılaştırması, Gezgin Fare, Hız (+4 more)

### Community 27 - ".update"
Cohesion: 0.19
Nodes (5): RawInput, Context, Frame, style_visuals(), Storage

### Community 28 - "nav_namespace_items"
Cohesion: 0.23
Nodes (12): FILETIME, com_init_sta(), describe(), enum_children(), filetime_to_system(), is_onedrive_path(), nav_namespace_items(), IShellItem (+4 more)

### Community 29 - "launch.rs"
Cohesion: 0.27
Nodes (9): media_group(), open_files(), Option, Path, PathBuf, PROPERTYKEY, Vec, sort_property() (+1 more)

### Community 30 - "wide"
Cohesion: 0.28
Nodes (9): IShellItemArray, exit_message_id(), mark_main_window(), AsRef, OsStr, shell_item_array(), show_properties(), storage_provider_state() (+1 more)

### Community 31 - "embed_windows_resource"
Cohesion: 0.29
Nodes (4): embed_windows_resource(), Path, main(), main()

### Community 32 - "make_icon.ps1"
Cohesion: 0.70
Nodes (3): Col(), Glow(), New-Icon()

### Community 33 - "clipboard_set_files"
Cohesion: 0.50
Nodes (4): clipboard_clear(), clipboard_set_files(), open_clipboard_retry(), preferred_drop_effect_format()

## Knowledge Gaps
- **13 isolated node(s):** `rustfare`, `Row`, `rustfare-setup`, `1. Kullanıcının gördüğü süre (uçtan uca)`, `2. Dosya motoru (aynı işlem, arayüz olmadan)` (+8 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 188 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **3 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `App` connect `App` to `fsops.rs`, `win.rs`, `Gallery`, `jobs.rs`, `.apply`, `CloudCache`, `IconCache`, `app.rs`, `Option`, `.navigate`, `.new`, `PathBuf`, `.update`?**
  _High betweenness centrality (0.199) - this node is a cross-community bridge._
- **Why does `SetupApp` connect `installer/src/main.rs` to `Gallery`?**
  _High betweenness centrality (0.125) - this node is a cross-community bridge._
- **Why does `Entry` connect `fsops.rs` to `index.rs`, `App`, `App`, `Gallery`, `.apply`, `CloudCache`, `IconCache`, `App`, `PathBuf`?**
  _High betweenness centrality (0.108) - this node is a cross-community bridge._
- **Are the 10 inferred relationships involving `wide()` (e.g. with `delete_list()` and `make_link()`) actually correct?**
  _`wide()` has 10 INFERRED edges - model-reasoned connections that need verification._
- **What connects `rustfare`, `Row`, `rustfare-setup` to the rest of the system?**
  _13 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `fsops.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05791026238161776 - nodes in this community are weakly interconnected._
- **Should `index.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06108442004118051 - nodes in this community are weakly interconnected._