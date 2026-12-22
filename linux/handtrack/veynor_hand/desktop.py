"""Tray icon and settings panel (GTK 3). Optional: without python3-gi, Veynor Hand runs without them."""
import logging

import gi
gi.require_version('Gtk', '3.0')
gi.require_version('GdkPixbuf', '2.0')
from gi.repository import GdkPixbuf, GLib, Gtk  # noqa: E402

from . import config  # noqa: E402

log = logging.getLogger('veynor-hand.desktop')


class Tray:
    def __init__(self, app):
        self.app = app
        self.menu = Gtk.Menu()
        self.pause_item = Gtk.MenuItem(label='Pause tracking')
        self.pause_item.connect('activate', lambda *_: app.toggle_pause())
        items = [self.pause_item]
        for label, fn in (('Show hand overlay', app.toggle_overlay), ('Calibrate…', app.start_calibration),
                          ('Settings…', app.open_settings), (None, None), ('Quit', app.quit)):
            item = Gtk.SeparatorMenuItem() if label is None else Gtk.MenuItem(label=label)
            if fn:
                item.connect('activate', lambda _i, f=fn: f())
            items.append(item)
        for item in items:
            self.menu.append(item)
        self.menu.show_all()
        self.indicator = self.icon = None
        try:
            gi.require_version('AyatanaAppIndicator3', '0.1')
            from gi.repository import AyatanaAppIndicator3 as AI
            self.AI = AI
            self.indicator = AI.Indicator.new('veynor-hand', 'input-gaming', AI.IndicatorCategory.HARDWARE)
            self.indicator.set_status(AI.IndicatorStatus.ACTIVE)
            self.indicator.set_menu(self.menu)
        except (ValueError, ImportError):
            self.icon = Gtk.StatusIcon()
            self.icon.connect('activate', lambda *_: app.toggle_pause())
            self.icon.connect('popup-menu', lambda _i, b, t: self.menu.popup(None, None, None, None, b, t))
        self.update(True, '')

    def update(self, paused: bool, note: str):
        text = 'Veynor Hand: paused (camera on, gestures off)' if paused else 'Veynor Hand: tracking'
        if note:
            text += ' · ' + note
        self.pause_item.set_label('Resume tracking' if paused else 'Pause tracking')
        icon = 'media-playback-pause' if paused else 'input-gaming'
        if self.indicator:
            self.indicator.set_icon_full(icon, text)
            self.indicator.set_title(text)
        elif self.icon:
            self.icon.set_from_icon_name(icon)
            self.icon.set_tooltip_text(text)


class SettingsPanel(Gtk.Window):
    """Sensitivity, deadzone, hand, camera, lighting and Direct Touch. Saved on every change."""

    def __init__(self, app):
        super().__init__(title='Veynor Hand settings')
        self.app, self.s = app, app.settings
        self.set_default_size(420, -1)
        self.set_border_width(14)
        grid = Gtk.Grid(column_spacing=12, row_spacing=10)
        self.add(grid)
        row = 0

        def label(text):
            nonlocal row
            w = Gtk.Label(label=text, xalign=0)
            grid.attach(w, 0, row, 1, 1)
            return w

        def scale(text, key, lo, hi, step, digits=2):
            nonlocal row
            label(text)
            adj = Gtk.Adjustment(value=getattr(self.s, key), lower=lo, upper=hi, step_increment=step)
            w = Gtk.Scale(orientation=Gtk.Orientation.HORIZONTAL, adjustment=adj, digits=digits, hexpand=True)
            w.connect('value-changed', lambda sc: self.set(key, round(sc.get_value(), digits) if digits else int(sc.get_value())))
            grid.attach(w, 1, row, 1, 1)
            row += 1

        def switch(text, key):
            nonlocal row
            label(text)
            w = Gtk.Switch(active=getattr(self.s, key), halign=Gtk.Align.START)
            w.connect('notify::active', lambda sw, _p: self.set(key, sw.get_active()))
            grid.attach(w, 1, row, 1, 1)
            row += 1

        def choice(text, key, options):
            nonlocal row
            label(text)
            w = Gtk.ComboBoxText()
            for value, name in options:
                w.append(value, name)
            w.set_active_id(getattr(self.s, key))
            w.connect('changed', lambda c: self.set(key, c.get_active_id()))
            grid.attach(w, 1, row, 1, 1)
            row += 1

        label('Camera (number or stream URL)')
        cam = Gtk.Entry(text=self.s.camera, hexpand=True)
        cam.connect('activate', lambda e: self.set('camera', e.get_text().strip() or '0', restart=True))
        grid.attach(cam, 1, row, 1, 1)
        row += 1
        choice('Cursor hand', 'hand', [('right', 'Right'), ('left', 'Left'), ('any', 'Either')])
        choice('Camera rotation', 'rotation', [('none', 'None'), ('cw', '90° clockwise'), ('ccw', '90° counter-clockwise'), ('180', '180°')])
        switch('Mirror picture', 'mirror')
        scale('Sensitivity', 'sensitivity', 0.5, 2.5, 0.05)
        scale('Deadzone (pixels)', 'deadzone_px', 0, 12, 0.5, 1)
        scale('Smoothing (lower = smoother)', 'smooth_min_cutoff', 0.3, 4.0, 0.1)
        scale('Pinch closes at', 'pinch_on', 0.15, 0.5, 0.01)
        scale('Pinch opens at', 'pinch_off', 0.25, 0.7, 0.01)
        switch('Brighten dark pictures', 'lighting_compensation')
        scale('"Too dark" below brightness', 'dark_threshold', 20, 120, 1, 0)
        switch('Direct Touch (air tap clicks)', 'direct_touch')
        switch('Start tracking at login', 'start_active')
        buttons = Gtk.Box(spacing=8)
        calib = Gtk.Button(label='Calibrate…')
        calib.connect('clicked', lambda *_: app.start_calibration())
        buttons.pack_start(calib, False, False, 0)
        grid.attach(buttons, 0, row, 2, 1)
        self.show_all()

    def set(self, key, value, restart=False):
        setattr(self.s, key, value)
        config.save(self.s)
        # Everything else is read live by the tracker and gestures; only a new camera needs a restart.
        if restart:
            self.app.restart_camera()


class GtkOverlay:
    """The debug overlay drawn in a GTK window. Used whenever the tray (GTK) is running, because
    OpenCV's own window toolkit and GTK crash when both run in one process."""

    def __init__(self, overlay):
        self.overlay = overlay
        self.window = None
        self.image = None
        self.pending = ''
        self.fullscreen = False

    @property
    def open(self):
        return self.window is not None

    def show(self, result, status):
        if result is None or result.frame is None:
            return self.take()
        import cv2
        frame = cv2.cvtColor(self.overlay.render(result, status), cv2.COLOR_BGR2RGB)
        h, w = frame.shape[:2]
        if self.window is None:
            self.window = Gtk.Window(title='Veynor Hand')
            self.window.set_default_size(w, h)
            self.image = Gtk.Image()
            self.window.add(self.image)
            self.window.connect('key-press-event', self.on_key)
            self.window.connect('destroy', lambda *_: self._closed())
            self.window.show_all()
        pix = GdkPixbuf.Pixbuf.new_from_bytes(GLib.Bytes.new(frame.tobytes()), GdkPixbuf.Colorspace.RGB, False, 8, w, h, w * 3)
        alloc = self.window.get_allocation()
        if alloc.width > 1 and (alloc.width, alloc.height) != (w, h):
            scale = min(alloc.width / w, alloc.height / h)
            pix = pix.scale_simple(max(1, int(w * scale)), max(1, int(h * scale)), GdkPixbuf.InterpType.BILINEAR)
        self.image.set_from_pixbuf(pix)
        return self.take()

    def on_key(self, _w, event):
        command = self.overlay.command_for_key(event.keyval if event.keyval < 256 else 0)
        if command == 'fullscreen':
            self.fullscreen = not self.fullscreen
            (self.window.fullscreen if self.fullscreen else self.window.unfullscreen)()
        elif command:
            self.pending = command

    def take(self):
        command, self.pending = self.pending, ''
        return command

    def keys(self):
        return self.take()

    def _closed(self):
        self.window = None

    def close(self):
        if self.window is not None:
            self.window.destroy()
            self.window = None
