"""Shared desktop and tool adapter for the native stitching engine."""
import json
import os
import struct
import subprocess
from dataclasses import dataclass
from pathlib import Path

from PIL import Image

BIN = Path(__file__).resolve().parents[1] / "stitch-core" / "target" / "release" / (
    "longshot.exe" if os.name == "nt" else "longshot")


def inspect_png(path: Path) -> dict:
    with Image.open(path, formats=["PNG"]) as image:
        width, height = image.size
        raw = image.info.get("LongScreenshot", "")
        image.verify()
    result = {"width": width, "height": height, "partial": None}
    if isinstance(raw, str) and raw.startswith("{") and len(raw) <= 512:
        try:
            info = json.loads(raw)
        except ValueError:
            return result
        if (isinstance(info, dict) and info.get("version") == 1
                and type(info.get("partial")) is bool
                and type(info.get("frames")) is int and info["frames"] > 0
                and isinstance(info.get("extent"), list) and len(info["extent"]) == 4
                and all(type(n) is int for n in info["extent"])):
            result.update({k: info[k] for k in ("partial", "extent", "frames")})
    return result


@dataclass(frozen=True)
class Progress:
    status: str
    frames: int
    width: int
    height: int


class Stitcher:
    def __init__(self, destination: Path):
        self.destination = destination
        self.process = subprocess.Popen(
            [str(BIN), str(destination)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        self.size = None

    def push(self, image: Image.Image) -> Progress:
        if self.size and self.size != image.size:
            raise ValueError("分帧尺寸不一致，请使用同一选区")
        width, height = self.size = image.size
        if min(width, height) < 64 or max(width, height) > 16384 or width * height > 40_000_000:
            raise ValueError("请使用至少 64 × 64 且不超过 4000 万像素的选区")
        stream = self.process.stdin
        stream.write(struct.pack(">II", width, height))
        stream.write(image.convert("RGB").tobytes())
        stream.flush()
        fields = self.process.stdout.readline().split()
        if len(fields) != 4:
            raise OSError("拼接进程已结束")
        return Progress(fields[0].decode("ascii"), *map(int, fields[1:]))

    def finish(self) -> dict:
        self.process.communicate(bytes(8))
        if self.process.returncode:
            raise OSError("没有可导出的画面")
        return inspect_png(self.destination)

    def cancel(self):
        if self.process.poll() is None:
            self.process.terminate()
            self.process.communicate()


def stitch_files(paths: list[Path], destination: Path) -> dict:
    if len(paths) < 2:
        raise ValueError("请选择两张以上按顺序排列的分帧")
    engine = Stitcher(destination)
    try:
        for i, path in enumerate(paths, 1):
            with Image.open(path, formats=["PNG"]) as source:
                status = engine.push(source)
            if status.status == "GapDetected":
                raise ValueError(f"第 {i} 帧没有接上，请补充中间画面")
        return engine.finish()
    finally:
        engine.cancel()
