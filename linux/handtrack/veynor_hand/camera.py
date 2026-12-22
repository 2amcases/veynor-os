"""Camera capture on its own thread. Keeps only the newest frame, so tracking never works on stale pictures.

The source is a device index ("0" -> /dev/video0, opened with V4L2) or a URL such as the Mac webcam
stream (http://192.168.64.1:8090/cam.mjpg). Stream sources reconnect by themselves.
"""
import logging
import threading
import time

import cv2

log = logging.getLogger('veynor-hand.camera')
ROTATIONS = {'cw': cv2.ROTATE_90_CLOCKWISE, 'ccw': cv2.ROTATE_90_COUNTERCLOCKWISE, '180': cv2.ROTATE_180}


class Camera:
    def __init__(self, source: str, width: int, height: int, fps: int):
        self.source, self.width, self.height, self.fps = source, width, height, fps
        self.lock = threading.Lock()
        self.frame = None
        self.stamp = 0.0
        self.count = 0
        self.error = ''
        self.running = False
        self.thread = None
        self.measured_fps = 0.0

    def _open(self):
        if self.source.isdigit():
            cap = cv2.VideoCapture(int(self.source), cv2.CAP_V4L2)
            if not cap.isOpened():
                cap = cv2.VideoCapture(int(self.source))
        else:
            cap = cv2.VideoCapture(self.source, cv2.CAP_FFMPEG)
        if cap.isOpened():
            cap.set(cv2.CAP_PROP_FRAME_WIDTH, self.width)
            cap.set(cv2.CAP_PROP_FRAME_HEIGHT, self.height)
            cap.set(cv2.CAP_PROP_FPS, self.fps)
            cap.set(cv2.CAP_PROP_BUFFERSIZE, 1)
        return cap

    def start(self):
        self.running = True
        self.thread = threading.Thread(target=self._run, name='camera', daemon=True)
        self.thread.start()

    def stop(self):
        self.running = False
        if self.thread:
            self.thread.join(timeout=2)

    def _run(self):
        cap, last_report, frames = None, time.monotonic(), 0
        while self.running:
            if cap is None or not cap.isOpened():
                cap = self._open()
                if not cap.isOpened():
                    self.error = f'Camera {self.source!r} not found or busy. Retrying…'
                    log.warning(self.error)
                    time.sleep(2)
                    continue
                self.error = ''
                log.info('camera %s opened', self.source)
            ok, frame = cap.read()
            if not ok or frame is None:
                self.error = 'Camera stopped sending pictures. Reconnecting…'
                cap.release()
                cap = None
                time.sleep(0.5)
                continue
            now = time.monotonic()
            with self.lock:
                self.frame, self.stamp = frame, now
                self.count += 1
            frames += 1
            if now - last_report >= 1.0:
                self.measured_fps = frames / (now - last_report)
                frames, last_report = 0, now
        if cap is not None:
            cap.release()          # the camera light goes out

    def latest(self, after: int = -1):
        """(frame, timestamp, count) for the newest frame, or None if none newer than `after`."""
        with self.lock:
            if self.frame is None or self.count == after:
                return None
            return self.frame, self.stamp, self.count


def prepare(frame, mirror: bool, rotation: str):
    if rotation in ROTATIONS:
        frame = cv2.rotate(frame, ROTATIONS[rotation])
    if mirror:
        frame = cv2.flip(frame, 1)
    return frame


def brightness(frame) -> float:
    small = cv2.resize(frame, (64, 48))
    return float(cv2.cvtColor(small, cv2.COLOR_BGR2GRAY).mean())


def compensate(frame):
    """Brighten a dim picture (CLAHE on the lightness channel) so the hand model can still see."""
    lab = cv2.cvtColor(frame, cv2.COLOR_BGR2LAB)
    l, a, b = cv2.split(lab)
    l = cv2.createCLAHE(clipLimit=3.0, tileGridSize=(8, 8)).apply(l)
    return cv2.cvtColor(cv2.merge((l, a, b)), cv2.COLOR_LAB2BGR)
