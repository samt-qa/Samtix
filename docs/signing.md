# Code signing (SignPath Foundation)

Samtix releases are meant to be signed through the
[SignPath Foundation](https://signpath.org/) program, which gives open-source
projects a free code-signing certificate. Signing matters for two things:

- **The Windows 11 File Explorer menu.** Windows only shows the "Samtix"
  submenu in its short right-click menu when it comes from a package
  (`samtix-shell.msix`) signed with a certificate the PC trusts. Unsigned
  packages are refused when they declare an application, which a menu handler
  must. Without signing, the submenu only works with Windows Developer Mode on;
  everyone else gets the classic entries under "Show more options".
- **SmartScreen.** A signed installer does not show the "unknown publisher"
  warning.

Until signing is set up, the release workflow skips every signing step and
publishes unsigned files, exactly as before.

## What gets signed

`.github/workflows/release.yml` sends two requests to SignPath:

| Artifact configuration | Files | Definition |
|---|---|---|
| `binaries` | `samtix.exe`, `samtix-settings.exe`, `samtix-rename.exe`, `samtix-utilities.exe`, `samtix_shell.dll`, `samtix-shell.msix` | `packaging/signpath/binaries.xml` |
| `installer` | `Samtix-<version>-x64-setup.exe` | `packaging/signpath/installer.xml` |

The signed binaries go into the installer and the portable zip; the signed
installer replaces the unsigned one, and `SHA256SUMS.txt` and the winget
manifests are recomputed (`scripts/package.ps1 -RefreshChecksums`).

## Setting it up (one time, by the maintainer)

1. **Apply** at <https://signpath.org/apply> for the GitHub repository
   `samt-qa/Samtix`. The program requires an OSI license (MIT: yes), releases
   built by CI from the public repository (yes: `release.yml`), and a
   "Code signing policy" section in the README naming the project's roles
   (authors, reviewers, approvers) and a privacy statement. Add that section
   when applying.
2. Once approved, in the SignPath web app:
   - Project slug: `samtix`.
   - Artifact configurations: `binaries` and `installer`, with the contents
     of the two XML files in `packaging/signpath/`.
   - Signing policy: `release-signing` (or another slug; then set the
     repository variable `SIGNPATH_POLICY`).
   - Trusted build system: GitHub.com, linked to the repository.
   - Create an API token for a CI user that may submit to that policy.
3. In GitHub, repository **Settings → Secrets and variables → Actions**:
   - Secret `SIGNPATH_API_TOKEN`: the API token.
   - Variable `SIGNPATH_ORGANIZATION_ID`: the organization id from SignPath.
   - Variable `SIGNPATH_PUBLISHER`: the **exact subject** of the signing
     certificate (for example `CN=SignPath Foundation, O=SignPath Foundation,
     L=Lewes, S=Delaware, C=US`; copy it from the certificate SignPath shows).
     The msix manifest's `Publisher` must equal it, or Windows rejects the
     signed package.
4. Push a version tag. The run log shows "Sign binaries (SignPath)"; approve
   the request in SignPath if the policy asks for manual approval.

## Checking a signed release

```powershell
Get-AuthenticodeSignature "$env:LOCALAPPDATA\Programs\Samtix\samtix.exe" | Format-List Status, SignerCertificate
Get-AppxPackage Samtix.ShellMenu | Format-List Name, Version, Publisher, SignatureKind
```

A Developer Mode registration shows `IsDevelopmentMode: True` and the
publisher `CN=Samtix`; the signed package shows the certificate's subject.
