## What and why

<!-- What does this change, and why? Link the issue: Fixes #... -->

## How it was tested

<!-- Commands run, manual checks. For UI changes add screenshots in Arabic and English. -->

## Checklist

- [ ] `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test --workspace` pass
- [ ] `npm --prefix apps/settings run build` passes (if the UI changed)
- [ ] New user-visible text is in `locales/ar` **and** `locales/en`
- [ ] No `unsafe` outside `crates/platform/src/windows` (each block has `// SAFETY:`)
- [ ] Commit messages follow Conventional Commits
