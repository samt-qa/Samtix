tray-tooltip = Samtix
tray-open-settings = Open settings
tray-tools = Open a tool
tray-modules = Modules
tray-language = Language
tray-exit = Exit

notify-hotkey-conflict-title = Shortcut unavailable
notify-hotkey-conflict-body = { $hotkey } is already used by another program. Choose a different shortcut in settings.
notify-settings-missing-title = Settings app not found
notify-settings-missing-body = Reinstall Samtix to restore the settings window.
notify-settings-invalid-title = Settings file is invalid
notify-settings-invalid-body = { $file } could not be read; defaults are being used.

## Bulk Rename (Phase 4): Explorer context-menu entry

rename-shell-verb = Rename with Samtix
folders-shell-verb = Create folders here…

## Text Tools: results shown after a text action (menu labels are in common.ftl)

tt-count-words = Words: { $count }
tt-count-chars = Characters: { $count }
tt-count-chars-no-spaces = Characters without spaces: { $count }
tt-count-lines = Lines: { $count }
tt-error-json = Not valid JSON. The text was left unchanged.
tt-error-base64 = Not valid Base64. The text was left unchanged.
tt-error-not-text = The decoded data is not text. The text was left unchanged.


## Screenshot: overlay, paste dialog and notification

ss-region-hint = Drag to select an area · Esc to cancel
ss-ask-title = Save the screenshot as
ss-ask-body = Choose the format of the image file pasted into this folder.
ss-ask-png = PNG
ss-ask-jpeg = JPEG
ss-ask-remember = Remember my choice
ss-toast-saved-copied = Screenshot saved and copied
ss-toast-saved = Screenshot saved
ss-toast-copied = Screenshot copied
ss-toast-size = { $width } × { $height } px · paste it anywhere
ss-toast-open-folder = Open folder
ss-toast-failed = Screenshot not saved
ss-toast-failed-body = Check the folder in Samtix settings.
ss-toast-saved-not-copied = Screenshot saved, not copied
ss-toast-copied-not-saved = Screenshot copied, not saved


## Clipboard: history popup and paste stack

cb-popup-placeholder = Search clipboard history
cb-popup-empty = Nothing copied yet
cb-popup-no-match = No matches
cb-popup-hint = Enter paste · Shift+Enter plain text · Ctrl+P pin · Shift+Del remove
cb-menu-paste = Paste
cb-menu-paste-plain = Paste as plain text
cb-menu-pin = Pin
cb-menu-unpin = Unpin
cb-menu-delete = Remove
cb-menu-clear = Clear unpinned items
cb-kind-text = Text
cb-kind-rich = Formatted text
cb-kind-image = Image
cb-kind-files = { $n ->
    [one] 1 file
   *[other] { $n } files
}
cb-image-title = Image { $width } × { $height }
cb-age-now = now
cb-age-minutes = { $n } min ago
cb-age-hours = { $n } h ago
cb-age-days = { $n } d ago
cb-from-device = from { $name }
cb-stack-collecting = Paste stack: copy items, then paste them one by one with Ctrl+V · Esc ends
cb-stack-count = { $n ->
    [one] Paste stack: 1 item left · Esc ends
   *[other] Paste stack: { $n } items left · Esc ends
}


## Undo Close Window

uc-tray-reopen = Reopen last closed window
uc-tray-list = Recently closed windows…
uc-list-empty = No closed windows yet
uc-list-clear = Clear list
uc-list-admin = administrator
uc-confirm-elevated-title = Start as administrator?
uc-confirm-elevated-body = { $app } was running as administrator. Start it again as administrator? Windows will ask for permission.

## Disk space map

dm-tray-open = Disk space map
dm-shell-verb = Analyze space with Samtix

## Port Inspector

pi-tray-open = Who is using this port?

## Timers

tm-tray-open = Timers
tm-notify-title = Samtix timers
tm-notify-countdown = Your { $duration } timer has finished.
tm-notify-work-done = Focus session done. Time for a break.
tm-notify-break-done = Break is over. Ready to focus?
tm-notify-cycle-done = Pomodoro cycle complete. Well done!

## Recipes

rc-stopped = The recipe stopped at step { $step }.
rc-image-saved = Image saved: { $file }
rc-image-copied = Image copied. Paste it anywhere.
rc-image-ready = Screenshot taken.

## Drop Shelf

ds-tray-open = Drop Shelf
ds-count =
    { $n ->
        [one] 1 item
       *[other] { $n } items
    }
ds-empty = Drop files here
ds-drop-here = Release to add to the shelf
ds-clear = Clear the shelf
ds-close = Close
ds-drag-all = Drag all items
ds-remove = Remove from the shelf
ds-name-text = Text
ds-name-link = Link
ds-name-image = Image
ds-name-file = File

## System Info

si-tray-open = Device info
si-tray-bar = Performance bar

## Performance bar (native window inside the runner)

pb-cpu = CPU
pb-memory = Memory
pb-memory-detail = Memory: { $used } of { $total } GB
pb-gpu = GPU
pb-disk = Disk
pb-gpu-temp = GPU temperature
pb-disk-temp = Disk temperature (hottest)
pb-download = Download
pb-upload = ↑ { $value }
pb-upload-title = Upload
pb-kbps = { $value } Kbps
pb-mbps = { $value } Mbps
pb-gbps = { $value } Gbps
pb-nothing = Choose readings in Settings
pb-close = Close the performance bar
