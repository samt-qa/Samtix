# Roadmap / حالة المراحل

Phase status and acceptance results for Samtix. Each phase starts only after the previous one passes its acceptance criteria.

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, `core`, platform traits + Linux/macOS stubs, runner (tray, single instance, logs), settings + IPC + i18n, CI | ✅ Done (see acceptance below) |
| 1 | Settings app (Tauri 2 + React + TS), themes, ar/en | ✅ Done (see acceptance below) |
| 2 | Always on Top | ✅ Done (see acceptance below; the elevated-app case is still to verify) |
| 3 | Color Picker | ✅ Done (see acceptance below) |
| 4 | Bulk Rename | ✅ Done (see acceptance below) |
| 5 | Installer, portable zip, winget, docs | ✅ Done (see acceptance below) |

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

## Phase 2 acceptance

| Criterion | Result |
|---|---|
| Pin and unpin work on Explorer, Chrome, VS Code, and an elevated app (when Samtix runs elevated) | **Explorer** (`CabinetWClass`), **Chrome** and **VS Code** (`Chrome_WidgetWin_1`), and **Notepad** (packaged Windows 11 app): verified cross-process with the ignored smoke tests in `crates/platform/src/windows/always_on_top.rs`. Run them with `cargo test -p samtix-platform -- --ignored --test-threads=1 smoke`; `program_smoke` takes the program from `SAMTIX_SMOKE_EXE`, `SAMTIX_SMOKE_ARGS` and `SAMTIX_SMOKE_CLASS` (Chrome: `--new-window about:blank`, VS Code: `--new-window`). Each test checks that `WS_EX_TOPMOST` is set, the frame is created and follows a move, the thin frame switches to the DWM border, and `WS_EX_TOPMOST` is cleared on unpin. Notepad was also verified end to end through the release runner and a synthesized hotkey: pin, unpin, re-pin, then exiting the runner unpins it. **Not verified yet: an elevated app with Samtix elevated**, which needs a UAC prompt. |
| The frame follows the window with no noticeable lag | The frame moves on `EVENT_OBJECT_LOCATIONCHANGE`, with no polling timer. Tests check that after a move the frame surrounds the window's DWM bounds evenly. On Windows 11, thin frames (1–2 px) are the window's own DWM border, which cannot lag. Not yet judged by eye during fast drags or across monitors with different DPI. |
| No hook while nothing is pinned | Verified: `active_hooks() == 0` before the first pin, after the last unpin, and after a pinned window is destroyed (unit test, smoke tests, and the runner log `hooks=0`). |

Implementation notes:
- **Frame.** On Windows 11 with a thickness of 1–2 px, Samtix recolors the window's own border with `DWMWA_BORDER_COLOR`. The original color is saved and restored. Opacity and the rounded-corners option don't apply there, since the DWM border follows the window's own corners. Thicker frames, and all frames on Windows 10, are an anti-aliased ring drawn in software into four thin click-through layered windows (`UpdateLayeredWindow` with per-pixel alpha), concentric with the window's rounded corners and reaching 2 px under the window so no gap shows at the corners. On Windows 11 the window's own border is recolored too, so the ring joins it without a grey seam. Only the ring's pixels are kept, not a window-sized surface.
- **Colors.** "Theme color" is the light-theme brand primary `#8A1538`. The Windows accent color is read from `HKCU\Software\Microsoft\Windows\DWM\AccentColor` when a window is pinned or settings change, not live when the accent changes.
- **Game Mode** is detected the same way as PowerToys (`SHQueryUserNotificationState` reports full-screen Direct3D).
- **Crash recovery.** Windows pinned by a run that crashed keep a window property, and the next start takes them back.
- **Elevated windows.** Pinning an elevated window from a non-elevated Samtix fails (UIPI) and is only logged. There is no notification yet.

## Phase 3 acceptance

| Criterion | Result |
|---|---|
| Every format converts correctly | `samtix-color-core` tests check HEX, RGB, HSL, HSV, HSB, HSI, HWB, CMYK, CIELAB, CIEXYZ, Oklab, Oklch, NCol, Decimal, VEC4, BGR and HEX Int against reference values taken from the PowerToys unit tests (`ColorConverterTest.cs`), plus custom `%Re`-style templates and color names (nearest by ΔE in Oklab). |
| Appears in < 100 ms | 12–26 ms in release from activation to the first frame ([benchmarks](benchmarks.md)). |
| Zero cost while inactive | Window, low-level hooks and timer are created on activation and destroyed on pick or cancel. |
| Multi-monitor, per-monitor DPI | The overlay thread runs Per-Monitor v2; badge and loupe scale with `GetDpiForMonitor` of the monitor under the cursor and stay inside its work area. Checked on one monitor only: **a mixed-DPI two-monitor setup was not available, so that case is not verified.** |
| Editor | Page `color_picker_editor` in the settings window: history (configurable length, pin, delete, clear), every enabled format with a copy button, lighter/darker shades, RGB/HSL sliders. Strings in both languages, RTL-safe. |

Why the editor is a settings page: the settings window already has the UI stack, the
translations, RTL and themes, and it costs nothing when closed. A second native window
in the runner would have meant a second UI toolkit and resident memory. The runner opens
it with `--page color_picker_editor` after a pick (when "open the editor" is chosen); the
conversions still run in Rust (`color_info` command), so the page and the picker always agree.

Also in place:
- Win+Shift+C (configurable). Left click, Enter or Space picks; Esc or right click cancels; arrow keys move the cursor by one pixel; the wheel zooms the loupe.
- The badge shows a swatch and the value in the default format, and optionally the approximate color name (Arabic or English, following the app language).
- Light/dark overlay follows the Windows app theme, with the Samtix brand colors.
- Not verified: the full hotkey → pick → clipboard path in the running runner (the overlay was tested through `picker_live`, and the module through unit tests), and the native editor window visually (the same UI builds and type-checks).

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

## Phase 5 acceptance

| Criterion | Result |
|---|---|
| Installer | `Samtix-<v>-x64-setup.exe` (Inno Setup 6, 4.1 MB), English and Arabic, per user without admin (all users optional). Tested on this machine: silent install, Start menu entry, launch from the installed folder, Explorer menu pointing to the installed exe; silent uninstall removed the files, the Start menu entry, the uninstall entry, the autostart value and both Explorer menu keys, and kept the settings folder (the interactive uninstall asks). |
| Portable zip | `Samtix-<v>-x64-portable.zip` (4.4 MB). Tested: unzipped to a temp folder, `samtix.exe` wrote its logs and state to `data\` beside it, `--quit` stopped it. |
| winget manifest | `Samt.Samtix` manifests (version, installer, en-US and ar-SA locales, schema 1.10) generated with the installer's SHA-256 by `scripts/package.ps1`. Not yet submitted to `microsoft/winget-pkgs`; that needs the published release URL. |
| README ar/en with screenshots, CONTRIBUTING, NOTICE | Done; screenshots retaken with the new icon, plus `CHANGELOG.md`, [adding-a-module.md](adding-a-module.md) and [releasing.md](releasing.md). |

Also in place: icon and version info in all three executables (version from `Cargo.toml`), `samtix --uninstall`, and a tag-driven release workflow that creates a draft release. Not done: code signing (SmartScreen will warn on the first downloads), automatic updates, ARM64. See [releasing.md](releasing.md).

## Known follow-ups inside later phases

- **Start elevated at logon** (Task Scheduler variant): still open after Phase 5.
  Today, "start with Windows" uses the per-user `Run` key and "run as administrator"
  restarts through UAC.
- **Windows 11 modern context menu** (`IExplorerCommand` + sparse package): after Phase 4,
  see [explorer-integration.md](explorer-integration.md).
