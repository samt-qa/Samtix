# Adding a module (a new tool)

This guide shows how a tool is wired into Samtix, using the existing modules as the
reference. Read it next to the code: [Always on Top](../crates/modules/always-on-top/src/lib.rs)
is the simplest complete example (one hotkey, Win32 work in the platform layer), the
[Color Picker](../crates/modules/color-picker/src/lib.rs) adds a pure logic crate and a
settings-window editor page, and [Bulk Rename](../crates/modules/rename/src/lib.rs) is a
module with no hotkey that launches its own on-demand window.

Throughout the guide the new tool is called `my_tool` (crate `samtix-module-my-tool`).
Replace it with your tool's id.

> Open an issue before you start, so we can agree on the scope and on the memory
> budget of the always-running process (see [CONTRIBUTING.md](../CONTRIBUTING.md)).

## How the pieces fit

```text
crates/core/src/module.rs        the Module trait every tool implements
crates/modules/my-tool/          your module: settings parsing, policy, tests (no OS calls)
crates/platform/src/my_tool.rs   OS-facing API of your tool: types + per-OS re-exports
crates/platform/src/windows/     the Win32 implementation (the only place with `unsafe`)
apps/runner/src/app.rs           builtin_modules(): the runner owns and drives modules
apps/settings/src-tauri/src/backend.rs   builtin_modules(): the settings window lists them
apps/settings/src/               the React page for the tool's settings
locales/{ar,en}/*.ftl            every visible string, in both languages
```

The runner constructs every module at startup, but a module must cost nothing until
`enable` is called: no thread, window, hook, timer or hotkey while it is disabled. The
runner asks a module for its hotkeys only while it is enabled, registers them, and calls
`on_hotkey(action)` when one fires. Settings live in `<config dir>/my_tool.json`; the
runner merges them over `default_settings()` and calls `on_settings_changed` when the
settings window (or `samtix --reload my_tool`) reports a change.

## Checklist

### 1. The module crate

- [ ] Create `crates/modules/my-tool/Cargo.toml`, modelled on
      [`crates/modules/always-on-top/Cargo.toml`](../crates/modules/always-on-top/Cargo.toml):
      `version.workspace = true` (and the other workspace fields), dependencies from the
      workspace (`samtix-core`, `samtix-platform`, `serde_json`, `tracing`), and
      `[lints] workspace = true`.
- [ ] Add the crate to `members` and to `[workspace.dependencies]` in the root
      [`Cargo.toml`](../Cargo.toml).
- [ ] In `crates/modules/my-tool/src/lib.rs`, implement
      [`samtix_core::module::Module`](../crates/core/src/module.rs):

| Method | What to do |
|---|---|
| `id()` | A stable snake_case id. It is also the settings file name, the page id in the settings window and the Fluent key suffix (`module-my_tool`). Never change it after a release. |
| `default_settings()` | The full default JSON (without the `version` envelope). The settings window shows these as defaults and offers "reset". Use the key `hotkey` for the main shortcut so the shared shortcut recorder and conflict check work. |
| `enable(ctx, settings)` | Parse settings and get ready. Create nothing expensive yet if it can wait until the first activation (the Color Picker creates its overlay only when the hotkey fires). `ctx.config_dir` and `ctx.language` are available. |
| `disable()` | Release everything: windows, hooks, timers, pinned state. After this the module must hold no OS resource. |
| `on_settings_changed(settings)` | Re-parse and apply live. Return early if nothing changed. |
| `on_hotkey(action)` | Handle the `action` string you returned from `hotkeys()`. |
| `supported_on()` | The operating systems where the tool works, for example `&[Os::Windows]`. Others show it as "not supported on this system yet". |
| `hotkeys(settings)` | The shortcuts wanted for these settings (`HotkeyBinding { action, hotkey }`). Fall back to the default if the stored value does not parse. Tools without a hotkey (like Bulk Rename) leave the default empty list. |

- [ ] Parse settings into a typed `Config` that never fails: unknown values fall back to
      the defaults and numbers are clamped, so a hand-edited JSON file cannot break the
      module (see `Config::from_settings` in Always on Top).
- [ ] Keep policy here and OS calls out. The module decides *what* to do; the platform
      layer only does what it is told. If the logic is substantial and pure (formats,
      parsing, an engine), put it in its own crate like
      [`crates/color-core`](../crates/color-core) or [`crates/rename-core`](../crates/rename-core).
      Such a crate must not depend on any OS crate; if you add one, also add it to the
      `core-purity` job in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml).
- [ ] Return errors through `samtix_core::module::ModuleError`, log with `tracing`
      (`tracing::info!(module = ID, ...)`), and never call `unwrap()` (clippy denies it).
- [ ] Add unit tests in the same file (`#[cfg(test)] mod tests`): defaults round-trip,
      clamping and fallbacks, the hotkey default, and any policy that can be tested
      without the OS.

### 2. Platform code

- [ ] Add `crates/platform/src/my_tool.rs` with the plain types your module needs and the
      functions it calls, following [`pin.rs`](../crates/platform/src/pin.rs) or
      [`picker.rs`](../crates/platform/src/picker.rs):
      `#[cfg(windows)] pub use crate::windows::my_tool::{...};` and, for other systems,
      a `#[cfg(not(windows))] mod unsupported` with the same signatures returning
      `Err(PlatformError::Unsupported)` (or a harmless `None` / `0`).
      Declare it with `pub mod my_tool;` in [`crates/platform/src/lib.rs`](../crates/platform/src/lib.rs).
- [ ] Put the Win32 implementation in `crates/platform/src/windows/my_tool.rs` and add it
      to [`windows/mod.rs`](../crates/platform/src/windows/mod.rs). Add any new
      `windows` crate features to [`crates/platform/Cargo.toml`](../crates/platform/Cargo.toml).
- [ ] `unsafe` is allowed **only** under `crates/platform/src/windows`, and every
      `unsafe` block gets a `// SAFETY:` comment explaining why it is sound.
- [ ] Linux and macOS must still build: CI runs `cargo clippy` and `cargo test` on all
      three systems. If you need a broader trait (like `WindowOps` or `ScreenCapture` in
      `lib.rs`), add a stub to [`crates/platform/src/unsupported.rs`](../crates/platform/src/unsupported.rs).
- [ ] Create nothing while idle: no polling timers, and global hooks only while they are
      actually needed (Always on Top installs WinEvent hooks only while a window is
      pinned; the Color Picker's low-level hooks exist only while the picker is on screen).
- [ ] For behavior that needs a real desktop, add `#[ignore]` smoke tests (see
      `crates/platform/src/windows/always_on_top.rs` and `picker_live` in
      `crates/platform/src/windows/color_picker.rs`), and say in the
      PR how to run them.

### 3. Register the module

- [ ] Runner: add the dependency to [`apps/runner/Cargo.toml`](../apps/runner/Cargo.toml)
      and a `Box::new(samtix_module_my_tool::MyTool::new())` to `builtin_modules()` in
      [`apps/runner/src/app.rs`](../apps/runner/src/app.rs). The tray menu, hotkey
      registration, live reload and `--open-settings my_tool` then work with no
      further changes.
- [ ] Settings window: add the same dependency to
      [`apps/settings/src-tauri/Cargo.toml`](../apps/settings/src-tauri/Cargo.toml) and the
      module to `builtin_modules()` in
      [`apps/settings/src-tauri/src/backend.rs`](../apps/settings/src-tauri/src/backend.rs).
      Keep the same order as the runner (the array length there is fixed, so update it).
- [ ] If the tool has its own window (like `apps/rename-ui`), add it as a new app under
      `apps/`, add it to the workspace, and make sure the release packaging
      ([`scripts/package.ps1`](../scripts/package.ps1), [`packaging/`](../packaging))
      ships the new exe.

### 4. The settings page

All in [`apps/settings/src`](../apps/settings/src):

- [ ] [`api.ts`](../apps/settings/src/api.ts): add `"my_tool"` to `ModuleId`, and the
      same defaults as `default_settings()` to `defaults` in `mockBridge()`, so the
      browser mock (`npm run dev`) shows the page.
- [ ] [`pages/ToolPages.tsx`](../apps/settings/src/pages/ToolPages.tsx): add
      `MyToolPage`, built from `<ModulePage id="my_tool">` (hero, enable switch, greyed
      out while off). Add `<ActivationGroup ctx={ctx} />` if the tool has a hotkey, then
      your groups using the controls in
      [`components/Controls.tsx`](../apps/settings/src/components/Controls.tsx)
      (`Group`, `Row`, `SwitchRow`, `Select`, `Slider`, `Segmented`, `NumberInput`).
      Setting keys must match `default_settings()` exactly. Every change goes through
      `ctx.update({...})`, which saves the JSON and notifies the runner.
- [ ] [`App.tsx`](../apps/settings/src/App.tsx): add `"my_tool"` to `PAGES` and render
      `{page === "my_tool" && <MyToolPage />}`. The sidebar entry and its on/off switch
      come from the module list automatically.
- [ ] [`components/Icons.tsx`](../apps/settings/src/components/Icons.tsx): add an icon
      (24×24 stroke SVG like the others) and a case in `ModuleIcon`.
- [ ] [`components/Illustrations.tsx`](../apps/settings/src/components/Illustrations.tsx):
      add a small illustration for the page hero and a case in `Illustration`. Use the
      CSS variables (`var(--primary)`, `var(--accent)`, …) so it follows the theme.
- [ ] RTL: use logical CSS properties only (`margin-inline-start`, `inset-inline-end`,
      …), never `left`/`right`. Wrap shortcuts, paths and numbers in `dir="ltr"` or
      `<bdi>`.
- [ ] Check the page in the browser mock in both languages and both themes:
      `npm --prefix apps/settings run dev`, then open
      `http://localhost:5173/?page=my_tool&lang=ar&theme=dark` (and `lang=en`,
      `theme=light`). Check the minimum window width (780 px) in Arabic.

### 5. Strings

- [ ] [`locales/en/common.ftl`](../locales/en/common.ftl) and
      [`locales/ar/common.ftl`](../locales/ar/common.ftl): `module-my_tool` (the name,
      used by the tray, the sidebar and the page title) and `module-my_tool-desc`.
- [ ] `locales/{en,ar}/settings.ftl`: the page strings, with a short prefix of your own
      (the existing pages use `cp-`, `aot-` and `rn-`).
- [ ] `locales/{en,ar}/runner.ftl`: anything the runner itself shows (notifications,
      menu entries).
- [ ] Both languages must define exactly the same ids:
      `cargo test -p samtix-core` runs `all_locales_parse_and_have_same_keys`. Never
      hard-code a visible string in Rust or TypeScript.
- [ ] The product name is always written **Samtix** in Latin letters, in Arabic text too.

### 6. Ported code and credits

- [ ] If you port behavior from [PowerToys](https://github.com/microsoft/PowerToys), start
      each file with a header comment naming the PowerToys source files it comes from,
      like the top of `crates/modules/always-on-top/src/lib.rs`. Re-implement the logic
      in idiomatic Rust; do not translate line by line.
- [ ] Add the mapping (`src/modules/<powertoy>/ -> crates/modules/my-tool, ...`) to
      [NOTICE](../NOTICE).

### 7. Performance

- [ ] Measure the idle runner with the tool enabled and disabled, using the method in
      [docs/benchmarks.md](benchmarks.md) (release build, wait 3 s, sample 10 s with
      `Get-Process`): working set, private bytes, CPU time, threads, and the size of
      `samtix.exe`. Disabled must be indistinguishable from not having the module.
- [ ] If the tool has a latency target (the Color Picker's is under 100 ms to the first
      frame), add a test or log line that measures it.
- [ ] Add a section for your tool to [docs/benchmarks.md](benchmarks.md) with the numbers,
      and a comparison with the PowerToys equivalent if you can.

### 8. Before the pull request

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/settings run build
```

- [ ] Add the tool to the tools table in [README.md](../README.md) (English and Arabic)
      and an entry under `[Unreleased]` in [CHANGELOG.md](../CHANGELOG.md).
- [ ] Attach screenshots of the page in Arabic and English.
- [ ] In the PR description, list what you verified by hand on a real desktop and what
      you could not verify (for example mixed-DPI monitors or elevated windows).
