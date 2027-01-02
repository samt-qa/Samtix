"""Draw the Store package logos from the app icon (needs Pillow).

Run from the repository root after the icon changes:
    python packaging/store/make-assets.py
"""

from pathlib import Path

from PIL import Image

ICONS = Path("apps/settings/src-tauri/icons")
OUT = Path("packaging/store/assets")

big = Image.open(ICONS / "icon.png").convert("RGBA")
big = big.crop(big.getbbox())


def drawn(size: int) -> Image.Image:
    """The icon at `size` px; the smallest sizes have their own drawing."""
    if size in (16, 24):
        ico = Image.open(ICONS / "icon.ico")
        ico.size = (size, size)
        return ico.convert("RGBA")
    return big.resize((size, size), Image.Resampling.LANCZOS)


def save(name: str, canvas: int, icon: int) -> None:
    im = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    at = (canvas - icon) // 2
    im.paste(drawn(icon), (at, at))
    im.save(OUT / name, optimize=True)


for scale in (100, 125, 150, 200, 400):
    k = scale / 100
    save(f"StoreLogo.scale-{scale}.png", round(50 * k), round(50 * k))
    save(f"Square44x44Logo.scale-{scale}.png", round(44 * k), round(44 * k))
    save(f"Square150x150Logo.scale-{scale}.png", round(150 * k), round(96 * k))
for size in (16, 24, 32, 48, 256):
    save(f"Square44x44Logo.targetsize-{size}.png", size, size)
    save(f"Square44x44Logo.targetsize-{size}_altform-unplated.png", size, size)
