# Benchmarks

Measured at the end of each phase. Method: release build, start the process,
wait 3 s, then sample over 10 s of idle with `Get-Process` (Windows PowerShell).

Test machine: Windows 11 Pro (build 26300), Rust 1.95.0.

## Phase 0 — runner (2026-12-01)

| Metric | Samtix runner | Target |
|---|---|---|
| Binary size (`samtix.exe`, release) | 678 KB | — |
| Working set, idle | **11.0 MB** | < 15 MB ✅ |
| Private bytes, idle | **1.7 MB** | — |
| CPU time over 10 s idle | **0 ms** | 0 % ✅ |
| Threads | 5 (main/UI, IPC, plus OS-owned) | — |

Live reload: editing `color_picker.json` and sending `samtix --reload color_picker`
re-registered the hotkey (`Win+Shift+C` → `Ctrl+Alt+F9`) in the running process, in under
1 ms, with no restart (see the runner log).

### Comparison with PowerToys 0.100.2 (same machine, same moment)

| Process | Working set | Private bytes |
|---|---|---|
| `PowerToys` (runner) | 53.9 MB | 84.6 MB |
| `PowerToys.ColorPickerUI` (idle, resident) | 127.5 MB | 113.7 MB |
| `PowerToys.AlwaysOnTop` | 4.2 MB | 19.1 MB |

The PowerToys numbers are for a real install with more modules enabled, so treat this
as an order-of-magnitude comparison. The like-for-like comparison is runner vs. runner:
11.0 MB vs. 53.9 MB working set. In Samtix, the Color Picker and Always on Top run inside
the runner, so there is no separate resident process like `ColorPickerUI`.

## Phase 1 — settings window (2026-12-01)

| Metric | Samtix settings | Notes |
|---|---|---|
| Binary size (`samtix-settings.exe`, release) | 3.9 MB | UI, fonts (Arabic and Latin subsets only, about 180 KB) and icons embedded |
| Frontend bundle | 294 KB JS (91 KB gzip), 12 KB CSS | React 19 + Fluent |
| Memory while open (whole process tree) | 27 MB exe + WebView2 children: 270 MB private, 349 MB working set (shared pages counted once per process) | measured 4 s after opening |
| Memory while closed | **0** | the process and all WebView2 children exit when the window closes (verified) |
| Second launch | focuses the open window and switches page | `tauri-plugin-single-instance` |

The runner was unchanged at idle (Phase 0 numbers still apply). The settings window is
the one place where Samtix uses a WebView, and it costs nothing when closed. PowerToys
Settings (WinUI 3) also runs only while open. It was not opened for a measurement here.

## Phase 4 — Bulk Rename (2026-12-01)

Acceptance: rename 10,000 files in under 2 seconds, and undo restores them exactly.
Test: `crates/modules/rename/tests/bench_10k.rs` (opt-in, it creates 10,000 files):

```powershell
cargo test -p samtix-module-rename --release --test bench_10k -- --ignored --nocapture
```

It creates `IMG_00000.jpg` … `IMG_09999.jpg`, lists the folder, previews
`IMG_(\d+)` → `photo_$YYYY$MM$DD_${start=1,padding=5}_$1` (regex, counter, date
variables from each file's modified time), renames, writes the undo journal, undoes,
and checks that the folder listing and file contents match the original exactly.
The 2 s budget is checked on preview + rename + journal.

| Step (10,000 files, release) | Data drive (D:, NTFS) | `%TEMP%` on C: (NTFS) |
|---|---|---|
| List folder + file times | 147 ms | 220–250 ms |
| Preview (engine, conflict checks) | 33 ms | 29–33 ms |
| Rename | **0.98–1.01 s** | **1.75–2.54 s** |
| Write undo journal | 22–27 ms | 11–17 ms |
| Undo | 0.97–0.99 s | 1.76–3.27 s |
| Undo restores names and contents exactly | ✅ | ✅ |

Notes:
- Renaming is one `MoveFileExW` call per item (no replace, no extra existence check;
  chains and swaps fall back to a temporary name). The cost is the file system itself:
  plain `std::fs::rename` in a loop measured the same on this machine (≈150 µs per file
  on C:), and 4–16 threads in the same folder did not help (the folder is locked per
  rename).
- The C: numbers vary a lot because two other builds were running on the machine at
  the same time, and `%TEMP%` sits under the user profile, which the antivirus watches
  closely. One run of three on C: took 2.54 s (over budget); on D: every run passed with
  half the budget left. Re-measure on an idle machine before the release.
- The engine alone (`samtix-rename-core`, no disk) is covered by
  `preview_10k_items_is_fast` in its unit tests; most of the 30 ms preview above is the
  existence checks against the folder listing.
- PowerToys PowerRename renames through `IFileOperation`, which is much heavier per
  item. It was not measured side by side here.

The rename window (`samtix-rename.exe`, Tauri) shares the settings app's frontend
bundle (second Vite entry, `rename.html`: 22 KB JS, 5 KB CSS on top of the shared
chunk). Like the settings window it runs only while open. Five launches in a row (one
per selected file, as Explorer may do) ended with **one** process and one window
(debug build: 42 MB working set for the exe, plus WebView2 children).

