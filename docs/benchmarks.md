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
