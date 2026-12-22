"""Hand tracking on its own thread: MediaPipe Hand Landmarker (21 joints per hand, up to 2 hands),
fully on this computer. Reads the camera's newest frame, publishes the newest result.
"""
import logging
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path

import cv2
import mediapipe as mp
from mediapipe.tasks.python import BaseOptions
from mediapipe.tasks.python import vision

from .camera import Camera, brightness, compensate, prepare
from .hands import Hand

log = logging.getLogger('veynor-hand.tracker')
MODEL = Path(__file__).resolve().parent.parent / 'models' / 'hand_landmarker.task'


@dataclass
class Result:
    t: float                       # camera timestamp of the frame (monotonic seconds)
    hands: list = field(default_factory=list)
    frame: object = None           # the prepared picture (only kept when the overlay wants it)
    light: float = 255.0
    infer_ms: float = 0.0
    seq: int = 0


class Tracker:
    def __init__(self, camera: Camera, settings, keep_frames=lambda: False):
        self.camera, self.settings, self.keep_frames = camera, settings, keep_frames
        if not MODEL.exists():
            raise FileNotFoundError(f'Hand model missing: {MODEL} (run install.sh)')
        options = vision.HandLandmarkerOptions(
            base_options=BaseOptions(model_asset_path=str(MODEL)),
            running_mode=vision.RunningMode.VIDEO,
            num_hands=2,
            min_hand_detection_confidence=settings.detect_confidence,
            min_hand_presence_confidence=settings.detect_confidence,
            min_tracking_confidence=settings.track_confidence)
        self.landmarker = vision.HandLandmarker.create_from_options(options)
        self.lock = threading.Lock()
        self.result = None
        self.seq = 0
        self.running = False
        self.thread = None
        self.fps = 0.0

    def start(self):
        self.running = True
        self.thread = threading.Thread(target=self._run, name='tracker', daemon=True)
        self.thread.start()

    def stop(self):
        self.running = False
        if self.thread:
            self.thread.join(timeout=2)
        self.landmarker.close()

    def _run(self):
        seen, last_ts, frames, since = -1, 0, 0, time.monotonic()
        while self.running:
            got = self.camera.latest(seen)
            if got is None:
                time.sleep(0.003)
                continue
            frame, stamp, seen = got
            s = self.settings
            frame = prepare(frame, s.mirror, s.rotation)
            light = brightness(frame)
            if s.lighting_compensation and light < s.dark_threshold:
                frame = compensate(frame)
            rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
            ts = max(last_ts + 1, int(stamp * 1000))          # VIDEO mode needs rising timestamps
            last_ts = ts
            t0 = time.monotonic()
            out = self.landmarker.detect_for_video(mp.Image(image_format=mp.ImageFormat.SRGB, data=rgb), ts)
            infer = (time.monotonic() - t0) * 1000
            hands = []
            for points, sides in zip(out.hand_landmarks or [], out.handedness or []):
                side = sides[0].category_name if sides else 'Right'
                hands.append(Hand([(p.x, p.y, p.z) for p in points], side, sides[0].score if sides else 1.0))
            self.seq += 1
            result = Result(t=stamp, hands=hands, frame=frame if self.keep_frames() else None, light=light, infer_ms=infer, seq=self.seq)
            with self.lock:
                self.result = result
            frames += 1
            now = time.monotonic()
            if now - since >= 1.0:
                self.fps, frames, since = frames / (now - since), 0, now

    def latest(self, after: int = -1):
        with self.lock:
            r = self.result
        return r if r and r.seq != after else None
