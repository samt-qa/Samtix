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
cp-custom-hint = اكتب أي نص مع معاملات: ‎%Re %Gr %Bl‎ (أحمر، أخضر، أزرق)، ‎%Hu‎ (الصبغة)، ‎%Sl %Ll‎ (HSL)، ‎%Cy %Ma %Ye %Bk‎ (CMYK)، ‎%Na‎ (اسم اللون). أضف x أو X للست عشري، و f لقيمة بين 0 و1. مثال:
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
unit-degrees = { $value }°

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
