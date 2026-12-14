import random

from pytest import fixture, raises
from PIL import Image
from PySide6.QtCore import QRect
from PySide6.QtWidgets import QApplication

from desktop.stitch import Stitcher, inspect_png, stitch_files
from desktop.window import Recording, Window


@fixture
def mock_frames(tmp_path):
    canvas = Image.frombytes("RGB", (320, 1600), random.Random(27).randbytes(320*1600*3))
    files = []
    for offset in [0, 170, 350, 900]:
        path = tmp_path / f"frame-{offset}.png"
        canvas.crop((0, offset, 320, offset+640)).save(path)
        files.append(path)
    return canvas, files


def test_native_result_and_shared_metadata(mock_frames, tmp_path):
    canvas, paths = mock_frames
    output = tmp_path / "result.png"
    info = stitch_files(paths[:3], output)
    assert info == {"width": 320, "height": 990, "partial": False,
                    "extent": [0, 0, 0, 350], "frames": 3}
    with Image.open(output) as image:
        assert image.tobytes() == canvas.crop((0, 0, 320, 990)).tobytes()
    assert inspect_png(paths[0])["partial"] is None


def test_gap_refuses_offline_export_and_flags_live_result(mock_frames, tmp_path):
    _, paths = mock_frames
    output = tmp_path / "missing.png"
    with raises(ValueError, match="第 2 帧"):
        stitch_files([paths[0], paths[-1]], output)
    assert not output.exists()
    live = Stitcher(output)
    for path in [paths[0], paths[-1]]:
        with Image.open(path) as frame:
            live.push(frame)
    assert live.finish()["partial"] is True


def test_picker_cancel_recover_and_export_without_screen(mock_frames, tmp_path):
    app = QApplication.instance() or QApplication([])
    _, paths = mock_frames
    images = iter([paths[0], paths[-1], paths[1]])
    def mock_grab(*_):
        with Image.open(next(images)) as image:
            return image.copy()
    area = QRect(0, 95, 320, 640)
    output = tmp_path / "preview.png"
    bar = Recording(None, area, output, mock_grab)
    assert bar.position_bar(QRect(0, 0, 1024, 800))
    assert not output.exists()
    bar.toggle_capture()
    bar.tick()
    assert bar.partial
    bar.tick()
    assert not bar.partial
    bar.toggle_capture()
    assert inspect_png(output)["height"] == 810
    received = tmp_path / "confirmed.png"
    view = Window(tmp_path, received)
    view.show_image(output)
    view.overview()
    view.read()
    assert not received.exists()
    view.export()
    assert received.read_bytes() == output.read_bytes()
    cancel = Recording(None, area, tmp_path / "canceled.png", lambda *_: Image.new("RGB", (320, 640)))
    cancel.toggle_capture()
    cancel.reject()
    app.processEvents()
    assert not cancel.output.exists()
