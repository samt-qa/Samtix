<div align="center">

<img src="docs/images/logo.svg" width="96" height="96" alt="Samtix logo">

# Samtix

**Lightweight, bilingual power tools for Windows, written in Rust.**

Clipboard · Color Picker · Always on Top · Bulk Rename · Text Tools · Snippets, and more: 14 tools in all. Arabic and English, right-to-left done properly, and an always-on process that stays around 17 MB.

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

- **Tiny when idle.** The background process is native Rust with no WebView and no .NET: about **17 MB** working set (3.5 MB private memory) with all 14 tools on, and **0% CPU** at idle. On the same machine the PowerToys runner uses 54 MB.
- **Zero cost when closed.** The settings window and the rename window start only when you open them and exit completely when you close them. The color picker overlay exists only while it is on screen.
- **Disabled means gone.** A tool you turn off loads nothing and holds no shortcut.
- **Bilingual by design.** Arabic and English, with a mirrored RTL layout. Every visible string comes from [Fluent](https://projectfluent.org) files that the Rust code and the UI share.
- **Private.** No telemetry. Nothing leaves your computer unless you click “Check for updates” or turn on clipboard sync between your own PCs. See the [privacy policy](PRIVACY.md).
- **Built to travel.** All OS-specific code sits behind one platform layer, so Linux and macOS ports need no rewrite.

Measured numbers and the method are in [docs/benchmarks.md](docs/benchmarks.md).

## Tools

| Tool | What it does | Default shortcut |
|---|---|---|
| **Color Picker** | Pick any pixel on screen with a zoom loupe. The badge shows the value and the nearest color name (Arabic or English). Copies HEX, RGB, HSL, HSV, CMYK, CIELAB, Oklab, Oklch and 9 more formats, plus your own templates. An editor keeps your history (pin, delete), shows every format with a copy button, lighter and darker shades, and RGB/HSL sliders. Opens in 12–26 ms. | `Win+Shift+C` |
| **Always on Top** | Pin the active window above all others, with a colored frame that follows it (the native DWM border on Windows 11 for thin frames). Theme, Windows accent or custom color; thickness, opacity, rounded corners, sound, excluded apps, and off during Game Mode. No hook is installed until something is pinned. | `Win+Ctrl+T` |
| **Bulk Rename** | Search & replace (text or regex with groups), counters, date variables in English or Arabic, case changes, files/folders/subfolders. Live preview with a checkbox per item, conflicts shown in red with the reason, and Undo. Arabic-aware: remove tashkeel and tatweel, normalize hamza, taa marbuta and alef maqsura, convert ٠١٢ ↔ 012. Renames 10,000 files in about 1 s on an NTFS data drive. | “Rename with Samtix” in the Explorer context menu |
| **Text Tools** | Fix text typed with the wrong keyboard layout (`dukd` → `يعني`, works between any two installed layouts; with nothing selected it fixes the current line). A text actions menu on the selection: Arabic cleanup (tashkeel, tatweel, letter normalizing, ٠١٢ ↔ 012, Arabic to Latin letters), letter case, line tools (sort, remove duplicates, reverse, join, unwrap paragraphs, counts) and developer helpers (Base64, URL, JSON, quotes; off by default). Every action has its own switch; your clipboard is put back afterwards. | `Win+Shift+K` (fix layout), `Win+Shift+E` (menu) |
| **Snippets** | Save texts you type often and insert them anywhere, from a small picker menu or with each snippet's own shortcut. `{date}` and `{time}` are filled in; short texts are typed, longer ones pasted with your clipboard restored. | `Win+Shift+Q` (picker) |
| **Screenshot** | Capture a region (the screen freezes under a dimmed overlay on every monitor, with the size in pixels and an optional magnifier), the full screen (monitor under the cursor or all monitors) or the active window. Then, each step with its own switch: save to the Desktop, Pictures\Screenshots or any folder as PNG or JPEG with a date-and-time name, copy to the clipboard, a shutter sound and a notification with “Open folder”. Paste the capture in any app, or in a File Explorer folder or on the desktop to get a real image file (PNG or JPEG, asked or fixed). Optional Print Screen key. Nothing runs between captures. | `Win+Ctrl+Shift+S` region · `Win+Ctrl+Shift+F` full screen · `Win+Ctrl+Shift+W` window |
| **Clipboard** | Searchable history of text, formatted text, images and copied files, in a native popup near the caret that opens in under 20 ms; type to filter (Arabic-aware), Enter pastes into the app you were in, Shift+Enter pastes plain text, pin or remove items. Skips anything an app marks private (password managers) and apps you exclude; history stays in memory unless you turn on encrypted saving. Paste stack: copy several things, then paste them one by one with Ctrl+V. Optional sync between your own PCs on the local network, paired with a 6-digit code and encrypted end to end (off by default, see [clipboard-sync.md](docs/clipboard-sync.md)). | `Win+Alt+V` (history) · `Win+Alt+C` (paste stack) |
| **Undo Close Window** | Reopen the window you just closed: Explorer folders and apps come back at their old position. A second shortcut shows the last 10 closed windows (configurable) to pick from. Choose whether Explorer and apps are included and exclude apps. Elevated apps are reopened only after you confirm; system and Store (UWP) windows are skipped. The list lives in memory only. | `Win+Ctrl+Shift+Z` (list: `Win+Ctrl+Shift+H`) |
| **Disk space map** | Scan a drive or folder in parallel with live progress and cancel, then see what takes the space in a treemap or sunburst, with sortable lists of the largest folders, files and file types. Drill down and back up, show in Explorer, or move to the Recycle Bin after confirming. “Analyze space with Samtix” in the Explorer context menu (optional). | `Win+Ctrl+Shift+E` |
| **Port Inspector** | Who is using this port? Every TCP and UDP socket, IPv4 and IPv6, with process name, PID, path, addresses and state. Search by port, auto-refresh, and end a process after confirming (with a warning for system processes). Without admin rights it says what it cannot see and offers to restart as administrator; it never elevates on its own. | `Win+Ctrl+Shift+P` |
| **Timers & Pomodoro** | A small always-on-top window you can drag anywhere: countdown presets or any duration (`25`, `1:30`, `1h30m`, `٤٥`), stopwatch, and a configurable Pomodoro cycle. Sound and a Windows notification at the end. Compact mode with optional click-through, remembers its position, Arabic-Indic or Latin digits. | `Win+Ctrl+Shift+K` |
| **Recipes** | Chain Samtix tools into one shortcut, as simple blocks rather than code: start from the selected text, the clipboard, a picked color or a screenshot; change it (any text tool, keyboard layout fix, find & replace, a template, a color format); then paste, type, copy, save or copy the image, or notify. Every recipe has its own switch and shortcut, and steps that do not fit together are flagged in settings. | per recipe |
| **Drop Shelf** | Shake the mouse while dragging files and a small always-on-top shelf appears next to the cursor; drop the files on it, go to another folder or app, then drag them out one by one or all together. Also takes text, links and images dragged from browsers or apps. Files stay where they are: the shelf only remembers them (copying them into the shelf folder is optional), and dragging out always copies, so your originals are never moved or deleted. Shelf folder, automatic clean-up of its own files, tray entry and shake sensitivity are configurable. | `Win+Shift+D` or shake while dragging |
| **System Info** | A CPU-Z–style window with the device's details: processor, memory modules, motherboard and firmware (TPM, Secure Boot), graphics and monitors, disks with their health, and network. Serial numbers and MAC addresses stay hidden until you show them; one button copies a text report. Plus a small always-on-top performance bar (CPU, memory, network, GPU, optional disk activity and graphics and disk temperature) that you can drag anywhere; it is drawn natively, so it costs a few MB. Each part has its own switch, shortcut and tray entry. | `Win+Ctrl+Shift+I` (window) · `Win+Ctrl+Shift+M` (bar) |

The settings window also has: start when you sign in, run as administrator, shortcut conflict detection (against other Samtix tools and other programs), settings backup and restore, and an update check. Progress is tracked in the [roadmap](docs/roadmap.md).

## Screenshots

<table>
  <tr>
    <td><img src="docs/images/settings-general-ar-light.png" alt="General page in Arabic, light theme"></td>
    <td><img src="docs/images/color-editor-ar-dark.png" alt="Color editor in Arabic, dark theme, with color history, nearest color name and shades"></td>
  </tr>
  <tr>
    <td align="center">General · Arabic · Light</td>
    <td align="center">Color editor · Arabic · Dark</td>
  </tr>
  <tr>
    <td><img src="docs/images/settings-color-picker-en-light.png" alt="Color Picker settings in English, light theme, with a shortcut conflict shown in red"></td>
    <td><img src="docs/images/rename-en-light.png" alt="Bulk Rename window in English, light theme, previewing Arabic file names with one conflict"></td>
  </tr>
  <tr>
    <td align="center">Color Picker · English · Light (shortcut conflict in red)</td>
    <td align="center">Bulk Rename · Arabic file names, one conflict</td>
  </tr>
</table>

## Getting started

### Install

Samtix runs on Windows 10 and 11 (x64). Pick one of these:

| Method | How |
|---|---|
| **winget** | `winget install Samt.Samtix` (available once the package is accepted into [winget-pkgs](https://github.com/microsoft/winget-pkgs)) |
| **Installer** | Download `Samtix-<version>-x64-setup.exe` from [GitHub Releases](https://github.com/samt-qa/Samtix/releases) and run it. It installs for your user only, so no administrator rights are needed. |
| **Portable** | Download `Samtix-<version>-x64-portable.zip` from [GitHub Releases](https://github.com/samt-qa/Samtix/releases), extract it anywhere (a USB stick works) and run `samtix.exe`. Settings are stored in a `data` folder next to the exe, and nothing is written to `%APPDATA%`. |

The settings and rename windows use the Microsoft Edge WebView2 Runtime, which is built into Windows 11.

After starting, a Samtix icon appears in the notification area. Right-click it for settings, quick on/off for each tool, the language and Exit.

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
| Settings (one JSON file per tool) | `%APPDATA%\Samt\Samtix\` (portable: `data\` next to `samtix.exe`) |
| Logs (daily, last 7 kept) | `logs\` inside the settings folder |
| Log level | `SAMTIX_LOG=debug` |

Editing a JSON file by hand works too. Run `samtix --reload` and the change applies immediately.

### Building from source

Requirements:

- Windows 10 or 11
- [Rust](https://rustup.rs) 1.89 or newer (stable, MSVC toolchain)
- [Node.js](https://nodejs.org) 22 or newer, for the settings and rename UI
- Microsoft Edge WebView2 Runtime (built into Windows 11)

```powershell
git clone https://github.com/samt-qa/Samtix.git
cd Samtix
npm --prefix apps/settings ci
npm --prefix apps/settings run build   # the settings and rename exes embed this UI
cargo build --release
.\target\release\samtix.exe
```

To produce the installer and the portable zip, run [`scripts/package.ps1`](scripts/package.ps1). It needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the installer. Releases are built the same way by [`.github/workflows/release.yml`](.github/workflows/release.yml); see [docs/releasing.md](docs/releasing.md).

## Architecture

```mermaid
flowchart LR
    subgraph always["Always running (native Rust, ~17 MB)"]
        R["samtix<br/>tray · hotkeys · IPC server"] --> M["Modules<br/>Color Picker · Always on Top · Rename<br/>Text Tools · Snippets"]
        M --> P["samtix-platform<br/>Win32 today · Linux/macOS stubs"]
    end
    S["samtix-settings<br/>Tauri 2 + React<br/>(on demand)"] -- "named pipe IPC" --> R
    N["samtix-rename<br/>Tauri 2 + React<br/>(from Explorer, on demand)"] -- "renames files" --> D[("Your files")]
    S -- "writes JSON" --> F[("%APPDATA%\Samt\Samtix")]
    R -- "reads JSON" --> F
```

```text
crates/core          OS-independent: Module trait, settings + migrations, Fluent i18n, IPC, hotkeys, brand
crates/platform      Platform traits + Windows implementation (Linux/macOS stubs)
crates/color-core    Color conversions and formats (pure, unit-tested)
crates/rename-core   Rename engine (pure, unit-tested)
crates/text-core     Layout fixing, text actions, snippets (pure, unit-tested)
crates/modules/*     Color Picker, Always on Top, Bulk Rename, Text Tools, Snippets
crates/modules/*     Color Picker, Always on Top, Bulk Rename, Clipboard
apps/runner          The always-running `samtix` process
apps/settings        Settings window: Tauri 2 (src-tauri/) + React + TypeScript (src/); also hosts the rename UI (rename.html)
apps/rename-ui       The rename window `samtix-rename` (Tauri 2, shares the settings frontend)
locales/{ar,en}      Fluent translations shared by Rust and the UI
```

Some rules the code follows:
- `unsafe` code lives only in `crates/platform/src/windows`, and every block has a `// SAFETY:` comment.
- The core crates never depend on an OS crate. CI checks this.
- Production code never calls `unwrap()`.

Want to add a tool? [docs/adding-a-module.md](docs/adding-a-module.md) walks through it step by step.

## Roadmap

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, core, platform layer, runner, settings + IPC + i18n, CI | ✅ |
| 1 | Settings window: themes, Arabic/English, General page | ✅ |
| 2 | Always on Top | ✅ |
| 3 | Color Picker | ✅ |
| 4 | Bulk Rename | ✅ |
| 5 | Installer, portable zip, winget, docs | ✅ done |

**Next.** Samtix keeps growing. These are ideas, not promises, and the order is open for discussion in [issues](https://github.com/samt-qa/Samtix/issues):

- More PowerToys-style tools, for example a quick launcher, text extractor (OCR, with Arabic), image resizer, keyboard shortcut guide, file locksmith and mouse utilities (find my mouse, highlighter).
- The Windows 11 modern context menu for Bulk Rename ([explorer-integration.md](docs/explorer-integration.md)).
- Linux (X11 first) and macOS. The platform layer and the CI matrix already target both.

Changes in each release are listed in [CHANGELOG.md](CHANGELOG.md).

## Contributing

Contributions are welcome, from bug reports and translations to code. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Good places to begin:

- **Translations.** Strings live in [`locales/`](locales). Arabic and English must define the same keys, and a test checks it.
- **New tools.** Follow [docs/adding-a-module.md](docs/adding-a-module.md).
- **Ports.** Implement a trait from [`crates/platform`](crates/platform/src/lib.rs) for Linux or macOS.
- **Issues** labeled `good first issue`.

Please report security problems privately. See [SECURITY.md](SECURITY.md).

## License and credits

Samtix is released under the [MIT License](LICENSE). © 2026 [Samt Software Solutions](https://github.com/samt-qa).

Parts of the behavior are ported from [Microsoft PowerToys](https://github.com/microsoft/PowerToys), which is also MIT-licensed. [NOTICE](NOTICE) lists the source files and includes the PowerToys license. Samtix is an independent project, not affiliated with or endorsed by Microsoft.

---

<div dir="rtl" align="right">

## بالعربية

**Samtix** مجموعة أدوات خفيفة ومفتوحة المصدر لويندوز، مكتوبة بلغة Rust، ومستوحاة من Microsoft PowerToys، مع دعم كامل للعربية من اليمين لليسار.

### لماذا Samtix؟
- **خفيفة جدًا:** العملية الدائمة تستهلك نحو **17 ميجابايت** وهي خاملة (منها 3.5 ميجابايت ذاكرة خاصة) مع تشغيل الأدوات الأربع عشرة كلها، و**0%** من المعالج. للمقارنة، يستهلك PowerToys نحو 54 ميجابايت على نفس الجهاز.
- **لا تكلفة وهي مغلقة:** نافذة الإعدادات ونافذة إعادة التسمية تعملان عند فتحهما فقط، وتُغلقان نهائيًا عند إغلاقهما. ومنتقي الألوان لا يوجد إلا وهو ظاهر على الشاشة.
- **الأداة المعطّلة لا تستهلك شيئًا:** لا تُحمَّل ولا تحجز أي اختصار.
- **عربية أصيلة:** الواجهة كاملة بالعربية والإنجليزية، باتجاه صحيح من اليمين لليسار، وكل النصوص من ملفات ترجمة واحدة يشترك فيها Rust والواجهة.
- **خصوصية:** لا تتبّع إطلاقًا. لا يخرج شيء من جهازك إلا عند البحث عن تحديثات بضغطة منك.

الأرقام وطريقة القياس في [docs/benchmarks.md](docs/benchmarks.md).

### الأدوات
| الأداة | الوصف | الاختصار |
|---|---|---|
| منتقي الألوان | التقط أي لون من الشاشة مع عدسة تكبير، واعرف اسم أقرب لون بالعربية أو الإنجليزية، وانسخه بالتنسيق الذي تريده (HEX وRGB وHSL وOklch و13 تنسيقًا آخر، أو قالبك الخاص). ومعه محرر يحفظ سجل الألوان مع التثبيت والحذف، ويعرض كل التنسيقات ودرجات أفتح وأغمق. يظهر خلال 12 إلى 26 مللي ثانية. | `Win+Shift+C` |
| تثبيت النافذة فوق الكل | ثبّت النافذة النشطة فوق باقي النوافذ بإطار ملوّن يتبعها (حدود DWM الأصلية في ويندوز 11 للإطار الرفيع)، مع اختيار اللون والسماكة والشفافية واستثناء برامج معيّنة وإيقافها في وضع الألعاب. | `Win+Ctrl+T` |
| إعادة التسمية بالجملة | بحث واستبدال (نص أو تعابير نمطية)، وعدّادات، وتواريخ بأسماء عربية أو إنجليزية، وتغيير حالة الأحرف، مع معاينة حيّة وتعارضات بالأحمر مع سببها، وتراجع. ومعها إزالة التشكيل والتطويل، وتوحيد الهمزات والتاء المربوطة والألف المقصورة، وتحويل الأرقام ٠١٢ ↔ 012. تعيد تسمية 10,000 ملف في نحو ثانية واحدة على قرص بيانات NTFS. | «إعادة التسمية بـ Samtix» من قائمة الزر الأيمن في المستكشف |
| أدوات النص | صحّح النص المكتوب بلغة لوحة المفاتيح الخطأ (<bdi>`dukd`</bdi> ← يعني، بين أي لغتين مثبتتين، وإذا لم يُحدد شيء يصحح السطر الحالي). ومعها قائمة إجراءات على النص المحدد: تنظيف النص العربي (التشكيل والتطويل وتوحيد الحروف والأرقام ٠١٢ ↔ 012 والكتابة بحروف لاتينية)، وحالة الأحرف، وأدوات الأسطر (الترتيب وحذف المكرر والعكس والدمج وعرض الإحصاءات)، وأدوات للمطورين (Base64 وURL وJSON وعلامات الاقتباس، متوقفة افتراضيًا). لكل إجراء مفتاح تشغيل خاص، وتعود الحافظة كما كانت بعد التنفيذ. | `Win+Shift+K` (التصحيح)، `Win+Shift+E` (القائمة) |
| النصوص الجاهزة | احفظ النصوص التي تكتبها كثيرًا وأدرجها في أي مكان من قائمة صغيرة أو باختصار خاص لكل نص. يُستبدل `{date}` و`{time}` بالتاريخ والوقت، والنص القصير يُكتب والطويل يُلصق ثم تعود الحافظة كما كانت. | `Win+Shift+Q` (القائمة) |
| لقطة الشاشة | التقط منطقة (تتجمّد الشاشة تحت طبقة معتمة على كل الشاشات، مع المقاس بالبكسل وعدسة مكبّرة اختيارية)، أو الشاشة كاملة (التي عليها المؤشر أو كل الشاشات)، أو النافذة النشطة. وبعدها، ولكل خطوة مفتاح تشغيل خاص: الحفظ على سطح المكتب أو في الصور › لقطات الشاشة أو أي مجلد بصيغة PNG أو JPEG وباسم فيه التاريخ والوقت، والنسخ إلى الحافظة، وصوت الغالق، وإشعار فيه «فتح المجلد». الصق اللقطة في أي تطبيق، أو في مجلد بمستكشف الملفات أو على سطح المكتب لتحصل على ملف صورة حقيقي (PNG أو JPEG، بسؤال أو باختيار ثابت). ومفتاح Print Screen اختياري. لا يعمل شيء بين لقطة وأخرى. | <span dir="ltr">`Win+Ctrl+Shift+S`</span> منطقة · <span dir="ltr">`Win+Ctrl+Shift+F`</span> الشاشة كاملة · <span dir="ltr">`Win+Ctrl+Shift+W`</span> النافذة |
| الحافظة | سجل قابل للبحث للنصوص والنصوص المنسّقة والصور والملفات المنسوخة، في نافذة صغيرة قرب المؤشر تظهر في أقل من 20 مللي ثانية؛ اكتب للتصفية (مع مراعاة العربية)، وEnter يلصق في البرنامج الذي كنت فيه، وShift+Enter يلصق نصًا عاديًا، مع التثبيت والحذف. يتجاهل ما يَسِمه البرنامج بأنه خاص (مديرو كلمات المرور) والبرامج التي تستثنيها، ويبقى السجل في الذاكرة ما لم تفعّل حفظه مشفّرًا. وحزمة اللصق: انسخ عدة أشياء ثم الصقها واحدًا تلو الآخر بـ Ctrl+V. ومزامنة اختيارية بين أجهزتك على الشبكة المحلية، تقترن برمز من 6 أرقام ومشفّرة من طرف إلى طرف (متوقفة افتراضيًا). | `Win+Alt+V` (السجل) · `Win+Alt+C` (حزمة اللصق) |
| استرجاع النوافذ المغلقة | أعد فتح النافذة التي أغلقتها للتو: مجلدات المستكشف والبرامج تعود إلى مكانها السابق. واختصار ثانٍ يعرض آخر 10 نوافذ مغلقة (قابلة للتغيير) لتختار منها، مع اختيار تضمين المستكشف والبرامج واستثناء برامج معيّنة. البرامج التي تعمل كمسؤول لا تُفتح إلا بعد تأكيدك، ونوافذ النظام وتطبيقات المتجر (UWP) تُتجاهل. القائمة في الذاكرة فقط. | `Win+Ctrl+Shift+Z` (القائمة: `Win+Ctrl+Shift+H`) |
| خريطة المساحة | افحص قرصًا أو مجلدًا بالتوازي مع عرض التقدّم وإمكانية الإيقاف، ثم اعرف ما يشغل المساحة في مخطط مستطيلات أو حلقات، مع قوائم قابلة للفرز لأكبر المجلدات والملفات وأنواع الملفات. انزل في المجلدات واصعد منها، وأظهر العنصر في المستكشف أو انقله إلى سلة المحذوفات بعد التأكيد. ومعها «تحليل المساحة باستخدام Samtix» في قائمة الزر الأيمن (اختياري). | `Win+Ctrl+Shift+E` |
| من يحتل هذا المنفذ؟ | كل منافذ TCP وUDP بنوعيها IPv4 وIPv6 مع اسم العملية ورقمها ومسارها والعناوين والحالة. ابحث برقم المنفذ، وفعّل التحديث التلقائي، وأنهِ العملية بعد التأكيد (مع تحذير لعمليات النظام). دون صلاحيات المسؤول يوضّح ما لا يستطيع رؤيته ويعرض إعادة التشغيل كمسؤول، ولا يرفع صلاحياته من تلقاء نفسه. | `Win+Ctrl+Shift+P` |
| المؤقتات | نافذة صغيرة فوق الكل تسحبها حيث تشاء: مؤقتات جاهزة أو أي مدة (`25` أو `1:30` أو `1h30m` أو `٤٥`)، وساعة إيقاف، ودورة بومودورو قابلة للضبط. صوت وإشعار من Windows عند الانتهاء. وضع مصغّر مع تمرير النقرات اختياريًا، وتتذكّر مكانها، وتعرض الأرقام عربية أو لاتينية حسب اللغة. | `Win+Ctrl+Shift+K` |
| الوصفات | اربط أدوات Samtix في اختصار واحد بكتل بسيطة لا برمجة: ابدأ من النص المحدد أو الحافظة أو لون تلتقطه أو لقطة شاشة، ثم غيّره (أي أداة نص، إصلاح لغة الكتابة، بحث واستبدال، قالب، صيغة لون)، ثم الصق أو اكتب أو انسخ أو احفظ الصورة أو انسخها أو أظهر إشعارًا. لكل وصفة مفتاح تشغيل واختصار خاص، والخطوات غير المتوافقة تظهر في الإعدادات. | لكل وصفة |
| درج الإفلات | هزّ الفأرة أثناء سحب الملفات فيظهر درج صغير فوق النوافذ بجوار المؤشر؛ أفلت الملفات فيه، وانتقل إلى مجلد أو برنامج آخر، ثم اسحبها منه واحدًا واحدًا أو كلها معًا. ويقبل أيضًا النصوص والروابط والصور المسحوبة من المتصفح أو البرامج. تبقى ملفاتك في مكانها: الدرج يتذكرها فقط (ونسخها إلى مجلد الدرج اختياري)، والسحب منه ينسخ دائمًا، فلا تُنقل ملفاتك الأصلية ولا تُحذف. مجلد الدرج والتنظيف التلقائي لملفاته وظهوره في قائمة Samtix وحساسية الهزّ كلها قابلة للضبط. | <span dir="ltr">`Win+Shift+D`</span> أو الهزّ أثناء السحب |
| معلومات الجهاز | نافذة على طريقة CPU-Z بتفاصيل جهازك: المعالج، وشرائح الذاكرة، واللوحة الأم والبرنامج الثابت (TPM والتمهيد الآمن)، وكرت الشاشة والشاشات، والأقراص وحالتها الصحية، والشبكة. الأرقام التسلسلية وعناوين MAC مخفية حتى تُظهرها، وزر واحد ينسخ تقريرًا نصيًا. ومعها شريط أداء صغير فوق النوافذ (المعالج والذاكرة والشبكة وكرت الشاشة، والقرص اختياريًا) تسحبه حيث تشاء، مرسوم بواجهة ويندوز الأصلية فلا يكلّف إلا بضعة ميجابايت. لكل جزء مفتاحه واختصاره ومدخله في شريط المهام. | `Win+Ctrl+Shift+I` (النافذة) · `Win+Ctrl+Shift+M` (الشريط) |

وفي نافذة الإعدادات أيضًا: التشغيل عند تسجيل الدخول، والتشغيل كمسؤول، وكشف تعارض الاختصارات، والنسخ الاحتياطي والاستعادة، والبحث عن تحديثات.

### التثبيت
يعمل Samtix على ويندوز 10 و11 (x64). اختر طريقة من هذه:

- **winget:** نفّذ `winget install Samt.Samtix` (متاح بعد قبول الحزمة في winget-pkgs).
- **المثبّت:** نزّل `Samtix-<version>-x64-setup.exe` من [صفحة الإصدارات](https://github.com/samt-qa/Samtix/releases) وشغّله. يثبَّت لحسابك فقط، فلا يحتاج صلاحيات المسؤول.
- **النسخة المحمولة:** نزّل `Samtix-<version>-x64-portable.zip` من [صفحة الإصدارات](https://github.com/samt-qa/Samtix/releases)، وفك ضغطه في أي مكان، وشغّل `samtix.exe`. تُحفظ الإعدادات في مجلد `data` بجوار الملف التنفيذي، ولا يُكتب شيء في `%APPDATA%`.

بعد التشغيل تظهر أيقونة Samtix في منطقة الإشعارات. انقر عليها بالزر الأيمن لفتح الإعدادات، وتشغيل كل أداة أو إيقافها، وتغيير اللغة، والخروج.

الإعدادات محفوظة في `%APPDATA%\Samt\Samtix\` (أو في مجلد `data` في النسخة المحمولة)، والسجلات في المجلد الفرعي `logs`.

### البناء من المصدر
تحتاج Rust بإصدار 1.89 أو أحدث، وNode.js بإصدار 22 أو أحدث، ثم نفّذ الأوامر المذكورة في قسم «Building from source» أعلاه. ولإنتاج المثبّت والنسخة المحمولة شغّل `scripts/package.ps1` (يحتاج Inno Setup 6).

### خارطة الطريق
| المرحلة | النطاق | الحالة |
|---|---|---|
| 0 | الأساس: النواة وطبقة النظام والعملية الدائمة والإعدادات والترجمة وCI | ✅ |
| 1 | نافذة الإعدادات: السمات والعربية والإنجليزية | ✅ |
| 2 | تثبيت النافذة فوق الكل | ✅ |
| 3 | منتقي الألوان | ✅ |
| 4 | إعادة التسمية بالجملة | ✅ |
| 5 | المثبّت والنسخة المحمولة وwinget والتوثيق | ✅ اكتملت |

**ما بعد ذلك:** Samtix مشروع مستمر. هذه أفكار وليست وعودًا: أدوات أخرى على نمط PowerToys (مثل مشغّل سريع، واستخراج النص من الصور مع دعم العربية، وتغيير حجم الصور، ودليل الاختصارات، وأدوات الفأرة)، وقائمة ويندوز 11 الحديثة لإعادة التسمية، ثم لينكس وmacOS. سجل التغييرات في [CHANGELOG.md](CHANGELOG.md).

### المساهمة
نرحّب بكل مساهمة: بلاغات الأخطاء، وتحسين الترجمة، والشيفرة. ابدأ من [CONTRIBUTING.md](CONTRIBUTING.md)، ولإضافة أداة جديدة راجع [docs/adding-a-module.md](docs/adding-a-module.md).

**الرخصة:** MIT. © 2026 Samt Software Solutions. أجزاء من السلوك منقولة من Microsoft PowerToys (رخصة MIT أيضًا)، والتفاصيل في [NOTICE](NOTICE). Samtix مشروع مستقل لا يتبع Microsoft.

</div>
