# Contributing to Samtix

Thanks for helping. Bug reports, translations, docs and code are all welcome.

## Before you start

- For anything bigger than a small fix, open an issue first so we can agree on the approach.
- Be kind. See the [Code of Conduct](CODE_OF_CONDUCT.md).

## Setting up

You need Windows 10/11, Rust 1.89+ (MSVC) and Node.js 22+.

```powershell
npm --prefix apps/settings ci
npm --prefix apps/settings run build
cargo build
cargo test --workspace
```

To work on the settings UI without building the app, run `npm --prefix apps/settings run dev` and open <http://localhost:5173>. In a normal browser the UI talks to an in-memory mock (`apps/settings/src/api.ts`). Add `?lang=en&theme=dark&page=color_picker` to preset the view.

## Adding a new tool

A new tool is a module crate plus a settings page, strings in both languages and a few registrations. [docs/adding-a-module.md](docs/adding-a-module.md) has the step-by-step checklist with file paths.

## Checks your PR must pass

CI runs these on Windows, Linux and macOS:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/settings run build   # TypeScript type check + build
```

## Code rules

- **`unsafe` only in `crates/platform/src/windows`**, and every block has a `// SAFETY:` comment explaining why it is sound.
- **Core crates stay pure.** `crates/core`, `crates/color-core`, `crates/rename-core` and `crates/text-core` must not depend on any OS crate. CI enforces this.
- **Errors:** use `thiserror` in libraries and `anyhow` in apps. Never call `unwrap()` in production code (clippy denies it).
- **Pure logic gets unit tests.** This applies to anything in the core crates and anything a module can test without the OS.
- **Ported behavior:** if you port logic from PowerToys, add a header comment naming the source files and update [NOTICE](NOTICE) if needed.
- **Performance is a feature.** If a change affects memory or CPU of the always-running `samtix` process, include before/after numbers. [docs/benchmarks.md](docs/benchmarks.md) explains the method.

## Translations

All user-visible text lives in `locales/<lang>/*.ftl` ([Fluent](https://projectfluent.org/fluent/guide/)). Never hard-code a string in Rust or TypeScript.

- Every language must define the same message ids. `cargo test -p samtix-core` checks this.
- In the UI, use logical CSS properties (`margin-inline-start`, `inset-inline-end`, …) and never `left`/`right`, so RTL keeps working.
- To add a language, copy `locales/en/` and translate it, then add the code to `SUPPORTED` in `crates/core/src/i18n.rs` and to `LANGS` in `apps/settings/src/i18n.ts`.

## Commits and pull requests

- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): `feat(color-picker): add Oklch`, `fix(runner): …`, `docs: …`.
- Keep each PR focused on one change. Describe what changed, why, and how you tested it. Add screenshots for UI changes, in both Arabic and English.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
