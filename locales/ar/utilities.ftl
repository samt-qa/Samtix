## Utilities windows (apps/utilities-ui): disk space map, port inspector, timers

## Shared

util-cancel = إلغاء
util-dismiss = إخفاء
util-unit-b = بايت
util-unit-kb = ك.ب
util-unit-mb = م.ب
util-unit-gb = ج.ب
util-unit-tb = ت.ب
util-unit-s = ث

## Disk space map

dm-window-title = خريطة المساحة
dm-pick-title = ماذا تريد أن يحلّل Samtix؟
dm-pick-hint = تلميح: انقر بزر الفأرة الأيمن على أي مجلد في المستكشف واختر «تحليل المساحة باستخدام Samtix».
dm-drive-free = { $free } متاحة من { $total }
dm-choose-folder = اختيار مجلد…
dm-refresh-drives = تحديث الأقراص
dm-new-scan = فحص جديد
dm-error-not-folder = ‏«{ $path }» ليس مجلدًا يمكن فحصه.
dm-scanning = جارٍ الفحص…
dm-stat-size = الحجم
dm-stat-files = الملفات
dm-stat-folders = المجلدات
dm-stat-time = الوقت
dm-cancel = إيقاف الفحص
dm-summary = { $files } ملف في { $folders } مجلد
dm-partial = جزئي (أُوقف الفحص)
dm-errors =
    { $count ->
        [one] تعذّرت قراءة عنصر واحد
        [two] تعذّرت قراءة عنصرين
       *[other] تعذّرت قراءة { $count } عنصر
    }
dm-errors-hint = المجلدات التي لم يسمح Windows لـ Samtix بفتحها تُحسب فارغة.
dm-breadcrumb = الموقع
dm-chart-label = نوع المخطط
dm-view-treemap = مستطيلات
dm-view-sunburst = حلقات
dm-up = مستوى للأعلى
dm-hint = انقر للتحديد، وانقر نقرًا مزدوجًا على مجلد لفتحه، وBackspace للرجوع.
dm-empty = هذا المجلد فارغ.
dm-others =
    { $count ->
        [one] عنصر أصغر
        [two] عنصران أصغر
       *[other] { $count } عناصر أصغر
    }
dm-select-hint = حدّد مجلدًا أو ملفًا لتنفيذ إجراء عليه.
dm-open = فتح
dm-reveal = إظهار في المستكشف
dm-recycle = نقل إلى سلة المحذوفات
dm-recycle-title = النقل إلى سلة المحذوفات؟
dm-recycle-body-folder = سيُنقل هذا المجلد وكل ما فيه إلى سلة المحذوفات:
dm-recycle-body-file = سيُنقل هذا الملف إلى سلة المحذوفات:
dm-recycle-size = الحجم: { $size }. يمكنك استعادته من سلة المحذوفات.
dm-recycled = نُقل «{ $name }» إلى سلة المحذوفات.
dm-recycle-failed = تعذّر النقل إلى سلة المحذوفات: { $error }
dm-tab-dirs = المجلدات
dm-tab-files = الملفات
dm-tab-types = الأنواع
dm-col-name = الاسم
dm-col-type = النوع
dm-col-size = الحجم
dm-col-files = الملفات
dm-no-extension = (بلا امتداد)

## Port inspector

pi-window-title = من يحتل هذا المنفذ؟
pi-search-label = البحث برقم المنفذ أو اسم العملية أو رقمها
pi-search-placeholder = المنفذ، مثل 3000
pi-listening-only = المستمعة فقط
pi-auto-refresh = تحديث كل { $seconds } ث
pi-refresh = تحديث
pi-restart-admin = إعادة التشغيل كمسؤول
pi-admin-hint = يُظهر مالك كل منفذ ويسمح بإنهاء العمليات المحمية. سيطلب Windows الإذن.
pi-admin-badge = مسؤول
pi-admin-declined = ما زال Samtix يعمل دون صلاحيات المسؤول.
pi-col-protocol = البروتوكول
pi-col-local = العنوان المحلي
pi-col-remote = العنوان البعيد
pi-col-state = الحالة
pi-col-process = العملية
pi-col-pid = رقم العملية
pi-col-actions = الإجراءات
pi-unknown-process = (غير معروفة)
pi-system = نظام
pi-kill = إنهاء العملية
pi-kill-title = إنهاء هذه العملية؟
pi-kill-body = ستُغلق { $name } (رقم العملية { $pid }) فورًا.
pi-kill-system-warning = هذه عملية من Windows أو النظام. قد يؤدي إنهاؤها إلى عدم استقرار Windows أو إغلاق جلستك.
pi-kill-unsaved = سيضيع أي عمل غير محفوظ فيها.
pi-killed = أُنهيت { $name } (رقم العملية { $pid }).
pi-kill-denied = لم يسمح Windows بإنهاء هذه العملية. أعد المحاولة كمسؤول.
pi-kill-gone = كانت العملية قد انتهت بالفعل.
pi-kill-refused = لا ينهي Samtix هذه العملية: فهي حرجة لـ Windows أو تغيّرت منذ تحميل القائمة.
pi-kill-failed = تعذّر إنهاء العملية: { $error }
pi-no-match = لا شيء يستخدم «{ $query }».
pi-empty = لا توجد منافذ تطابق عوامل التصفية.
pi-count = { $shown } من { $total } منفذ
pi-limited = بعض العمليات مخفية دون صلاحيات المسؤول.
pi-state-closed = مغلق
pi-state-listen = يستمع
pi-state-syn_sent = يتصل
pi-state-syn_received = يتصل
pi-state-established = متصل
pi-state-fin_wait1 = يُغلق
pi-state-fin_wait2 = يُغلق
pi-state-close_wait = يُغلق
pi-state-closing = يُغلق
pi-state-last_ack = يُغلق
pi-state-time_wait = بانتظار الإغلاق
pi-state-delete_tcb = يُغلق
pi-state-unknown = غير معروفة

## Timers

tm-window-title = المؤقتات
tm-tab-countdown = مؤقت
tm-tab-stopwatch = ساعة إيقاف
tm-tab-pomodoro = بومودورو
tm-phase-work = تركيز
tm-phase-short_break = استراحة قصيرة
tm-phase-long_break = استراحة طويلة
tm-cycle = { $done }/{ $total }
tm-minutes-short = { $n } د
tm-custom-label = مدة مخصصة
tm-custom-placeholder = 1:30
tm-custom-hint = دقائق، أو د:ث، أو مثل 1h30m. اضغط Enter للبدء.
tm-start = بدء
tm-pause = إيقاف مؤقت
tm-restart = إعادة البدء
tm-reset = إعادة ضبط
tm-skip = تخطٍّ
tm-add-minute = +{ $n } د
tm-compact = عرض مصغّر
tm-expand = عرض كامل
tm-close = إغلاق
tm-close-hint = إغلاق المؤقتات (تتوقف المؤقتات الجارية)
tm-click-through = تمرير النقرات
tm-click-through-hint = تذهب النقرات إلى النافذة التي تحتها. اضغط اختصار المؤقتات لاستعادتها.
