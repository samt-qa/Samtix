## Settings window (apps/settings)

settings-window-title = Samtix Settings

nav-label = Settings sections
nav-general = General
nav-modules = Tools
nav-about = About
nav-toggle-module = Turn { $name } on or off

## General page

general-desc = Language, appearance and how Samtix starts.

group-appearance = Appearance
language-label = Language
language-hint = The window and the tray menu switch right away.
theme-label = Theme
theme-hint = Follow the system or pick a fixed theme.
theme-system = System
theme-light = Light
theme-dark = Dark

group-startup = Startup
run-at-startup = Start when I sign in
run-at-startup-hint = Samtix starts quietly in the notification area.
run-elevated = Run as administrator
run-elevated-hint = Lets shortcuts and pinning work on programs that run as administrator. Applies the next time Samtix starts.
elevated-now = Running as administrator now
not-elevated-now = Not running as administrator now

group-backup = Backup and restore
config-folder = Settings folder
config-folder-open = Open folder
export-label = Export settings
export-hint = Save every setting to one file.
export-button = Export…
import-label = Import settings
import-hint = Replace the current settings with a saved file.
import-button = Import…
export-done = Settings exported.
import-done = Settings imported.
file-filter = Samtix settings

group-updates = Updates
current-version = Version { $version }
updates-hint = Checks GitHub Releases only when you click. Nothing else is sent.
updates-check = Check for updates
updates-checking = Checking…
updates-latest = You have the latest version.
updates-available = Version { $version } is available.
updates-download = Download
updates-failed = Couldn't check for updates. Check your connection and try again.

runner-down-title = Samtix isn't running
runner-down-body = Your changes are saved. Shortcuts and the tray icon come back when Samtix runs.
runner-down-start = Start Samtix
runner-start-failed = Couldn't start Samtix: { $error }

## Shared by module pages

module-enable = Enable { $name }
module-off-note = Turned off. It uses no memory and no shortcut until you turn it on.

group-activation = Activation
hotkey-label = Shortcut
hotkey-hint = Select the shortcut, then press the new keys.
hotkey-recording = Press the new shortcut… Esc cancels.
hotkey-edit = Change shortcut, current { $hotkey }
hotkey-reset = Reset to default
hotkey-need-modifier = Include at least one of Win, Ctrl, Alt or Shift.
hotkey-bad-key = That key can't be part of a shortcut.
hotkey-taken = Another program is already using this shortcut.
hotkey-used-by = { $module } already uses this shortcut.
hotkey-runtime-conflict = Samtix couldn't register this shortcut because another program is using it.

save-failed = Couldn't save: { $error }
action-failed = Something went wrong: { $error }

## Color Picker page

cp-group-behavior = Behavior
cp-click-action = When you click
cp-click-copy = Copy the color
cp-click-editor = Open the editor
cp-default-format = Copy format
cp-show-name = Show the color name
cp-show-name-hint = The closest named color, in the interface language.
cp-group-editor = Editor
cp-history-length = Colors to remember
cp-history-hint = From 1 to 100.

## Always on Top page

aot-group-frame = Frame
aot-frame-enabled = Draw a frame around pinned windows
aot-frame-color = Frame color
aot-color-theme = Theme color
aot-color-windows = Windows accent color
aot-color-custom = Custom
aot-custom-color = Custom color
aot-frame-thickness = Thickness
aot-frame-opacity = Opacity
aot-rounded = Rounded corners
aot-group-behavior = Behavior
aot-sound = Play a sound when pinning or unpinning
aot-game-mode = Turn off while Game Mode is on
aot-group-exclusions = Excluded apps
aot-exclusions-hint = One program per line, for example game.exe. Their windows are never pinned.

## Bulk Rename page

rn-group-integration = Integration
rn-context-menu = Show in the File Explorer context menu
rn-context-menu-hint = Right-click files or folders and choose “Rename with Samtix”.
rn-group-history = History
rn-remember-last = Remember the last options
rn-max-history = Search and replace entries to keep

## About page

about-tagline = Lightweight tools for Windows, in Arabic and English.
about-privacy = No telemetry. Nothing leaves your computer unless you check for updates.
about-source = Source code
about-license = MIT license
about-credits = Inspired by Microsoft PowerToys (MIT). Parts of its behavior were ported to Rust.
about-powertoys = Microsoft PowerToys

## Units

unit-px = { $value } px
unit-percent = { $value }%

## Color Picker: formats, custom formats and the editor (Phase 3)

cp-open-editor = Open the editor
cp-open-editor-hint = Picked colors, every format, shades and manual adjustment.
cp-group-formats = Formats
cp-formats-hint = Formats shown in the editor, in this order. The copy format above is used even if it is hidden here.
cp-format-move-up = Move { $name } up
cp-format-move-down = Move { $name } down
cp-format-toggle = Show { $name }
cp-group-custom = Custom formats
cp-custom-hint = Write any text with parameters: %Re %Gr %Bl (red, green, blue), %Hu (hue), %Sl %Ll (HSL), %Cy %Ma %Ye %Bk (CMYK), %Na (color name). Add x or X for hex, f for 0–1. Example:
cp-custom-name = Name
cp-custom-template = Template
cp-custom-preview = Preview:
cp-custom-add = Add a format
cp-custom-remove = Remove { $name }
cp-custom-new-name = Format { $n }
cp-custom-name-taken = This name is empty or already used by another format.
cp-editor-title = Color editor
cp-editor-desc = Your picked colors in every format you enabled.
cp-editor-back = Color Picker settings
cp-history = History
cp-history-empty-before = No colors yet. Press
cp-history-empty-after = and click anywhere on the screen.
cp-history-clear = Clear unpinned
cp-history-pin = Pin
cp-history-unpin = Unpin
cp-history-delete = Delete
cp-history-select = Select { $color }
cp-selected = Selected color
cp-name-hint = Closest named color
cp-adjust = Adjust
cp-adjust-red = Red
cp-adjust-green = Green
cp-adjust-blue = Blue
cp-adjust-hue = Hue
cp-adjust-saturation = Saturation
cp-adjust-lightness = Lightness
cp-adjust-save = Save to history
cp-shades = Lighter and darker
cp-shades-hint = Same hue, lighter on one side and darker on the other. Click one to select it.
cp-formats-values = Formats
cp-copy = Copy
cp-copy-value = Copy { $name }
cp-copied = Copied { $value }
unit-degrees = { $value }°

## Clipboard

unit-mb = { $value } MB
cb-group-history = History
cb-history-enabled = Clipboard history
cb-history-enabled-hint = Remember what you copy and paste it again from a searchable list.
cb-popup-hotkey = Open the history
cb-max-items = Items to keep
cb-keep-days = Forget items after (days)
cb-keep-days-hint = 0 keeps them until the list is full. Pinned items never expire.
cb-persist = Keep history after restart
cb-persist-hint = Saved encrypted for your Windows account only. Off: the history lives in memory and is gone when Samtix exits.
cb-store-rich = Keep formatting (HTML and rich text)
cb-store-images = Keep images
cb-max-image = Largest image
cb-store-files = Keep copied files
cb-store-files-hint = Only the file paths are kept, not the files.
cb-group-privacy = Privacy
cb-excluded = Never record copies from
cb-excluded-hint = One program per line. Copies that an app marks as private (password managers do) are always skipped and never read.
cb-group-stack = Paste stack
cb-stack-enabled = Paste stack
cb-stack-enabled-hint = Press the shortcut, copy several items, then paste them one by one with Ctrl+V. Esc or the shortcut ends it.
cb-stack-hotkey = Start or end the paste stack
cb-stack-order = Paste order
cb-order-fifo = First copied first
cb-order-lifo = Last copied first
cb-group-sync = Sync between your PCs
cb-sync-enabled = Sync with paired PCs
cb-sync-enabled-hint = Copies go to your paired PCs on the same local network, encrypted end to end. Nothing goes to the internet.
cb-sync-images = Also sync images
cb-sync-files = Also sync files
cb-sync-files-hint = Up to 32 MB per copy. Received files are saved in Downloads\Samtix.
cb-device-name = This PC's name
cb-device-name-hint = Shown on your other PCs while pairing.
cb-pair-show = Pair from this PC
cb-pair-show-hint = Show a code here, then type it on the other PC. The code works once, for 5 minutes.
cb-pair-show-button = Show a code
cb-pair-cancel = Cancel
cb-pair-attempts = Wrong code entered. { $n } attempts left.
cb-pair-expired = The code expired. Show a new one.
cb-pair-burned = Too many wrong attempts. The code was cancelled; show a new one.
cb-pair-enter = Pair with a code
cb-pair-enter-hint = Type the code shown on the other PC.
cb-pair-join = Pair
cb-pair-joining = Pairing…
cb-paired-with = Paired with { $name }
cb-pair-failed = Pairing failed: { $error }
cb-devices = Paired PCs
cb-no-devices = No paired PCs yet.
cb-unpair = Unpair
cb-unpair-named = Unpair { $name }
cb-firewall-note = The first time sync or pairing starts, Windows Firewall may ask to allow Samtix on private networks. Allow it on private networks only.
