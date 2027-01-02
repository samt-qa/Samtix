## Settings window (apps/settings)

settings-window-title = Samtix Settings

nav-label = Settings sections
nav-general = General
nav-modules = Tools
nav-about = About
nav-module-on = On
nav-module-off = Off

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
run-at-startup-blocked = Turned off in Windows. Turn it on in Settings > Apps > Startup.
run-elevated = Run as administrator
run-elevated-hint = Lets shortcuts and pinning work on programs that run as administrator. Applies the next time Samtix starts.
elevated-now = Running as administrator now
not-elevated-now = Not running as administrator now

group-explorer = File Explorer
windows11-menu = Samtix in the Windows 11 right-click menu
windows11-menu-hint = Shows one "Samtix" entry with the tools inside it in the short menu, instead of separate entries under "Show more options". Turn off to keep the classic entries. Each tool's own menu switch still applies.
windows11-menu-hint-store = Shows one "Samtix" entry with the tools inside it in the short menu. Turn off to hide it. Each tool's own menu switch still applies.
windows11-menu-pending = Setting up…
windows11-menu-active = Showing in the menu
windows11-menu-unavailable = Not available on this PC: this build is not signed and Developer Mode is off. The classic entries are used.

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
import-warn-title = Check this settings file
import-warn-desc = Importing it would change these privacy settings. Import only files you trust.
import-warn-excluded = Copies from these programs would be recorded again: { $apps }
import-warn-sync = Clipboard sync with paired PCs would turn on.
import-warn-sync-files = Copied files would be sent to paired PCs.
import-warn-history = Clipboard history would turn on.
import-warn-persist = Clipboard history would be kept on disk after restart.
import-warn-recipes = { $count ->
    [one] Adds 1 recipe.
   *[other] Adds { $count } recipes.
}
import-warn-snippets = { $count ->
    [one] Adds 1 snippet.
   *[other] Adds { $count } snippets.
}
import-warn-network = Network folders in the file are ignored and reset to the default: { $folders }
import-warn-cancel = Cancel
import-warn-confirm = Import anyway

group-updates = Updates
current-version = Version { $version }
updates-hint = Checks GitHub Releases only when you click. Nothing else is sent.
updates-hint-store = Updates come from the Microsoft Store.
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
rn-group-adding = Adding items
rn-drag-drop = Add by drag and drop
rn-drag-drop-hint = Drop files and folders anywhere on the Bulk Rename window. Folders bring everything inside them.
rn-paste = Add by pasting (Ctrl+V)
rn-paste-hint = Ctrl+V and the Paste button add files and folders copied in File Explorer, or paths copied as text.
rn-subfolder-levels = Subfolder levels for a new rename
rn-subfolder-levels-hint = How deep inside added folders items take part. You can change it in the window; with “Remember the last options” on, your last choice is kept.
rn-levels-all = All levels
rn-levels-count =
    { $count ->
        [one] { $count } level
       *[other] { $count } levels
    }
rn-group-folders = Quick Folders
rn-qf-enabled = Create folders quickly
rn-qf-enabled-hint = A window that creates many folders, nested at any depth, from a short list. Open it with “Create folders” in the Bulk Rename window or from File Explorer.
rn-qf-context-menu = Show “Create folders here…” in the File Explorer context menu
rn-qf-context-menu-hint = On folders and on the empty area of an open folder.
rn-qf-series = Series such as { "{1..10}" }, { "{01..12}" } and { "{a,b}" }
rn-qf-templates = Templates
rn-qf-templates-hint = Built-in templates, and saving your own lists to use again.
rn-qf-paste = Paste list button
rn-qf-copy = Copy the folder structure of an existing folder
rn-qf-open-after = Open the folder after creating (starting choice)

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
cp-custom-hint = Write any text with parameters: %Re %Gr %Bl (red, green, blue), %Hu (hue), %Sl %Ll (HSL), %Cy %Ma %Ye %Bk (CMYK), %Tw (nearest Tailwind class), %Na (color name). Add x or X for hex, f for 0–1, t for 0–1 with three decimals. Example:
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
cp-show-contrast = Show the contrast checker
cp-show-contrast-hint = In the editor: the WCAG contrast of two colors, with a text sample.
cp-contrast = Contrast checker
cp-contrast-text = Text
cp-contrast-background = Background
cp-contrast-swap = Swap text and background
cp-contrast-selected = Selected color
cp-contrast-white = White
cp-contrast-black = Black
cp-contrast-ratio = Contrast ratio (WCAG 2)
cp-contrast-aa-normal = AA · normal text
cp-contrast-aa-large = AA · large text
cp-contrast-aaa-normal = AAA · normal text
cp-contrast-aaa-large = AAA · large text
cp-contrast-pass = Pass
cp-contrast-fail = Fail
cp-contrast-sample-large = Large text sample
cp-contrast-sample-normal = Normal text reads like this sentence.
cp-contrast-hint = Normal text needs 4.5:1 for AA and 7:1 for AAA. Large text (18 pt, or 14 pt bold) needs 3:1 and 4.5:1.
aot-group-ghost = Ghost mode
aot-ghost-enabled = Turn on ghost mode
aot-ghost-enabled-hint = A shortcut that makes the active window see-through and click-through and keeps it on top, so you can watch a video or a reference over your work. Press it again to bring every ghost back.
aot-ghost-opacity = Ghost opacity
aot-ghost-opacity-hint = How visible a ghost window stays.
hotkey-used-here = Another shortcut of this tool already uses these keys.
unit-degrees = { $value }°

## Text Tools page (menu action names are in common.ftl)

tt-group-layout = Keyboard layout fixer
tt-layout-fix = Fix text typed with the wrong layout
tt-layout-fix-hint = Select the text and press the shortcut. It is retyped with your other keyboard layout, for example
tt-layout-switch = Switch the keyboard layout after fixing
tt-layout-switch-hint = So you can keep typing in the right language.
tt-layout-select-line = Fix the current line when nothing is selected
tt-layout-select-line-hint = Selects from the cursor back to the start of the line first.
tt-group-menu = Text actions menu
tt-menu = Text actions menu
tt-menu-hint = Select text and press the shortcut to choose an action from a small menu. The result replaces the selection.
tt-actions-of = Menu actions: { $group }
tt-developer-hint = Off by default. Turn on the ones you use.
tt-hint-remove_tashkeel = Removes the short vowel marks (ـَ ـُ ـِ ـّ ـْ).
tt-hint-remove_tatweel = Removes the stretching character used to lengthen words.
tt-hint-normalize_letters = Writes letter variants one way, which helps searching and comparing.
tt-normalize-hamza = أ إ آ become ا
tt-normalize-taa-marbuta = ة becomes ه
tt-normalize-alef-maqsura = ى becomes ي
tt-hint-digits_arabic = 2026 becomes ٢٠٢٦.
tt-hint-digits_latin = ٢٠٢٦ becomes 2026.
tt-hint-transliterate = Writes Arabic text with Latin letters, for names and addresses.
tt-hint-upper = Every letter in capitals.
tt-hint-lower = Every letter in small letters.
tt-hint-title = The first letter of each word in capitals.
tt-hint-sentence = The first letter of each sentence in capitals, the rest small.
tt-hint-trim_spaces = Removes spaces at line ends and repeated spaces.
tt-hint-remove_empty_lines = Removes lines that are empty or only spaces.
tt-hint-sort_asc = Sorts the lines alphabetically.
tt-hint-sort_desc = Sorts the lines in reverse alphabetical order.
tt-hint-remove_duplicate_lines = Keeps the first copy of each line.
tt-hint-reverse_lines = The last line first.
tt-hint-join_lines = Puts all lines on one line, separated by spaces.
tt-hint-unwrap_paragraphs = Joins the lines of each paragraph; blank lines between paragraphs stay.
tt-hint-base64_encode = Encodes the text as Base64 (UTF-8).
tt-hint-base64_decode = Decodes Base64 back to text.
tt-hint-url_encode = Encodes the text for use in a web address.
tt-hint-url_decode = Decodes a web address part back to text.
tt-hint-json_pretty = Indents JSON so it is easy to read. Invalid JSON is left unchanged.
tt-hint-json_minify = Removes the spaces and line breaks from JSON.
tt-hint-escape_quotes = Puts a backslash before quotes and backslashes.
tt-hint-unescape_quotes = Removes the backslashes added by escaping.
tt-hint-counts = Shows the number of words, characters and lines without changing the text.

## Snippets page

sn-group-picker = Snippet picker
sn-picker = Snippet picker
sn-picker-hint = Press the shortcut to choose a snippet from a small menu at the cursor.
sn-insert-method = How to insert
sn-insert-method-hint = Typing works everywhere but is slower; pasting is fast and puts your clipboard back afterwards.
sn-method-auto = Automatic
sn-method-type = Type it
sn-method-paste = Paste it
sn-group-list = Snippets
sn-placeholders = Placeholders:
sn-placeholder-date = today's date
sn-placeholder-time = the current time
sn-empty = No snippets yet. Add one for an e-mail address, a signature or an address you type often.
sn-add = Add snippet
sn-untitled = New snippet
sn-move-up = Move { $name } up
sn-move-down = Move { $name } down
sn-remove = Delete { $name }
sn-toggle = Turn { $name } on or off
sn-name = Name (shown in the picker)
sn-name-placeholder = For example: Work e-mail
sn-text = Text
sn-text-empty = An empty snippet is not shown in the picker.
sn-hotkey = Own shortcut (optional)
sn-hotkey-none = None
sn-hotkey-clear = Remove shortcut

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

## Undo Close Window

uc-group-list = Closed windows
uc-list-enabled = List of recently closed windows
uc-list-enabled-hint = A second shortcut shows the last closed windows; pick one to reopen it.
uc-list-hotkey = List shortcut
uc-max-entries = Windows to remember
uc-max-entries-hint = Kept in memory only, never saved to disk.
uc-tray-entry = Show in the tray menu
uc-tray-hint = Adds “Reopen last closed window” and the list to the Samtix tray menu.
uc-group-what = What to remember
uc-include-explorer = File Explorer folders
uc-include-explorer-hint = Reopens the same folder at the same position.
uc-include-apps = Programs
uc-include-apps-hint = Starts the program again with the same command line and moves it to its old place.
uc-exclusions = Never remember
uc-exclusions-hint = One program per line, for example keepass.exe. System windows are always skipped.
uc-privacy-note = Programs that ran as administrator are only started again after you confirm, and Windows asks for permission. Nothing is restarted silently.

## Disk Space Map

dm-group-integration = Integration
dm-context-menu = Show in the File Explorer context menu
dm-context-menu-hint = Right-click a folder, a drive or the inside of a folder and choose “Analyze space with Samtix”.
dm-tray-entry = Show in the tray menu
dm-tray-hint = Adds “Disk space map” to the Samtix tray menu.
dm-group-scan = Scan
dm-chart = Chart
dm-chart-treemap = Treemap
dm-chart-sunburst = Sunburst
dm-show-hidden = Count hidden and system files
dm-show-hidden-hint = They take space too (for example the page file).

## Port Inspector

pi-group-list = List
pi-auto-refresh = Refresh automatically
pi-refresh-seconds = Refresh every (seconds)
pi-show-tcp = Show TCP
pi-show-udp = Show UDP
pi-listening-only = Only listening ports
pi-listening-only-hint = Hide outgoing and established connections.
pi-tray-entry = Show in the tray menu
pi-tray-hint = Adds “Who is using this port?” to the Samtix tray menu.
pi-admin-note = Ending a process always asks first. Processes of other users and services need administrator rights; the window offers to restart as administrator, it never does so on its own.

## Timers

tm-group-countdown = Countdown
tm-presets = Quick durations (minutes)
tm-presets-hint = Shown as buttons in the timer window, for example 1, 5, 10, 25.
tm-tray-entry = Show in the tray menu
tm-tray-hint = Adds “Timers” to the Samtix tray menu.
tm-group-pomodoro = Pomodoro
tm-work-min = Focus (minutes)
tm-short-break-min = Short break (minutes)
tm-long-break-min = Long break (minutes)
tm-cycles = Focus sessions before a long break
tm-cycles-hint = One cycle is this many focus sessions with short breaks between them.
tm-auto-start = Start the next phase automatically
tm-auto-start-hint = Otherwise the timer waits for you after each phase.
tm-group-alerts = When time is up
tm-sound = Play a sound
tm-notification = Show a Windows notification
tm-notification-hint = Shown by Samtix from the notification area while it runs.
tm-group-window = Window
tm-always-on-top = Keep the timer above other windows
tm-click-through = Allow click-through in compact mode
tm-click-through-hint = Clicks go to the window underneath. Press the timers shortcut again to make the timer clickable.
tm-digits = Digits
tm-digits-auto = Follow the app language
tm-digits-latin = Latin (0123)
tm-digits-arabic = Arabic-Indic (٠١٢٣)

## Recipes

rc-group-list = Recipes
rc-intro = Each recipe is a chain of steps on one shortcut: the first step is where it starts, and every step takes what the step before it gave.
rc-empty = No recipes yet.
rc-add = Add recipe
rc-add-example = Start from an example…
rc-example-color_hsl = Pick a color → HSL → paste
rc-example-clean_upper = Selection → trim spaces → UPPERCASE → paste
rc-example-region_jpeg = Screen region → save as JPEG → copy → notify
rc-example-quote = Selection → put in «quotes» → paste
rc-example-url_copy = Clipboard → URL-encode → copy
rc-untitled = New recipe
rc-move-up = Move { $name } up
rc-move-down = Move { $name } down
rc-remove = Delete { $name }
rc-toggle = Turn { $name } on or off
rc-name = Name
rc-name-placeholder = For example: Color for CSS
rc-steps = Steps
rc-pick-source = Start with…
rc-add-step = Add a step…
rc-step-move-up = Move step { $n } up
rc-step-move-down = Move step { $n } down
rc-step-remove = Remove step { $n }
rc-step-selection = Selected text
rc-step-clipboard = Text on the clipboard
rc-step-pick_color = Pick a color from the screen
rc-step-screen_region = Screenshot of a region
rc-step-screen_full = Screenshot of the whole screen
rc-step-screen_window = Screenshot of the active window
rc-step-transform = Change the text
rc-step-fix_layout = Fix the keyboard layout
rc-step-replace = Find and replace
rc-step-template = Put the text in a template
rc-step-color_format = Write the color as
rc-step-save_image = Save the image
rc-step-copy_image = Copy the image
rc-step-paste = Paste (replaces the selection)
rc-step-type = Type it
rc-step-copy = Copy to the clipboard
rc-step-notify = Show a notification
rc-gives-text = gives text
rc-gives-color = gives a color
rc-gives-image = gives an image
rc-find = Find
rc-with = Replace with
rc-template = Template
rc-template-hint = is replaced by the text.
rc-folder-default = Pictures › Screenshots
rc-browse = Browse…
rc-folder-reset = Default folder
rc-problem-empty = Choose where the recipe starts.
rc-problem-too_long = A recipe can have at most { $max } steps.
rc-problem-unknown = Step { $n } is not recognized.
rc-problem-no_source = The first step must be where the recipe starts: selected text, the clipboard, a color or a screenshot.
rc-problem-second_source = Step { $n } can only be the first step.
rc-problem-mismatch = Step { $n } cannot take what the step before it gives.
rc-inactive = The recipe does not run until this is fixed.
rc-hotkey = Shortcut
rc-hotkey-none = None
rc-hotkey-clear = Remove shortcut

## Drop Shelf

ds-group-open = Opening the shelf
ds-shake = Shake to open
ds-shake-hint = While dragging files, shake the mouse quickly left and right and the shelf appears next to the cursor.
ds-sensitivity = Shake sensitivity
ds-sensitivity-low = Low
ds-sensitivity-medium = Medium
ds-sensitivity-high = High
ds-require-drag = Only while dragging and dropping
ds-require-drag-hint = Recommended. When off, any quick shake with the left button held opens the shelf, for example while drawing.
ds-hotkey-enabled = Open with a shortcut
ds-hotkey-enabled-hint = Opens the shelf next to the cursor without shaking.
ds-tray-entry = Show in the tray menu
ds-tray-hint = Adds “Drop Shelf” to the Samtix tray menu.
ds-group-items = Items
ds-copy-files = Copy dropped files into the shelf folder
ds-copy-files-hint = Off: the shelf only remembers where your files are, nothing is copied. On: a copy is kept, useful for files on a drive you are about to remove. Your originals are never moved or deleted either way.
ds-remove-after = Remove items after dragging them out
ds-remove-after-hint = Dragging out always copies; the item just leaves the shelf.
ds-close-empty = Close the shelf when it is empty
ds-remember = Keep items when Samtix restarts
ds-group-folder = Shelf folder
ds-folder = Folder for dropped text, images and links
ds-folder-default = Default folder
ds-browse = Browse…
ds-folder-reset = Use the default folder
ds-auto-clean = Delete old shelf files automatically
ds-auto-clean-hint = Only files the shelf created itself. Your own files in the folder are never touched.
ds-auto-clean-days = Delete after (days)
ds-clean-on-clear = Delete the shelf’s own files once they leave the shelf
ds-clean-on-clear-hint = Two minutes after an item is cleared, removed or dragged out, so a copy in progress can finish.

## Home

nav-home = Home
home-title = Welcome to Samtix
home-desc = Your tools at a glance: quick actions, every shortcut, and what is on.
home-whats-new = What's new
home-version = Version { $version } · release notes
home-conflicts = Shortcut conflicts
home-conflicts-count = { $count ->
    [one] One conflict to look at
   *[other] { $count } conflicts to look at
}
home-conflicts-none = No conflicts
home-tools-on = Tools on
home-tools-count = { $on } of { $total }
home-quick = Quick access
home-shortcuts = Shortcuts
home-shortcuts-none = No shortcuts are in use.
home-tools = Tools
home-open-tool = Open { $name } settings
home-runner-needed = Samtix is not running. Start it first.

quick-color_picker = Pick a color
quick-screenshot = Capture region
quick-rename = Bulk rename
quick-disk_map = Disk map
quick-port_inspector = Ports
quick-timers = Timer
quick-drop_shelf = Drop shelf
quick-undo_close = Closed windows

shortcut-color_picker-hotkey = Pick a color
shortcut-always_on_top-hotkey = Pin window on top
shortcut-always_on_top-ghost_hotkey = Ghost window
shortcut-text_tools-hotkey = Fix keyboard layout
shortcut-text_tools-menu_hotkey = Text tools menu
shortcut-snippets-hotkey = Snippet picker
shortcut-screenshot-hotkey = Capture region
shortcut-screenshot-hotkey_fullscreen = Capture full screen
shortcut-screenshot-hotkey_window = Capture window
shortcut-clipboard-hotkey = Clipboard history
shortcut-clipboard-stack_hotkey = Paste stack
shortcut-undo_close-hotkey = Reopen last closed
shortcut-undo_close-list_hotkey = Closed windows list
shortcut-disk_map-hotkey = Open disk map
shortcut-port_inspector-hotkey = Open port inspector
shortcut-timers-hotkey = Open timers
shortcut-drop_shelf-hotkey = Open drop shelf

## Shortcut conflicts window

conflicts-title = Shortcut conflicts
conflicts-desc = These shortcuts clash with another program or with each other. Change one, or ignore the conflict.
conflicts-none = No shortcut conflicts.
conflicts-external = Another program uses these keys
conflicts-internal = Used by more than one shortcut
conflicts-ignore = Ignore conflict
conflicts-open-page = Open page
dialog-close = Close

## System Info page

si-group-info = Device info window
si-info-enabled = Device info window
si-info-enabled-hint = A window with the processor, memory, board, graphics, storage and network details.
si-tray-entry = Show in the tray menu
si-tray-hint = Adds "Device info" to the Samtix tray menu.
si-show-serials-setting = Show serial numbers
si-sensors-setting = Show temperatures
si-sensors-hint = Graphics card and disk temperature, fan, power and SSD wear, where the hardware reports them.
si-show-serials-hint = Serial numbers, the UUID and MAC addresses stay hidden until you show them.
si-open-now = Open it now
si-open-now-hint = Reading the details takes a couple of seconds.
si-open-button = Open device info
pb-group = Performance bar
pb-enabled = Performance bar
pb-enabled-hint = A small strip that stays on top with live load. Drag it anywhere; the shortcut shows and hides it.
pb-tray-entry = Show in the tray menu
pb-at-startup = Show when Samtix starts
pb-at-startup-hint = Opens the bar every time Samtix starts.
pb-toggle-now = Show or hide it now
pb-toggle-button = Show / hide the bar
pb-group-readings = What the bar shows
pb-show-cpu = Processor (CPU)
pb-show-memory = Memory
pb-show-network = Network (download and upload)
pb-show-gpu = Graphics (GPU)
pb-show-gpu_temp = Graphics temperature
pb-show-gpu_temp-hint = Shows a dash if the driver does not report it.
pb-show-disk = Disk activity
pb-show-disk_temp = Disk temperature
pb-show-disk_temp-hint = The hottest SSD. Hard disks are skipped so they can go to sleep.
pb-labels = Labels under the values
pb-labels-hint = Turn off for a slimmer bar.
pb-refresh = Update every
pb-refresh-500 = Half a second
pb-refresh-1000 = 1 second
pb-refresh-2000 = 2 seconds
pb-refresh-5000 = 5 seconds
pb-click-through = Let clicks pass through
pb-click-through-hint = The bar can't be dragged or closed with the mouse while this is on; use the shortcut.

quick-system_info = Device info
quick-system_info-bar = Performance bar
shortcut-system_info-hotkey = Open device info
shortcut-system_info-bar_hotkey = Show / hide performance bar
