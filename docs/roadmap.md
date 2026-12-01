# Roadmap / حالة المراحل

Phase status and acceptance results for Samtix. Each phase starts only after the previous one passes its acceptance criteria.

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, `core`, platform traits + Linux/macOS stubs, runner (tray, single instance, logs), settings + IPC + i18n, CI | ✅ Done (see acceptance below) |
| 1 | Settings app (Tauri 2 + React + TS), themes, ar/en | ✅ Done (see acceptance below) |
| 2 | Always on Top | ✅ Done (see acceptance below; the elevated-app case is still to verify) |
| 3 | Color Picker | ⏳ Next |
| 4 | Bulk Rename | — |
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

## Phase 2 acceptance

| Criterion | Result |
|---|---|
| Pin and unpin work on Explorer, Chrome, VS Code, and an elevated app (when Samtix runs elevated) | **Explorer** (`CabinetWClass`), **Chrome** and **VS Code** (`Chrome_WidgetWin_1`), and **Notepad** (packaged Windows 11 app): verified cross-process with the ignored smoke tests in `crates/platform/src/windows/always_on_top.rs`. Run them with `cargo test -p samtix-platform -- --ignored --test-threads=1 smoke`; `program_smoke` takes the program from `SAMTIX_SMOKE_EXE`, `SAMTIX_SMOKE_ARGS` and `SAMTIX_SMOKE_CLASS` (Chrome: `--new-window about:blank`, VS Code: `--new-window`). Each test checks that `WS_EX_TOPMOST` is set, the frame is created and follows a move, the thin frame switches to the DWM border, and `WS_EX_TOPMOST` is cleared on unpin. Notepad was also verified end to end through the release runner and a synthesized hotkey: pin, unpin, re-pin, then exiting the runner unpins it. **Not verified yet: an elevated app with Samtix elevated**, which needs a UAC prompt. |
| The frame follows the window with no noticeable lag | The frame moves on `EVENT_OBJECT_LOCATIONCHANGE`, with no polling timer. Tests check that after a move the frame surrounds the window's DWM bounds evenly. On Windows 11, thin frames (1–2 px) are the window's own DWM border, which cannot lag. Not yet judged by eye during fast drags or across monitors with different DPI. |
| No hook while nothing is pinned | Verified: `active_hooks() == 0` before the first pin, after the last unpin, and after a pinned window is destroyed (unit test, smoke tests, and the runner log `hooks=0`). |

Implementation notes:
- **Frame.** On Windows 11 with a thickness of 1–2 px, Samtix recolors the window's own border with `DWMWA_BORDER_COLOR`. The original color is saved and restored. Opacity and the rounded-corners option don't apply there, since the DWM border follows the window's own corners. Thicker frames, and all frames on Windows 10, use a click-through layered window (`WS_EX_LAYERED | WS_EX_TRANSPARENT`) shaped as a ring with a window region and painted with GDI rather than Direct2D, so rounded corners are not anti-aliased.
- **Colors.** "Theme color" is the light-theme brand primary `#8A1538`. The Windows accent color is read from `HKCU\Software\Microsoft\Windows\DWM\AccentColor` when a window is pinned or settings change, not live when the accent changes.
- **Game Mode** is detected the same way as PowerToys (`SHQueryUserNotificationState` reports full-screen Direct3D).
- **Crash recovery.** Windows pinned by a run that crashed keep a window property, and the next start takes them back.
- **Elevated windows.** Pinning an elevated window from a non-elevated Samtix fails (UIPI) and is only logged. There is no notification yet.

## Known follow-ups inside later phases

- **Start elevated at logon** (Task Scheduler variant): Phase 5, together with the installer.
  Today, "start with Windows" uses the per-user `Run` key and "run as administrator"
  restarts through UAC.
- **Executable icon for the runner** (`.ico` resource): Phase 5. The settings exe already
  has one (`apps/settings/src-tauri/icons/`, generated from `icon.svg`, the same mark
  as `samtix_core::brand::render_icon_rgba`).
- **Color formats list, custom formats** on the Color Picker page: Phase 3, with `color-core`.
- **Windows 11 modern context menu** (`IExplorerCommand` + sparse package): after Phase 4,
  see `docs/`.
