import argparse
import io
import subprocess
import sys
import tempfile
from pathlib import Path
from uuid import uuid4

from mcp.server.fastmcp import FastMCP, Image
from PIL import Image as Raster

from desktop.stitch import inspect_png, stitch_files


def build(root: Path, pixels: bool, capture: bool) -> FastMCP:
    root = root.resolve(strict=True)
    if not root.is_dir():
        raise ValueError("Choose an existing inbox")
    server = FastMCP("LongScreenshot")

    def source(name: str) -> Path:
        candidate = root / name
        if (not name or any(c in name for c in "/\\:") or candidate.name != name
                or candidate.suffix.lower() != ".png" or candidate.is_symlink()
                or not candidate.is_file() or candidate.resolve().parent != root):
            raise ValueError("Choose a PNG in the authorized inbox")
        return candidate

    def describe(path: Path) -> dict:
        try:
            return {"file": path.name, **inspect_png(path)}
        except (ValueError, OSError, SyntaxError):
            raise ValueError("Unreadable PNG") from None

    @server.tool()
    def inspect_capture(file: str) -> dict:
        """Read PNG dimensions and stitching status only. Null means unknown."""
        return describe(source(file))

    @server.tool()
    def stitch_captures(files: list[str]) -> dict:
        """Stitch overlapping PNG frames in given order. Never overwrite input."""
        inputs = [source(name) for name in files]
        with tempfile.TemporaryDirectory(dir=root) as directory:
            output = Path(directory) / "stitched.png"
            try:
                stitch_files(inputs, output)
            except (OSError, SyntaxError):
                raise ValueError("Check frames and native engine") from None
            result = root / f"stitched-{uuid4().hex}.png"
            output.rename(result)
        return describe(result)

    if pixels:
        @server.tool()
        def read_region(file: str, left: int, top: int, width: int, height: int) -> Image:
            """Return only the explicitly requested rectangle, up to 2048 pixels per side."""
            path = source(file)
            with Raster.open(path, formats=["PNG"]) as original:
                if (min(left, top) < 0 or min(width, height) <= 0 or max(width, height) > 2048
                        or left + width > original.width or top + height > original.height):
                    raise ValueError("Choose a rectangle inside the image")
                tile = original.crop((left, top, left+width, top+height))
                tile.info.clear()
                data = io.BytesIO()
                tile.save(data, format="PNG")
                return Image(data=data.getvalue(), format="png")

    if capture:
        @server.tool()
        def request_capture() -> dict:
            """Open a visible picker. User must select, start, finish and approve output."""
            target = root / f"approved-{uuid4().hex}.png"
            code = "import sys;from pathlib import Path;from desktop.window import main;main(Path(sys.argv[1]))"
            result = subprocess.run([sys.executable, "-c", code, str(target)],
                                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL)
            if result.returncode:
                raise ValueError("Desktop session unavailable")
            return describe(target) if target.exists() else {"cancelled": True}

    return server


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--inbox", type=Path, required=True)
    parser.add_argument("--allow-pixels", action="store_true")
    parser.add_argument("--allow-capture", action="store_true")
    opts = parser.parse_args()
    build(opts.inbox, opts.allow_pixels, opts.allow_capture).run(transport="stdio")
