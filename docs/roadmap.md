# Roadmap / حالة المراحل

Phase status and acceptance results for Samtix. Each phase starts only after the previous one passes its acceptance criteria.

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, `core`, platform traits + Linux/macOS stubs, runner (tray, single instance, logs), settings + IPC + i18n, CI | ✅ Done (see acceptance below) |
| 1 | Settings app (Tauri 2 + React + TS), themes, ar/en | ✅ Done (see acceptance below) |
| 2 | Always on Top | ⏳ Next |
| 3 | Color Picker | ✅ Done (see acceptance below) |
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

## Known follow-ups inside later phases

- **Start elevated at logon** (Task Scheduler variant): Phase 5, together with the installer.
  Today, "start with Windows" uses the per-user `Run` key and "run as administrator"
  restarts through UAC.
- **Executable icon for the runner** (`.ico` resource): Phase 5. The settings exe already
  has one (`apps/settings/src-tauri/icons/`, generated from `icon.svg`, the same mark
  as `samtix_core::brand::render_icon_rgba`).
- **Windows 11 modern context menu** (`IExplorerCommand` + sparse package): after Phase 4,
  see `docs/`.
