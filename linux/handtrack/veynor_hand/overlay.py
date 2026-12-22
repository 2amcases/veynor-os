"""Debug overlay: the camera picture with a glowing hand skeleton, the gesture state, frame rate,
latency and a lighting warning. Keys (with the overlay focused): Q quit, F fullscreen,
H hide picture (skeleton only), P pause/resume, C calibrate.
"""
import cv2
import numpy as np

CONNECTIONS = [(0, 1), (1, 2), (2, 3), (3, 4), (0, 5), (5, 6), (6, 7), (7, 8), (5, 9), (9, 10), (10, 11), (11, 12),
               (9, 13), (13, 14), (14, 15), (15, 16), (13, 17), (17, 18), (18, 19), (19, 20), (0, 17)]
WINDOW = 'Veynor Hand'
RED, GREEN, AMBER, GREY = (73, 47, 217), (136, 255, 0), (40, 170, 240), (150, 150, 150)


class Overlay:
    def __init__(self):
        self.open = False
        self.fullscreen = False
        self.hide_picture = False

    def draw_hand(self, frame, hand, color):
        h, w = frame.shape[:2]
        pts = [(int(x * w), int(y * h)) for x, y, _ in hand.points]
        glow = frame.copy()
        for a, b in CONNECTIONS:
            cv2.line(glow, pts[a], pts[b], color, 12)
        cv2.addWeighted(glow, 0.35, frame, 0.65, 0, frame)
        for a, b in CONNECTIONS:
            cv2.line(frame, pts[a], pts[b], color, 2, cv2.LINE_AA)
        for p in pts:
            cv2.circle(frame, p, 4, (255, 255, 255), -1, cv2.LINE_AA)
        cv2.putText(frame, hand.side, (pts[0][0] - 20, pts[0][1] + 24), cv2.FONT_HERSHEY_SIMPLEX, 0.5, color, 1, cv2.LINE_AA)

    def show(self, result, status: dict) -> str:
        """Draw one frame in an OpenCV window. Returns a key command: 'quit', 'pause', 'calibrate' or ''."""
        if result is None or result.frame is None:
            return self.keys()
        frame = self.render(result, status)
        h, w = frame.shape[:2]
        if not self.open:
            cv2.namedWindow(WINDOW, cv2.WINDOW_NORMAL | cv2.WINDOW_KEEPRATIO)
            cv2.resizeWindow(WINDOW, w, h)
            self.open = True
        cv2.imshow(WINDOW, frame)
        return self.keys()

    def command_for_key(self, key: int) -> str:
        if key in (ord('q'), 27):
            return 'quit'
        if key == ord('h'):
            self.hide_picture = not self.hide_picture
        elif key == ord('p'):
            return 'pause'
        elif key == ord('c'):
            return 'calibrate'
        elif key == ord('f'):
            return 'fullscreen'
        return ''

    def render(self, result, status: dict):
        """The picture with skeleton and readouts (BGR), for either window toolkit."""
        frame = np.zeros_like(result.frame) if self.hide_picture else result.frame.copy()
        h, w = frame.shape[:2]
        for i, hand in enumerate(result.hands):
            self.draw_hand(frame, hand, GREEN if i == 0 else AMBER)
        x0, y0, x1, y1 = status.get('calibration', (0, 0, 1, 1))
        cv2.rectangle(frame, (int(x0 * w), int(y0 * h)), (int(x1 * w), int(y1 * h)), GREY, 1)
        lines = [
            ('PAUSED (fist or P to resume)' if status.get('paused') else 'Tracking', RED if status.get('paused') else GREEN),
            (f"{status.get('fps', 0):.0f} fps  model {result.infer_ms:.0f} ms  latency {status.get('latency_ms', 0):.0f} ms", GREY),
        ]
        if status.get('dark'):
            lines.append(('Too dark: turn on a light or face a window', AMBER))
        if status.get('message'):
            lines.append((status['message'], AMBER))
        for i, (text, color) in enumerate(lines):
            cv2.putText(frame, text, (10, 22 + i * 20), cv2.FONT_HERSHEY_SIMPLEX, 0.5, color, 1, cv2.LINE_AA)
        cv2.putText(frame, 'Q quit  F fullscreen  H hide picture  P pause  C calibrate', (10, h - 10),
                    cv2.FONT_HERSHEY_SIMPLEX, 0.4, GREY, 1, cv2.LINE_AA)
        return frame

    def keys(self) -> str:
        if not self.open:
            return ''
        command = self.command_for_key(cv2.waitKey(1) & 0xFF)
        if command == 'fullscreen':
            self.fullscreen = not self.fullscreen
            cv2.setWindowProperty(WINDOW, cv2.WND_PROP_FULLSCREEN, cv2.WINDOW_FULLSCREEN if self.fullscreen else cv2.WINDOW_NORMAL)
            command = ''
        if command:
            return command
        try:
            if cv2.getWindowProperty(WINDOW, cv2.WND_PROP_VISIBLE) < 1:
                self.close()
        except cv2.error:
            self.close()
        return ''

    def close(self):
        if self.open:
            try:
                cv2.destroyWindow(WINDOW)
            except cv2.error:
                pass
            self.open = False
