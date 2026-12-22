#!/usr/bin/env python3
"""Mac hand tracker for Veynor Hand: camera -> MediaPipe Hands -> one text line per frame on stdout.

Run by vhand-send (which signs and sends each frame to the Linux VM). Fully on this Mac.
Output:  F <seq> <capture_to_print_us> <hands> [<L|R> <score> <x y z> x 21]...
Coordinates are for the mirrored picture (moving your hand right moves x up), 0..1.

  python tracker.py [--camera 0] [--width 640 --height 480] [--two-hands] [--preview]
"""
import argparse
import sys
import time

import cv2
import mediapipe as mp


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--camera', type=int, default=0)
    p.add_argument('--width', type=int, default=640)
    p.add_argument('--height', type=int, default=480)
    p.add_argument('--two-hands', action='store_true', help='track 2 hands (two-hand zoom); a bit slower')
    p.add_argument('--full-model', action='store_true', help='more accurate, slower model')
    p.add_argument('--preview', action='store_true', help='show the camera with the skeleton (debug)')
    a = p.parse_args()

    cap = cv2.VideoCapture(a.camera, cv2.CAP_AVFOUNDATION if sys.platform == 'darwin' else cv2.CAP_V4L2)
    cap.set(cv2.CAP_PROP_FRAME_WIDTH, a.width)
    cap.set(cv2.CAP_PROP_FRAME_HEIGHT, a.height)
    cap.set(cv2.CAP_PROP_FPS, 30)
    if not cap.isOpened():
        print('tracker: camera not available' + (' (allow Terminal in System Settings > Privacy > Camera)' if sys.platform == 'darwin' else ' (is a webcam plugged in?)'), file=sys.stderr)
        return 1
    hands = mp.solutions.hands.Hands(
        static_image_mode=False,
        max_num_hands=2 if a.two_hands else 1,
        model_complexity=1 if a.full_model else 0,   # 0 = lite: fastest
        min_detection_confidence=0.6,
        min_tracking_confidence=0.5)
    draw = mp.solutions.drawing_utils
    print(f'tracker: camera {a.camera} open, {"2 hands" if a.two_hands else "1 hand"}, '
          f'{"full" if a.full_model else "lite"} model', file=sys.stderr)
    seq, out = 0, sys.stdout
    try:
        while True:
            ok, frame = cap.read()
            captured = time.perf_counter()
            if not ok:
                print('tracker: camera stopped', file=sys.stderr)
                return 1
            frame = cv2.flip(frame, 1)
            rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
            rgb.flags.writeable = False
            res = hands.process(rgb)
            parts = []
            found = list(zip(res.multi_hand_landmarks or [], res.multi_handedness or []))
            for lms, handed in found:
                c = handed.classification[0]
                parts.append('R' if c.label == 'Right' else 'L')
                parts.append(f'{c.score:.2f}')
                parts.extend(f'{v:.4f}' for l in lms.landmark for v in (l.x, l.y, l.z))
            seq += 1
            us = int((time.perf_counter() - captured) * 1e6)
            out.write(f'F {seq} {us} {len(found)} {" ".join(parts)}\n')
            out.flush()
            if a.preview:
                for lms, _ in found:
                    draw.draw_landmarks(frame, lms, mp.solutions.hands.HAND_CONNECTIONS)
                cv2.imshow('Veynor Hand (Mac tracker)', frame)
                if cv2.waitKey(1) & 0xFF == ord('q'):
                    return 0
    except (KeyboardInterrupt, BrokenPipeError):
        return 0
    finally:
        cap.release()          # camera light off
        hands.close()


if __name__ == '__main__':
    sys.exit(main())
