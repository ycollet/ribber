"""Regenerate icons using rsvg-convert, ImageMagick, and macOS iconutil."""

from pathlib import Path
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"


def render(size, destination):
    subprocess.run([
        "rsvg-convert", "--width", str(size), "--height", str(size),
        "--output", str(destination), str(ASSETS / "ribber.svg"),
    ], check=True)


def main():
    for size, filename in [
        (1024, "ribber.png"), (512, "ribber-512.png"), (256, "ribber-256.png"),
    ]:
        render(size, ASSETS / filename)
    subprocess.run([
        "magick", str(ASSETS / "ribber.png"),
        "-define", "icon:auto-resize=256,128,64,48,32,16", str(ASSETS / "ribber.ico"),
    ], check=True)
    with tempfile.TemporaryDirectory(prefix="ribber-icons-") as temporary:
        iconset = Path(temporary) / "ribber.iconset"
        iconset.mkdir()
        for size in [16, 32, 128, 256, 512]:
            render(size, iconset / f"icon_{size}x{size}.png")
            render(size * 2, iconset / f"icon_{size}x{size}@2x.png")
        subprocess.run([
            "iconutil", "--convert", "icns", "--output",
            str(ASSETS / "ribber.icns"), str(iconset),
        ], check=True)


if __name__ == "__main__":
    main()
