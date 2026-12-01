# Changelog

All notable changes to Samtix are listed here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and Samtix uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Undo Close Window** (استرجاع النوافذ المغلقة): `Win+Ctrl+Shift+Z` reopens the last
  closed Explorer folder or app at its old position; `Win+Ctrl+Shift+H` lists the last
  closed windows. Settings: list size, include Explorer, include apps, excluded apps, tray
  entries. Elevated apps need a confirmation (and Windows' UAC prompt); system and UWP
  windows are skipped. The history is kept in memory only.
- **Disk space map** (خريطة المساحة): parallel scan with progress and cancel, treemap or
  sunburst, sortable largest folders/files/types, drill down and up, show in Explorer,
  move to the Recycle Bin after confirming. Optional “Analyze space with Samtix” entry in
  the Explorer context menu (for folders, folder backgrounds and drives), removed by
  `samtix --uninstall`. `Win+Ctrl+Shift+E`.
- **Port Inspector** (من يحتل هذا المنفذ؟): TCP/UDP over IPv4 and IPv6 with PID, process
  name, path, addresses and state; search by port; auto-refresh; end a process after
  confirming, with a warning for system processes and a refusal for critical ones.
  Access denied is explained, with a “Restart as administrator” button.
  `Win+Ctrl+Shift+P`.
- **Timers & Pomodoro** (المؤقتات): always-on-top, draggable, compact window with
  countdown presets and custom durations, stopwatch and Pomodoro; sound and a Windows
  notification at the end; compact mode with optional click-through; remembers its
  position; Arabic-Indic or Latin digits. `Win+Ctrl+Shift+K`.
- `samtix-utilities.exe`: one on-demand Tauri app for the disk map, port and timer
  windows. It starts from the hotkey or the tray (“Open a tool”) and exits when its last
  window closes. Included in the installer, the portable zip and the uninstaller's
  process list.
- Every new tool has its own on/off switch and a switch per feature (tray entries,
  context menu, list, auto-refresh, sound, notification, click-through and so on).

## [0.1.0] - 2026-12-01

First version of Samtix: three tools, a tray app that stays around 11 MB in memory, and a
settings window in Arabic and English.

### Added

#### Install
- Installer (`Samtix-0.1.0-x64-setup.exe`) in English and Arabic. Installs for the current
  user without administrator rights; uninstalling removes everything Samtix registered
  and asks before deleting your settings.
- Portable zip (`Samtix-0.1.0-x64-portable.zip`): run `samtix.exe` from any folder, settings
  are kept in a `data` folder next to it.
- winget package `Samt.Samtix` (available once accepted into winget-pkgs).

#### Samtix in the background
- A small native process (`samtix.exe`) in the notification area: about 11 MB of memory
  and 0% CPU while idle. Right-click the icon to open settings, turn each tool on or off,
  change the language or exit.
- A tool you turn off loads nothing and holds no shortcut.
- Start when you sign in, and optionally run as administrator so shortcuts also work in
  programs that run as administrator.
- Only one copy runs at a time; starting it again opens the settings window.
- Settings are plain JSON files in `%APPDATA%\Samt\Samtix\`. Edits made by hand apply
  immediately with `samtix --reload`.
- Daily log files (the last 7 are kept).

#### Settings window
- Arabic and English, with a proper right-to-left layout. Switching language or theme
  (light, dark or follow Windows) is instant.
- Pages for General, each tool and About. Changes save automatically and apply right away.
- A shortcut recorder that warns when a shortcut is already used by another Samtix tool
  or by another program.
- Back up and restore all settings to a file, and check GitHub for a newer version (only
  when you click).
- The window costs nothing while closed.

#### Color Picker (`Win+Shift+C`)
- Pick any pixel on screen with a zoom loupe (mouse wheel to zoom, arrow keys to move by
  one pixel). Left click, Enter or Space picks; Esc or right click cancels.
- Copies the color in the format you choose: HEX, RGB, HSL, HSV, HSB, HSI, HWB, CMYK,
  CIELAB, CIEXYZ, Oklab, Oklch, NCol, Decimal, VEC4, BGR or HEX Int, or your own template.
- Shows the nearest color name in Arabic or English.
- Color editor: history of picked colors (pin, delete, clear), every enabled format with
  a copy button, lighter and darker shades, and RGB/HSL sliders.
- Appears in 12–26 ms and uses nothing while it is not on screen. Works across monitors
  with per-monitor DPI.

#### Always on Top (`Win+Ctrl+T`)
- Pin the active window above all others, and press again to unpin.
- A colored frame with smooth, rounded corners follows the pinned window and joins it
  without a gap. On Windows 11, thin frames use the window's own border. Choose the theme color, the Windows accent color or a custom color, plus
  thickness, opacity and rounded corners.
- Optional sound, a list of excluded apps, and an option to stay off during Game Mode.
- Windows pinned before a crash are taken back on the next start, and everything is
  unpinned when Samtix exits.

#### Bulk Rename (“Rename with Samtix” in the Explorer context menu)
- Rename many files and folders at once with search and replace, as plain text or a
  regular expression with groups.
- Counters (`${start=1,increment=1,padding=3}`), date and time variables with English or
  Arabic month and day names, and case changes (UPPER, lower, Title, Capitalize Each Word,
  Sentence).
- Arabic options: remove tashkeel and tatweel, normalize hamza, taa marbuta and alef
  maqsura, and convert digits between ٠١٢ and 012.
- Live preview with a checkbox per item. Conflicts (duplicate names, existing files,
  characters or names Windows does not allow, paths that are too long) are shown in red
  with the reason and are never applied.
- Undo the last rename exactly. Renames 10,000 files in about one second on an NTFS data
  drive.
- Remembers your last options and search and replace history.
- The menu entry is added for your user only and can be turned off in settings. On
  Windows 11 it is under “Show more options”.

### Known limitations
- Pinning a window of a program that runs as administrator needs Samtix to run as
  administrator too.
- Bulk Rename does not yet appear in the Windows 11 compact context menu, and does not
  support image metadata variables or regex look-around.
- Windows only for now. Linux and macOS are planned.
- The files are not code-signed yet, so Windows SmartScreen may warn the first time you
  run the installer. Choose "More info" then "Run anyway", and compare the file with
  `SHA256SUMS.txt`.

[Unreleased]: https://github.com/samt-qa/Samtix/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/samt-qa/Samtix/releases/tag/v0.1.0
