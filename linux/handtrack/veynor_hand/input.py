"""Carry out gesture Actions on the desktop.

Backends, picked automatically from the session (override with settings.backend):
  xlib      X11, XTest in-process via python-xlib. Fastest: no process per cursor move.
  xdotool   X11 fallback (one short process per action).
  ydotool   Wayland (needs the ydotoold service running).
  dry-run   Log actions only, never touch the desktop. Good for first tests.
"Run" actions start a program directly (never through a shell).
"""
import logging
import os
import shutil
import subprocess

log = logging.getLogger('veynor-hand.input')

KEY_ALIASES = {'ctrl': 'Control_L', 'control': 'Control_L', 'alt': 'Alt_L', 'shift': 'Shift_L', 'super': 'Super_L',
               'plus': 'plus', 'minus': 'minus', 'enter': 'Return', 'esc': 'Escape', 'left': 'Left', 'right': 'Right',
               'up': 'Up', 'down': 'Down', 'tab': 'Tab', 'space': 'space'}


def keysyms(combo: str) -> list:
    return [KEY_ALIASES.get(k.strip().lower(), k.strip()) for k in combo.split('+') if k.strip()]


class Backend:
    name = 'base'

    def screen(self):
        return (1920, 1080)

    def move(self, x, y): ...
    def button(self, n, down): ...
    def scroll(self, dx, dy): ...
    def keys(self, combo): ...

    def click(self, x, y, n=1):
        self.move(x, y)
        self.button(n, True)
        self.button(n, False)


class DryRun(Backend):
    name = 'dry-run'

    def __init__(self, screen=(1920, 1080)):
        self.size = screen

    def screen(self):
        return self.size

    def move(self, x, y): log.debug('move %d %d', x, y)
    def button(self, n, down): log.info('button %d %s', n, 'down' if down else 'up')
    def scroll(self, dx, dy): log.info('scroll %d %d', dx, dy)
    def keys(self, combo): log.info('keys %s', combo)


class Xlib(Backend):
    name = 'xlib'

    def __init__(self):
        from Xlib import X, XK, display
        from Xlib.ext import xtest
        self.X, self.XK, self.xtest = X, XK, xtest
        self.d = display.Display()
        if not self.d.has_extension('XTEST'):
            raise RuntimeError('X server has no XTEST extension')
        self.root = self.d.screen().root

    def screen(self):
        s = self.d.screen()
        return (s.width_in_pixels, s.height_in_pixels)

    def move(self, x, y):
        self.xtest.fake_input(self.d, self.X.MotionNotify, x=int(x), y=int(y))
        self.d.flush()

    def button(self, n, down):
        self.xtest.fake_input(self.d, self.X.ButtonPress if down else self.X.ButtonRelease, n)
        self.d.flush()

    def scroll(self, dx, dy):
        # X11 wheel buttons: 4 up, 5 down, 6 left, 7 right. dy > 0 = scroll down.
        for _ in range(abs(dy)):
            b = 5 if dy > 0 else 4
            self.button(b, True); self.button(b, False)
        for _ in range(abs(dx)):
            b = 7 if dx > 0 else 6
            self.button(b, True); self.button(b, False)

    def keys(self, combo):
        codes = [self.d.keysym_to_keycode(self.XK.string_to_keysym(k)) for k in keysyms(combo)]
        if not all(codes):
            log.warning('unknown key in %r', combo)
            return
        for c in codes:
            self.xtest.fake_input(self.d, self.X.KeyPress, c)
        for c in reversed(codes):
            self.xtest.fake_input(self.d, self.X.KeyRelease, c)
        self.d.flush()


class Xdotool(Backend):
    name = 'xdotool'

    def _run(self, *args):
        subprocess.run(['xdotool', *map(str, args)], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def screen(self):
        out = subprocess.run(['xdotool', 'getdisplaygeometry'], capture_output=True, text=True).stdout.split()
        return (int(out[0]), int(out[1])) if len(out) == 2 else (1920, 1080)

    def move(self, x, y): self._run('mousemove', int(x), int(y))
    def button(self, n, down): self._run('mousedown' if down else 'mouseup', n)
    def scroll(self, dx, dy):
        if dy: self._run('click', '--repeat', abs(dy), 5 if dy > 0 else 4)
        if dx: self._run('click', '--repeat', abs(dx), 7 if dx > 0 else 6)
    def keys(self, combo): self._run('key', '+'.join(keysyms(combo)))


class Ydotool(Backend):
    """Wayland. ydotool talks to /dev/uinput through the ydotoold service."""
    name = 'ydotool'
    BUTTONS = {1: 0x00, 2: 0x02, 3: 0x01}     # left, middle, right

    def __init__(self, screen=(1920, 1080)):
        self.size = screen

    def _run(self, *args):
        subprocess.run(['ydotool', *map(str, args)], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def screen(self):
        return self.size

    def move(self, x, y): self._run('mousemove', '--absolute', '-x', int(x), '-y', int(y))
    def button(self, n, down):
        code = self.BUTTONS.get(n, 0x00) | (0x40 if down else 0x80)
        self._run('click', hex(code))
    def scroll(self, dx, dy): self._run('mousemove', '--wheel', '-x', -dx, '-y', -dy)
    def keys(self, combo): log.warning('keys on Wayland need key codes; %r skipped (configure a ydotool key map)', combo)


def pick(name: str = 'auto', screen_hint=(1920, 1080)) -> Backend:
    if name == 'dry-run':
        return DryRun(screen_hint)
    wayland = os.environ.get('XDG_SESSION_TYPE') == 'wayland' or (os.environ.get('WAYLAND_DISPLAY') and not os.environ.get('DISPLAY'))
    order = [name] if name != 'auto' else (['ydotool', 'xlib', 'xdotool'] if wayland else ['xlib', 'xdotool', 'ydotool'])
    for candidate in order:
        try:
            if candidate == 'xlib' and os.environ.get('DISPLAY'):
                return Xlib()
            if candidate == 'xdotool' and shutil.which('xdotool') and os.environ.get('DISPLAY'):
                return Xdotool()
            if candidate == 'ydotool' and shutil.which('ydotool'):
                return Ydotool(screen_hint)
        except Exception as error:          # missing module, no XTEST, ...
            log.info('input backend %s unavailable: %s', candidate, error)
    log.warning('no input backend works here; running in dry-run mode (actions are only logged)')
    return DryRun(screen_hint)


class Output:
    """Turns Actions into backend calls; logs the gestures people should see."""

    def __init__(self, backend: Backend):
        self.b = backend
        self.held = set()

    def apply(self, action):
        k = action.kind
        if k == 'move':
            self.b.move(action.x, action.y)
        elif k == 'click':
            self.b.click(action.x, action.y, action.button)
            log.info('gesture: click at %d,%d', action.x, action.y)
        elif k == 'down':
            self.b.move(action.x, action.y)
            self.b.button(action.button, True)
            self.held.add(action.button)
            log.info('gesture: drag start')
        elif k == 'up':
            self.b.move(action.x, action.y)
            self.b.button(action.button, False)
            self.held.discard(action.button)
            log.info('gesture: drag end')
        elif k == 'scroll':
            self.b.scroll(action.dx, action.dy)
        elif k == 'keys':
            self.b.keys(action.keys)
            log.info('gesture: %s (%s)', action.text or 'keys', action.keys)
        elif k == 'run' and self.b.name == 'dry-run':
            log.info('gesture: %s (dry run: not started)', action.text or action.command[0])
        elif k == 'run':
            try:
                subprocess.Popen(action.command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
                log.info('gesture: %s', action.text or action.command[0])
            except OSError as error:
                log.warning('could not start %s: %s', action.command, error)
        elif k in ('pause', 'resume', 'calibrated', 'info'):
            log.info('gesture: %s', action.text or k)

    def release_all(self):
        for n in list(self.held):
            self.b.button(n, False)
        self.held.clear()
