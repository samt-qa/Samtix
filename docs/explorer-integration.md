# Explorer integration (Bulk Rename)

## Now: classic context menu verb

"Rename with Samtix" is a classic shell verb, written per user under `HKCU`, so no
administrator rights are needed. Code: `crates/platform/src/windows/shell_menu.rs`
(registry), `crates/modules/rename/src/context_menu.rs` (when to add or remove it).

```text
HKCU\Software\Classes\*\shell\SamtixRename            (files)
HKCU\Software\Classes\Directory\shell\SamtixRename    (folders)
    (Default)         = Rename with Samtix   (label in the UI language)
    MUIVerb           = Rename with Samtix
    Icon              = "<install dir>\samtix-rename.exe",0
    MultiSelectModel  = Player
    command\(Default) = "<install dir>\samtix-rename.exe" "%1"
```

When it is written:
- The Rename module is enabled (general settings) **and** "Show in the File Explorer
  context menu" is on (rename settings). Both the runner (module `enable` / settings change) and
  the settings window (after saving) call `context_menu::sync`, so the menu follows the
  toggle even when the runner is not running.
- It is removed when either switch is turned off. Stopping the runner does not remove
  it: the rename window works on its own.
- The label follows the UI language at the time of the sync (`rename-shell-verb` in
  `locales/*/runner.ftl`).

Several selected items, one window:
- `MultiSelectModel=Player` makes Explorer pass the whole selection (it still starts
  one process per item for this verb type, up to its own limit).
- `samtix-rename.exe` uses `tauri-plugin-single-instance`: every later process hands its
  paths to the first one and exits. The first window collects the paths that arrive
  within 150 ms and adds them in one go, so a selection of many files opens one window
  with all of them. Verified by starting the exe five times in a row: one process.
- Limits of the classic verb: Explorer refuses verbs on more than 15 selected items by
  default (`MultipleInvokePromptMinimum`); above that the user gets a prompt. Files and
  folders can also be added with the window's "Add files" / "Add folder" buttons
  (drag and drop is not implemented yet).

Remove by hand (if Samtix was deleted without uninstalling):

```powershell
reg delete "HKCU\Software\Classes\*\shell\SamtixRename" /f
reg delete "HKCU\Software\Classes\Directory\shell\SamtixRename" /f
```

On Windows 11 the classic verb shows under "Show more options" (Shift+F10).

## Later: Windows 11 modern menu

The top-level Windows 11 menu only lists `IExplorerCommand` handlers that belong to a
packaged app. PowerToys does this with a COM DLL plus a sparse MSIX package
(`PowerRenameContextMenu`). Plan for Samtix:

1. A small `cdylib` crate (`samtix-rename-shell`) using `windows-rs` `#[implement]`
   for `IExplorerCommand` (+ `IObjectWithSite`): `GetTitle` from the same `.ftl` string,
   `GetIcon`, `GetState` (hidden when the module is off: read `general.json`), and
   `Invoke`, which receives the whole `IShellItemArray` at once and starts
   `samtix-rename.exe` with the paths (or a temporary file with the list, to avoid the
   32k command-line limit). One invoke per selection, so no 15-item limit and no
   process per item.
2. A sparse package (`AppxManifest.xml` with `desktop4:FileExplorerContextMenus` and
   `com:SurrogateServer`/`com:Class` for the DLL), registered at install with
   `Add-AppxPackage -ExternalLocation`. It must be signed with a certificate the
   machine trusts; this is the main cost and belongs with the installer work (Phase 10).
3. When the modern handler is installed, the classic verb is not written, to avoid two
   entries in "Show more options".

Not in Phase 4: needs code signing and an installer, and cannot be tested without them.
