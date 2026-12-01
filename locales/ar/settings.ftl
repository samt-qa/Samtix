## نافذة الإعدادات (apps/settings)

settings-window-title = إعدادات Samtix

nav-label = أقسام الإعدادات
nav-general = عام
nav-modules = الأدوات
nav-about = حول
nav-toggle-module = تشغيل { $name } أو إيقافه

## الصفحة العامة

general-desc = اللغة والمظهر وطريقة بدء Samtix.

group-appearance = المظهر
language-label = اللغة
language-hint = تتغيّر النافذة وقائمة شريط المهام فورًا.
theme-label = السمة
theme-hint = اتبع النظام أو اختر سمة ثابتة.
theme-system = النظام
theme-light = فاتحة
theme-dark = داكنة

group-startup = بدء التشغيل
run-at-startup = التشغيل عند تسجيل الدخول
run-at-startup-hint = تبدأ Samtix بهدوء في منطقة الإشعارات.
run-elevated = التشغيل كمسؤول
run-elevated-hint = يسمح للاختصارات والتثبيت بالعمل على البرامج التي تعمل كمسؤول. يُطبَّق عند تشغيل Samtix في المرة القادمة.
elevated-now = تعمل الآن كمسؤول
not-elevated-now = لا تعمل الآن كمسؤول

group-backup = النسخ الاحتياطي والاستعادة
config-folder = مجلد الإعدادات
config-folder-open = فتح المجلد
export-label = تصدير الإعدادات
export-hint = احفظ كل الإعدادات في ملف واحد.
export-button = تصدير…
import-label = استيراد الإعدادات
import-hint = استبدل الإعدادات الحالية بملف محفوظ.
import-button = استيراد…
export-done = صُدِّرت الإعدادات.
import-done = استُوردت الإعدادات.
file-filter = إعدادات Samtix

group-updates = التحديثات
current-version = الإصدار { $version }
updates-hint = يفحص GitHub Releases فقط عند الضغط، ولا يُرسل أي شيء آخر.
updates-check = البحث عن تحديثات
updates-checking = جارٍ البحث…
updates-latest = لديك أحدث إصدار.
updates-available = الإصدار { $version } متاح.
updates-download = تنزيل
updates-failed = تعذّر البحث عن تحديثات. تحقّق من اتصالك وحاول مرة أخرى.

runner-down-title = Samtix لا تعمل
runner-down-body = تغييراتك محفوظة. تعود الاختصارات وأيقونة شريط المهام عند تشغيل Samtix.
runner-down-start = تشغيل Samtix
runner-start-failed = تعذّر تشغيل Samtix: { $error }

## مشترك بين صفحات الأدوات

module-enable = تفعيل { $name }
module-off-note = متوقفة. لا تستهلك ذاكرة ولا تحجز اختصارًا حتى تفعّلها.

group-activation = التفعيل
hotkey-label = الاختصار
hotkey-hint = اختر الاختصار ثم اضغط المفاتيح الجديدة.
hotkey-recording = اضغط الاختصار الجديد… Esc للإلغاء.
hotkey-edit = تغيير الاختصار، الحالي { $hotkey }
hotkey-reset = إعادة الافتراضي
hotkey-need-modifier = استخدم واحدًا على الأقل من Win أو Ctrl أو Alt أو Shift.
hotkey-bad-key = لا يمكن استخدام هذا المفتاح في اختصار.
hotkey-taken = برنامج آخر يستخدم هذا الاختصار.
hotkey-used-by = { $module } تستخدم هذا الاختصار.
hotkey-runtime-conflict = تعذّر على Samtix تسجيل هذا الاختصار لأن برنامجًا آخر يستخدمه.

save-failed = تعذّر الحفظ: { $error }
action-failed = حدث خطأ: { $error }

## صفحة منتقي الألوان

cp-group-behavior = السلوك
cp-click-action = عند النقر
cp-click-copy = نسخ اللون
cp-click-editor = فتح المحرر
cp-default-format = تنسيق النسخ
cp-show-name = إظهار اسم اللون
cp-show-name-hint = أقرب لون معروف، بلغة الواجهة.
cp-group-editor = المحرر
cp-history-length = عدد الألوان المحفوظة
cp-history-hint = من 1 إلى 100.

## صفحة تثبيت النافذة

aot-group-frame = الإطار
aot-frame-enabled = رسم إطار حول النوافذ المثبّتة
aot-frame-color = لون الإطار
aot-color-theme = لون السمة
aot-color-windows = لون تمييز ويندوز
aot-color-custom = مخصص
aot-custom-color = اللون المخصص
aot-frame-thickness = السماكة
aot-frame-opacity = الشفافية
aot-rounded = زوايا دائرية
aot-group-behavior = السلوك
aot-sound = تشغيل صوت عند التثبيت أو الإلغاء
aot-game-mode = الإيقاف أثناء وضع اللعب
aot-group-exclusions = البرامج المستثناة
aot-exclusions-hint = برنامج واحد في كل سطر، مثل game.exe. لا تُثبَّت نوافذها أبدًا.

## صفحة إعادة التسمية

rn-group-integration = التكامل
rn-context-menu = الإظهار في قائمة الزر الأيمن في مستكشف الملفات
rn-context-menu-hint = انقر بالزر الأيمن على ملفات أو مجلدات واختر «إعادة التسمية بـ Samtix».
rn-group-history = السجلّ
rn-remember-last = تذكّر آخر الخيارات
rn-max-history = عدد عبارات البحث والاستبدال المحفوظة
rn-group-adding = إضافة العناصر
rn-drag-drop = الإضافة بالسحب والإفلات
rn-drag-drop-hint = أفلِت الملفات والمجلدات في أي مكان من نافذة إعادة التسمية بالجملة. المجلد يُضاف بكل ما بداخله.
rn-paste = الإضافة باللصق (Ctrl+V)
rn-paste-hint = يضيف Ctrl+V وزر «لصق» الملفاتِ والمجلداتِ المنسوخة في مستكشف الملفات، أو المسارات المنسوخة نصًّا.
rn-subfolder-levels = مستويات المجلدات الفرعية عند البدء
rn-subfolder-levels-hint = إلى أي عمق داخل المجلدات المضافة تدخل العناصر في إعادة التسمية. يمكنك تغييره من النافذة، ومع تفعيل «تذكّر آخر الخيارات» يُحفظ آخر اختيار لك.
rn-levels-all = كل المستويات
rn-levels-count =
    { $count ->
        [zero] بلا مستويات
        [one] مستوى واحد
        [two] مستويان
        [few] { $count } مستويات
       *[other] { $count } مستوى
    }
rn-group-folders = إنشاء المجلدات السريع
rn-qf-enabled = إنشاء المجلدات بسرعة
rn-qf-enabled-hint = نافذة تنشئ مجلدات كثيرة، متداخلة بأي عمق، من قائمة قصيرة. افتحها بزر «إنشاء مجلدات» في نافذة إعادة التسمية بالجملة أو من مستكشف الملفات.
rn-qf-context-menu = إظهار «إنشاء مجلدات هنا…» في قائمة الزر الأيمن في مستكشف الملفات
rn-qf-context-menu-hint = على المجلدات وعلى المساحة الفارغة داخل مجلد مفتوح.
rn-qf-series = السلاسل مثل { "⁦{1..10}⁩" } و{ "⁦{01..12}⁩" } و{ "⁦{a,b}⁩" }
rn-qf-templates = القوالب
rn-qf-templates-hint = قوالب مدمجة، وحفظ قوائمك لاستخدامها مرة أخرى.
rn-qf-paste = زر «لصق قائمة»
rn-qf-copy = نسخ بنية المجلدات من مجلد موجود
rn-qf-open-after = فتح المجلد بعد الإنشاء (الاختيار المبدئي)

## صفحة حول

about-tagline = أدوات خفيفة لويندوز، بالعربية والإنجليزية.
about-privacy = لا يوجد تتبّع. لا يخرج شيء من جهازك إلا عند البحث عن تحديثات.
about-source = الشيفرة المصدرية
about-license = رخصة MIT
about-credits = مستوحاة من Microsoft PowerToys (رخصة MIT). نُقلت أجزاء من سلوكها إلى Rust.
about-powertoys = Microsoft PowerToys

## الوحدات

unit-px = { $value } بكسل
unit-percent = { $value }٪

## منتقي الألوان: التنسيقات والتنسيقات المخصصة والمحرر (المرحلة 3)

cp-open-editor = فتح المحرر
cp-open-editor-hint = الألوان الملتقطة بكل التنسيقات، مع درجات اللون والتعديل اليدوي.
cp-group-formats = التنسيقات
cp-formats-hint = التنسيقات الظاهرة في المحرر بهذا الترتيب. يُستخدم تنسيق النسخ أعلاه حتى لو كان مخفيًا هنا.
cp-format-move-up = نقل { $name } لأعلى
cp-format-move-down = نقل { $name } لأسفل
cp-format-toggle = إظهار { $name }
cp-group-custom = تنسيقات مخصصة
cp-custom-hint = اكتب أي نص مع معاملات: ‎%Re %Gr %Bl‎ (أحمر، أخضر، أزرق)، ‎%Hu‎ (الصبغة)، ‎%Sl %Ll‎ (HSL)، ‎%Cy %Ma %Ye %Bk‎ (CMYK)، ‎%Tw‎ (أقرب فئة في Tailwind)، ‎%Na‎ (اسم اللون). أضف x أو X للست عشري، و f لقيمة بين 0 و1، و t لقيمة بين 0 و1 بثلاث منازل عشرية. مثال:
cp-custom-name = الاسم
cp-custom-template = القالب
cp-custom-preview = المعاينة:
cp-custom-add = إضافة تنسيق
cp-custom-remove = حذف { $name }
cp-custom-new-name = تنسيق { $n }
cp-custom-name-taken = الاسم فارغ أو مستخدم لتنسيق آخر.
cp-editor-title = محرر الألوان
cp-editor-desc = الألوان التي التقطتها بكل التنسيقات المفعّلة.
cp-editor-back = إعدادات منتقي الألوان
cp-history = السجل
cp-history-empty-before = لا توجد ألوان بعد. اضغط
cp-history-empty-after = ثم انقر على أي مكان في الشاشة.
cp-history-clear = مسح غير المثبّتة
cp-history-pin = تثبيت
cp-history-unpin = إلغاء التثبيت
cp-history-delete = حذف
cp-history-select = اختيار { $color }
cp-selected = اللون المحدد
cp-name-hint = أقرب لون معروف
cp-adjust = تعديل
cp-adjust-red = الأحمر
cp-adjust-green = الأخضر
cp-adjust-blue = الأزرق
cp-adjust-hue = الصبغة
cp-adjust-saturation = التشبع
cp-adjust-lightness = الإضاءة
cp-adjust-save = حفظ في السجل
cp-shades = أفتح وأغمق
cp-shades-hint = نفس الصبغة، أفتح من جهة وأغمق من الأخرى. انقر على درجة لاختيارها.
cp-formats-values = التنسيقات
cp-copy = نسخ
cp-copy-value = نسخ { $name }
cp-copied = نُسخ { $value }
cp-show-contrast = إظهار فاحص التباين
cp-show-contrast-hint = في المحرر: التباين بين لونين وفق معيار WCAG، مع نموذج للنص.
cp-contrast = فاحص التباين
cp-contrast-text = النص
cp-contrast-background = الخلفية
cp-contrast-swap = تبديل النص والخلفية
cp-contrast-selected = اللون المحدد
cp-contrast-white = أبيض
cp-contrast-black = أسود
cp-contrast-ratio = نسبة التباين (WCAG 2)
cp-contrast-aa-normal = AA · نص عادي
cp-contrast-aa-large = AA · نص كبير
cp-contrast-aaa-normal = AAA · نص عادي
cp-contrast-aaa-large = AAA · نص كبير
cp-contrast-pass = يجتاز
cp-contrast-fail = لا يجتاز
cp-contrast-sample-large = نموذج لنص كبير
cp-contrast-sample-normal = هكذا يبدو النص العادي في هذه الجملة.
cp-contrast-hint = يحتاج النص العادي إلى ‎4.5:1‎ لمستوى AA و‎7:1‎ لمستوى AAA، ويحتاج النص الكبير (18 نقطة، أو 14 نقطة بخط عريض) إلى ‎3:1‎ و‎4.5:1‎.
aot-group-ghost = وضع الشبح
aot-ghost-enabled = تفعيل وضع الشبح
aot-ghost-enabled-hint = اختصار يجعل النافذة النشطة شفافة لا تستقبل النقرات ويُبقيها فوق النوافذ، لتشاهد مقطعًا أو مرجعًا فوق عملك. اضغطه مرة أخرى لإعادة كل النوافذ الشبحية إلى طبيعتها.
aot-ghost-opacity = وضوح النافذة الشبحية
aot-ghost-opacity-hint = مدى ظهور النافذة وهي في وضع الشبح.
hotkey-used-here = اختصار آخر لهذه الأداة يستخدم هذه المفاتيح.
unit-degrees = { $value }°
