"""Run with python -m desktop. Screen access starts only after a visible selection."""
import shutil
import sys
import tempfile
from pathlib import Path

from PIL import Image
from PySide6.QtCore import Qt, QRect, QTimer, Signal
from PySide6.QtGui import QColor, QCursor, QImage, QPainter, QPixmap
from PySide6.QtWidgets import (
    QApplication, QDialog, QFileDialog, QGraphicsScene, QGraphicsView,
    QHBoxLayout, QLabel, QMessageBox, QPushButton, QVBoxLayout, QWidget,
)

from .stitch import Stitcher, inspect_png, stitch_files

STYLE = """
QWidget {background:#101b26;color:#e9f2f4;font-size:14px;}
QLabel#title {font-size:23px;font-weight:600;}
QLabel#note {color:#a7bdc9;}
QPushButton {background:#243746;border:1px solid #3a5060;border-radius:8px;padding:9px 16px;}
QPushButton:hover {background:#345065;}
QPushButton:disabled {color:#657786;}
QPushButton#primary {background:#8be5c5;color:#102926;font-weight:600;border:0;}
QGraphicsView {background:#0a121b;border:1px solid #314553;border-radius:10px;}
"""


def button(row, title, action, primary=False):
    widget = QPushButton(title)
    if primary:
        widget.setObjectName("primary")
    widget.clicked.connect(action)
    row.addWidget(widget)
    return widget


class Selector(QDialog):
    def __init__(self, screen):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setGeometry(screen.geometry())
        self.setCursor(Qt.CrossCursor)
        self.region = QRect()
        self.start = None

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.fillRect(self.rect(), QColor(6, 21, 32, 128))
        painter.setPen(QColor("#99ffe0"))
        if self.region.isValid():
            painter.setCompositionMode(QPainter.CompositionMode_Clear)
            painter.fillRect(self.region, Qt.transparent)
            painter.setCompositionMode(QPainter.CompositionMode_SourceOver)
            painter.drawRect(self.region.adjusted(0, 0, -1, -1))
        painter.drawText(26, 38, "框选滚动区域，给控制条留出空间。Esc 取消。")
        painter.end()

    def mousePressEvent(self, event):
        if event.button() == Qt.RightButton:
            self.reject()
        else:
            self.start = event.position().toPoint()

    def mouseMoveEvent(self, event):
        if self.start is not None:
            self.region = QRect(self.start, event.position().toPoint()).normalized().intersected(self.rect())
            self.update()

    def mouseReleaseEvent(self, event):
        self.mouseMoveEvent(event)
        if min(self.region.width(), self.region.height()) >= 64:
            self.accept()
        else:
            self.start = None


def grab(screen, region):
    pixmap = screen.grabWindow(0, region.x(), region.y(), region.width(), region.height())
    if pixmap.isNull():
        raise OSError("选区不可读取，请检查系统录屏权限")
    image = pixmap.toImage().convertToFormat(QImage.Format_RGB888)
    return Image.frombytes("RGB", (image.width(), image.height()), image.constBits().tobytes(),
                           "raw", "RGB", image.bytesPerLine(), 1)


class Recording(QDialog):
    def __init__(self, screen, area, output, source=grab):
        super().__init__(None, Qt.WindowStaysOnTopHint | Qt.Tool | Qt.FramelessWindowHint)
        self.screen, self.area, self.source = screen, area, source
        self.output, self.engine, self.partial = output, None, False
        self.reason = ""
        self.setStyleSheet(STYLE)
        row = QHBoxLayout(self)
        self.label = QLabel("选区已就绪")
        self.label.setFixedWidth(208)
        row.addWidget(self.label)
        self.toggle = button(row, "开始", self.toggle_capture, True)
        button(row, "取消", self.reject)
        self.timer = QTimer(self)
        self.timer.timeout.connect(self.tick)

    def position_bar(self, bounds):
        self.adjustSize()
        for x, y in [(0, 0), (0, bounds.height() - self.height()),
                     (bounds.width() - self.width(), 0),
                     (bounds.width() - self.width(), bounds.height() - self.height())]:
            rect = QRect(x, y, self.width(), self.height())
            if not self.area.intersects(rect):
                self.move(bounds.topLeft() + rect.topLeft())
                return True
        return False

    def toggle_capture(self):
        try:
            if self.engine is None:
                self.engine = Stitcher(self.output)
                self.toggle.setText("完成")
                self.timer.start(125)
                self.tick()
                return
            self.timer.stop()
            self.engine.finish()
            self.accept()
        except (OSError, ValueError) as error:
            self.reason = str(error)
            self.reject()

    def tick(self):
        try:
            result = self.engine.push(self.source(self.screen, self.area))
        except (OSError, ValueError) as error:
            self.reason = str(error)
            self.reject()
            return
        self.partial = result.status == "GapDetected"
        self.label.setText("未接上，请慢慢拖回上一屏" if self.partial else
                           f"{result.frames} 帧    {result.width} × {result.height}")
        self.toggle.setText("保存已截" if self.partial else "完成")

    def done(self, code):
        self.timer.stop()
        if self.engine is not None:
            self.engine.cancel()
        super().done(code)


class Window(QWidget):
    def __init__(self, folder, requested=None):
        super().__init__()
        self.folder, self.requested = folder, requested
        self.image = None
        self.setWindowTitle("LongScreenshot")
        self.resize(920, 680)
        self.setStyleSheet(STYLE)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(24, 24, 24, 22)
        layout.setSpacing(14)
        header = QHBoxLayout()
        title = QLabel("长截图")
        title.setObjectName("title")
        header.addWidget(title)
        header.addStretch()
        if not requested:
            button(header, "打开手机原图", self.open_image)
            button(header, "导入分帧", self.open_frames)
        button(header, "框选截图", self.capture, True)
        layout.addLayout(header)
        self.scene = QGraphicsScene(self)
        self.preview = QGraphicsView(self.scene)
        self.preview.setDragMode(QGraphicsView.ScrollHandDrag)
        self.scene.addText("Agent 请求一张截图，只有确认保存后才会返回。" if requested else
                           "框选要滚动的区域，或打开手机分享的原始 PNG。").setDefaultTextColor(QColor("#acd3ce"))
        layout.addWidget(self.preview)
        footer = QHBoxLayout()
        self.status = QLabel("仅在点击开始后采集选区 · 手动滚动")
        self.status.setObjectName("note")
        footer.addWidget(self.status, 1)
        button(footer, "全图", self.overview)
        button(footer, "阅读", self.read)
        self.save = button(footer, "确认交给 Agent" if requested else "另存 PNG", self.export, True)
        self.save.setEnabled(False)
        layout.addLayout(footer)

    def show_image(self, path):
        info = inspect_png(path)
        bitmap = QPixmap(str(path))
        if bitmap.isNull():
            raise ValueError("无法载入这张 PNG")
        self.image = path
        self.scene.clear()
        self.scene.addPixmap(bitmap)
        self.scene.setSceneRect(self.scene.itemsBoundingRect())
        state = {True: "仅已截部分", False: "已接续", None: "无拼接信息"}[info["partial"]]
        self.status.setText(f"{info['width']} × {info['height']}  ·  {state}")
        self.save.setEnabled(True)
        self.read()

    def overview(self):
        if self.image:
            self.preview.fitInView(self.scene.sceneRect(), Qt.KeepAspectRatio)

    def read(self):
        if self.image:
            rect = self.scene.sceneRect()
            scale = min(1.5, max((self.preview.width()-20) / rect.width(),
                                 (self.preview.height()-20) / rect.height()))
            self.preview.resetTransform()
            self.preview.scale(scale, scale)
            self.preview.horizontalScrollBar().setValue(0)
            self.preview.verticalScrollBar().setValue(0)

    def capture(self):
        screen = QApplication.screenAt(QCursor.pos()) or self.screen()
        self.hide()
        try:
            selector = Selector(screen)
            if not selector.exec():
                return
            target = self.folder / "capture.png"
            controls = Recording(screen, selector.region, target)
            if not controls.position_bar(screen.geometry()):
                self.status.setText("请在选区外给控制条留出约 70 像素的上下边距")
                return
            if controls.exec():
                self.show_image(target)
            elif controls.reason:
                self.status.setText("未能采集。请检查系统权限和拼接内核。")
        except (OSError, ValueError):
            self.status.setText("截图失败，请重新选择")
        finally:
            self.show()

    def open_image(self):
        name, _ = QFileDialog.getOpenFileName(self, "打开长图", "", "PNG (*.png)")
        if name:
            try:
                self.show_image(Path(name))
            except (OSError, ValueError):
                self.status.setText("无法读取这张 PNG")

    def open_frames(self):
        files, _ = QFileDialog.getOpenFileNames(self, "按拼接顺序选择", "", "PNG (*.png)")
        if not files:
            return
        try:
            target = self.folder / "joined.png"
            stitch_files([Path(f) for f in files], target)
            self.show_image(target)
        except ValueError as error:
            self.status.setText(str(error))
        except OSError:
            self.status.setText("请检查所选文件和本机拼接内核")

    def export(self):
        if self.requested:
            target = self.requested
        else:
            name, _ = QFileDialog.getSaveFileName(self, "保存长图", "LongScreenshot.png", "PNG (*.png)")
            if not name:
                return
            target = Path(name)
        try:
            if self.requested:
                with self.image.open("rb") as source, target.open("xb") as dest:
                    shutil.copyfileobj(source, dest)
                self.close()
            elif self.image.resolve() != target.resolve():
                shutil.copyfile(self.image, target)
                self.status.setText("已保存原始 PNG")
        except OSError:
            self.status.setText("未能写入，请重新选择保存位置")


def main(requested=None):
    app = QApplication(sys.argv[:1])
    with tempfile.TemporaryDirectory() as folder:
        window = Window(Path(folder), requested)
        window.show()
        app.exec()
