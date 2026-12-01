## Quick Folders window (apps/rename-ui, folders.html)

qf-title = Create folders

## Target folder

qf-target = Create in
qf-target-choose = Choose…
qf-target-none = No folder chosen yet
qf-target-missing = This folder does not exist.

## Editor

qf-editor = Folders to create
qf-editor-hint = One folder per line. Indent a line (Tab or spaces) or use / to put it inside the folder above.
qf-placeholder =
    Project
      Images
      Videos
    Reports/2026/Q1
qf-series = Expand series such as { "{1..10}" }
qf-help-title = Series and examples
qf-help-numbers = Numbers from 1 to 10
qf-help-padding = Zero padded: 01, 02 … 12
qf-help-step = With a step: 0, 10, 20 … 100
qf-help-letters = Letters (English or Arabic alphabet)
qf-help-list = A list of names
qf-help-combine = Every year with every month
qf-help-path = Folders inside folders on one line
qf-insert = Insert…
qf-snippet-numbers = Numbers 1–10
qf-snippet-month_numbers = Months as numbers (01–12)
qf-snippet-month_names = Month names
qf-snippet-day_numbers = Days of the month (01–31)
qf-snippet-weekdays = Weekday names
qf-snippet-years = Years (this year and the next two)
qf-snippet-today = Today’s date

## Templates

qf-templates = Use a template…
qf-template-builtin = Built in
qf-template-saved = Saved
qf-template-save = Save as template
qf-template-name = Template name
qf-template-save-confirm = Save
qf-template-cancel = Cancel
qf-template-delete = Delete template
qf-template-saved-msg = Template “{ $name }” saved.
qf-template-deleted-msg = Template “{ $name }” deleted.
qf-tpl-design = Design project
qf-tpl-course = Course with units
qf-tpl-year = Twelve months
qf-tpl-clients = Clients

## Paste and copy

qf-paste-list = Paste list
qf-paste-hint = Paste rows copied from Excel or a text file. Each row is a folder; cells in a row go inside each other, and empty cells at the start of a row put it inside the row above.
qf-paste-empty = The clipboard has no text.
qf-copy-structure = Copy structure from…
qf-copy-hint = Copies the folders (not the files) of an existing folder into the list.
qf-copied =
    { $count ->
        [one] Copied { $count } folder.
       *[other] Copied { $count } folders.
    }
qf-copied-truncated = Only the first { $count } folders were copied.

## Preview

qf-preview = Preview
qf-count-create = To create: { $count }
qf-count-exists = Already there: { $count }
qf-count-invalid = Problems: { $count }
qf-status-exists = Exists
qf-problem-empty = The name is empty
qf-problem-invalid_char = Contains a character Windows does not allow (< > : " / \ | ? *)
qf-problem-reserved_name = Reserved by Windows (CON, PRN, AUX, NUL, COM1, LPT1…)
qf-problem-dot_name = “.” and “..” are not valid names
qf-problem-path_too_long = The full path would be too long
qf-problem-trailing_dot_space = Windows removes dots and spaces at the end of a name
qf-problem-parent_invalid = The folder above it cannot be created
qf-problem-file_exists = A file with this name already exists
qf-too-many = More than { $limit } folders. Use smaller series.
qf-empty-preview = Type folder names to see them here.

## Actions

qf-open-after = Open the folder after creating
qf-create = Create folders
qf-creating = Creating…
qf-shortcut-hint = Ctrl+Enter creates the folders.
qf-done =
    { $count ->
        [one] Created { $count } folder.
       *[other] Created { $count } folders.
    }
qf-failed = { $count } folders could not be created. First error: { $error }
qf-undo = Undo last create
qf-undone =
    { $count ->
        [one] Removed { $count } folder.
       *[other] Removed { $count } folders.
    }
qf-undo-kept = { $count } folders were kept because they are no longer empty.
qf-error = Something went wrong: { $error }
