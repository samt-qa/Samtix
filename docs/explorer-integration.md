# Explorer integration

## Classic context menu verbs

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

## Windows 11 short menu

Windows 11 lists only `IExplorerCommand` handlers of packaged apps in its short
right-click menu. Samtix adds one entry, "Samtix", with a submenu holding every
verb above.

Pieces:
- `samtix_shell.dll` (`apps/shell-ext`, code in
  `crates/platform/src/windows/shell_ext.rs`): two COM classes, one for files
  and folders, one for the empty area of an open folder. The submenu is built
  from the Samtix verb list (below), so module switches and the UI language
  apply unchanged. A selection reaches the handler whole: Bulk Rename gets
  every path in one launch (no 15-item limit, no process per item); other
  verbs start once per item (at most 16).
- A sparse package `Samtix.ShellMenu` (`packaging/shell/AppxManifest.xml`) that
  declares the menu and points COM at the DLL. Its external location is the
  Samtix folder. Packaged menus cannot target drives, so the drive entry of the
  disk map stays a classic verb.
- `crates/platform/src/windows/modern_menu.rs`: the runner registers the
  package for the current user at start and whenever the General setting
  "Samtix in the Windows 11 right-click menu" (`windows11_menu`, on by default)
  changes. It uses the signed `samtix-shell.msix` when present, otherwise the
  loose `shell\AppxManifest.xml` if Developer Mode is on. The outcome is in
  `runtime_state.json` (`explorer_menu`) and on the General page.

The verb list: every verb is written to
`HKCU\Software\Samt\Samtix\ShellMenu\<Files|Folders|Background|Drives>\<key>`
(`Label`, `Icon`, `Exe`, `Args`, `Multi`, `Command`). While the short menu is
active (`Modern` = `1` under `ShellMenu`), the classic verbs for files,
folders and folder backgrounds are removed, so "Show more options" does not
list them twice; turning the setting off, or a failed registration, writes
them back from the list.

Signing: Windows accepts the package only when it is signed with a trusted
certificate, or in Developer Mode. Release signing is set up through SignPath,
see `docs/signing.md`.

The handler runs in a COM Surrogate (`dllhost.exe`), not in Explorer. When
testing a rebuilt DLL, end that `dllhost.exe` first.

Testing from a tool that is itself a packaged app (for example the Claude
desktop app): processes it starts see its private copy of `HKCU\Software` and
`%APPDATA%`, so a runner started from there writes the verb list where
Explorer cannot see it. Start the runner from Explorer or a normal terminal.

Live test: `cargo test -p samtix-platform --lib live_handler -- --ignored`
(needs the package registered).
