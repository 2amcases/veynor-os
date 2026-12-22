"""Gesture tests with invented hands (no camera, no MediaPipe). Run: python3 -m unittest discover tests"""
import unittest

from veynor_hand import hands as H
from veynor_hand.config import Settings
from veynor_hand.filters import OneEuro
from veynor_hand.gestures import Engine

FPS = 1 / 30


def hand(side='Right', fingers=(True, True, True, True), thumb_gap=1.2, x=0.5, y=0.5, scale=0.2, thumb_out=False, tip_z=0.0, palm_cam=True):
    """A hand with the wrist at (x, y+scale) and fingers pointing up. Units follow MediaPipe (0..1)."""
    pts = [(x, y, 0.0)] * 21
    wx, wy = x, y + scale
    pts = list(pts)
    pts[0] = (wx, wy, 0.0)
    # index, middle, ring, pinky bases left -> right (mirrored right palm facing camera: index on the left)
    flip = 1 if palm_cam == (side == 'Right') else -1
    bases = [-0.3, -0.1, 0.1, 0.3]
    for i, (mcp, pip, tip) in enumerate([(5, 6, 8), (9, 10, 12), (13, 14, 16), (17, 18, 20)]):
        bx = wx + bases[i] * scale * flip
        pts[mcp] = (bx, wy - scale * (1.0 if i == 1 else 0.95), 0.0)
        pts[pip] = (bx, wy - scale * 1.4, 0.0)
        pts[tip] = (bx, wy - scale * (2.0 if fingers[i] else 1.0), tip_z if i == 0 else 0.0)
    pts[7] = pts[6]
    pts[9] = (wx, wy - scale, 0.0)
    if thumb_out:
        pts[4] = (pts[5][0] - scale * 1.0 * flip, pts[5][1], 0.0)
    else:
        pts[4] = (pts[8][0] + thumb_gap * scale, pts[8][1], 0.0)
    return H.Hand(pts, side)


def open_hand(**kw): return hand(**kw)
def pinch(**kw): return hand(thumb_gap=0.05, **kw)
def fist(**kw): return hand(fingers=(False, False, False, False), thumb_gap=0.2, **kw)


class Run:
    def __init__(self, **settings):
        self.s = Settings(start_active=True, **settings)
        self.e = Engine(self.s, (1000, 1000))
        self.t = 0.0
        self.actions = []

    def feed(self, frames, n=1):
        for _ in range(n):
            for f in (frames if isinstance(frames, list) else [frames]):
                hands = [] if f is None else (f if isinstance(f, tuple) else (f,))
                self.actions += self.e.step(self.t, list(hands))
                self.t += FPS
        return self

    def kinds(self, *only):
        return [a.kind for a in self.actions if not only or a.kind in only]


class Geometry(unittest.TestCase):
    def test_poses(self):
        self.assertTrue(H.is_open_palm(open_hand()))
        self.assertTrue(H.palm_facing_camera(open_hand()))
        self.assertFalse(H.palm_facing_camera(open_hand(palm_cam=False)))
        self.assertTrue(H.palm_facing_camera(open_hand(side='Left')))
        self.assertLess(H.pinch_gap(pinch()), 0.3)
        self.assertTrue(H.is_fist(fist()))
        self.assertTrue(H.is_thumb_only(hand(fingers=(False,) * 4, thumb_out=True)))

    def test_one_euro_smooths_jitter_but_follows_moves(self):
        f = OneEuro(1.4, 0.03)
        out = [f(500 + (3 if i % 2 else -3), i * FPS) for i in range(60)]
        self.assertLess(max(out[30:]) - min(out[30:]), 3)
        g = OneEuro(1.4, 0.03)
        for i in range(30):
            v = g(i * 30.0, i * FPS)
        self.assertGreater(v, 29 * 30 * 0.8)


class Cursor(unittest.TestCase):
    def test_moves_and_freezes_when_hand_lost(self):
        r = Run().feed(open_hand(x=0.5), 10)
        moves = [a for a in r.actions if a.kind == 'move']
        self.assertTrue(moves)
        n = len(r.actions)
        r.feed(None, 10)
        self.assertEqual(len(r.actions), n, 'no movement while the hand is gone')

    def test_returns_smoothly_not_jumping(self):
        r = Run().feed(open_hand(x=0.3), 20)
        last = [a for a in r.actions if a.kind == 'move'][-1]
        r.actions = []
        r.feed(None, 5).feed(open_hand(x=0.7), 3)
        first = [a for a in r.actions if a.kind == 'move'][0]
        self.assertLess(abs(first.x - last.x), 300, 'eases toward the new position')


class Pinch(unittest.TestCase):
    def test_quick_pinch_clicks_once(self):
        r = Run().feed(open_hand(), 10).feed(pinch(), 4).feed(open_hand(), 4)
        self.assertEqual(r.kinds('click'), ['click'])

    def test_held_still_pinch_does_not_click(self):
        r = Run().feed(open_hand(), 10).feed(pinch(), 30).feed(open_hand(), 4)
        self.assertEqual(r.kinds('click', 'down'), [])

    def test_pinch_and_move_drags_and_always_releases(self):
        r = Run().feed(open_hand(), 10).feed(pinch(), 2)
        r.feed([pinch(x=0.5 + i * 0.02) for i in range(10)])
        self.assertIn('down', r.kinds())
        r.feed(None, 15)
        self.assertEqual(r.kinds('down', 'up'), ['down', 'up'], 'losing the hand releases the button')

    def test_hold_then_move_scrolls(self):
        r = Run().feed(open_hand(), 10).feed(pinch(), 16)
        r.feed([pinch(y=0.5 - i * 0.02) for i in range(10)])
        scrolls = [a for a in r.actions if a.kind == 'scroll']
        self.assertTrue(scrolls and all(a.dy > 0 for a in scrolls), 'hand up = page up = scroll down')
        self.assertEqual(r.kinds('click', 'down'), [])

    def test_pause_mid_drag_releases_button(self):
        r = Run().feed(open_hand(), 10).feed(pinch(), 2).feed([pinch(x=0.5 + i * 0.02) for i in range(10)])
        r.e.paused = False
        acts = r.e.release_all()
        self.assertEqual([a.kind for a in acts], ['up'])


class HoldGestures(unittest.TestCase):
    def test_palm_held_opens_launcher_once(self):
        r = Run().feed(open_hand(), 45)
        self.assertEqual(r.kinds('run'), ['run'])
        r.feed(open_hand(), 60)
        self.assertEqual(r.kinds('run'), ['run'], 'drop the palm before it fires again')

    def test_back_of_hand_does_not_open_launcher(self):
        self.assertEqual(Run().feed(open_hand(palm_cam=False), 60).kinds('run'), [])

    def test_fist_pauses_and_resumes(self):
        r = Run().feed(fist(), 45)
        self.assertTrue(r.e.paused)
        r.feed(open_hand(), 30).feed(fist(), 45)
        self.assertFalse(r.e.paused)

    def test_paused_ignores_pinches(self):
        r = Run().feed(fist(), 45).feed(open_hand(), 5).feed(pinch(), 4).feed(open_hand(), 4)
        self.assertEqual(r.kinds('click'), [])


class Others(unittest.TestCase):
    def test_two_hand_spread_zooms_in_without_clicking(self):
        r = Run().feed((open_hand(x=0.3), open_hand(side='Left', x=0.7)), 5)
        r.feed([(pinch(x=0.4 - i * 0.02), pinch(side='Left', x=0.6 + i * 0.02)) for i in range(10)])
        r.feed((open_hand(x=0.2), open_hand(side='Left', x=0.8)), 5)
        self.assertIn('zoom in', [a.text for a in r.actions])
        self.assertEqual(r.kinds('click'), [])

    def test_thumb_swipe_right_next_workspace(self):
        r = Run().feed([hand(fingers=(False,) * 4, thumb_out=True, x=0.3 + i * 0.04) for i in range(8)])
        keys = [a.keys for a in r.actions if a.kind == 'keys']
        self.assertEqual(keys, [r.s.workspace_next_keys])

    def test_slow_thumb_drift_is_not_a_swipe(self):
        r = Run().feed([hand(fingers=(False,) * 4, thumb_out=True, x=0.3 + i * 0.003) for i in range(60)])
        self.assertEqual(r.kinds('keys'), [])

    def test_air_tap_clicks_in_direct_touch(self):
        r = Run(direct_touch=True).feed(open_hand(), 10)
        r.feed(open_hand(tip_z=-0.12), 3).feed(open_hand(), 3)
        self.assertEqual(r.kinds('click'), ['click'])
        self.assertEqual(Run().feed(open_hand(), 10).feed(open_hand(tip_z=-0.12), 3).feed(open_hand(), 3).kinds('click'), [])

    def test_calibration_sets_box(self):
        r = Run()
        r.e.calibrating = True
        r.feed(open_hand(x=0.3, y=0.3), 3).feed(pinch(x=0.3, y=0.3), 3).feed(open_hand(x=0.7, y=0.6), 3).feed(pinch(x=0.7, y=0.6), 3)
        self.assertIn('calibrated', r.kinds())
        x0, y0, x1, y1 = r.s.calibration
        self.assertTrue(x1 > x0 and y1 > y0)
        self.assertFalse(r.e.calibrating)


if __name__ == '__main__':
    unittest.main()
