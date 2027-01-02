"""Draw the Store screenshots: the app's own pages with sample data, in a
window frame with a caption. Nothing from this computer is shown.

Needs Microsoft Edge, and the development server (only it has sample data),
started in apps/settings:
    npx vite --port 5188 --host 127.0.0.1
then, in the repository root:
    python packaging/store/make-screenshots.py
"""

import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
BASE = "http://127.0.0.1:5188/"
OUT = Path("packaging/store/screenshots")
ICON = Path("packaging/store/assets/Square44x44Logo.targetsize-48.png")

# name, page, theme, window size, English caption, Arabic caption
SCENES = [
    ("1-home", "index.html?page=home", "light", (1400, 860),
     "Small tools for Windows, in one light app", "أدوات صغيرة لـWindows في تطبيق واحد خفيف"),
    ("2-rename", "rename.html?", "light", (1400, 860),
     "Rename many files at once and see the result first", "أعد تسمية ملفات كثيرة دفعة واحدة وشاهد النتيجة أولًا"),
    ("3-disk-map", "diskmap.html?path=D:%5C", "dark", (1400, 860),
     "See what takes up your disk space", "اعرف ما الذي يملأ القرص"),
    ("4-clipboard", "index.html?page=clipboard", "light", (1400, 860),
     "Clipboard history that stays on your PC", "سجل للحافظة يبقى على جهازك"),
    ("5-system-info", "sysinfo.html?", "dark", (1400, 860),
     "Your PC's details at a glance", "تفاصيل جهازك في لمحة"),
    ("6-color-editor", "index.html?page=color_picker_editor", "dark", (1400, 860),
     "Pick any color and copy it in the format you need", "التقط أي لون وانسخه بالصيغة التي تريدها"),
]

PAGE = """<!doctype html><html lang="{lang}" dir="{dir}"><meta charset="utf-8"><style>
body{{margin:0;width:1920px;height:1080px;overflow:hidden;background:linear-gradient(160deg,#8f1b40,#4e0a1f);
font-family:"Segoe UI Variable Display","Segoe UI",sans-serif;color:#fff;display:flex;flex-direction:column;align-items:center}}
h1{{font-size:46px;font-weight:600;margin:52px 0 38px;letter-spacing:0}}
.w{{border-radius:12px;overflow:hidden;box-shadow:0 30px 80px #0008;background:{bar}}}
.t{{height:36px;display:flex;align-items:center;gap:10px;padding:0 14px;font-size:13px;color:{ink}}}
.t img{{width:18px;height:18px}} .a{{display:block;width:{w}px;height:{h}px}}
</style><h1>{caption}</h1><div class="w"><div class="t"><img src="{icon}">Samtix</div>
<img class="a" src="{app}"></div></html>"""


def edge(url: str, out: Path, size: tuple[int, int]) -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        subprocess.run(
            [EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={profile}", "--no-first-run",
             "--hide-scrollbars", f"--window-size={size[0]},{size[1]}", "--virtual-time-budget=12000",
             f"--screenshot={out}", url],
            check=True, capture_output=True, timeout=60,
        )


def shoot(job):
    (name, page, theme, size, en, ar), lang = job
    dark = theme == "dark"
    sep = "" if page.endswith("?") else "&"
    out = (OUT / lang / f"{name}.png").resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        app, scene = Path(tmp) / "app.png", Path(tmp) / "scene.html"
        edge(f"{BASE}{page}{sep}lang={lang}&theme={theme}&store", app, size)
        scene.write_text(PAGE.format(
            lang=lang, dir="rtl" if lang == "ar" else "ltr",
            bar="#202020" if dark else "#f3f3f3", ink="#ddd" if dark else "#333",
            w=size[0], h=size[1], caption=en if lang == "en" else ar,
            icon=ICON.resolve().as_uri(), app=app.as_uri(),
        ), encoding="utf-8")
        edge(scene.as_uri(), out, (1920, 1080))
    return out


with ThreadPoolExecutor(3) as pool:
    for path in pool.map(shoot, [(s, lang) for lang in ("en", "ar") for s in SCENES]):
        print(path)
