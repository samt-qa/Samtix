# Changelog

All notable changes to Samtix are listed here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and Samtix uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.0] - 2027-01-02

### Added
- A Microsoft Store package (`scripts/build-store-package.ps1`). There, updates come from
  the Store, starting with Windows uses the system's startup list, settings live in the
  package folder and go with the app, and "run as administrator" is not offered. The
  right-click menu is the Windows 11 "Samtix" entry only: no classic entries and none on
  drives.
- A [privacy policy](PRIVACY.md) in English and Arabic.

### Fixed
- Disk space map: in Arabic, the folders inside each block were drawn in the wrong place
  and their names were missing.

## [0.3.0] - 2026-12-30

### Added

#### System Info
- Graphics card and disk temperature in the performance bar, each with its own switch
  (both off until you turn them on). The bar shows the hottest card and the hottest SSD.
- Temperature, fan speed and power of the graphics card, and temperature and rated life
  used of the disks, in the System Info window and its report. Turn them off with "Show
  temperatures". Readings come from Windows itself: no driver is installed and no
  administrator rights are needed. Hardware that does not report a value shows none;
  processor temperature needs a kernel driver and is not included.

### Fixed
- System Info: the monitor refresh rate was labelled "Refresh".

## [0.2.0] - 2026-12-02

### Added

#### Color Picker
- Developer copy formats, each with its own switch in the format list (off until you
  turn them on): **CSS oklch** (`oklch(68.78% 0.133 35.78)`, valid CSS Color 4 syntax),
  **Tailwind** (the nearest class of the default palette, e.g. `red-400`, picked by the
  smallest Oklab difference), **Tailwind exact** (the arbitrary value `[#E07A5F]`, for
  when the nearest class is not close enough), **SwiftUI**
  (`Color(red: 0.878, green: 0.478, blue: 0.373)`) and **Flutter / Compose**
  (`Color(0xFFE07A5F)`, the same code in Flutter and Jetpack Compose).
- Custom formats accept `%Tw` (nearest Tailwind class) and the `t` formatter (0–1 with
  three decimals, e.g. `%Ret`).
- Contrast checker in the color editor: text and background colors (the selected color,
  white, black or any color), the WCAG 2 contrast ratio, AA and AAA results for normal
  and large text, a live text sample and a swap button. Turn it off with "Show the
  contrast checker" on the Color Picker page.

#### Always on Top
- Ghost mode (off by default): a second shortcut, `Win+Ctrl+G`, makes the active window
  see-through and click-through and keeps it on top, so you can watch a video or a
  reference over your work. Press it again to turn every ghost back into a normal window.
  Choose the shortcut and the opacity (20–90%) in settings. The window's original
  look is restored exactly when you un-ghost or unpin it, turn the tool off, exit
  Samtix, and after a crash on the next start. Windows that draw their own transparency
  are left alone.

#### Bulk Rename: adding items faster
- Drop files and folders anywhere on the Bulk Rename window to add them; folders bring
  everything inside them, however deeply nested. The window shows a drop zone while you
  drag.
- Paste with Ctrl+V (outside text boxes) or the new Paste button: adds files and folders
  copied in File Explorer, or paths copied as text (one per line).
- "Subfolder levels" (All, 1, 2, 3, …) next to "Items inside subfolders" limits how deep
  inside the added folders items are renamed.
- Folders in the list can be folded and unfolded, show how many items they contain, and
  "Expand all" / "Collapse all" keep deep trees readable.
- Large folders are read in the background with a "Reading folders…" note; you are told
  when the 200,000-item limit leaves items out.
- Settings: switches for drag and drop and for pasting, and the subfolder levels a new
  rename starts with.

#### Quick Folders: create many folders at once
- A new "Create folders" window: type one folder per line and nest with indentation,
  `/`, or cells pasted from Excel; expand series such as `Chapter {1..10}`, `{01..12}`,
  `{a..e}`, Arabic letters, `{2025,2026}/{01..12}`; insert numbers, months, days, years
  or today's date; start from built-in templates or save your own; copy the folder
  structure (folders only) of an existing folder.
- A live preview shows what will be created, what already exists, and why a name cannot
  be used (invalid characters, reserved names, trailing dots or spaces, too long).
- Ctrl+Enter creates, the folder can open afterwards, and Undo removes only the folders
  it created that are still empty.
- Open it with "Create folders here…" in the File Explorer context menu (on folders and
  on the empty area of an open folder), or with "Create folders" in the Bulk Rename
  window. Each part has its own switch in Settings; uninstalling removes the menu entry.

#### Text Tools (new tool, `Win+Shift+K` and `Win+Shift+E`)
- Keyboard layout fixer: select text typed with the wrong layout and press the shortcut
  to retype it with your other installed layout (`dukd hgpdk` → `يعني الحين`). Works between
  any installed layouts (built-in US and Arabic 101 tables as a fallback). With nothing
  selected it fixes the current line; it can switch the window's layout afterwards. Each
  option has its own switch.
- Text actions menu on the selection, each action with its own switch: Arabic (remove
  tashkeel, remove tatweel, normalize letters, ٠١٢ ↔ 012, Arabic to Latin letters), case
  (UPPERCASE, lowercase, Title Case, Sentence case), lines (trim spaces, remove empty lines,
  sort A→Z / Z→A, remove duplicates, reverse, join, unwrap paragraphs), counts (shown in a
  small popup, text unchanged) and developer helpers, off by default (Base64, URL and quote
  escaping both ways, JSON format / minify; invalid input shows an error and changes
  nothing). Long menus are split into submenus.
- Your clipboard is saved before and restored after each action (when nothing else changed
  it meanwhile), and Samtix' temporary clipboard text is kept out of clipboard history.

#### Snippets (new tool, `Win+Shift+Q`)
- Save texts you type often; add, edit, reorder, delete and switch each one on or off in
  settings. Each snippet can have its own shortcut.
- Snippet picker: a small menu at the cursor with all enabled snippets.
- `{date}` and `{time}` placeholders. Short single-line texts are typed, longer ones pasted
  (or choose always type / always paste), with the clipboard restored.

#### Under the hood
- `samtix-text-core`: pure, unit-tested crate with the layout conversion, text actions and
  snippet logic; Bulk Rename now shares its Arabic and case functions.
- Hotkey actions can be created at run time (one per snippet).

#### Screenshot
- Capture a region, the full screen or the active window, each with its own shortcut and
  switch: `Win+Ctrl+Shift+S`, `Win+Ctrl+Shift+F` and `Win+Ctrl+Shift+W`. Optionally the
  Print Screen key alone; if Windows keeps it for the Snipping Tool, the settings page says
  so and opens the right Windows setting.
- Region: the screen freezes under a dimmed overlay on every monitor; drag to select, with
  the size in pixels and an optional magnifier. Esc or a right-click cancels.
- Full screen: the monitor under the cursor or all monitors. Active window: its visible
  frame, without the shadow.
- After a capture, each step can be turned off: save to the Desktop, Pictures\Screenshots or
  a folder you choose (file name pattern with date and time, PNG or JPEG with a quality
  setting), copy to the clipboard, shutter sound, and a notification with a preview and
  “Open folder”.
- Paste the capture anywhere. In a File Explorer folder or on the desktop it becomes a real
  image file: Samtix asks PNG or JPEG (with “Remember my choice”), or always uses the format
  set in “When pasting in a folder”.
- Nothing runs between captures: no hook, window, timer or thread. +187 KB to `samtix.exe`
  (see docs/benchmarks.md).

#### Clipboard
- Clipboard history: text, formatted text (HTML/RTF with a plain-text fallback), images
  and copied files. `Win+Alt+V` opens a small searchable list near the text cursor (or
  the mouse) in under 20 ms; typing filters (Arabic letters are matched loosely: hamza
  forms, taa marbuta, alef maqsura, tashkeel), Enter pastes into the app you were in,
  Shift+Enter pastes plain text, Ctrl+P pins, Shift+Del removes, and the menu clears
  everything not pinned. Right-to-left layout in Arabic, and each row reads in its own
  direction.
- Privacy: copies that an app marks as private (`ExcludeClipboardContentFromMonitorProcessing`,
  `CanIncludeInClipboardHistory = 0`, `CanUploadToCloudClipboard = 0`, as password
  managers do) are skipped without being read, and so are copies from excluded apps
  (popular password managers are excluded by default). The history stays in memory
  unless "Keep history after restart" is on; then it is saved encrypted with Windows
  DPAPI for your account, and deleted when you turn the option off. Pinned items never
  expire.
- Paste stack (`Win+Alt+C`): copy several items, then each Ctrl+V pastes the next one,
  first-copied-first or last-copied-first. A small indicator shows how many are left;
  Esc or the shortcut ends it. Uses a temporary Ctrl+V/Esc shortcut, no keyboard hook.
- Sync between your own PCs (off by default): pair two PCs with a 6-digit code, then
  copies (text by default, images and files optional) travel over the local network
  only, encrypted with the Noise protocol. See [docs/clipboard-sync.md](docs/clipboard-sync.md),
  including the Windows Firewall prompt.
- Each part has its own switch; with everything off the tool watches nothing and holds
  no shortcut.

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

- **Recipes** (الوصفات): chain Samtix tools into one shortcut as simple blocks: start
  from the selected text, the clipboard, a picked color or a screenshot; change it (text
  tools, keyboard layout fix, find & replace, a template, a color format); then paste,
  type, copy, save or copy the image, or notify. Every recipe has its own switch and
  shortcut, and steps that do not fit together are flagged.
- **Drop Shelf** (درج الإفلات): shake the mouse while dragging files and a small
  always-on-top shelf appears next to the cursor; park files, text, links and images on
  it and drag them out elsewhere. Originals are never moved or deleted. `Win+Shift+D`.
- **System Info** (معلومات الجهاز): a CPU-Z–style window (processor, memory modules,
  motherboard and firmware with TPM and Secure Boot, graphics and monitors, disks and
  their health, network). Serial numbers and MAC addresses stay hidden until shown; Copy
  report copies everything as text. `Win+Ctrl+Shift+I`.
- **Performance bar**: a small always-on-top strip with live CPU, memory, network
  (download and upload), GPU and optional disk load, the same counters as Task Manager.
  Drag it anywhere (it remembers where), choose the readings, refresh rate and labels,
  optional click-through and show at startup. Drawn as a native window inside the
  background process: about 7 MB while shown, nothing while hidden. `Win+Ctrl+Shift+M`.
- **Home page** in Settings: what's new, a shortcut-conflicts card, tools on, quick
  access buttons, every shortcut, and every tool with its switch.
- **Shortcut conflicts window**: conflicts with other programs and between Samtix tools,
  grouped by shortcut; change the shortcut in place or tick "Ignore conflict".
- Icons on the settings rows.
- Samtix entries in the Windows 11 compact right-click menu.

### Security

- When Samtix runs as administrator, the windows it opens (Settings, Color Picker
  editor, the tool windows) start as the normal user, so a replaced file in the install
  folder never gets administrator rights.
- The background process's internal pipe is named after the user's account and session
  and only that user (and the system) may open it; a client that connects and stays
  silent no longer blocks it.
- The log records only the type of each internal message, never text from the
  clipboard or recipes.
- Settings backup and restore accept only `.json` files; folders on network shares are
  refused for screenshots, recipes and the drop shelf; before restoring, Samtix lists
  changes that affect privacy (fewer excluded apps, sync or history saving turned on,
  new recipes or snippets) and asks to confirm. An invalid excluded-apps list falls back
  to the default password-manager exclusions.

### Changed

- Faster and lighter in the background: Always on Top and Undo Close listen only to the
  window events they use, Explorer folders are looked up only when a window's title
  changes, start-up work (open windows, parked shelf files) runs in the background,
  clipboard history reads and window tracking run on their own threads, the in-memory
  clipboard history is capped at 24 MB when not saved to disk, Word and Excel no longer
  render RTF or images for every text copy, a screenshot on the clipboard is kept
  compressed, and the Timers window sleeps while no timer runs.
- Tool windows (Settings, Bulk Rename, System Info, Disk Map, Ports, Timers) use about
  half the memory: WebView2 renders without the GPU process (about 115–130 MB per open
  window instead of 230–440 MB), and a minimized window releases most of its memory.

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

[Unreleased]: https://github.com/samt-qa/Samtix/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/samt-qa/Samtix/compare/v0.3.0...v1.0.0
[0.3.0]: https://github.com/samt-qa/Samtix/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/samt-qa/Samtix/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/samt-qa/Samtix/releases/tag/v0.1.0
