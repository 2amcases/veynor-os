#!/usr/bin/env python3
"""Veynor Hand: control the Linux desktop with your bare hands and a webcam.

  python3 main.py                      start (paused unless settings say otherwise; fist or tray to resume)
  python3 main.py --active --overlay   start tracking now, with the debug overlay
  python3 main.py --camera http://192.168.64.1:8090/cam.mjpg   use the Mac webcam stream (VM testing)
  python3 main.py --dry-run --overlay  see gestures in the log without touching the desktop
  python3 main.py --calibrate          map your comfortable hand area to the screen

Threads: the camera and the hand model each run on their own thread and always use the newest
frame. The main thread runs gestures, input, the overlay and the tray.
"""
import argparse
import logging
import signal
import sys
import time

from veynor_hand import config
from veynor_hand.camera import Camera
from veynor_hand.gestures import Engine
from veynor_hand.input import Output, pick
from veynor_hand.overlay import Overlay
from veynor_hand.tracker import Tracker

log = logging.getLogger('veynor-hand')


class App:
    def __init__(self, args):
        self.settings = config.load()
        if args.camera:
            self.settings.camera = args.camera
        if args.active:
            self.settings.start_active = True
        backend = pick('dry-run' if args.dry_run else self.settings.backend, (args.screen_w, args.screen_h))
        log.info('input backend: %s, screen %dx%d', backend.name, *backend.screen())
        self.output = Output(backend)
        self.engine = Engine(self.settings, backend.screen())
        self.overlay = Overlay()
        self.show_overlay = args.overlay or self.settings.overlay
        self.camera = Camera(self.settings.camera, self.settings.width, self.settings.height, self.settings.fps)
        self.tracker = Tracker(self.camera, self.settings, keep_frames=lambda: self.show_overlay)
        self.seq = -1
        self.message, self.message_until = '', 0.0
        self.last_dark_warning = 0.0
        self.last_stats = 0.0
        self.latency_ms = 0.0
        self.running = True
        self.tray = None
        self.panel = None
        if args.calibrate:
            self.start_calibration()

    # ── controls (tray, overlay keys, settings) ──
    def say(self, text, seconds=4.0):
        self.message, self.message_until = text, time.monotonic() + seconds
        log.info(text)

    def toggle_pause(self):
        if not self.engine.paused:
            for a in self.engine.release_all():
                self.output.apply(a)
        self.output.release_all()
        self.engine.set_paused(not self.engine.paused)
        self.say('Paused' if self.engine.paused else 'Tracking')

    def toggle_overlay(self):
        self.show_overlay = not self.show_overlay
        if not self.show_overlay:
            self.overlay.close()

    def start_calibration(self):
        self.engine.calibrating = True
        self.show_overlay = True
        self.say('Calibrate: point at the TOP-LEFT corner of the screen and pinch', 30)

    def open_settings(self):
        from veynor_hand.desktop import SettingsPanel
        if self.panel is None or not self.panel.get_visible():
            self.panel = SettingsPanel(self)
        self.panel.present()

    def restart_camera(self):
        self.camera.stop()
        self.camera.source = self.settings.camera
        self.camera.start()
        self.say(f'Camera: {self.settings.camera}')

    def quit(self):
        self.running = False

    # ── one tick of the main loop ──
    def tick(self):
        result = self.tracker.latest(self.seq)
        now = time.monotonic()
        if result is not None:
            self.seq = result.seq
            for action in self.engine.step(result.t, result.hands):
                self.output.apply(action)
                if action.kind in ('calibrated',):
                    config.save(self.settings)
                    self.say('Calibrated')
                elif action.kind == 'info' and action.text and action.text != 'scroll':
                    self.say(action.text, 30)
                elif action.kind in ('pause', 'resume'):
                    self.output.release_all()
                    self.say('Paused' if action.kind == 'pause' else 'Tracking')
            self.latency_ms = (time.monotonic() - result.t) * 1000
            if now - self.last_stats >= 5:
                self.last_stats = now
                log.info('stats: camera %.0f fps, tracking %.0f fps, model %.0f ms, latency %.0f ms, hands %d, light %.0f',
                         self.camera.measured_fps, self.tracker.fps, result.infer_ms, self.latency_ms, len(result.hands), result.light)
            if result.light < self.settings.dark_threshold and now - self.last_dark_warning > 15:
                self.last_dark_warning = now
                log.warning('too dark (brightness %.0f): turn on a light or face a window', result.light)
        status = {
            'paused': self.engine.paused, 'fps': self.tracker.fps, 'latency_ms': self.latency_ms,
            'dark': bool(result and result.light < self.settings.dark_threshold),
            'message': self.camera.error or (self.message if now < self.message_until else ''),
            'calibration': self.settings.calibration,
        }
        if self.tray:
            self.tray.update(self.engine.paused, status['message'])
        if self.show_overlay:
            command = self.overlay.show(result, status) if result else self.overlay.keys()
            if command == 'quit':
                self.quit()
            elif command == 'pause':
                self.toggle_pause()
            elif command == 'calibrate':
                self.start_calibration()
        return self.running

    def run(self, use_tray: bool):
        self.camera.start()
        self.tracker.start()
        log.info('started %s; %s', 'tracking' if not self.engine.paused else 'PAUSED (make a fist or use the tray to resume)',
                 f'camera {self.settings.camera}')
        try:
            if use_tray:
                try:
                    import gi
                    gi.require_version('Gtk', '3.0')
                    from gi.repository import GLib, Gtk
                    from veynor_hand.desktop import GtkOverlay, Tray
                    self.tray = Tray(self)
                    # OpenCV windows and GTK can't share a process: draw the overlay with GTK instead.
                    self.overlay.close()
                    self.overlay = GtkOverlay(self.overlay)

                    def step():
                        if not self.tick():
                            Gtk.main_quit()
                            return False
                        return True
                    GLib.timeout_add(5, step)
                    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (self.quit(), True)[1])
                    Gtk.main()
                    return
                except (ImportError, ValueError) as error:
                    log.info('tray unavailable (%s); running without it', error)
            while self.tick():
                time.sleep(0.004)
        except KeyboardInterrupt:
            pass
        finally:
            for a in self.engine.release_all():
                self.output.apply(a)
            self.output.release_all()
            self.tracker.stop()
            self.camera.stop()
            self.overlay.close()
            log.info('stopped; camera off')


def main():
    p = argparse.ArgumentParser(description='Veynor Hand: bare-hand desktop control with a webcam')
    p.add_argument('--camera', help='device number or stream URL (overrides settings)')
    p.add_argument('--active', action='store_true', help='start tracking now instead of paused')
    p.add_argument('--overlay', action='store_true', help='show the debug overlay')
    p.add_argument('--calibrate', action='store_true', help='start calibration')
    p.add_argument('--dry-run', action='store_true', help='log gestures, never move the mouse or press keys')
    p.add_argument('--no-tray', action='store_true')
    p.add_argument('--screen-w', type=int, default=1920, help='screen width for Wayland/dry-run')
    p.add_argument('--screen-h', type=int, default=1080)
    p.add_argument('-v', '--verbose', action='store_true')
    args = p.parse_args()
    logging.basicConfig(level=logging.DEBUG if args.verbose else logging.INFO, format='%(asctime)s %(name)s: %(message)s', datefmt='%H:%M:%S')
    try:
        app = App(args)
    except FileNotFoundError as error:
        log.error('%s', error)
        return 1
    app.run(use_tray=not args.no_tray)
    return 0


if __name__ == '__main__':
    sys.exit(main())
