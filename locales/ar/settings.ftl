## نافذة الإعدادات (apps/settings)

settings-window-title = إعدادات Samtix

nav-label = أقسام الإعدادات
nav-general = عام
nav-modules = الأدوات
nav-about = حول
nav-module-on = مُفعّلة
nav-module-off = متوقفة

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
run-at-startup-blocked = موقوف من Windows. فعّله من الإعدادات > التطبيقات > بدء التشغيل.
run-elevated = التشغيل كمسؤول
run-elevated-hint = يسمح للاختصارات والتثبيت بالعمل على البرامج التي تعمل كمسؤول. يُطبَّق عند تشغيل Samtix في المرة القادمة.
elevated-now = تعمل الآن كمسؤول
not-elevated-now = لا تعمل الآن كمسؤول

group-explorer = مستكشف الملفات
windows11-menu = Samtix في قائمة الزر الأيمن في ويندوز 11
windows11-menu-hint = يُظهر عنصرًا واحدًا باسم «Samtix» وفيه الأدوات في القائمة المختصرة، بدل عناصر منفصلة تحت «إظهار مزيد من الخيارات». أوقفه لإبقاء العناصر الكلاسيكية. يبقى مفتاح القائمة الخاص بكل أداة ساريًا.
windows11-menu-hint-store = يُظهر عنصرًا واحدًا باسم «Samtix» وفيه الأدوات في القائمة المختصرة. أوقفه لإخفائه. يبقى مفتاح القائمة الخاص بكل أداة ساريًا.
windows11-menu-pending = جارٍ الإعداد…
windows11-menu-active = ظاهر في القائمة
windows11-menu-unavailable = غير متاح على هذا الجهاز: هذا الإصدار غير موقّع ووضع المطوّر متوقف. تُستخدم العناصر الكلاسيكية.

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
import-warn-title = راجع ملف الإعدادات هذا
import-warn-desc = استيراده سيغيّر إعدادات الخصوصية هذه. لا تستورد إلا ملفات تثق بها.
import-warn-excluded = ستُسجَّل النسخ من هذه البرامج من جديد: { $apps }
import-warn-sync = ستعمل مزامنة الحافظة مع الأجهزة المقترنة.
import-warn-sync-files = ستُرسَل الملفات المنسوخة إلى الأجهزة المقترنة.
import-warn-history = سيعمل سجل الحافظة.
import-warn-persist = سيُحفظ سجل الحافظة على القرص بعد إعادة التشغيل.
import-warn-recipes = { $count ->
    [one] يضيف وصفة واحدة.
    [two] يضيف وصفتين.
    [few] يضيف { $count } وصفات.
   *[other] يضيف { $count } وصفة.
}
import-warn-snippets = { $count ->
    [one] يضيف نصًا جاهزًا واحدًا.
    [two] يضيف نصين جاهزين.
    [few] يضيف { $count } نصوص جاهزة.
   *[other] يضيف { $count } نصًا جاهزًا.
}
import-warn-network = تُتجاهَل مجلدات الشبكة في الملف وتعود إلى الافتراضي: { $folders }
import-warn-cancel = إلغاء
import-warn-confirm = استيراد على أي حال

group-updates = التحديثات
current-version = الإصدار { $version }
updates-hint = يفحص GitHub Releases فقط عند الضغط، ولا يُرسل أي شيء آخر.
updates-hint-store = تصل التحديثات من Microsoft Store.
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

## صفحة أدوات النص (أسماء إجراءات القائمة في common.ftl)

tt-group-layout = مصحح لغة لوحة المفاتيح
tt-layout-fix = تصحيح النص المكتوب بلغة لوحة المفاتيح الخطأ
tt-layout-fix-hint = حدد النص واضغط الاختصار، فيُعاد كتابته بلغة لوحة المفاتيح الأخرى، مثلًا
tt-layout-switch = تبديل لغة لوحة المفاتيح بعد التصحيح
tt-layout-switch-hint = لتكمل الكتابة باللغة الصحيحة.
tt-layout-select-line = تصحيح السطر الحالي إذا لم يُحدد شيء
tt-layout-select-line-hint = يحدد من المؤشر إلى بداية السطر أولًا.
tt-group-menu = قائمة إجراءات النص
tt-menu = قائمة إجراءات النص
tt-menu-hint = حدد نصًا واضغط الاختصار لتختار إجراءً من قائمة صغيرة، وتحل النتيجة محل النص المحدد.
tt-actions-of = إجراءات القائمة: { $group }
tt-developer-hint = متوقفة افتراضيًا. شغّل ما تستخدمه منها.
tt-hint-remove_tashkeel = يحذف الحركات (ـَ ـُ ـِ ـّ ـْ).
tt-hint-remove_tatweel = يحذف حرف المد المستخدم لإطالة الكلمات.
tt-hint-normalize_letters = يكتب صور الحرف الواحد بشكل واحد، مما يسهّل البحث والمقارنة.
tt-normalize-hamza = أ إ آ تصبح ا
tt-normalize-taa-marbuta = ة تصبح ه
tt-normalize-alef-maqsura = ى تصبح ي
tt-hint-digits_arabic = ‎2026 تصبح ٢٠٢٦.
tt-hint-digits_latin = ٢٠٢٦ تصبح 2026.
tt-hint-transliterate = يكتب النص العربي بحروف لاتينية، للأسماء والعناوين.
tt-hint-upper = كل الأحرف الإنجليزية كبيرة.
tt-hint-lower = كل الأحرف الإنجليزية صغيرة.
tt-hint-title = أول حرف من كل كلمة كبير.
tt-hint-sentence = أول حرف من كل جملة كبير والباقي صغير.
tt-hint-trim_spaces = يحذف المسافات في نهايات الأسطر والمسافات المتكررة.
tt-hint-remove_empty_lines = يحذف الأسطر الفارغة أو التي فيها مسافات فقط.
tt-hint-sort_asc = يرتب الأسطر أبجديًا.
tt-hint-sort_desc = يرتب الأسطر أبجديًا بالعكس.
tt-hint-remove_duplicate_lines = يبقي أول نسخة من كل سطر.
tt-hint-reverse_lines = آخر سطر يصبح أولًا.
tt-hint-join_lines = يضع كل الأسطر في سطر واحد تفصلها مسافات.
tt-hint-unwrap_paragraphs = يدمج أسطر كل فقرة، وتبقى الأسطر الفارغة بين الفقرات.
tt-hint-base64_encode = يرمّز النص بصيغة Base64 ‏(UTF-8).
tt-hint-base64_decode = يفك ترميز Base64 إلى نص.
tt-hint-url_encode = يرمّز النص لاستخدامه في عنوان ويب.
tt-hint-url_decode = يفك ترميز جزء من عنوان ويب إلى نص.
tt-hint-json_pretty = يرتب JSON بمسافات بادئة ليسهل قراءته. إذا لم يكن JSON صالحًا يبقى النص كما هو.
tt-hint-json_minify = يحذف المسافات وفواصل الأسطر من JSON.
tt-hint-escape_quotes = يضع شرطة مائلة عكسية قبل علامات الاقتباس والشرطات العكسية.
tt-hint-unescape_quotes = يحذف الشرطات العكسية التي أضافها التهريب.
tt-hint-counts = يعرض عدد الكلمات والأحرف والأسطر دون تغيير النص.

## صفحة النصوص الجاهزة

sn-group-picker = قائمة النصوص الجاهزة
sn-picker = قائمة النصوص الجاهزة
sn-picker-hint = اضغط الاختصار لتختار نصًا جاهزًا من قائمة صغيرة عند المؤشر.
sn-insert-method = طريقة الإدراج
sn-insert-method-hint = الكتابة تعمل في كل مكان لكنها أبطأ، واللصق سريع ويعيد محتوى الحافظة بعده.
sn-method-auto = تلقائي
sn-method-type = كتابة
sn-method-paste = لصق
sn-group-list = النصوص الجاهزة
sn-placeholders = المتغيرات:
sn-placeholder-date = تاريخ اليوم
sn-placeholder-time = الوقت الحالي
sn-empty = لا توجد نصوص جاهزة بعد. أضف بريدك الإلكتروني أو توقيعك أو عنوانك الذي تكتبه كثيرًا.
sn-add = إضافة نص جاهز
sn-untitled = نص جاهز جديد
sn-move-up = نقل { $name } لأعلى
sn-move-down = نقل { $name } لأسفل
sn-remove = حذف { $name }
sn-toggle = تشغيل { $name } أو إيقافه
sn-name = الاسم (يظهر في القائمة)
sn-name-placeholder = مثلًا: بريد العمل
sn-text = النص
sn-text-empty = النص الجاهز الفارغ لا يظهر في القائمة.
sn-hotkey = اختصار خاص (اختياري)
sn-hotkey-none = بلا اختصار
sn-hotkey-clear = إزالة الاختصار

## Screenshot

ss-group-captures = الالتقاط
ss-region = التقاط منطقة
ss-region-hint = تتجمّد الشاشة وتعتم؛ اسحب لتحديد المنطقة. Esc للإلغاء.
ss-magnifier = إظهار عدسة مكبّرة أثناء التحديد
ss-magnifier-hint = عرض مكبّر بجوار المؤشر لتحديد الحواف بدقة البكسل.
ss-fullscreen = التقاط الشاشة كاملة
ss-fullscreen-scope = التقاط الشاشة كاملة يشمل
ss-scope-cursor = الشاشة التي عليها المؤشر
ss-scope-all = كل الشاشات
ss-window = التقاط النافذة النشطة
ss-window-hint = النافذة التي تستخدمها، دون ظلها.
ss-hotkey-duplicate = هذا الاختصار مستخدم لالتقاط آخر. اختر اختصارًا مختلفًا.
ss-group-print-screen = مفتاح Print Screen
ss-print-screen = استخدام مفتاح Print Screen أيضًا
ss-print-screen-hint = اضغط Print Screen وحده دون مفاتيح تعديل.
ss-print-screen-action = وظيفة Print Screen
ss-print-screen-taken = يستخدم Windows مفتاح Print Screen لفتح أداة القصّ. أوقف خيار «استخدام مفتاح Print Screen لفتح لقطة الشاشة» في إعدادات Windows، ثم أطفئ هذا المفتاح وشغّله من جديد.
ss-print-screen-open-settings = فتح إعدادات لوحة المفاتيح
ss-group-save = الحفظ
ss-auto-save = حفظ كل لقطة تلقائيًا
ss-location = الحفظ في
ss-location-desktop = سطح المكتب
ss-location-screenshots = الصور › لقطات الشاشة
ss-location-custom = مجلد آخر
ss-custom-folder = المجلد
ss-custom-folder-none = لم يُختر مجلد بعد.
ss-browse = استعراض…
ss-pattern = اسم الملف
ss-pattern-tokens = المتغيّرات:
ss-pattern-preview = مثال:
ss-group-format = صيغة الصورة
ss-format = الصيغة
ss-format-hint = PNG تحفظ كل بكسل كما هو. JPEG تعطي ملفات أصغر للصور الفوتوغرافية.
ss-jpeg-quality = جودة JPEG
ss-group-clipboard = الحافظة
ss-copy = النسخ إلى الحافظة
ss-copy-hint = الصقها في أي تطبيق يقبل الصور.
ss-paste-as-file = اللصق كملف في المجلدات
ss-paste-as-file-hint = اللصق على سطح المكتب أو في مجلد بمستكشف الملفات يُنشئ ملف صورة هناك.
ss-paste-folder-format = عند اللصق في مجلد
ss-paste-ask = السؤال كل مرة
ss-paste-png = PNG دائمًا
ss-paste-jpeg = JPEG دائمًا
ss-group-after = بعد الالتقاط
ss-notification = إظهار إشعار
ss-notification-hint = مع معاينة وزر «فتح المجلد».
ss-sound = تشغيل صوت الغالق
ss-warn-no-capture = كل أنواع الالتقاط متوقفة، فلا يفعل أي اختصار شيئًا.
ss-warn-no-output = الحفظ والنسخ متوقفان معًا، فلن تذهب اللقطات إلى أي مكان.

## الحافظة

unit-mb = { $value } م.ب
cb-group-history = السجل
cb-history-enabled = سجل الحافظة
cb-history-enabled-hint = تذكّر ما تنسخه والصقه مرة أخرى من قائمة قابلة للبحث.
cb-popup-hotkey = فتح السجل
cb-max-items = عدد العناصر المحفوظة
cb-keep-days = انسَ العناصر بعد (أيام)
cb-keep-days-hint = 0 يُبقيها حتى تمتلئ القائمة. العناصر المثبّتة لا تنتهي صلاحيتها أبدًا.
cb-persist = الاحتفاظ بالسجل بعد إعادة التشغيل
cb-persist-hint = يُحفظ مشفّرًا لحساب Windows الخاص بك فقط. عند الإيقاف يبقى السجل في الذاكرة ويزول عند إغلاق Samtix.
cb-store-rich = الاحتفاظ بالتنسيق (HTML والنص المنسّق)
cb-store-images = الاحتفاظ بالصور
cb-max-image = أكبر حجم للصورة
cb-store-files = الاحتفاظ بالملفات المنسوخة
cb-store-files-hint = تُحفظ مسارات الملفات فقط، لا الملفات نفسها.
cb-group-privacy = الخصوصية
cb-excluded = لا تسجّل النسخ من
cb-excluded-hint = برنامج واحد في كل سطر. ما يَسِمه التطبيق بأنه خاص (كمديري كلمات المرور) يُتجاهل دائمًا ولا يُقرأ.
cb-group-stack = حزمة اللصق
cb-stack-enabled = حزمة اللصق
cb-stack-enabled-hint = اضغط الاختصار، وانسخ عدة عناصر، ثم الصقها واحدًا تلو الآخر بـ Ctrl+V. ينهيها Esc أو الاختصار.
cb-stack-hotkey = بدء حزمة اللصق أو إنهاؤها
cb-stack-order = ترتيب اللصق
cb-order-fifo = الأقدم نسخًا أولًا
cb-order-lifo = الأحدث نسخًا أولًا
cb-group-sync = المزامنة بين أجهزتك
cb-sync-enabled = المزامنة مع الأجهزة المقترنة
cb-sync-enabled-hint = يصل ما تنسخه إلى أجهزتك المقترنة على الشبكة المحلية نفسها، مشفّرًا من طرف إلى طرف. لا شيء يذهب إلى الإنترنت.
cb-sync-images = مزامنة الصور أيضًا
cb-sync-files = مزامنة الملفات أيضًا
cb-sync-files-hint = حتى 32 م.ب لكل نسخة. تُحفظ الملفات المستلمة في Downloads\Samtix.
cb-device-name = اسم هذا الجهاز
cb-device-name-hint = يظهر على أجهزتك الأخرى أثناء الاقتران.
cb-pair-show = الاقتران من هذا الجهاز
cb-pair-show-hint = اعرض رمزًا هنا ثم اكتبه على الجهاز الآخر. يصلح الرمز مرة واحدة ولمدة 5 دقائق.
cb-pair-show-button = اعرض رمزًا
cb-pair-cancel = إلغاء
cb-pair-attempts = أُدخل رمز خاطئ. المحاولات المتبقية: { $n }.
cb-pair-expired = انتهت صلاحية الرمز. اعرض رمزًا جديدًا.
cb-pair-burned = محاولات خاطئة كثيرة، فأُلغي الرمز. اعرض رمزًا جديدًا.
cb-pair-enter = الاقتران برمز
cb-pair-enter-hint = اكتب الرمز الظاهر على الجهاز الآخر.
cb-pair-join = اقتران
cb-pair-joining = جارٍ الاقتران…
cb-paired-with = تم الاقتران مع { $name }
cb-pair-failed = فشل الاقتران: { $error }
cb-devices = الأجهزة المقترنة
cb-no-devices = لا أجهزة مقترنة بعد.
cb-unpair = إلغاء الاقتران
cb-unpair-named = إلغاء الاقتران مع { $name }
cb-firewall-note = عند بدء المزامنة أو الاقتران أول مرة قد يطلب جدار حماية Windows السماح لـ Samtix على الشبكات الخاصة. اسمح به على الشبكات الخاصة فقط.

## استرجاع النوافذ المغلقة

uc-group-list = النوافذ المغلقة
uc-list-enabled = قائمة النوافذ المغلقة مؤخرًا
uc-list-enabled-hint = اختصار ثانٍ يعرض آخر النوافذ المغلقة؛ اختر واحدة لإعادة فتحها.
uc-list-hotkey = اختصار القائمة
uc-max-entries = عدد النوافذ التي تُتذكَّر
uc-max-entries-hint = تُحفظ في الذاكرة فقط، ولا تُكتب على القرص أبدًا.
uc-tray-entry = إظهارها في قائمة شريط المهام
uc-tray-hint = يضيف «إعادة فتح آخر نافذة مغلقة» والقائمة إلى قائمة Samtix في شريط المهام.
uc-group-what = ما الذي يُتذكَّر
uc-include-explorer = مجلدات مستكشف الملفات
uc-include-explorer-hint = يعيد فتح المجلد نفسه في الموضع نفسه.
uc-include-apps = البرامج
uc-include-apps-hint = يشغّل البرنامج مجددًا بسطر الأوامر نفسه وينقله إلى مكانه السابق.
uc-exclusions = لا تتذكّر أبدًا
uc-exclusions-hint = برنامج في كل سطر، مثل keepass.exe. نوافذ النظام تُتجاهل دائمًا.
uc-privacy-note = البرامج التي كانت تعمل بصلاحيات المسؤول لا تُشغَّل مجددًا إلا بعد تأكيدك، ويطلب Windows الإذن. لا شيء يُعاد تشغيله دون علمك.

## خريطة المساحة

dm-group-integration = التكامل
dm-context-menu = إظهارها في قائمة الزر الأيمن في المستكشف
dm-context-menu-hint = انقر بالزر الأيمن على مجلد أو قرص أو داخل مجلد واختر «تحليل المساحة باستخدام Samtix».
dm-tray-entry = إظهارها في قائمة شريط المهام
dm-tray-hint = يضيف «خريطة المساحة» إلى قائمة Samtix في شريط المهام.
dm-group-scan = الفحص
dm-chart = المخطط
dm-chart-treemap = مستطيلات
dm-chart-sunburst = حلقات
dm-show-hidden = احتساب الملفات المخفية وملفات النظام
dm-show-hidden-hint = هي أيضًا تشغل مساحة (مثل ملف الترحيل).

## من يحتل هذا المنفذ؟

pi-group-list = القائمة
pi-auto-refresh = التحديث تلقائيًا
pi-refresh-seconds = التحديث كل (ثانية)
pi-show-tcp = إظهار TCP
pi-show-udp = إظهار UDP
pi-listening-only = المنافذ المستمعة فقط
pi-listening-only-hint = إخفاء الاتصالات الصادرة والقائمة.
pi-tray-entry = إظهارها في قائمة شريط المهام
pi-tray-hint = يضيف «من يحتل هذا المنفذ؟» إلى قائمة Samtix في شريط المهام.
pi-admin-note = إنهاء أي عملية يطلب تأكيدك دائمًا. عمليات المستخدمين الآخرين والخدمات تحتاج صلاحيات المسؤول؛ تعرض النافذة إعادة التشغيل كمسؤول، ولا تفعل ذلك من تلقاء نفسها.

## المؤقتات

tm-group-countdown = العدّ التنازلي
tm-presets = مدد سريعة (بالدقائق)
tm-presets-hint = تظهر أزرارًا في نافذة المؤقت، مثل 1، 5، 10، 25.
tm-tray-entry = إظهارها في قائمة شريط المهام
tm-tray-hint = يضيف «المؤقتات» إلى قائمة Samtix في شريط المهام.
tm-group-pomodoro = بومودورو
tm-work-min = التركيز (دقائق)
tm-short-break-min = استراحة قصيرة (دقائق)
tm-long-break-min = استراحة طويلة (دقائق)
tm-cycles = جلسات التركيز قبل الاستراحة الطويلة
tm-cycles-hint = الدورة الواحدة هي هذا العدد من جلسات التركيز تتخللها استراحات قصيرة.
tm-auto-start = بدء المرحلة التالية تلقائيًا
tm-auto-start-hint = وإلا ينتظرك المؤقت بعد كل مرحلة.
tm-group-alerts = عند انتهاء الوقت
tm-sound = تشغيل صوت
tm-notification = إظهار إشعار Windows
tm-notification-hint = يُظهره Samtix من منطقة الإشعارات أثناء عمله.
tm-group-window = النافذة
tm-always-on-top = إبقاء المؤقت فوق النوافذ الأخرى
tm-click-through = السماح بتمرير النقرات في الوضع المصغّر
tm-click-through-hint = تذهب النقرات إلى النافذة التي تحته. اضغط اختصار المؤقتات مرة أخرى ليصبح المؤقت قابلًا للنقر.
tm-digits = الأرقام
tm-digits-auto = حسب لغة التطبيق
tm-digits-latin = لاتينية (0123)
tm-digits-arabic = عربية هندية (٠١٢٣)

## Recipes

rc-group-list = الوصفات
rc-intro = كل وصفة سلسلة خطوات على اختصار واحد: الخطوة الأولى هي من أين تبدأ، وكل خطوة تأخذ ما أعطته الخطوة التي قبلها.
rc-empty = لا توجد وصفات بعد.
rc-add = إضافة وصفة
rc-add-example = ابدأ من مثال…
rc-example-color_hsl = التقط لونًا ← HSL ← الصق
rc-example-clean_upper = النص المحدد ← إزالة المسافات الزائدة ← أحرف كبيرة ← الصق
rc-example-region_jpeg = جزء من الشاشة ← احفظ بصيغة JPEG ← انسخ ← إشعار
rc-example-quote = النص المحدد ← ضعه بين «علامتي تنصيص» ← الصق
rc-example-url_copy = الحافظة ← ترميز URL ← انسخ
rc-untitled = وصفة جديدة
rc-move-up = نقل { $name } لأعلى
rc-move-down = نقل { $name } لأسفل
rc-remove = حذف { $name }
rc-toggle = تشغيل { $name } أو إيقافها
rc-name = الاسم
rc-name-placeholder = مثلًا: لون لـ CSS
rc-steps = الخطوات
rc-pick-source = ابدأ من…
rc-add-step = أضف خطوة…
rc-step-move-up = نقل الخطوة { $n } لأعلى
rc-step-move-down = نقل الخطوة { $n } لأسفل
rc-step-remove = حذف الخطوة { $n }
rc-step-selection = النص المحدد
rc-step-clipboard = النص الموجود في الحافظة
rc-step-pick_color = التقاط لون من الشاشة
rc-step-screen_region = لقطة لجزء من الشاشة
rc-step-screen_full = لقطة للشاشة كاملة
rc-step-screen_window = لقطة للنافذة النشطة
rc-step-transform = تغيير النص
rc-step-fix_layout = إصلاح لغة الكتابة
rc-step-replace = بحث واستبدال
rc-step-template = وضع النص في قالب
rc-step-color_format = كتابة اللون بصيغة
rc-step-save_image = حفظ الصورة
rc-step-copy_image = نسخ الصورة
rc-step-paste = لصق (مكان التحديد)
rc-step-type = كتابته حرفًا حرفًا
rc-step-copy = نسخ إلى الحافظة
rc-step-notify = إظهار إشعار
rc-gives-text = يعطي نصًا
rc-gives-color = يعطي لونًا
rc-gives-image = يعطي صورة
rc-find = ابحث عن
rc-with = استبدل بـ
rc-template = القالب
rc-template-hint = يُستبدل بالنص.
rc-folder-default = الصور › لقطات الشاشة
rc-browse = استعراض…
rc-folder-reset = المجلد الافتراضي
rc-problem-empty = اختر من أين تبدأ الوصفة.
rc-problem-too_long = الحد الأقصى للوصفة { $max } خطوة.
rc-problem-unknown = الخطوة { $n } غير معروفة.
rc-problem-no_source = يجب أن تكون الخطوة الأولى نقطة البداية: النص المحدد أو الحافظة أو لون أو لقطة شاشة.
rc-problem-second_source = الخطوة { $n } لا تكون إلا خطوة أولى.
rc-problem-mismatch = الخطوة { $n } لا تقبل ما تعطيه الخطوة التي قبلها.
rc-inactive = لن تعمل الوصفة حتى يُصلَح هذا.
rc-hotkey = الاختصار
rc-hotkey-none = بلا
rc-hotkey-clear = إزالة الاختصار

## درج الإفلات

ds-group-open = فتح الدرج
ds-shake = الهزّ لفتح الدرج
ds-shake-hint = أثناء سحب الملفات، حرّك الفأرة يمينًا ويسارًا بسرعة فيظهر الدرج بجوار المؤشر.
ds-sensitivity = حساسية الهزّ
ds-sensitivity-low = منخفضة
ds-sensitivity-medium = متوسطة
ds-sensitivity-high = عالية
ds-require-drag = أثناء السحب والإفلات فقط
ds-require-drag-hint = مستحسن. عند إيقافه، يفتح أي هزّ سريع مع الضغط على الزر الأيسر الدرجَ، كما في أثناء الرسم.
ds-hotkey-enabled = الفتح باختصار
ds-hotkey-enabled-hint = يفتح الدرج بجوار المؤشر دون هزّ.
ds-tray-entry = إظهاره في قائمة شريط المهام
ds-tray-hint = يضيف «درج الإفلات» إلى قائمة Samtix في شريط المهام.
ds-group-items = العناصر
ds-copy-files = نسخ الملفات المُفلتة إلى مجلد الدرج
ds-copy-files-hint = عند الإيقاف يتذكر الدرج مكان ملفاتك فقط ولا يُنسخ شيء. عند التشغيل تُحفظ نسخة، وهذا مفيد لملفات على قرص ستفصله. لا تُنقل ملفاتك الأصلية ولا تُحذف في الحالتين.
ds-remove-after = إزالة العناصر بعد سحبها إلى الخارج
ds-remove-after-hint = السحب إلى الخارج ينسخ دائمًا؛ يغادر العنصر الدرج فقط.
ds-close-empty = إغلاق الدرج عندما يفرغ
ds-remember = الاحتفاظ بالعناصر بعد إعادة تشغيل Samtix
ds-group-folder = مجلد الدرج
ds-folder = مجلد النصوص والصور والروابط المُفلتة
ds-folder-default = المجلد الافتراضي
ds-browse = استعراض…
ds-folder-reset = استخدام المجلد الافتراضي
ds-auto-clean = حذف ملفات الدرج القديمة تلقائيًا
ds-auto-clean-hint = الملفات التي أنشأها الدرج بنفسه فقط. لا تُمسّ ملفاتك الأخرى في المجلد أبدًا.
ds-auto-clean-days = الحذف بعد (أيام)
ds-clean-on-clear = حذف ملفات الدرج الخاصة به حين تغادره
ds-clean-on-clear-hint = بعد دقيقتين من إفراغ العنصر أو إزالته أو سحبه، حتى يكتمل أي نسخ جارٍ.

## Home

nav-home = الرئيسية
home-title = أهلًا بك في Samtix
home-desc = أدواتك في لمحة: إجراءات سريعة، وكل الاختصارات، وما هو مُفعّل.
home-whats-new = ما الجديد
home-version = الإصدار { $version } · ملاحظات الإصدار
home-conflicts = تعارض الاختصارات
home-conflicts-count = { $count ->
    [one] تعارض واحد يحتاج نظرة
    [two] تعارضان يحتاجان نظرة
   *[other] تعارضات تحتاج نظرة: { $count }
}
home-conflicts-none = لا توجد تعارضات
home-tools-on = الأدوات المُفعّلة
home-tools-count = { $on } من { $total }
home-quick = وصول سريع
home-shortcuts = الاختصارات
home-shortcuts-none = لا توجد اختصارات مستخدمة.
home-tools = الأدوات
home-open-tool = فتح إعدادات { $name }
home-runner-needed = Samtix لا يعمل الآن. شغّله أولًا.

quick-color_picker = التقاط لون
quick-screenshot = تصوير منطقة
quick-rename = إعادة تسمية
quick-disk_map = خريطة القرص
quick-port_inspector = المنافذ
quick-timers = مؤقت
quick-drop_shelf = رف الإسقاط
quick-undo_close = النوافذ المغلقة

shortcut-color_picker-hotkey = التقاط لون
shortcut-always_on_top-hotkey = تثبيت النافذة في الأعلى
shortcut-always_on_top-ghost_hotkey = النافذة الشفافة
shortcut-text_tools-hotkey = تصحيح لغة الكتابة
shortcut-text_tools-menu_hotkey = قائمة أدوات النص
shortcut-snippets-hotkey = منتقي المقاطع
shortcut-screenshot-hotkey = تصوير منطقة
shortcut-screenshot-hotkey_fullscreen = تصوير الشاشة كاملة
shortcut-screenshot-hotkey_window = تصوير نافذة
shortcut-clipboard-hotkey = سجل الحافظة
shortcut-clipboard-stack_hotkey = مكدس اللصق
shortcut-undo_close-hotkey = إعادة فتح آخر نافذة مغلقة
shortcut-undo_close-list_hotkey = قائمة النوافذ المغلقة
shortcut-disk_map-hotkey = فتح خريطة القرص
shortcut-port_inspector-hotkey = فتح فاحص المنافذ
shortcut-timers-hotkey = فتح المؤقتات
shortcut-drop_shelf-hotkey = فتح رف الإسقاط

## Shortcut conflicts window

conflicts-title = تعارض الاختصارات
conflicts-desc = هذه الاختصارات تتعارض مع برنامج آخر أو مع بعضها. غيّر أحدها، أو تجاهل التعارض.
conflicts-none = لا توجد تعارضات في الاختصارات.
conflicts-external = برنامج آخر يستخدم هذه المفاتيح
conflicts-internal = يستخدمها أكثر من اختصار
conflicts-ignore = تجاهل التعارض
conflicts-open-page = فتح الصفحة
dialog-close = إغلاق

## System Info page

si-group-info = نافذة معلومات الجهاز
si-info-enabled = نافذة معلومات الجهاز
si-info-enabled-hint = نافذة فيها تفاصيل المعالج والذاكرة واللوحة الأم وكرت الشاشة والتخزين والشبكة.
si-tray-entry = إظهارها في قائمة شريط المهام
si-tray-hint = يضيف «معلومات الجهاز» إلى قائمة Samtix في شريط المهام.
si-show-serials-setting = إظهار الأرقام التسلسلية
si-sensors-setting = إظهار درجات الحرارة
si-sensors-hint = حرارة كرت الشاشة والأقراص والمروحة والطاقة واستهلاك SSD، إذا كانت القطعة توفرها.
si-show-serials-hint = تبقى الأرقام التسلسلية والمعرّف الفريد وعناوين MAC مخفية حتى تُظهرها.
si-open-now = افتحها الآن
si-open-now-hint = قراءة التفاصيل تأخذ ثانيتين تقريبًا.
si-open-button = فتح معلومات الجهاز
pb-group = شريط الأداء
pb-enabled = شريط الأداء
pb-enabled-hint = شريط صغير يبقى فوق النوافذ ويعرض الحمل مباشرة. اسحبه إلى أي مكان، والاختصار يُظهره ويُخفيه.
pb-tray-entry = إظهاره في قائمة شريط المهام
pb-at-startup = إظهاره عند بدء Samtix
pb-at-startup-hint = يفتح الشريط في كل مرة يبدأ فيها Samtix.
pb-toggle-now = إظهاره أو إخفاؤه الآن
pb-toggle-button = إظهار / إخفاء الشريط
pb-group-readings = ما يعرضه الشريط
pb-show-cpu = المعالج (CPU)
pb-show-memory = الذاكرة
pb-show-network = الشبكة (التنزيل والرفع)
pb-show-gpu = كرت الشاشة (GPU)
pb-show-gpu_temp = حرارة كرت الشاشة
pb-show-gpu_temp-hint = تظهر شرطة إذا كان تعريف الكرت لا يوفرها.
pb-show-disk = نشاط القرص
pb-show-disk_temp = حرارة القرص
pb-show-disk_temp-hint = أعلى حرارة بين أقراص SSD. لا تُقرأ الأقراص الدوّارة حتى لا يُمنع سكونها.
pb-labels = عناوين تحت القيم
pb-labels-hint = أوقفها لشريط أنحف.
pb-refresh = التحديث كل
pb-refresh-500 = نصف ثانية
pb-refresh-1000 = ثانية واحدة
pb-refresh-2000 = ثانيتان
pb-refresh-5000 = ٥ ثوانٍ
pb-click-through = تمرير النقرات عبره
pb-click-through-hint = لا يمكن سحب الشريط أو إغلاقه بالفأرة أثناء تشغيل هذا الخيار؛ استخدم الاختصار.

quick-system_info = معلومات الجهاز
quick-system_info-bar = شريط الأداء
shortcut-system_info-hotkey = فتح معلومات الجهاز
shortcut-system_info-bar_hotkey = إظهار / إخفاء شريط الأداء
