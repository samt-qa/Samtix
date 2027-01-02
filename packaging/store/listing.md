# Microsoft Store submission

What to enter in Partner Center for Samtix, field by field. Copy the text
inside the boxes. `python packaging/store/check-listing.py` checks the lengths.

## Properties

| Field | Value |
|---|---|
| Category | Utilities & tools |
| Accesses, collects or transmits personal information | Yes (the tools work with the clipboard and files on the PC; nothing reaches the publisher) |
| Privacy policy URL | https://github.com/samt-qa/Samtix/blob/main/PRIVACY.md |
| Website | https://github.com/samt-qa/Samtix |
| Support contact | https://github.com/samt-qa/Samtix/issues |
| Price | Free |

Answer the age rating questions for a utility: no violence, no purchases, no
user-to-user communication, no location sharing.

## Submission options

### Why runFullTrust is needed

```text runfulltrust
Samtix is a classic Win32 desktop app (Rust) that bundles small productivity tools. It needs runFullTrust because its features use Win32 APIs that are not available to sandboxed apps:
- global keyboard shortcuts the user can change (RegisterHotKey);
- keeping the active window on top and drawing a frame around it (SetWindowPos on windows of other apps);
- reading the selected text and pasting into the active app when the user presses a shortcut (SendInput and the clipboard);
- capturing a region, window or screen, and picking a color from the screen;
- renaming files and measuring folder sizes in folders the user chooses;
- listing open network ports and hardware details;
- a notification-area icon and a File Explorer context-menu command (packaged COM server).
The app runs as the signed-in user, never asks for administrator rights, installs no driver or service, and sends no data to the publisher.
```

### Notes for certification

```text notes
No account or sign-in is needed.
1. Start Samtix. The Settings window opens and an icon appears in the notification area. Closing the window leaves the tools running; right-click the icon and choose Exit to stop them.
2. Every tool can be tried from its page in Settings or from Home > Quick access. For example, Win+Ctrl+T pins the active window and Win+Ctrl+Shift+S captures a region.
3. On Windows 11, right-click a file or folder and choose Samtix to try Bulk Rename and the disk space map.
4. "Start when I sign in" is off until the user turns it on.
5. Clipboard sync is off by default and only works between the user's own PCs on a local network.
```

## English (United States)

### Short description

```text en short 1000
Fourteen small tools for Windows in one light app: color picker, clipboard history, bulk rename, screenshots, always on top, text tools and more. In English and Arabic, with no ads and no tracking.
```

### Description

```text en description 10000
Samtix puts fourteen everyday tools in one light app. Turn on the ones you need; the others load nothing and use no shortcut.

TOOLS
• Color Picker: pick any pixel and copy it as HEX, RGB, HSL and more.
• Clipboard: a searchable history of text, images and files, and a paste stack.
• Bulk Rename: rename many files at once, see the result first, and undo.
• Screenshot: capture a region, a window or the whole screen.
• Always on Top: keep a window above the others, with a colored frame.
• Text Tools: fix text typed in the wrong keyboard layout, change case, sort lines, clean up Arabic text.
• Snippets: insert texts you type often.
• Undo Close Window: reopen the window you just closed.
• Disk Space Map: see which folders and files take up the space.
• Port Inspector: find out which program uses a network port.
• Timers: countdown, stopwatch and Pomodoro in a small floating window.
• Recipes: chain tools into one shortcut.
• Drop Shelf: shake the mouse while dragging files to park them, then drop them elsewhere.
• System Info: your PC's hardware details, and an optional performance bar.

MADE FOR ENGLISH AND ARABIC
The whole app works in both languages, with a true right-to-left layout in Arabic.

PRIVATE
No account, no ads, no tracking. Clipboard history stays in memory unless you choose to save it, and then it is encrypted. Optional clipboard sync works only between your own PCs on your local network.

GOOD TO KNOW
• Samtix runs in the notification area. Right-click its icon for quick access.
• Every shortcut can be changed or turned off.
• Graphics card and disk temperatures are shown when the hardware reports them. Processor temperature is not available.
• Samtix does not run as administrator, so it cannot end protected processes or act on windows of programs that do.

Samtix is free and open source under the MIT license.
```

### What's new

```text en whatsnew 1500
First release in the Microsoft Store.
```

### Product features

```text en features 200
Fourteen tools, each with its own on/off switch
Searchable clipboard history and paste stack
Bulk rename with live preview and undo
Screenshots of a region, a window or the full screen
Color picker with a zoom loupe and an editor
Keep any window on top with a colored frame
Fix text typed in the wrong keyboard layout
Map of what takes up your disk space
Countdown, stopwatch and Pomodoro timers
Hardware details and an optional performance bar
English and Arabic with a right-to-left layout
No ads, no account, no tracking
```

### Search terms

```text en terms 40
color picker
clipboard history
bulk rename
screenshot
always on top
disk space
arabic tools
```

## Arabic (Saudi Arabia)

### Short description

```text ar short 1000
أربع عشرة أداة صغيرة لـWindows في تطبيق واحد خفيف: منتقي الألوان وسجل الحافظة وإعادة التسمية بالجملة ولقطات الشاشة وتثبيت النوافذ وأدوات النص وغيرها. بالعربية والإنجليزية، بلا إعلانات ولا تتبّع.
```

### Description

```text ar description 10000
يجمع Samtix أربع عشرة أداة يومية في تطبيق واحد خفيف. فعّل ما تحتاجه منها، وما توقفه لا يُحمَّل ولا يحجز اختصارًا.

الأدوات
• منتقي الألوان: التقط أي نقطة على الشاشة وانسخ لونها بصيغة HEX أو RGB أو HSL وغيرها.
• الحافظة: سجل قابل للبحث للنصوص والصور والملفات، مع لصق عدة عناصر بالتتابع.
• إعادة التسمية بالجملة: أعد تسمية ملفات كثيرة دفعة واحدة، وشاهد النتيجة أولًا، وتراجع متى شئت.
• لقطة الشاشة: صوّر منطقة أو نافذة أو الشاشة كاملة.
• تثبيت النافذة فوق الكل: أبقِ نافذة فوق غيرها بإطار ملوّن.
• أدوات النص: صحّح ما كُتب بلغة لوحة مفاتيح خاطئة، وغيّر حالة الأحرف، ورتّب الأسطر، ونظّف النص العربي من التشكيل والتطويل.
• النصوص الجاهزة: أدرج النصوص التي تكتبها كثيرًا.
• استرجاع النوافذ المغلقة: أعد فتح النافذة التي أغلقتها للتو.
• خريطة المساحة: اعرف أي المجلدات والملفات تملأ القرص.
• من يحتل هذا المنفذ؟: اعرف أي برنامج يستخدم منفذ الشبكة.
• المؤقتات: عدّ تنازلي وساعة إيقاف وبومودورو في نافذة صغيرة عائمة.
• الوصفات: اجمع عدة أدوات في اختصار واحد.
• درج الإفلات: هزّ الفأرة أثناء سحب الملفات لتضعها جانبًا، ثم أفلتها في مكان آخر.
• معلومات الجهاز: تفاصيل عتاد جهازك، مع شريط أداء اختياري.

بالعربية والإنجليزية
يعمل التطبيق كله باللغتين، مع واجهة عربية حقيقية من اليمين إلى اليسار.

خصوصيتك
لا حساب ولا إعلانات ولا تتبّع. يبقى سجل الحافظة في الذاكرة إلا إذا اخترت حفظه، وعندها يُحفظ مشفّرًا. ومزامنة الحافظة اختيارية، وتعمل بين أجهزتك فقط على شبكتك المحلية.

من المفيد أن تعرف
• يعمل Samtix في منطقة الإشعارات. اضغط أيقونته بالزر الأيمن للوصول السريع.
• يمكنك تغيير أي اختصار أو إيقافه.
• تظهر حرارة كرت الشاشة والأقراص إذا كان العتاد يوفرها. حرارة المعالج غير متاحة.
• لا يعمل Samtix كمسؤول، فلا يمكنه إنهاء العمليات المحمية ولا التحكم في نوافذ البرامج التي تعمل كمسؤول.

Samtix مجاني ومفتوح المصدر برخصة MIT.
```

### What's new

```text ar whatsnew 1500
أول إصدار في Microsoft Store.
```

### Product features

```text ar features 200
أربع عشرة أداة، لكل واحدة مفتاح تشغيل وإيقاف
سجل حافظة قابل للبحث ولصق بالتتابع
إعادة تسمية بالجملة مع معاينة مباشرة وتراجع
لقطات لمنطقة أو نافذة أو الشاشة كاملة
منتقي ألوان مع عدسة تكبير ومحرر
تثبيت أي نافذة فوق غيرها بإطار ملوّن
تصحيح النص المكتوب بلغة لوحة مفاتيح خاطئة
خريطة لما يملأ القرص
عدّ تنازلي وساعة إيقاف وبومودورو
تفاصيل العتاد وشريط أداء اختياري
العربية والإنجليزية بواجهة من اليمين إلى اليسار
بلا إعلانات ولا حساب ولا تتبّع
```

### Search terms

```text ar terms 40
منتقي الألوان
سجل الحافظة
إعادة تسمية الملفات
لقطة شاشة
تثبيت النافذة
مساحة القرص
أدوات عربية
```

## Images

`packaging/store/screenshots/en` and `packaging/store/screenshots/ar`, six each
(1920 × 1080), in the order of their names. They show sample data and come from
`packaging/store/make-screenshots.py`.
