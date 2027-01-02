# Releasing Samtix

The version lives in one place: `version` under `[workspace.package]` in the root
`Cargo.toml`. Every crate, all three executables, the Tauri apps and the
installer take it from there.

## What a release contains

| File | What it is |
|---|---|
| `Samtix-<v>-x64-setup.exe` | Inno Setup installer. Per user by default (`%LOCALAPPDATA%\Programs\Samtix`, no admin); "all users" can be chosen in the first dialog. English and Arabic. |
| `Samtix-<v>-x64-portable.zip` | The same three executables plus `portable.txt`. With that file present, settings and logs live in `data\` next to `samtix.exe`. |
| `SHA256SUMS.txt` | Checksums of the two files above. |
| `winget-manifests-<v>.zip` | Manifests for `Samt.Samtix`, ready to submit to `microsoft/winget-pkgs`. |

## Steps

1. Update `version` in `Cargo.toml` and run `cargo check` so `Cargo.lock` follows.
2. In `CHANGELOG.md`, rename `[Unreleased]` to `[<v>] - <date>` and start a new empty `[Unreleased]`. The release notes are taken from that section.
3. Commit (`chore: release v<v>`), then tag and push:

   ```powershell
   git tag v<v>
   git push origin main v<v>
   ```

4. The **Release** workflow (`.github/workflows/release.yml`) checks that the tag matches `Cargo.toml`, runs the tests, builds everything with `scripts/package.ps1` and creates a **draft** GitHub release with the files attached.
5. Download the installer from the draft, install it on a clean Windows 10/11 machine, try each tool, then uninstall. Publish the draft.
6. winget (first time and every release): unzip the manifests and submit them, e.g. with [wingetcreate](https://github.com/microsoft/winget-create):

   ```powershell
   wingetcreate submit --token <github-token> <unzipped-manifest-folder>
   ```

   After the first version is accepted, later versions can use `wingetcreate update Samt.Samtix --version <v> --urls <installer-url> --submit`.

The "Check for updates" button in Settings compares the running version with the latest **published** GitHub release, so users see a new version only after step 5.

## Building the release files locally

```powershell
pwsh scripts/package.ps1            # builds everything, then packages
pwsh scripts/package.ps1 -SkipBuild # packages what is already in target\release
```

Needs Rust (MSVC), Node.js 22+ and Inno Setup 6 (`winget install JRSoftware.InnoSetup`). Output goes to `target\package\`.

## Microsoft Store package

```powershell
pwsh scripts/package.ps1                # builds the executables
pwsh scripts/build-store-package.ps1    # target\store\Samtix-<v>-x64.msix
```

Upload the `.msix` in Partner Center with the texts in `packaging/store/listing.md`; it is not signed here, Microsoft signs it. The Store refuses versions that start with 0 (pass `-Version 1.0.0` until `Cargo.toml` gets there), and each upload needs a higher version than the last.

The executables are the same files as in the installer. They notice the package's `AppxManifest.xml` next to them (`crates/platform/src/store.rs`) and then:

- keep settings in `%LOCALAPPDATA%\Packages\SamtSoftware.Samtix_w4gvyrej5ggb0\LocalState`, which Windows deletes with the app;
- use the startup task from the manifest instead of the `Run` key;
- take the Explorer menu from the manifest: nothing is registered, the setting only hides or shows the entry, and there are no classic verbs (so none on drives);
- hide the update check and everything that restarts as administrator;
- open Settings when started by the user.

Logos come from `python packaging/store/make-assets.py`.

To try a build, with Developer Mode on: `Add-AppxPackage -Register target\store\layout\AppxManifest.xml`. Remove it with `Get-AppxPackage SamtSoftware.Samtix | Remove-AppxPackage`.

## How install and uninstall work

- The installer asks a running Samtix to exit (`samtix --quit`) before replacing files, so upgrades need no reboot.
- Never change the installer's `AppId` in `packaging/windows/samtix.iss`: upgrades and winget (`ProductCode`) depend on it.
- The uninstaller closes the settings and rename windows, then runs `samtix --uninstall`. That stops the runner and removes everything Samtix registered for the user: the "start with Windows" entry and the Explorer "Rename with Samtix" menu. It then offers to delete `%APPDATA%\Samt\Samtix`; silent uninstalls keep it.
- A new module that registers something in the system (a registry entry, a scheduled task, a shell extension) must also remove it in `samtix --uninstall` (`apps/runner/src/main.rs`, `uninstall()`).

## Not done yet

- **Code signing.** The executables and installer are unsigned, so SmartScreen warns on first run until the files build reputation. Signing (for example with Azure Trusted Signing) belongs in the release workflow before packaging.
- **Automatic updates.** Samtix only tells users that a new version exists. An in-app updater could download the new installer and run it with `/SILENT`.
- **ARM64 builds.**
