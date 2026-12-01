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

## Phase 2 — Always on Top (2026-12-01)

Release runner with only Always on Top enabled, same method as Phase 0. The pin was done
through the real hotkey (synthesized key presses) on a Notepad window. Rust 1.100.1.

| Metric | Samtix runner | Notes |
|---|---|---|
| Binary size (`samtix.exe`, release) | 776 KB | +98 KB over Phase 0 (DWM, WinEvent hooks, frame window, sounds) |
| Working set, idle, nothing pinned | **11.4 MB** | < 15 MB target still met |
| Private bytes, idle | **1.7 MB** | |
| CPU time over 10 s idle | **0 ms** | |
| Working set with one window pinned (4 px frame) | **11.4 MB** | the frame is one GDI window shaped with a region, no bitmap |
| CPU time over 5 s with a pinned window, idle | **0 ms** | no timer; the frame moves only on WinEvents |
| WinEvent hooks, nothing pinned | **0** | from the runner log (`hooks=`) |
| WinEvent hooks, one window pinned | 3 | 1 global (foreground) + 2 scoped to the pinned window's process |
| Threads | 5 | unchanged |

### Comparison with PowerToys Always on Top (0.102.3, same machine)

| Process | Working set | Private bytes |
|---|---|---|
| `PowerToys.AlwaysOnTop` (separate resident process, idle) | 31.1 MB | 18.0 MB |
| Samtix (inside the runner) | no measurable change | no measurable change |

PowerToys keeps a separate process with global hooks for 7 events all the time, plus a
Direct2D frame window and a 100 ms refresh timer per pinned window. Samtix installs no hook
until something is pinned, uses the native DWM border for thin frames on Windows 11, and
otherwise draws one click-through layered window per pinned window.

## Phase 3 — Color Picker (2026-12-01)

| Metric | Result | Target |
|---|---|---|
| Activation → first frame on screen (release, cold: window, hooks, capture, first render) | **12–26 ms** (5 runs: 16.4, 26.0, 25.2, 13.9, 12.2) | < 100 ms ✅ |
| Same, debug build | 21.7 ms | — |
| Work while inactive | **none**: no window, no hooks, no timer exist between activations | 0 ✅ |
| Capture per frame | `BitBlt` of the pixel under the cursor (loupe hidden, the default) or of the loupe area (25×25 px at the first wheel zoom, 7×7 at the deepest, at 100 % scale), never the whole screen | small region ✅ |
| Refresh while active | `SetTimer` at the monitor's refresh rate (clamped 30–240 Hz); mouse moves coalesce into one pending frame | ≤ display rate ✅ |
| Runner binary (`samtix.exe`, release) | 795 KB (was 678 KB; +117 KB for color-core, overlay, history) | — |
| Editor | a page of the settings window: costs nothing when closed (Phase 1 numbers apply while open) | — |

Method: `cargo test --release -p samtix-platform picker_live -- --ignored --nocapture`
starts a real picker session on the desktop and times `start()` until the first
`UpdateLayeredWindow`. The runner logs the same number (`latency_us`, "color picker
visible") on every activation. The test also checks that the overlay is excluded from
its own capture (`WDA_EXCLUDEFROMCAPTURE`).

PowerToys keeps `PowerToys.ColorPickerUI` resident (127.5 MB working set in the Phase 0
comparison). Samtix has no extra process: the picker lives in the runner and exists only
while it is on screen.
