import asyncio
import base64
import io
import json
import random
import sys

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from PIL import Image


def test_stdio_permissions_and_native_stitch(tmp_path):
    root = tmp_path / "inbox"
    root.mkdir()
    original = Image.frombytes("RGB", (320, 880), random.Random(5).randbytes(320*880*3))
    original.crop((0, 0, 320, 640)).save(root / "one.png")
    original.crop((0, 240, 320, 880)).save(root / "two.png")
    original.save(tmp_path / "outside.png")

    async def check(pixels):
        args = ["-m", "agent", "--inbox", str(root)]
        if pixels:
            args.extend(["--allow-pixels", "--allow-capture"])
        params = StdioServerParameters(command=sys.executable, args=args)
        async with stdio_client(params) as streams, ClientSession(*streams) as session:
            await session.initialize()
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert ("request_capture" in names) is pixels
            assert ("read_region" in names) is pixels
            bad = await session.call_tool("inspect_capture", {"file": "../outside.png"})
            assert bad.isError
            call = await session.call_tool("stitch_captures", {"files": ["one.png", "two.png"]})
            assert not call.isError
            result = json.loads(call.content[0].text)
            assert result["height"] == 880 and result["partial"] is False
            assert result["file"] not in ("one.png", "two.png")
            inspection = await session.call_tool("inspect_capture", {"file": result["file"]})
            assert json.loads(inspection.content[0].text) == result
            if pixels:
                region = await session.call_tool("read_region", {
                    "file": result["file"], "left": 10, "top": 630, "width": 40, "height": 80})
                tile = Image.open(io.BytesIO(base64.b64decode(region.content[0].data)))
                assert tile.tobytes() == original.crop((10, 630, 50, 710)).tobytes()
                outside = await session.call_tool("read_region", {
                    "file": "one.png", "left": 0, "top": 500, "width": 200, "height": 300})
                assert outside.isError

    asyncio.run(check(False))
    asyncio.run(check(True))
