## نافذة إنشاء المجلدات (apps/rename-ui، folders.html)

qf-title = إنشاء مجلدات

## المجلد الهدف

qf-target = الإنشاء داخل
qf-target-choose = اختيار…
qf-target-none = لم يُختر مجلد بعد
qf-target-missing = هذا المجلد غير موجود.

## المحرّر

qf-editor = المجلدات المطلوب إنشاؤها
qf-editor-hint = مجلد في كل سطر. أزِح السطر (بـ Tab أو مسافات) أو استخدم / لوضعه داخل المجلد الذي فوقه.
qf-placeholder =
    مشروع
      صور
      فيديو
    تقارير/2026/الربع الأول
qf-series = توسيع السلاسل مثل { "⁦{1..10}⁩" }
qf-help-title = السلاسل وأمثلة عليها
qf-help-numbers = الأرقام من 1 إلى 10
qf-help-padding = بأصفار بادئة: 01، 02 … 12
qf-help-step = بخطوة: 0، 10، 20 … 100
qf-help-letters = حروف (أبجدية عربية أو إنجليزية)
qf-help-list = قائمة أسماء
qf-help-combine = كل سنة مع كل شهر
qf-help-path = مجلدات داخل مجلدات في سطر واحد
qf-insert = إدراج…
qf-snippet-numbers = الأرقام 1–10
qf-snippet-month_numbers = الأشهر بالأرقام (01–12)
qf-snippet-month_names = أسماء الأشهر
qf-snippet-day_numbers = أيام الشهر (01–31)
qf-snippet-weekdays = أسماء أيام الأسبوع
qf-snippet-years = السنوات (هذه السنة والسنتان التاليتان)
qf-snippet-today = تاريخ اليوم

## القوالب

qf-templates = استخدام قالب…
qf-template-builtin = مدمجة
qf-template-saved = محفوظة
qf-template-save = حفظ كقالب
qf-template-name = اسم القالب
qf-template-save-confirm = حفظ
qf-template-cancel = إلغاء
qf-template-delete = حذف القالب
qf-template-saved-msg = حُفظ القالب «{ $name }».
qf-template-deleted-msg = حُذف القالب «{ $name }».
qf-tpl-design = مشروع تصميم
qf-tpl-course = مقرر دراسي بوحدات
qf-tpl-year = اثنا عشر شهرًا
qf-tpl-clients = العملاء

## اللصق والنسخ

qf-paste-list = لصق قائمة
qf-paste-hint = الصق صفوفًا منسوخة من Excel أو من ملف نصي. كل صف مجلد، وخلايا الصف الواحد يدخل بعضها في بعض، والخلايا الفارغة في أول الصف تضعه داخل الصف الذي فوقه.
qf-paste-empty = لا يوجد نص في الحافظة.
qf-copy-structure = نسخ بنية مجلد…
qf-copy-hint = ينسخ مجلدات مجلدٍ موجود (دون الملفات) إلى القائمة.
qf-copied =
    { $count ->
        [zero] لم يُنسخ أي مجلد.
        [one] نُسخ مجلد واحد.
        [two] نُسخ مجلدان.
        [few] نُسخت { $count } مجلدات.
        [many] نُسخ { $count } مجلدًا.
       *[other] نُسخ { $count } مجلد.
    }
qf-copied-truncated = نُسخت أول { $count } مجلد فقط.

## المعاينة

qf-preview = المعاينة
qf-count-create = للإنشاء: { $count }
qf-count-exists = موجودة مسبقًا: { $count }
qf-count-invalid = مشكلات: { $count }
qf-status-exists = موجود
qf-problem-empty = الاسم فارغ
qf-problem-invalid_char = يحتوي على حرف لا يسمح به ويندوز (< > : " / \ | ? *)
qf-problem-reserved_name = اسم محجوز في ويندوز (CON، PRN، AUX، NUL، COM1، LPT1…)
qf-problem-dot_name = «.» و«..» ليسا اسمين صالحين
qf-problem-path_too_long = المسار الكامل سيكون أطول من المسموح
qf-problem-trailing_dot_space = يحذف ويندوز النقاط والمسافات من آخر الاسم
qf-problem-parent_invalid = لا يمكن إنشاء المجلد الذي فوقه
qf-problem-file_exists = يوجد ملف بهذا الاسم مسبقًا
qf-too-many = أكثر من { $limit } مجلد. استخدم سلاسل أصغر.
qf-empty-preview = اكتب أسماء المجلدات لتظهر هنا.

## الإجراءات

qf-open-after = فتح المجلد بعد الإنشاء
qf-create = إنشاء المجلدات
qf-creating = جارٍ الإنشاء…
qf-shortcut-hint = Ctrl+Enter ينشئ المجلدات.
qf-done =
    { $count ->
        [zero] لم يُنشأ أي مجلد.
        [one] أُنشئ مجلد واحد.
        [two] أُنشئ مجلدان.
        [few] أُنشئت { $count } مجلدات.
        [many] أُنشئ { $count } مجلدًا.
       *[other] أُنشئ { $count } مجلد.
    }
qf-failed = تعذّر إنشاء { $count } من المجلدات. أول خطأ: { $error }
qf-undo = التراجع عن آخر إنشاء
qf-undone =
    { $count ->
        [zero] لم يُحذف أي مجلد.
        [one] حُذف مجلد واحد.
        [two] حُذف مجلدان.
        [few] حُذفت { $count } مجلدات.
        [many] حُذف { $count } مجلدًا.
       *[other] حُذف { $count } مجلد.
    }
qf-undo-kept = أُبقي على { $count } من المجلدات لأنها لم تعد فارغة.
qf-error = حدث خطأ: { $error }
