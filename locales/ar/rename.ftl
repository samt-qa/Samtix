## نافذة إعادة التسمية بالجملة (apps/rename-ui، المرحلة 4)

ru-title = إعادة التسمية بالجملة

## البحث والاستبدال

ru-group-search = البحث والاستبدال
ru-search = ابحث عن
ru-search-placeholder = نص أو نمط للبحث
ru-replace = استبدل بـ
ru-replace-placeholder = النص الجديد (اتركه فارغًا للحذف)
ru-use-regex = استخدام التعابير النمطية
ru-match-all = كل التطابقات
ru-case-sensitive = مطابقة حالة الأحرف

## النطاق

ru-group-apply = التطبيق على
ru-apply-both = الاسم والامتداد
ru-apply-name = الاسم فقط
ru-apply-ext = الامتداد فقط
ru-group-include = تضمين
ru-include-files = الملفات
ru-include-folders = المجلدات
ru-include-subfolders = محتوى المجلدات الفرعية
ru-subfolder-levels = مستويات المجلدات الفرعية
ru-subfolder-levels-hint = 1 = ما بداخل المجلدات المضافة مباشرةً فقط.
ru-levels-all = كل المستويات
ru-levels-count =
    { $count ->
        [zero] بلا مستويات
        [one] مستوى واحد
        [two] مستويان
        [few] { $count } مستويات
       *[other] { $count } مستوى
    }

## حالة الأحرف

ru-group-case = حالة الأحرف
ru-case-none = كما هي
ru-case-upper = أحرف كبيرة (UPPERCASE)
ru-case-lower = أحرف صغيرة (lowercase)
ru-case-title = أسلوب العناوين (Title Case)
ru-case-capitalize = أول حرف من كل كلمة (Capitalize Each Word)
ru-case-sentence = أول حرف فقط (Sentence case)

## العربية

ru-group-arabic = العربية
ru-ar-tashkeel = إزالة التشكيل
ru-ar-tatweel = إزالة التطويل (ـ)
ru-ar-hamza = توحيد الهمزات (أ إ آ ← ا)
ru-ar-taa = التاء المربوطة إلى هاء (ة ← ه)
ru-ar-alef-maqsura = الألف المقصورة إلى ياء (ى ← ي)
ru-ar-digits = الأرقام
ru-digits-keep = كما هي
ru-digits-western = إلى الأرقام العربية الغربية (٠١٢ ← 012)
ru-digits-indic = إلى الأرقام الهندية (012 ← ٠١٢)

## التواريخ

ru-group-dates = التواريخ
ru-time-source = متغيرات التاريخ تستخدم
ru-time-modified = تاريخ التعديل
ru-time-created = تاريخ الإنشاء
ru-date-names = أسماء الأشهر والأيام
ru-names-en = بالإنجليزية
ru-names-ar = بالعربية

## مرجع سريع

ru-help-title = مرجع سريع
ru-help-counter = عدّاد: البداية، والخطوة، والأصفار البادئة
ru-help-dates = السنة، الشهر، اليوم، الساعة (24)، الدقيقة، الثانية
ru-help-names = اسم الشهر، اسم اليوم
ru-help-capture = مجموعة الالتقاط الأولى في التعبير النمطي
ru-help-dollar = علامة الدولار نفسها

## المعاينة

ru-col-current = الاسم الحالي
ru-col-new = الاسم الجديد
ru-select-all = تحديد الكل
ru-filter = العرض
ru-filter-all = كل العناصر
ru-filter-changed = المتغيّر فقط
ru-count-total = العناصر: { $count }
ru-count-rename = ستتغيّر: { $count }
ru-count-conflicts = تعارضات: { $count }
ru-add-files = إضافة ملفات
ru-add-folder = إضافة مجلد
ru-paste = لصق
ru-create-folders = إنشاء مجلدات
ru-create-folders-hint = إنشاء مجلدات جديدة كثيرة دفعة واحدة
ru-paste-hint = إضافة الملفات والمجلدات المنسوخة في مستكشف الملفات (Ctrl+V)
ru-paste-empty = لا توجد في الحافظة ملفات أو مجلدات أو مسارات لإضافتها.
ru-scanning = جارٍ قراءة المجلدات…
ru-limit-hit = تتسع القائمة لـ { $limit } عنصر على الأكثر، لذلك لم تُضَف بعض العناصر.
ru-drop-title = أفلِت للإضافة
ru-drop-hint = ملفات ومجلدات بكل ما بداخلها
ru-empty-drop = يمكنك أيضًا سحب الملفات والمجلدات وإفلاتها هنا.
ru-empty-paste = أو انسخها في مستكشف الملفات ثم اضغط Ctrl+V هنا.
ru-expand = توسيع
ru-collapse = طيّ
ru-expand-all = توسيع الكل
ru-collapse-all = طيّ الكل
ru-folder-items =
    { $count ->
        [zero] لا عناصر بداخله
        [one] عنصر واحد بداخله
        [two] عنصران بداخله
        [few] { $count } عناصر بداخله
        [many] { $count } عنصرًا بداخله
       *[other] { $count } عنصر بداخله
    }
ru-folder = مجلد
ru-file = ملف
ru-empty = انقر بالزر الأيمن على ملفات أو مجلدات في مستكشف الملفات واختر «إعادة التسمية بـ Samtix»، أو أضفها من هنا.
ru-no-match = لا يطابق أي عنصر. غيّر عبارة البحث أو الخيارات.
ru-regex-error = تعبير نمطي غير صالح: { $error }

## التعارضات

ru-conflict-empty = الاسم الجديد فارغ
ru-conflict-invalid_char = يحتوي على حرف لا يسمح به ويندوز (< > : " / \ | ? *)
ru-conflict-reserved_name = اسم محجوز في ويندوز (CON، PRN، AUX، NUL، COM1، LPT1…)
ru-conflict-dot_name = «.» و«..» ليسا اسمين صالحين
ru-conflict-path_too_long = المسار الكامل سيكون أطول من المسموح
ru-conflict-duplicate = عنصر آخر سيأخذ الاسم نفسه
ru-conflict-exists = يوجد ملف أو مجلد بهذا الاسم مسبقًا

## الإجراءات

ru-rename = إعادة التسمية
ru-renaming = جارٍ إعادة التسمية…
ru-undo = التراجع عن آخر إعادة تسمية
ru-done = أُعيدت تسمية { $count } من العناصر.
ru-undone = استُعيد { $count } من الأسماء.
ru-failed = تعذّر تغيير { $count } من العناصر. أول خطأ: { $error }
ru-error = حدث خطأ: { $error }
