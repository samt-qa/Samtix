# Roadmap / حالة المراحل

Phase status and acceptance results for Samtix. Each phase starts only after the previous one passes its acceptance criteria.

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, `core`, platform traits + Linux/macOS stubs, runner (tray, single instance, logs), settings + IPC + i18n, CI | ✅ Done (see acceptance below) |
| 1 | Settings app (Tauri 2 + React + TS), themes, ar/en | ✅ Done (see acceptance below) |
| 2 | Always on Top | ⏳ Next |
| 3 | Color Picker | — |
| 4 | Bulk Rename | ✅ Done (see acceptance below) |
| 5 | Installer, portable zip, winget, docs | — |

## Phase 0 acceptance

| Criterion | Result |
|---|---|
| `cargo build` on Windows, Linux, macOS | Windows built and tested locally. Linux (`x86_64-unknown-linux-gnu`) and macOS (`aarch64-apple-darwin`) pass `cargo clippy --all-targets -D warnings` locally. A full build and test on all three runs in `.github/workflows/ci.yml` once the repo is pushed. |
| Idle runner < 15 MB | 11.0 MB working set, 0 ms CPU over 10 s ([benchmarks](benchmarks.md)) |
| A JSON settings change reaches the runner without a restart | Verified live: hotkey rebound and module disabled through IPC in the same process. Also covered by `apps/runner` unit tests (`json_change_applies_live`). |

## Phase 1 acceptance

| Criterion | Result |
|---|---|
| Switching Arabic ↔ English is instant | Language comes from the settings state; changing it re-renders the whole UI and flips `dir` in the same frame, with no reload. Checked in the browser build (UI dev server with the mock backend). |
| Switching light ↔ dark is instant | Theme is a `data-theme` attribute over CSS variables (brand tokens in `samtix_core::brand`). "System" follows `prefers-color-scheme` live. The window title bar follows via `setTheme`. |
| RTL without alignment bugs | The stylesheet uses logical properties only (no `left`/`right`/`margin-left`...; checked by grep). At the minimum window width (780 px), no element overflows the content area on any page in Arabic. Hotkeys, paths and numbers are isolated LTR (`dir="ltr"` / `<bdi>`). |

Also in place:
- Every visible string comes from `locales/{ar,en}/settings.ftl` through `@fluent/react`. `samtix-core`'s locale test checks that both languages define the same ids.
- Changes save automatically and reach the runner over IPC.
- The shortcut recorder checks for conflicts against other Samtix tools, against the runner's report, and against the OS (a brief `RegisterHotKey` test).
- Pages: General, the three tools, and About. Tools that aren't supported on the current OS are shown disabled.
- The window runs as a single instance (a second launch focuses it and switches page). Closing it ends the whole process tree.
- Not verified visually: the native window itself, because the screen was locked during the run. The same UI was checked in the browser.

## Phase 4 acceptance

| Criterion | Result |
|---|---|
| Comprehensive engine unit tests: regex, counter, dates, Arabic, conflicts, order | 50 tests in `samtix-rename-core` (`cargo test -p samtix-rename-core`), plus file-system tests in `samtix-module-rename` and `apps/rename-ui` (scan, apply, undo, swaps, history). |
| Rename 10,000 files in under 2 s | 0.98–1.01 s on a data drive (D:). 1.75–2.54 s in `%TEMP%` on C: while other builds ran; one of three C: runs was over budget. See [benchmarks](benchmarks.md#phase-4--bulk-rename-2026-12-01). |
| Undo restores exactly | Verified on 10,000 files (names and contents) and on a tree with renamed folders, files inside them and a name swap. |

Also in place:
- Engine (`crates/rename-core`, pure): literal or regex search (`$1`, `${name}`, `$0`), case sensitivity, first or all matches, name/extension/both, files/folders/subfolder items, case transforms (UPPER, lower, Title, Capitalize Each Word, Sentence), counters `${start=,increment=,padding=}`, date variables (`$YYYY $YY $MMMM $MMM $MM $DDDD $DD $hh $HH $mm $ss $fff $TT`…, English or Arabic names), Arabic options (tashkeel, tatweel, hamza, taa marbuta, alef maqsura, ٠١٢ ↔ 012), conflict detection (duplicates, existing names, forbidden characters, reserved names, path length), deepest-first execution with swap/chain handling, JSON undo journal.
- Rename window (`apps/rename-ui`, `samtix-rename.exe`): live preview with a checkbox per item, conflicts in red with the reason, All / Renamed only filter, remembered options and search/replace history (`rename-ui.json`), Undo, Arabic/English and RTL. The list is virtualized.
- Explorer: "Rename with Samtix" in the classic context menu for files and folders (`HKCU`, no admin), added and removed from the settings window or the runner. Several selected items open one window.
- Not verified by hand: right-clicking in Explorer and the native window itself (checked through the browser build and by launching the exe). The registry entry was written and removed only by the unit test; nothing was left installed.
- Not done: the Windows 11 modern menu, see [explorer-integration.md](explorer-integration.md). Image metadata variables (`$DATE_TAKEN`…) and the random-string generator of PowerRename are not ported. The regex engine is Rust's `regex` (no look-around or back-references).

## Known follow-ups inside later phases

- **Start elevated at logon** (Task Scheduler variant): Phase 5, together with the installer.
  Today, "start with Windows" uses the per-user `Run` key and "run as administrator"
  restarts through UAC.
- **Executable icon for the runner** (`.ico` resource): Phase 5. The settings exe already
  has one (`apps/settings/src-tauri/icons/`, generated from `icon.svg`, the same mark
  as `samtix_core::brand::render_icon_rgba`).
- **Color formats list, custom formats** on the Color Picker page: Phase 3, with `color-core`.
- **Windows 11 modern context menu** (`IExplorerCommand` + sparse package): after Phase 4,
  see [explorer-integration.md](explorer-integration.md).
