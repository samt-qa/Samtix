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
| Working set with one window pinned (4 px frame) | **11.4 MB** | measured with the first GDI frame; the anti-aliased ring (four strips) keeps only the ring's pixels, e.g. about 160 KB for an 880×590 window at 150 % |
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

## Screenshot (2026-12-01)

| Metric | Result | Notes |
|---|---|---|
| Runner binary (`samtix.exe`, release) | 1,046 KB (was 859 KB without the module: **+187 KB**) | measured by building the runner with and without the module |
| … of which PNG + JPEG encoders | ≈ 108 KB | `png` 0.18 (with its deflate backend) and `jpeg-encoder` 0.7, pure Rust; measured by stubbing out `encode()` |
| Working set, idle, module disabled → enabled | 7.55 MB → 7.67 MB (+0.1 MB, noise) | see method below |
| Private bytes, idle, disabled → enabled | 1.46 MB → 1.43 MB (no change) | |
| CPU time over 10 s idle, enabled | **0 ms** | |
| Threads / handles added when enabled | **0 / 0** | |
| Windows, hooks, timers while idle | **none** | the overlay, the toast, the format dialog and the clipboard owner window are created on demand and destroyed afterwards |

Method: the runner could not be started for this measurement (another Samtix instance was
running in the session, and Samtix is single-instance), so the module was measured on its
own in a release test process: `idle_footprint` in `crates/modules/screenshot/src/lib.rs`
waits 20 s disabled, enables the module with the default settings and waits 20 s more.
`Get-Process` sampled it for 10 s in each phase, after 3 s of settling (same tooling as
Phase 0). The hotkeys themselves are kernel-side `RegisterHotKey` entries and cost no
process memory.

```powershell
cargo test --release -p samtix-module-screenshot -- --ignored --exact tests::idle_footprint --nocapture
```

While capturing, memory follows the screen size: the region overlay keeps the frozen
screen plus a dimmed copy (2 × 4 bytes per physical pixel: 2 × 14.7 MB for one 2560×1440
monitor), freed as soon as the selection ends. A capture stays in memory only while
Samtix owns the clipboard (one 4-byte-per-pixel copy); pasted files are encoded on
request. Overlay latency is logged on every activation ("screenshot overlay visible");
it was not measured here because the workstation was locked during this session.



## Clipboard (2026-12-01)

Release build, Rust 1.100.1. The runner itself could not be started for this
measurement (another Samtix runner was running and the single-instance lock allows one
per session), so a runner-like harness was measured instead: the same platform event
loop and tray icon, with the Clipboard tool off or enabled with its default settings
(history on and watching the clipboard, paste stack ready, sync off). Same sampling
method as above (3 s wait, 10 s of `Get-Process`), two runs each:

```powershell
cargo build --release -p samtix-module-clipboard --example idle_cost
target\release\examples\idle_cost.exe off   # or: on
```

| Metric | Tool off | Tool on (defaults) | Notes |
|---|---|---|---|
| Working set, idle | 10.3 MB | **10.4 MB** | listener window + two hotkeys |
| Private bytes, idle | 1.7 MB | **1.7 MB** | empty history |
| CPU time over 10 s idle | 0 ms | **0 ms** | no timer, no polling, no hook |
| Threads | 4 | 4 | sync off: no network thread |

| Popup | Result | Target |
|---|---|---|
| Hotkey → popup painted, 200 history items, Arabic UI (`idle_cost popup`, 5 runs) | **7.7–18.9 ms** (18.9, 9.6, 7.7, 8.2, 10.2) | < 150 ms ✅ |
| `show_popup` alone, 30 rows (`popup_live`, LTR / RTL) | 14.8 ms / 7.2 ms | — |

| Runner binary (`samtix.exe`, release) | Size |
|---|---|
| Before the Clipboard tool | 857 KB |
| With it | 1,315 KB (+458 KB: Noise/X25519/ChaCha20/BLAKE2s, SPAKE2, PNG codec, popup) |

Why a native popup: the popup is a plain Win32/GDI window created on the hotkey and
destroyed on close, inside the runner. It needs no second process and no copy of the
history outside the runner, and costs nothing while closed. A WebView2 popup would
either stay resident (the settings window costs about 270 MB private with its WebView2
children, Phase 1) or start a WebView on every press, which takes hundreds of ms.

Memory while in use is bounded: the history is capped at the item limit and 64 MB
in total (images kept as PNG plus a 48 px thumbnail; text over 4 MB is not recorded).
With sync on, three more threads wait in the OS (UDP discovery, TCP accept, send queue)
and use no CPU while idle. Sync was not measured live here, because listening on the
network would raise the Windows Firewall prompt on the test machine.

Clipboard capture itself (reading formats, privacy checks, paste) could not be timed on
this machine: in the sandbox the tests ran in, `OpenClipboard` fails with
`ERROR_ACCESS_DENIED` for every process. The capture and paste-stack paths are covered
by the `#[ignore]` live tests below, which need a normal desktop session:

```powershell
cargo test -p samtix-platform clip_formats_live -- --ignored
cargo test -p samtix-module-clipboard live_ -- --ignored --test-threads=1
```

They put their own test text on the clipboard and restore the previous text afterwards
(other formats of what was there are lost).

## Utilities: Undo Close Window, Disk space map, Port Inspector, Timers (2026-12-01)

Idle memory of the real Windows event loop with the four new modules on or off. The
older tools were off in both runs, settings came from a temporary folder, and samples
were taken 3 s and 13 s after start. Another Samtix runner was already running on the
test machine (single-instance lock), so this was measured with the opt-in test that
drives the same `App` and `NativePlatform` as `samtix.exe`, inside the release test
binary:

```powershell
$env:SAMTIX_BENCH = 'on'   # or 'off'
cargo test -p samtix --release default_idle_memory -- --ignored --nocapture
```

| Release, idle (two runs each) | Four modules off | Four modules on |
|---|---|---|
| Working set | 11.1 MB | 12.4–12.5 MB |
| Private bytes | 2.1 MB | 2.3–2.4 MB |
| CPU over 10 s idle | 0 ms | 0–15 ms |
| Threads | 6 | 6 |

The difference comes from Undo Close Window, the only one of the four that works inside
the runner: out-of-context WinEvent hooks (window destroyed/hidden, foreground,
move/size end, minimize end) and a small in-memory list. The few milliseconds of CPU are
those hooks running while other windows on the machine changed. Disk space map, Port
Inspector and Timers only register a hotkey (and optionally a tray entry) in the runner.
Their windows live in `samtix-utilities.exe` (release: 4.2 MB), which runs only while one
of them is open: about 26–28 MB working set for the exe plus one WebView2 process tree,
and **0** once the last window is closed.

## All 14 tools on, plus the native performance bar (2026-12-02)

Release build, every tool enabled with default settings, runner (`samtix.exe`) measured
with `Get-Process` after about 25 minutes of normal desktop use.

| Metric | Value | Notes |
|---|---|---|
| Working set, idle | **16.7 MB** | up from 11 MB in Phase 0: 14 tools instead of 5 |
| Private bytes, idle | **3.5 MB** | |
| CPU over 60 s | 0.05 s (about 0.08 % of one core) | user active on the desktop; 0.000 s over 20 s when untouched |
| Threads | 4 | |
| Binary size (`samtix.exe`, release) | 1.9 MB | |

Performance bar (System Info), now a native layered window inside the runner instead of
a WebView2 window:

| | WebView2 bar (before) | Native bar |
|---|---|---|
| Private memory | about 184 MB (exe + WebView2 processes) | about 7 MB more in the runner while shown, nothing while hidden |
| CPU, 1 s refresh | about 1.2 % of one core | about 0.2–0.36 % of one core |
