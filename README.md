<div align="center">

<img src="docs/images/logo.svg" width="96" height="96" alt="Samtix logo">

# Samtix

**Lightweight, bilingual power tools for Windows, written in Rust.**

Color Picker · Always on Top · Bulk Rename. Arabic and English, right-to-left done properly, and an always-on process that stays around 11 MB.

[![CI](https://github.com/samt-qa/Samtix/actions/workflows/ci.yml/badge.svg)](https://github.com/samt-qa/Samtix/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-8A1538.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/rust-2024%20edition-B8963E.svg)](https://www.rust-lang.org)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-informational.svg)](#roadmap)

[English](#why-samtix) · [العربية](#بالعربية)

<img src="docs/images/settings-always-on-top-en-dark.png" width="820" alt="Samtix settings window in English, dark theme, showing the Always on Top page">

</div>

---

## Why Samtix?

[Microsoft PowerToys](https://github.com/microsoft/PowerToys) is great, but it is big. It keeps several .NET processes in memory, and Arabic support stops at translation. Samtix takes the tools people use most and rebuilds them small and fast, with Arabic treated as a first-class language:

- **Tiny when idle.** The background process is native Rust with no WebView and no .NET: **11 MB** working set and **0% CPU** at idle. On the same machine the PowerToys runner uses 54 MB.
- **Zero cost when closed.** The settings window and the rename window start only when you open them and exit completely when you close them.
- **Disabled means gone.** A tool you turn off loads nothing and holds no shortcut.
- **Bilingual by design.** Arabic and English, with a mirrored RTL layout. Every visible string comes from [Fluent](https://projectfluent.org) files that the Rust code and the UI share.
- **Private.** No telemetry. Nothing leaves your computer unless you click “Check for updates”.
- **Built to travel.** All OS-specific code sits behind one platform layer, so Linux and macOS ports need no rewrite.

Measured numbers and the method are in [docs/benchmarks.md](docs/benchmarks.md).

## Tools

| Tool | What it does | Default shortcut | Status |
|---|---|---|---|
| **Color Picker** | Pick any pixel on screen, with a zoom loupe and multi-monitor/DPI support. Copies HEX, RGB, HSL, Oklch and more, plus your own templates. | `Win+Shift+C` | Phase 3 |
| **Always on Top** | Pin the active window above all others, with a colored frame (native DWM border on Windows 11). | `Win+Ctrl+T` | Phase 2 |
| **Bulk Rename** | Search & replace, regex, counters, dates, live preview and undo. Arabic-aware: remove diacritics, normalize hamza, convert ٠١٢ ↔ 012. | Explorer context menu | Phase 4 |

The foundation (runner, tray, hotkeys, settings, IPC, i18n) and the settings window are done. Progress is tracked in the [roadmap](docs/roadmap.md).

## Screenshots

<table>
  <tr>
    <td><img src="docs/images/settings-general-ar-light.png" alt="General page in Arabic, light theme"></td>
    <td><img src="docs/images/settings-color-picker-ar-dark.png" alt="Color Picker page in Arabic, dark theme, with a shortcut conflict shown in red"></td>
  </tr>
  <tr>
    <td align="center">General · Arabic · Light</td>
    <td align="center">Color Picker · Arabic · Dark (shortcut conflict in red)</td>
  </tr>
</table>

## Getting started

> Samtix is in active development and there is no installer yet (planned for Phase 5). For now, build it from source.

### Requirements

- Windows 10 or 11
- [Rust](https://rustup.rs) 1.89 or newer (stable, MSVC toolchain)
- [Node.js](https://nodejs.org) 22 or newer, for the settings UI
- Microsoft Edge WebView2 Runtime (built into Windows 11)

### Build and run

```powershell
git clone https://github.com/samt-qa/Samtix.git
cd Samtix
npm --prefix apps/settings ci
npm --prefix apps/settings run build   # the settings exe embeds this UI
cargo build --release
.\target\release\samtix.exe
```

A Samtix icon appears in the notification area. Right-click it for settings, quick on/off for each tool, the language and Exit.

### Command line

```text
samtix                      start, or open settings if Samtix is already running
samtix --autostart          start silently (used by "Start when I sign in")
samtix --open-settings ID   open settings at a page (general, color_picker, ...)
samtix --reload [ID]        re-read general.json, or <ID>.json, without a restart
samtix --quit               stop the running instance
```

### Settings and logs

| What | Where |
|---|---|
| Settings (one JSON file per tool) | `%APPDATA%\Samt\Samtix\` |
| Logs (daily, last 7 kept) | `%APPDATA%\Samt\Samtix\logs\` |
| Log level | `SAMTIX_LOG=debug` |

Editing a JSON file by hand works too. Run `samtix --reload` and the change applies immediately.

## Architecture

```mermaid
flowchart LR
    subgraph always["Always running (native Rust, ~11 MB)"]
        R["samtix<br/>tray · hotkeys · IPC server"] --> M["Modules<br/>Color Picker · Always on Top · Rename"]
        M --> P["samtix-platform<br/>Win32 today · Linux/macOS stubs"]
    end
    S["samtix-settings<br/>Tauri 2 + React<br/>(on demand)"] -- "named pipe IPC" --> R
    S -- "writes JSON" --> F[("%APPDATA%\Samt\Samtix")]
    R -- "reads JSON" --> F
```

```text
crates/core          OS-independent: Module trait, settings + migrations, Fluent i18n, IPC, hotkeys, brand
crates/platform      Platform traits + Windows implementation (Linux/macOS stubs)
crates/color-core    Color conversions and formats (pure, unit-tested)
crates/rename-core   Rename engine (pure, unit-tested)
crates/modules/*     Color Picker, Always on Top, Bulk Rename
apps/runner          The always-running `samtix` process
apps/settings        Settings window: Tauri 2 (src-tauri/) + React + TypeScript (src/)
locales/{ar,en}      Fluent translations shared by Rust and the UI
```

Some rules the code follows:
- `unsafe` code lives only in `crates/platform/src/windows`, and every block has a `// SAFETY:` comment.
- The core crates never depend on an OS crate. CI checks this.
- Production code never calls `unwrap()`.

## Roadmap

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, core, platform layer, runner, settings + IPC + i18n, CI | ✅ |
| 1 | Settings window: themes, Arabic/English, General page | ✅ |
| 2 | Always on Top | ⏳ next |
| 3 | Color Picker | — |
| 4 | Bulk Rename | — |
| 5 | Installer, portable zip, winget | — |

Linux (X11 first) and macOS come after the Windows release. The platform layer and the CI matrix already target both.

## Contributing

Contributions are welcome, from bug reports and translations to code. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Good places to begin:

- **Translations.** Strings live in [`locales/`](locales). Arabic and English must define the same keys, and a test checks it.
- **Ports.** Implement a trait from [`crates/platform`](crates/platform/src/lib.rs) for Linux or macOS.
- **Issues** labeled `good first issue`.

Please report security problems privately. See [SECURITY.md](SECURITY.md).

## License and credits

Samtix is released under the [MIT License](LICENSE). © 2026 [Samt Software Solutions](https://github.com/samt-qa).

Parts of the behavior are ported from [Microsoft PowerToys](https://github.com/microsoft/PowerToys), which is also MIT-licensed. [NOTICE](NOTICE) lists the source files and includes the PowerToys license. Samtix is an independent project, not affiliated with or endorsed by Microsoft.

---

<div dir="rtl" align="right">

## بالعربية

**سَمْتِكس** مجموعة أدوات خفيفة ومفتوحة المصدر لويندوز، مكتوبة بلغة Rust، ومستوحاة من Microsoft PowerToys، مع دعم كامل للعربية من اليمين لليسار.

### لماذا سَمْتِكس؟
- **خفيفة جدًا:** العملية الدائمة تستهلك نحو **11 ميجابايت** وهي خاملة، و**0%** من المعالج. للمقارنة، يستهلك PowerToys نحو 54 ميجابايت على نفس الجهاز.
- **لا تكلفة وهي مغلقة:** نافذة الإعدادات ونافذة إعادة التسمية تعملان عند فتحهما فقط، وتُغلقان نهائيًا عند إغلاقهما.
- **عربية أصيلة:** الواجهة كاملة بالعربية والإنجليزية، باتجاه صحيح من اليمين لليسار، وكل النصوص من ملفات ترجمة واحدة.
- **خصوصية:** لا تتبّع إطلاقًا. لا يخرج شيء من جهازك إلا عند البحث عن تحديثات بضغطة منك.

### الأدوات
| الأداة | الوصف | الاختصار |
|---|---|---|
| منتقي الألوان | التقط أي لون من الشاشة، مع عدسة تكبير ودعم لأكثر من شاشة، وانسخه بالتنسيق الذي تريده | `Win+Shift+C` |
| تثبيت النافذة فوق الكل | ثبّت النافذة النشطة فوق باقي النوافذ بإطار ملوّن | `Win+Ctrl+T` |
| إعادة التسمية بالجملة | بحث واستبدال وتعابير نمطية وعدّادات وتواريخ، مع إزالة التشكيل وتوحيد الهمزات وتحويل الأرقام | من قائمة الزر الأيمن |

### البناء من المصدر
تحتاج Rust بإصدار 1.89 أو أحدث، وNode.js بإصدار 22 أو أحدث، ثم نفّذ الأوامر المذكورة في قسم «Build and run» أعلاه.

الإعدادات محفوظة في `%APPDATA%\Samt\Samtix\`.

### المساهمة
نرحّب بكل مساهمة: بلاغات الأخطاء، وتحسين الترجمة، والشيفرة. ابدأ من [CONTRIBUTING.md](CONTRIBUTING.md).

**الرخصة:** MIT. © 2026 Samt Software Solutions.

</div>
