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
