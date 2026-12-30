tray-tooltip = Samtix
tray-open-settings = فتح الإعدادات
tray-tools = فتح أداة
tray-modules = الأدوات
tray-language = اللغة
tray-exit = خروج

notify-hotkey-conflict-title = الاختصار غير متاح
notify-hotkey-conflict-body = الاختصار { $hotkey } مستخدم من برنامج آخر. اختر اختصارًا مختلفًا من الإعدادات.
notify-settings-missing-title = لم يُعثر على تطبيق الإعدادات
notify-settings-missing-body = أعد تثبيت Samtix لاستعادة نافذة الإعدادات.
notify-settings-invalid-title = ملف الإعدادات غير صالح
notify-settings-invalid-body = تعذّرت قراءة { $file }، وتُستخدم القيم الافتراضية.

## إعادة التسمية بالجملة (المرحلة 4): عنصر قائمة الزر الأيمن في المستكشف

rename-shell-verb = إعادة التسمية بـ Samtix
folders-shell-verb = إنشاء مجلدات هنا…

## أدوات النص: نتائج إجراء النص (أسماء عناصر القائمة في common.ftl)

tt-count-words = الكلمات: { $count }
tt-count-chars = الأحرف: { $count }
tt-count-chars-no-spaces = الأحرف دون المسافات: { $count }
tt-count-lines = الأسطر: { $count }
tt-error-json = النص ليس JSON صالحًا، ولم يتغير.
tt-error-base64 = النص ليس Base64 صالحًا، ولم يتغير.
tt-error-not-text = البيانات بعد فك الترميز ليست نصًا، ولم يتغير النص.


## لقطة الشاشة: طبقة التحديد ونافذة اللصق والإشعار

ss-region-hint = اسحب لتحديد منطقة · Esc للإلغاء
ss-ask-title = احفظ لقطة الشاشة بصيغة
ss-ask-body = اختر صيغة ملف الصورة الذي سيُلصق في هذا المجلد.
ss-ask-png = PNG
ss-ask-jpeg = JPEG
ss-ask-remember = تذكّر اختياري
ss-toast-saved-copied = حُفظت لقطة الشاشة ونُسخت
ss-toast-saved = حُفظت لقطة الشاشة
ss-toast-copied = نُسخت لقطة الشاشة
ss-toast-size = { $width } × { $height } بكسل · الصقها في أي مكان
ss-toast-open-folder = فتح المجلد
ss-toast-failed = لم تُحفظ لقطة الشاشة
ss-toast-failed-body = تحقّق من المجلد في إعدادات Samtix.
ss-toast-saved-not-copied = حُفظت لقطة الشاشة ولم تُنسخ
ss-toast-copied-not-saved = نُسخت لقطة الشاشة ولم تُحفظ


## الحافظة: نافذة السجل وحزمة اللصق

cb-popup-placeholder = ابحث في سجل الحافظة
cb-popup-empty = لم تنسخ شيئًا بعد
cb-popup-no-match = لا نتائج
cb-popup-hint = Enter للصق · Shift+Enter نصًا عاديًا · Ctrl+P للتثبيت · Shift+Del للحذف
cb-menu-paste = لصق
cb-menu-paste-plain = لصق كنص عادي
cb-menu-pin = تثبيت
cb-menu-unpin = إلغاء التثبيت
cb-menu-delete = حذف
cb-menu-clear = مسح العناصر غير المثبّتة
cb-kind-text = نص
cb-kind-rich = نص منسّق
cb-kind-image = صورة
cb-kind-files = { $n ->
    [zero] لا ملفات
    [one] ملف واحد
    [two] ملفان
    [few] { $n } ملفات
   *[other] { $n } ملف
}
cb-image-title = صورة { $width } × { $height }
cb-age-now = الآن
cb-age-minutes = { $n ->
    [one] منذ دقيقة
    [two] منذ دقيقتين
    [few] منذ { $n } دقائق
   *[other] منذ { $n } دقيقة
}
cb-age-hours = { $n ->
    [one] منذ ساعة
    [two] منذ ساعتين
    [few] منذ { $n } ساعات
   *[other] منذ { $n } ساعة
}
cb-age-days = { $n ->
    [one] منذ يوم
    [two] منذ يومين
    [few] منذ { $n } أيام
   *[other] منذ { $n } يومًا
}
cb-from-device = من { $name }
cb-stack-collecting = حزمة اللصق: انسخ العناصر ثم الصقها واحدًا تلو الآخر بـ Ctrl+V · Esc للإنهاء
cb-stack-count = { $n ->
    [zero] حزمة اللصق: لا عناصر متبقية · Esc للإنهاء
    [one] حزمة اللصق: بقي عنصر واحد · Esc للإنهاء
    [two] حزمة اللصق: بقي عنصران · Esc للإنهاء
    [few] حزمة اللصق: بقيت { $n } عناصر · Esc للإنهاء
   *[other] حزمة اللصق: بقي { $n } عنصرًا · Esc للإنهاء
}


## استرجاع النوافذ المغلقة

uc-tray-reopen = إعادة فتح آخر نافذة مغلقة
uc-tray-list = النوافذ المغلقة مؤخرًا…
uc-list-empty = لا توجد نوافذ مغلقة بعد
uc-list-clear = مسح القائمة
uc-list-admin = مسؤول
uc-confirm-elevated-title = التشغيل بصلاحيات المسؤول؟
uc-confirm-elevated-body = كان { $app } يعمل بصلاحيات المسؤول. هل تريد تشغيله مجددًا بصلاحيات المسؤول؟ سيطلب Windows الإذن.

## خريطة المساحة

dm-tray-open = خريطة المساحة
dm-shell-verb = تحليل المساحة باستخدام Samtix

## من يحتل هذا المنفذ؟

pi-tray-open = من يحتل هذا المنفذ؟

## المؤقتات

tm-tray-open = المؤقتات
tm-notify-title = مؤقتات Samtix
tm-notify-countdown = انتهى مؤقت { $duration }.
tm-notify-work-done = انتهت جلسة التركيز. حان وقت الاستراحة.
tm-notify-break-done = انتهت الاستراحة. هل أنت مستعد للتركيز؟
tm-notify-cycle-done = اكتملت دورة بومودورو. أحسنت!

## Recipes

rc-stopped = توقفت الوصفة عند الخطوة { $step }.
rc-image-saved = حُفظت الصورة: { $file }
rc-image-copied = نُسخت الصورة. الصقها في أي مكان.
rc-image-ready = التُقطت الشاشة.

## درج الإفلات

ds-tray-open = درج الإفلات
ds-count =
    { $n ->
        [zero] لا عناصر
        [one] عنصر واحد
        [two] عنصران
        [few] { $n } عناصر
        [many] { $n } عنصرًا
       *[other] { $n } عنصر
    }
ds-empty = أفلت الملفات هنا
ds-drop-here = أفلِت لإضافتها إلى الدرج
ds-clear = إفراغ الدرج
ds-close = إغلاق
ds-drag-all = اسحب كل العناصر
ds-remove = إزالة من الدرج
ds-name-text = نص
ds-name-link = رابط
ds-name-image = صورة
ds-name-file = ملف

## System Info

si-tray-open = معلومات الجهاز
si-tray-bar = شريط الأداء

## Performance bar (native window inside the runner)

pb-cpu = المعالج
pb-memory = الذاكرة
pb-memory-detail = الذاكرة: { $used } من { $total } GB
pb-gpu = كرت الشاشة
pb-disk = القرص
pb-gpu-temp = حرارة كرت الشاشة
pb-disk-temp = حرارة القرص (الأعلى)
pb-download = التنزيل
pb-upload = ↑ { $value }
pb-upload-title = الرفع
pb-kbps = { $value } Kbps
pb-mbps = { $value } Mbps
pb-gbps = { $value } Gbps
pb-nothing = اختر القراءات من الإعدادات
pb-close = إغلاق شريط الأداء
