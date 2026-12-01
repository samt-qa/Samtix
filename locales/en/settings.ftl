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

## Screenshot

ss-group-captures = Captures
ss-region = Capture a region
ss-region-hint = The screen freezes and dims; drag to select. Esc cancels.
ss-magnifier = Show a magnifier while selecting
ss-magnifier-hint = A zoomed view next to the cursor for pixel-exact edges.
ss-fullscreen = Capture the full screen
ss-fullscreen-scope = Full screen captures
ss-scope-cursor = The monitor under the cursor
ss-scope-all = All monitors
ss-window = Capture the active window
ss-window-hint = The window you are using, without its shadow.
ss-hotkey-duplicate = Another capture already uses this shortcut. Pick a different one.
ss-group-print-screen = Print Screen key
ss-print-screen = Also use the Print Screen key
ss-print-screen-hint = Press Print Screen alone, without modifiers.
ss-print-screen-action = Print Screen does
ss-print-screen-taken = Windows is using the Print Screen key to open the Snipping Tool. Turn off “Use the Print screen key to open screen capture” in Windows Settings, then turn this switch off and on again.
ss-print-screen-open-settings = Open keyboard settings
ss-group-save = Saving
ss-auto-save = Save every screenshot automatically
ss-location = Save to
ss-location-desktop = Desktop
ss-location-screenshots = Pictures › Screenshots
ss-location-custom = Another folder
ss-custom-folder = Folder
ss-custom-folder-none = No folder chosen yet.
ss-browse = Browse…
ss-pattern = File name
ss-pattern-tokens = Placeholders:
ss-pattern-preview = Example:
ss-group-format = Image format
ss-format = Format
ss-format-hint = PNG keeps every pixel exact. JPEG makes smaller files for photos.
ss-jpeg-quality = JPEG quality
ss-group-clipboard = Clipboard
ss-copy = Copy to the clipboard
ss-copy-hint = Paste into any app that accepts images.
ss-paste-as-file = Paste as a file in folders
ss-paste-as-file-hint = Pasting on the desktop or in a File Explorer folder creates an image file there.
ss-paste-folder-format = When pasting in a folder
ss-paste-ask = Ask every time
ss-paste-png = Always PNG
ss-paste-jpeg = Always JPEG
ss-group-after = After a capture
ss-notification = Show a notification
ss-notification-hint = With a preview and an “Open folder” button.
ss-sound = Play a shutter sound
ss-warn-no-capture = All captures are off, so no shortcut does anything.
ss-warn-no-output = Saving and copying are both off, so screenshots go nowhere.
