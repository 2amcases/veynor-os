#!/usr/bin/python3
"""Window, camera permission and X11 adapter for the local Vey gesture view."""
import json
import os
import signal
import sys
import time
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread


LOCKERS = (
    ('org.freedesktop.ScreenSaver', '/org/freedesktop/ScreenSaver'),
    ('org.xfce.ScreenSaver', '/org/xfce/ScreenSaver'),
)
CLICK_GAP = 0.5


def read_frame(message):
    """Accept only a bounded pointer coordinate and a Boolean left-click intent."""
    if set(message) != {'kind', 'point', 'click'} or type(message['click']) is not bool:
        raise ValueError('Invalid gesture frame')
    point = message['point']
    if point is not None:
        if not isinstance(point, dict) or set(point) != {'x', 'y'} or any(
            type(value) not in (int, float) or not 0 <= value <= 1 for value in point.values()
        ):
            raise ValueError('Invalid gesture position')
    return point, message['click']


class Assets(SimpleHTTPRequestHandler):
    def send_head(self):
        if self.headers.get('Host') != f'127.0.0.1:{self.server.server_port}':
            self.send_error(403)
            return None
        return super().send_head()

    def list_directory(self, path):
        self.send_error(404)

    def end_headers(self):
        self.send_header('Content-Security-Policy',
                         "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; "
                         "media-src 'self' blob:; object-src 'none'; frame-src 'none'; "
                         "frame-ancestors 'none'; form-action 'none'; base-uri 'none'")
        self.send_header('Permissions-Policy', 'camera=(self), microphone=()')
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Cache-Control', 'no-store')
        super().end_headers()

    def log_message(self, *_):
        pass


def run():
    import gi
    gi.require_version('Gtk', '3.0')
    gi.require_version('WebKit2', '4.1')
    from gi.repository import Gdk, Gio, GLib, Gtk, WebKit2
    from Xlib import X, display
    from Xlib.ext import xtest

    class GestureWindow:
        def __init__(self, url):
            self.url = url
            self.phase = 'off'
            self.deadline = 0.0
            self.last_click = float('-inf')
            self.prompt = None
            self.x11 = display.Display()
            if not self.x11.has_extension('XTEST'):
                raise RuntimeError('The guest X11 display does not support XTEST.')
            self.root = self.x11.screen().root
            self.width = self.height = 1
            bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
            self.lockers = [Gio.DBusProxy.new_sync(
                bus, Gio.DBusProxyFlags.DO_NOT_AUTO_START, None, name, path, name, None,
            ) for name, path in LOCKERS]
            for locker in self.lockers:
                locker.connect('g-signal', self.lock_changed)

            window = self.window = Gtk.Window(title='Veynor Gesture Control')
            window.set_default_size(440, 250)
            window.set_keep_above(True)
            window.set_wmclass('veynor-gestures', 'VeynorGestures')
            window.set_icon_name('input-mouse')
            window.connect('destroy', Gtk.main_quit)
            window.connect('window-state-event', self.window_state)
            self.open_view()
            window.show_all()
            GLib.timeout_add(500, self.check_session)

        def open_view(self):
            web = self.web = WebKit2.WebView.new_with_context(WebKit2.WebContext.new_ephemeral())
            settings = web.get_settings()
            settings.set_enable_media_stream(True)
            settings.set_enable_fullscreen(False)
            settings.set_javascript_can_open_windows_automatically(False)
            web.connect('decide-policy', self.navigation)
            web.connect('context-menu', lambda *_: True)
            web.connect('permission-request', self.permission)
            web.connect('web-process-terminated', lambda *_: self.window.destroy())
            messages = web.get_user_content_manager()
            messages.connect('script-message-received::gesture', self.receive)
            if not messages.register_script_message_handler('gesture'):
                raise RuntimeError('Could not register the local gesture view.')
            self.window.add(web)
            web.load_uri(self.url)
            web.show()

        def unlocked(self):
            # Require a live XFCE lock monitor before accepting pointer input.
            available = False
            for locker in self.lockers:
                if locker.get_name_owner() is None:
                    continue
                try:
                    active, = locker.call_sync('GetActive', None, Gio.DBusCallFlags.NO_AUTO_START,
                                               250, None).unpack()
                except GLib.Error:
                    continue
                if active:
                    return False
                available = True
            return available

        def check_session(self):
            if self.phase != 'off':
                if time.monotonic() > self.deadline or not self.unlocked():
                    self.stop('Tracking stopped. Start the camera again to resume.')
                else:
                    self.refresh_geometry()
            return True

        def refresh_geometry(self):
            size = self.root.get_geometry()
            self.width, self.height = size.width, size.height

        def lock_changed(self, proxy, sender, name, parameters):
            if name == 'ActiveChanged' and parameters.unpack() == (True,) and self.phase != 'off':
                self.stop('Tracking stopped because the screen locked.')

        def window_state(self, window, event):
            if event.new_window_state & (Gdk.WindowState.ICONIFIED | Gdk.WindowState.WITHDRAWN):
                if self.phase != 'off':
                    self.stop()
            return False

        def navigation(self, web, decision, kind):
            if kind == WebKit2.PolicyDecisionType.NAVIGATION_ACTION:
                if decision.get_navigation_action().get_request().get_uri() == self.url:
                    return False
            elif kind == WebKit2.PolicyDecisionType.RESPONSE:
                return False
            decision.ignore()
            return True

        def permission(self, web, request):
            if (self.phase != 'starting' or self.prompt or web.get_uri() != self.url
                    or not isinstance(request, WebKit2.UserMediaPermissionRequest)
                    or not request.props.is_for_video_device or request.props.is_for_audio_device):
                request.deny()
                return True

            dialog = Gtk.MessageDialog(transient_for=self.window, modal=True,
                                       message_type=Gtk.MessageType.QUESTION,
                                       text='Allow camera access for gesture control?')
            dialog.format_secondary_text('The camera is used on this device to move the Linux pointer.')
            dialog.add_button('Cancel', Gtk.ResponseType.CANCEL)
            dialog.add_button('Allow camera', Gtk.ResponseType.ACCEPT)
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            self.prompt = dialog

            def respond(prompt, response):
                self.prompt = None
                prompt.destroy()
                if response == Gtk.ResponseType.ACCEPT and self.phase == 'starting' and self.unlocked():
                    self.refresh_geometry()
                    self.phase = 'active'
                    self.deadline = time.monotonic() + 8
                    request.allow()
                else:
                    self.phase = 'off'
                    request.deny()

            dialog.connect('response', respond)
            dialog.show_all()
            return True

        def stop(self, notice=None):
            self.phase = 'off'
            if self.prompt:
                self.prompt.response(Gtk.ResponseType.CANCEL)
            self.web.set_camera_capture_state(WebKit2.MediaCaptureState.NONE)
            # A new ephemeral view clears camera grants and pending tracking work.
            self.web.get_user_content_manager().unregister_script_message_handler('gesture')
            self.web.destroy()
            self.open_view()
            if notice:
                self.window.set_title(f'Veynor Gesture Control · {notice}')

        def receive(self, manager, result):
            if self.web.get_uri() != self.url:
                return
            payload = result.get_js_value().to_string()
            if len(payload) > 256:
                return
            try:
                message = json.loads(payload)
                if not isinstance(message, dict):
                    return
                kind = message.get('kind')
                if kind == 'frame' and self.phase == 'active':
                    self.pointer(*read_frame(message))
                elif kind == 'start' and self.phase == 'off' and self.window.is_active():
                    if not self.unlocked():
                        self.stop('An active XFCE screen locker is required.')
                        return
                    self.window.set_title('Veynor Gesture Control')
                    self.phase = 'starting'
                    self.deadline = time.monotonic() + 60
                elif kind == 'failed' and self.phase != 'off':
                    self.stop('Camera or tracking unavailable.')
                elif kind == 'stop':
                    self.stop()
            except (ValueError, TypeError, RecursionError):
                return

        def pointer(self, point, click):
            now = time.monotonic()
            if now >= self.deadline:
                return
            self.deadline = now + 2
            if point is None:
                return
            xtest.fake_input(self.x11, X.MotionNotify, root=self.root,
                             x=round(point['x'] * (self.width - 1)),
                             y=round(point['y'] * (self.height - 1)))
            if click and now - self.last_click >= CLICK_GAP:
                xtest.fake_input(self.x11, X.ButtonPress, detail=1)
                xtest.fake_input(self.x11, X.ButtonRelease, detail=1)
                self.last_click = now
            self.x11.flush()

    if os.geteuid() == 0 or os.environ.get('XDG_SESSION_TYPE') != 'x11':
        raise RuntimeError('Open Gesture Control as your desktop user in the XFCE X11 session.')
    assets = Path(__file__).resolve().parent / 'web'
    if not (assets / 'index.html').is_file():
        raise RuntimeError('The built Vey gesture view is missing.')
    with ThreadingHTTPServer(('127.0.0.1', 0), partial(Assets, directory=assets)) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            controller = GestureWindow(f'http://127.0.0.1:{server.server_port}/index.html')
            GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, controller.window.destroy)
            Gtk.main()
        finally:
            server.shutdown()


if __name__ == '__main__':
    try:
        run()
    except (ImportError, RuntimeError, OSError) as error:
        print(f'Veynor Gesture Control: {error}', file=sys.stderr)
        sys.exit(1)
