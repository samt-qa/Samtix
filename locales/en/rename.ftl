## Bulk Rename window (apps/rename-ui, Phase 4)

ru-title = Bulk Rename

## Search and replace

ru-group-search = Search and replace
ru-search = Search for
ru-search-placeholder = Text or pattern to find
ru-replace = Replace with
ru-replace-placeholder = New text (leave empty to remove)
ru-use-regex = Use regular expressions
ru-match-all = Match all occurrences
ru-case-sensitive = Case sensitive

## Scope

ru-group-apply = Apply to
ru-apply-both = Name and extension
ru-apply-name = Name only
ru-apply-ext = Extension only
ru-group-include = Include
ru-include-files = Files
ru-include-folders = Folders
ru-include-subfolders = Items inside subfolders
ru-subfolder-levels = Subfolder levels
ru-subfolder-levels-hint = 1 = only what is directly inside the folders you added.
ru-levels-all = All levels
ru-levels-count =
    { $count ->
        [one] { $count } level
       *[other] { $count } levels
    }

## Text case

ru-group-case = Text case
ru-case-none = Keep as is
ru-case-upper = UPPERCASE
ru-case-lower = lowercase
ru-case-title = Title Case
ru-case-capitalize = Capitalize Each Word
ru-case-sentence = Sentence case

## Arabic

ru-group-arabic = Arabic
ru-ar-tashkeel = Remove diacritics (tashkeel)
ru-ar-tatweel = Remove tatweel (ـ)
ru-ar-hamza = Unify alef forms (أ إ آ → ا)
ru-ar-taa = Taa marbuta to haa (ة → ه)
ru-ar-alef-maqsura = Alef maqsura to yaa (ى → ي)
ru-ar-digits = Digits
ru-digits-keep = Keep as they are
ru-digits-western = To Western (٠١٢ → 012)
ru-digits-indic = To Arabic-Indic (012 → ٠١٢)

## Dates

ru-group-dates = Dates
ru-time-source = Date variables use
ru-time-modified = Date modified
ru-time-created = Date created
ru-date-names = Month and day names
ru-names-en = English
ru-names-ar = Arabic

## Cheat sheet

ru-help-title = Cheat sheet
ru-help-counter = Counter: start, step, zero padding
ru-help-dates = Year, month, day, hour (24 h), minute, second
ru-help-names = Month name, day name
ru-help-capture = Regex capture group 1
ru-help-dollar = A literal dollar sign

## Preview

ru-col-current = Current name
ru-col-new = New name
ru-select-all = Select all
ru-filter = Show
ru-filter-all = All items
ru-filter-changed = Renamed only
ru-count-total = Items: { $count }
ru-count-rename = To rename: { $count }
ru-count-conflicts = Conflicts: { $count }
ru-add-files = Add files
ru-add-folder = Add folder
ru-paste = Paste
ru-create-folders = Create folders
ru-create-folders-hint = Create many new folders at once
ru-paste-hint = Add files and folders copied in File Explorer (Ctrl+V)
ru-paste-empty = The clipboard has no files, folders or paths to add.
ru-scanning = Reading folders…
ru-limit-hit = The list holds at most { $limit } items, so some items were not added.
ru-drop-title = Drop to add
ru-drop-hint = Files and folders, with everything inside them
ru-empty-drop = You can also drop files and folders here.
ru-empty-paste = Or copy them in File Explorer and press Ctrl+V here.
ru-expand = Expand
ru-collapse = Collapse
ru-expand-all = Expand all
ru-collapse-all = Collapse all
ru-folder-items =
    { $count ->
        [one] { $count } item inside
       *[other] { $count } items inside
    }
ru-folder = Folder
ru-file = File
ru-empty = Right-click files or folders in File Explorer and choose “Rename with Samtix”, or add them here.
ru-no-match = No item matches. Change the search or the options.
ru-regex-error = Invalid regular expression: { $error }

## Conflicts

ru-conflict-empty = The new name is empty
ru-conflict-invalid_char = Contains a character Windows does not allow (< > : " / \ | ? *)
ru-conflict-reserved_name = Reserved by Windows (CON, PRN, AUX, NUL, COM1, LPT1…)
ru-conflict-dot_name = “.” and “..” are not valid names
ru-conflict-path_too_long = The full path would be too long
ru-conflict-duplicate = Another item gets the same name
ru-conflict-exists = A file or folder with this name already exists

## Actions

ru-rename = Rename
ru-renaming = Renaming…
ru-undo = Undo last rename
ru-done = Renamed { $count } items.
ru-undone = Restored { $count } names.
ru-failed = { $count } items could not be changed. First error: { $error }
ru-error = Something went wrong: { $error }
