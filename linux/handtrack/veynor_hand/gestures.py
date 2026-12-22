"""Gestures for Veynor Hand. Each gesture is one class; add your own by subclassing Gesture and
listing it in default_gestures().

A gesture never touches the mouse or keyboard itself. It reads the hands in a Context and returns
Actions; input.py carries them out. This keeps gestures testable with invented hands.

Built in:
  Cursor        index fingertip moves the cursor (calibrated, smoothed, deadzone, freezes when the
                hand is lost and eases back when it returns)
  PinchClick    pinch + quick release = left click; pinch + move = drag; pinch, hold still, then
                move = scroll
  PalmLauncher  open palm facing the camera, held still 1 s = app launcher (Veynor Smart Search)
  TwoHandZoom   pinch with both hands, spread / squeeze = zoom in / out
  ThumbSwipe    thumb out (other fingers curled), swipe left / right = previous / next workspace
  FistPause     fist held = pause tracking (and fist again = resume)
  AirTap        Direct Touch mode: push your index fingertip toward the screen and back = click
  Calibrate     point at the top-left, pinch; bottom-right, pinch; the box becomes the screen
"""
from dataclasses import dataclass, field

from . import hands as H
from .config import Settings
from .filters import OneEuro2D


@dataclass
class Action:
    kind: str                 # move, click, down, up, scroll, keys, run, pause, resume, calibrated, info
    x: float = 0
    y: float = 0
    dx: int = 0
    dy: int = 0
    button: int = 1
    keys: str = ''
    command: list = field(default_factory=list)
    text: str = ''


@dataclass
class Context:
    t: float                          # seconds
    settings: Settings
    screen: tuple                     # (width, height) in pixels
    primary: object = None            # the cursor hand (hands.Hand) or None
    secondary: object = None          # the other hand, if any
    engine: object = None

    def pinching(self, hand, was: bool = False) -> bool:
        if hand is None:
            return False
        if was:
            return H.pinch_gap(hand) < self.settings.pinch_off
        # A new pinch must not be a curled fist with the thumb resting on the fingers.
        return H.pinch_gap(hand) < self.settings.pinch_on and any(H.fingers_out(hand))


class Gesture:
    name = 'gesture'
    works_when_paused = False

    def update(self, ctx: Context) -> list:
        return []

    def reset(self):
        pass


# ── Cursor ─────────────────────────────────────────────────────────────
class Cursor(Gesture):
    name = 'cursor'
    REACQUIRE_S = 0.15

    def __init__(self, settings: Settings):
        self.filter = OneEuro2D(settings.smooth_min_cutoff, settings.smooth_beta)
        self.emitted = None        # last position sent to the system
        self.lost_since = None
        self.reacquired_at = None

    def target(self, ctx: Context):
        """Screen position for the cursor hand's index tip (calibrated, unsmoothed)."""
        s, (w, h) = ctx.settings, ctx.screen
        x, y = ctx.primary.points[H.INDEX_TIP][:2]
        x0, y0, x1, y1 = s.calibration
        u = (x - x0) / max(1e-3, x1 - x0)
        v = (y - y0) / max(1e-3, y1 - y0)
        u = min(1.0, max(0.0, 0.5 + (u - 0.5) * s.sensitivity))
        v = min(1.0, max(0.0, 0.5 + (v - 0.5) * s.sensitivity))
        return u * (w - 1), v * (h - 1)

    def update(self, ctx):
        e = ctx.engine
        if ctx.primary is None:
            # Hand gone: freeze where it is. Never jump.
            if self.lost_since is None:
                self.lost_since = ctx.t
            e.pointer = None
            return []
        self.filter.tune(ctx.settings.smooth_min_cutoff, ctx.settings.smooth_beta)
        if self.lost_since is not None:
            self.filter.reset()
            self.reacquired_at = ctx.t
            self.lost_since = None
        tx, ty = self.target(ctx)
        fx, fy = self.filter(tx, ty, ctx.t)
        e.pointer = (fx, fy)
        if e.cursor_lock is not None:
            return []                      # a pinch is holding the cursor still
        if self.emitted is not None and self.reacquired_at is not None:
            k = min(1.0, (ctx.t - self.reacquired_at) / self.REACQUIRE_S)
            if k < 1.0:
                fx = self.emitted[0] + (fx - self.emitted[0]) * k
                fy = self.emitted[1] + (fy - self.emitted[1]) * k
            else:
                self.reacquired_at = None
        if self.emitted is not None and H.dist(self.emitted, (fx, fy)) < ctx.settings.deadzone_px:
            return []
        self.emitted = (fx, fy)
        e.cursor = self.emitted
        return [Action('move', x=round(fx), y=round(fy))]

    def reset(self):
        self.filter.reset()


# ── Pinch: click, drag, scroll ─────────────────────────────────────────
class PinchClick(Gesture):
    name = 'pinch'

    def __init__(self):
        self.reset()

    def reset(self):
        self.state = 'idle'
        self.t0 = 0.0
        self.start = None
        self.anchor = None
        self.scroll_ref = None

    def _moved(self, ctx):
        p = ctx.engine.pointer
        return H.dist(p, self.start) if p and self.start else 0.0

    def _end(self, ctx, actions):
        ctx.engine.cursor_lock = None
        if ctx.engine.busy == self.name:
            ctx.engine.busy = None
        self.reset()
        return actions

    def update(self, ctx):
        e, s = ctx.engine, ctx.settings
        two_hand = ctx.pinching(ctx.secondary)
        if self.state == 'idle':
            if ctx.pinching(ctx.primary) and not two_hand and e.busy is None and e.pointer:
                self.state, self.t0 = 'pressed', ctx.t
                self.start = e.pointer
                self.anchor = e.cursor or e.pointer
                e.cursor_lock = self.anchor
            return []
        if ctx.primary is None:
            # Lost the hand mid-gesture: always let go of the button.
            return self._end(ctx, [Action('up', x=round(e.cursor[0]), y=round(e.cursor[1]))] if self.state == 'dragging' and e.cursor else [])
        held = (ctx.t - self.t0) * 1000
        pinched = ctx.pinching(ctx.primary, was=True)
        if self.state == 'pressed':
            if two_hand:
                return self._end(ctx, [])                    # becomes a two-hand zoom, not a click
            if not pinched:
                if held <= s.click_max_ms and self._moved(ctx) < s.drag_start_px:
                    return self._end(ctx, [Action('click', x=round(self.anchor[0]), y=round(self.anchor[1]))])
                return self._end(ctx, [])                    # a long, still pinch does nothing
            if self._moved(ctx) >= s.drag_start_px and held < s.scroll_hold_ms:
                self.state = 'dragging'
                e.busy = self.name
                e.cursor_lock = None
                return [Action('down', x=round(self.anchor[0]), y=round(self.anchor[1]))]
            if held >= s.scroll_hold_ms and self._moved(ctx) < s.drag_start_px:
                self.state = 'scrolling'
                e.busy = self.name
                self.scroll_ref = e.pointer
                return [Action('info', text='scroll')]
            return []
        if self.state == 'dragging':
            if not pinched:
                c = e.cursor or e.pointer
                return self._end(ctx, [Action('up', x=round(c[0]), y=round(c[1]))])
            return []
        # scrolling: grab-the-page feel. Move the hand up and the page goes up (scrolls down).
        if not pinched:
            return self._end(ctx, [])
        p, step = e.pointer, s.scroll_px_per_tick
        if not p:
            return []
        dy = int((self.scroll_ref[1] - p[1]) / step)
        dx = int((self.scroll_ref[0] - p[0]) / step)
        if dx or dy:
            self.scroll_ref = (self.scroll_ref[0] - dx * step, self.scroll_ref[1] - dy * step)
            return [Action('scroll', dx=dx, dy=dy)]
        return []


# ── Hold gestures share this: a pose held still for a while, with a cooldown ──
class HoldGesture(Gesture):
    hold_ms = 1000

    def __init__(self):
        self.reset()
        self.cool_until = 0.0
        self.armed = True

    def reset(self):
        self.since = None
        self.wrist = None

    def pose(self, ctx) -> bool:
        return False

    def hand(self, ctx):
        return ctx.primary

    def fire(self, ctx) -> list:
        return []

    def update(self, ctx):
        hand = self.hand(ctx)
        on = hand is not None and self.pose(ctx)
        if not on:
            self.reset()
            self.armed = True              # the pose must be dropped before it can fire again
            return []
        if ctx.engine.busy not in (None, self.name) or ctx.t < self.cool_until or not self.armed:
            return []
        w = hand.points[H.WRIST]
        if self.wrist and H.dist(w, self.wrist) / H.size(hand) > 0.25:
            self.since = None              # moving: start the count again
        if self.since is None:
            self.since, self.wrist = ctx.t, w
            return []
        if (ctx.t - self.since) * 1000 >= self.hold_ms:
            self.reset()
            self.armed = False
            self.cool_until = ctx.t + ctx.settings.cooldown_ms / 1000
            return self.fire(ctx)
        return []


class PalmLauncher(HoldGesture):
    name = 'palm'

    def pose(self, ctx):
        self.hold_ms = ctx.settings.palm_hold_ms
        return H.is_open_palm(ctx.primary) and H.palm_facing_camera(ctx.primary)

    def fire(self, ctx):
        return [Action('run', command=list(ctx.settings.launcher_command), text='launcher')]


class FistPause(HoldGesture):
    name = 'fist'
    works_when_paused = True

    def hand(self, ctx):
        # Any visible hand can pause or resume.
        return ctx.primary or ctx.secondary

    def pose(self, ctx):
        self.hold_ms = ctx.settings.fist_hold_ms
        return H.is_fist(self.hand(ctx))

    def fire(self, ctx):
        return [Action('resume' if ctx.engine.paused else 'pause')]


# ── Two-hand zoom ──────────────────────────────────────────────────────
class TwoHandZoom(Gesture):
    name = 'zoom'

    def __init__(self):
        self.reset()

    def reset(self):
        self.ref = None

    @staticmethod
    def _pinch_point(hand):
        a, b = hand.points[H.THUMB_TIP], hand.points[H.INDEX_TIP]
        return ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)

    def update(self, ctx):
        e = ctx.engine
        both = ctx.primary is not None and ctx.secondary is not None and \
            ctx.pinching(ctx.primary, self.ref is not None) and ctx.pinching(ctx.secondary, self.ref is not None)
        if not both:
            if e.busy == self.name:
                e.busy = None
            self.reset()
            return []
        if e.busy not in (None, self.name):
            return []
        e.busy = self.name
        d = H.dist(self._pinch_point(ctx.primary), self._pinch_point(ctx.secondary))
        if self.ref is None:
            self.ref = d
            return []
        step = ctx.settings.zoom_step
        if d > self.ref * (1 + step):
            self.ref = d
            return [Action('keys', keys=ctx.settings.zoom_in_keys, text='zoom in')]
        if d < self.ref * (1 - step):
            self.ref = d
            return [Action('keys', keys=ctx.settings.zoom_out_keys, text='zoom out')]
        return []


# ── Thumb swipe ────────────────────────────────────────────────────────
class ThumbSwipe(Gesture):
    name = 'swipe'
    WINDOW_S = 0.35

    def __init__(self):
        self.trail = []
        self.cool_until = 0.0

    def reset(self):
        self.trail = []

    def update(self, ctx):
        hand = ctx.primary
        if hand is None or not H.is_thumb_only(hand) or ctx.engine.busy not in (None, self.name):
            self.trail = []
            return []
        size = H.size(hand)
        x = hand.points[H.THUMB_TIP][0]
        self.trail = [(t, px) for t, px in self.trail if ctx.t - t <= self.WINDOW_S] + [(ctx.t, x)]
        if ctx.t < self.cool_until or len(self.trail) < 3:
            return []
        t0, x0 = self.trail[0]
        dx, dt = (x - x0) / size, max(1e-3, ctx.t - t0)
        s = ctx.settings
        if abs(dx) >= s.swipe_min_dist and abs(dx) / dt >= s.swipe_min_speed:
            self.trail = []
            self.cool_until = ctx.t + s.cooldown_ms / 1000
            keys = s.workspace_next_keys if dx > 0 else s.workspace_prev_keys
            return [Action('keys', keys=keys, text='next workspace' if dx > 0 else 'previous workspace')]
        return []


# ── Direct Touch: air tap ──────────────────────────────────────────────
class AirTap(Gesture):
    name = 'airtap'

    def __init__(self):
        self.reset()

    def reset(self):
        self.base = None
        self.pressed_at = None

    def update(self, ctx):
        s, e, hand = ctx.settings, ctx.engine, ctx.primary
        if not s.direct_touch or hand is None or e.busy is not None or not H.fingers_out(hand)[0]:
            self.reset()
            return []
        d = H.index_depth(hand)
        if self.base is None:
            self.base = d
            return []
        if self.pressed_at is None:
            if d - self.base >= s.air_tap_depth:
                self.pressed_at = ctx.t
                e.cursor_lock = e.cursor        # hold the cursor still while tapping
            else:
                self.base = self.base * 0.8 + d * 0.2
            return []
        if d - self.base < s.air_tap_depth * 0.5:
            quick = (ctx.t - self.pressed_at) * 1000 <= s.air_tap_max_ms
            at = e.cursor_lock or e.cursor
            e.cursor_lock = None
            self.pressed_at = None
            return [Action('click', x=round(at[0]), y=round(at[1]))] if quick and at else []
        if (ctx.t - self.pressed_at) * 1000 > s.air_tap_max_ms:
            e.cursor_lock = None
            self.pressed_at = None
            self.base = d
        return []


# ── Calibration ────────────────────────────────────────────────────────
class Calibrate(Gesture):
    """Active only while the engine is calibrating. Point at the screen's top-left corner and pinch,
    then the bottom-right corner and pinch."""
    name = 'calibrate'
    works_when_paused = True

    def __init__(self):
        self.reset()

    def reset(self):
        self.corners = []
        self.was_pinching = False

    def update(self, ctx):
        e = ctx.engine
        if not e.calibrating or ctx.primary is None:
            return []
        pinching = ctx.pinching(ctx.primary, self.was_pinching)
        out = []
        if pinching and not self.was_pinching:
            self.corners.append(tuple(ctx.primary.points[H.INDEX_TIP][:2]))
            if len(self.corners) == 1:
                out.append(Action('info', text='Now point at the BOTTOM-RIGHT corner and pinch'))
            else:
                (x0, y0), (x1, y1) = self.corners
                if x1 - x0 > 0.1 and y1 - y0 > 0.1:
                    ctx.settings.calibration = [round(x0, 3), round(y0, 3), round(x1, 3), round(y1, 3)]
                    out.append(Action('calibrated', text='Calibrated'))
                else:
                    out.append(Action('info', text='Corners too close; calibration not changed'))
                e.calibrating = False
                self.reset()
        self.was_pinching = pinching
        return out


def default_gestures(settings: Settings) -> list:
    """Order matters: the cursor runs first, then gestures that can take over the hand."""
    return [Calibrate(), Cursor(settings), FistPause(), TwoHandZoom(), PinchClick(), AirTap(), PalmLauncher(), ThumbSwipe()]


class Engine:
    def __init__(self, settings: Settings, screen: tuple, gestures: list = None):
        self.settings = settings
        self.screen = screen
        self.gestures = gestures or default_gestures(settings)
        self.paused = not settings.start_active
        self.calibrating = False
        self.busy = None           # name of the gesture that owns the hand right now
        self.cursor_lock = None    # a pinch holding the cursor still
        self.cursor = None         # last cursor position sent
        self.pointer = None        # where the hand points now (smoothed)

    def pick_hands(self, hands: list):
        want = {'right': 'Right', 'left': 'Left'}.get(self.settings.hand)
        primary = next((h for h in hands if h.side == want), None) if want else None
        primary = primary or (hands[0] if hands and (not want or len(hands) == 1) else None)
        secondary = next((h for h in hands if h is not primary), None)
        return primary, secondary

    def step(self, t: float, hands: list) -> list:
        primary, secondary = self.pick_hands(hands)
        ctx = Context(t=t, settings=self.settings, screen=self.screen, primary=primary, secondary=secondary, engine=self)
        actions = []
        for g in self.gestures:
            if self.calibrating and g.name not in ('calibrate', 'cursor'):
                continue
            if self.paused and not g.works_when_paused:
                continue
            actions += g.update(ctx)
        out = []
        for a in actions:
            if a.kind == 'pause':
                out += self.release_all()      # let go of a held button before pausing
                self.set_paused(True)
            elif a.kind == 'resume':
                self.set_paused(False)
            out.append(a)
        return out

    def set_paused(self, paused: bool):
        self.paused = paused
        if paused:
            # Drop anything in progress; a drag's button release is sent by the caller (release_all).
            self.busy = None
            self.cursor_lock = None
            for g in self.gestures:
                if not g.works_when_paused:
                    g.reset()

    def release_all(self) -> list:
        """Actions that make sure no mouse button is left held (pause, quit, errors)."""
        out = []
        for g in self.gestures:
            if isinstance(g, PinchClick) and g.state == 'dragging' and self.cursor:
                out.append(Action('up', x=round(self.cursor[0]), y=round(self.cursor[1])))
                g.reset()
        self.busy = None
        self.cursor_lock = None
        return out
