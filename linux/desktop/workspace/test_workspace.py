#!/usr/bin/env python3
"""Lock and window-closing tests for veynor-workspace, with a stand-in for GTK, WebKit and D-Bus.

  python3 linux/desktop/workspace/test_workspace.py
"""
import gc
import http.client
import importlib.machinery
import importlib.util
import sys
import tempfile
import threading
import types
import unittest
import urllib.parse
import weakref
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
LOGIN = 'org.freedesktop.login1'
SESSION = LOGIN + '.Session'


class Value:
    def __init__(self, value):
        self.value = value

    def unpack(self):
        return self.value


class Bus:
    """The system bus. Like the real one, signals stop when nobody holds the connection."""
    session = {'Active': True, 'LockedHint': False}
    live = None

    def __init__(self):
        self.handlers = []

    def call_sync(self, _name, _path, _iface, method, _args, *_):
        return Value({'GetUser': ('/user',), 'Get': (('8', '/session/8'),),
                      'GetAll': (dict(self.session),)}[method])

    def signal_subscribe(self, _sender, _iface, _signal, path, _arg, _flags, callback):
        self.handlers.append((path, callback))


def send(values, iface=SESSION):
    bus = Bus.live and Bus.live()
    for path, callback in (bus.handlers if bus else []):
        callback(None, LOGIN, path, '', 'PropertiesChanged', Value((iface, values, [])))


def bus_get_sync(kind, _cancel):
    if kind != 'system':
        raise GLibError('no session bus in this test')
    bus = Bus()
    Bus.live = weakref.ref(bus)
    return bus


class GLibError(Exception):
    pass


class Object:
    """A GTK or WebKit object: keeps its handlers (and what they hold) until they are disconnected."""
    def __init__(self, *_, **kw):
        self.handlers, self.kw, self.child = {}, kw, None

    def connect(self, name, callback):
        self.handlers[len(self.handlers) + 1] = (name, callback)
        return len(self.handlers)

    def disconnect(self, number):
        del self.handlers[number]

    def add(self, child):
        self.child = child

    def get_child(self):
        return self.child

    def reload(self):
        self.reloads = self.__dict__.get('reloads', 0) + 1

    def destroy(self):
        # GTK drops the handlers of destroyed widgets itself, but not those of other objects.
        handlers, self.handlers, child, self.child = self.handlers, {}, self.child, None
        for name, callback in handlers.values():
            if name == 'destroy':
                callback(self)
        child.handlers = {}

    def __getattr__(self, name):
        if name.startswith('__'):
            raise AttributeError(name)
        return lambda *_, **__: mock.MagicMock()


def load():
    glib = types.SimpleNamespace(Error=GLibError, Variant=lambda _t, v: v, VariantType=mock.MagicMock())
    gio = mock.MagicMock()
    gio.bus_get_sync, gio.BusType.SYSTEM, gio.BusType.SESSION = bus_get_sync, 'system', 'session'
    gtk = mock.MagicMock()
    gtk.Application, gtk.ApplicationWindow = type('Application', (), {'__init__': lambda self, **_: None}), Object
    webkit = mock.MagicMock()
    webkit.WebView, webkit.UserContentManager = Object, Object
    repo = types.SimpleNamespace(Gdk=mock.MagicMock(), Gio=gio, Gtk=gtk, GLib=glib, WebKit2=webkit)
    gi = types.SimpleNamespace(require_version=lambda *_: None, repository=repo)
    path = str(Path(__file__).with_name('veynor-workspace'))
    with mock.patch.dict(sys.modules, {'gi': gi, 'gi.repository': repo}), mock.patch.object(sys, 'argv', ['x']):
        loader = importlib.machinery.SourceFileLoader('workspace', path)
        module = importlib.util.module_from_spec(importlib.util.spec_from_loader('workspace', loader))
        loader.exec_module(module)
    return module


class NewsTest(unittest.TestCase):
    """The local server passes on Google News, for Veynor's own page only."""
    def setUp(self):
        spec = importlib.util.spec_from_file_location('serve', Path(__file__).with_name('serve.py'))
        self.serve = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.serve)
        self.asked = []
        self.serve.fetch_news = lambda uri: self.asked.append(uri) or b'<rss/>'
        self.server = self.serve.ThreadingHTTPServer(('127.0.0.1', 0), self.serve.Handler)
        self.host = f'127.0.0.1:{self.server.server_port}'
        self.server.origin_host = self.host
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()

    def ask(self, feed, **headers):
        c = http.client.HTTPConnection(self.host, timeout=5)
        c.request('GET', '/_veynor/news?feed=' + urllib.parse.quote(feed, safe=''), headers={'Host': self.host, **headers})
        answer = c.getresponse()
        body = answer.read()
        c.close()
        return answer.status, body

    def test_only_google_news_and_only_for_veynors_page(self):
        good = 'https://news.google.com/rss/search?q=a%20b'
        self.assertEqual(self.ask(good), (200, b'<rss/>'))
        self.assertEqual(self.asked, [good])
        for bad in ('https://news.google.com.evil.example/rss', 'https://news.google.com/rssx', 'http://news.google.com/rss', 'https://news.google.com@evil.example/rss',
                    'file:///etc/passwd', 'http://127.0.0.1:47654/', ''):
            self.assertEqual(self.ask(bad)[0], 403, bad)
        self.assertEqual(self.ask(good, Host='evil.example')[0], 403)
        self.assertEqual(self.ask(good, **{'Sec-Fetch-Site': 'cross-site'})[0], 403)
        self.assertEqual(len(self.asked), 1)

    def test_no_internet_is_an_error_not_a_crash(self):
        def offline(_uri):
            raise OSError('offline')
        self.serve.fetch_news = offline
        self.assertEqual(self.ask('https://news.google.com/rss')[0], 502)


class LockTest(unittest.TestCase):
    def setUp(self):
        Bus.session = {'Active': True, 'LockedHint': False}
        self.module = load()
        self.sent = []
        self.module.tell_hand_daemon = lambda command, _what: self.sent.append(command)
        self.app = self.module.Workspace()
        self.app.gesture_changed = lambda: None
        self.app.gesture_mode = 'on'
        self.app.hand_conn = object()
        self.app.watch_screen_lock()
        gc.collect()

    def test_lock_turns_the_camera_off_and_pauses_gestures(self):
        self.assertEqual(self.sent, [])
        send({'Active': False})
        self.assertEqual(self.sent, [b'camera-off\n'])
        self.assertEqual(self.app.gesture_mode, 'paused')

    def test_unlock_never_turns_anything_back_on(self):
        send({'Active': False})
        send({'Active': True})
        self.assertEqual(self.app.gesture_mode, 'paused')
        self.assertEqual(self.sent, [b'camera-off\n'])
        self.assertFalse(self.app.screen_lock_sources)

    def test_every_lock_counts(self):
        for active in (False, True, False):
            send({'Active': active})
        self.assertEqual(len(self.sent), 2)

    def test_lockers_that_only_set_the_hint(self):
        send({'LockedHint': True})
        self.assertEqual(self.sent, [b'camera-off\n'])

    def test_other_changes_are_ignored(self):
        send({'IdleHint': True})
        send({'Active': False}, iface=LOGIN + '.User')
        self.assertEqual(self.sent, [])

    def test_already_locked_at_start(self):
        Bus.session = {'Active': False, 'LockedHint': False}
        app = self.module.Workspace()
        app.gesture_changed = lambda: None
        app.watch_screen_lock()
        self.assertTrue(app.screen_lock_sources)

    def test_webcam_stops_even_if_the_tracking_service_is_gone(self):
        tracker = self.app.local_tracker = mock.MagicMock()
        self.app.hand_conn = None
        send({'Active': False})
        tracker.send_signal.assert_called_once_with(15)


class CloseTest(unittest.TestCase):
    def test_a_closed_window_lets_go_of_its_page(self):
        app = load().Workspace()
        app.context, app.device_key, app.native = object(), 'key', []
        app.open_tool('maps')
        window = app.windows['maps']
        page = weakref.ref(window.child)
        gc.collect()
        gc.disable()   # GObject reference cycles are not found by Python's collector
        try:
            window.destroy()
            self.assertNotIn('maps', app.windows)
            self.assertFalse(page() and any(n.endswith('veynorDesktop') for n, _ in
                                            page().kw['user_content_manager'].handlers.values()))
        finally:
            gc.enable()


class EngineTest(unittest.TestCase):
    def setUp(self):
        self.module = load()
        self.timers = []
        self.module.GLib.timeout_add = lambda _ms, run: self.timers.append(run)
        self.app = self.module.Workspace()
        self.app.context, self.app.device_key, self.app.native = object(), 'key', []

    def page(self, tool):
        self.app.open_tool(tool)
        return self.app.windows[tool].child

    def test_everyday_apps_share_one_engine(self):
        notes = self.page('notes')
        self.assertIs(notes.kw['web_context'], self.app.context)
        for tool in ('calculator', 'settings', 'maps'):
            page = self.page(tool)
            self.assertIs(page.kw['related_view'], notes)
            self.assertNotIn('web_context', page.kw)

    def test_drawing_mode_is_chosen_before_the_page_exists(self):
        # Set afterwards, a window that shares an engine stays blank.
        webkit = self.module.WebKit2
        for gpu, expected in ((True, 0), (False, 1)):
            webkit.Settings.reset_mock()
            self.app.gpu = gpu
            page = self.page('maps' if gpu else 'music')
            self.assertIs(page.kw['settings'], webkit.Settings.return_value)
            self.assertEqual(webkit.Settings.return_value.set_hardware_acceleration_policy.call_count, expected)

    def test_websites_ai_and_camera_never_share(self):
        self.page('notes')
        for tool in ('app-shop', 'assistant', 'second-brain', 'subtitles', 'camera', 'gesture-lab'):
            self.assertNotIn('related_view', self.page(tool).kw)

    def test_nobody_joins_the_engine_of_a_website(self):
        self.page('app-shop')
        self.assertNotIn('related_view', self.page('notes').kw)

    def test_the_browser_never_uses_veynors_engine_page_or_key(self):
        with tempfile.TemporaryDirectory() as home:
            self.module.BROWSER = Path(home) / 'browser'
            self.app.open_browser = mock.MagicMock()
            self.app.open_tool('browser', 'https://example.com')
            self.app.open_browser.assert_called_once_with('https://example.com')
            self.assertNotIn('browser', self.app.windows)
            source = Path(__file__).with_name('veynor-workspace').read_text()
            part = source[source.index('class Browser:'):source.index('class Workspace(')]
            for secret in ('bridge_script', 'device_key', 'app.context', 'add_script', 'script_message', 'app.manager'):
                self.assertNotIn(secret, part)
            self.assertIn('set_sandbox_enabled(True)', part)

    def test_what_you_type_becomes_a_website_or_a_search(self):
        go = self.module.web_address
        self.assertEqual(go('example.com'), 'https://example.com')
        self.assertEqual(go(' http://example.com/a?b=c '), 'http://example.com/a?b=c')
        self.assertEqual(go('localhost:3000'), 'http://localhost:3000')
        for words in ('blue shoes', 'what is 2+2?', 'weather'):
            self.assertTrue(go(words).startswith('https://duckduckgo.com/?q='), words)
        self.assertEqual(go('a&b=c'), 'https://duckduckgo.com/?q=a%26b%3Dc')

    def test_the_browser_never_opens_files_or_veynor_itself(self):
        for bad in ('file:///etc/passwd', 'javascript:alert(1)', 'data:text/html,x', 'about:config', '', '   ', 'https://me:secret@example.com',
                    'http://127.0.0.1:47653/', 'http://localhost:47653', 'http://127.1:47653/', 'http://127.0.0.1:47654/', 'https://a.com\nx', 'x' * 5000):
            self.assertIsNone(self.module.web_address(bad), bad)
        self.assertTrue(self.module.web_page('http://127.0.0.1:3000/'))

    def test_a_clicked_link_goes_to_the_chosen_browser_or_ours(self):
        app, info = self.app, self.module.Gio.AppInfo.get_default_for_uri_scheme
        app.open_browser = mock.MagicMock()
        firefox = info.return_value
        firefox.get_id.return_value, firefox.launch_uris.return_value = 'firefox.desktop', True
        app.open_link('https://example.com/a')
        firefox.launch_uris.assert_called_once_with(['https://example.com/a'], None)
        app.open_browser.assert_not_called()
        info.return_value = None
        app.open_link('https://example.com/a')
        app.open_browser.assert_called_once_with('https://example.com/a')
        for bad in ('file:///etc/passwd', 'http://127.0.0.1:47653/', 'mailto:a@b.c'):
            app.open_link(bad)
        self.assertEqual(app.open_browser.call_count, 1)

    def test_a_page_can_only_open_a_link_after_a_click(self):
        kinds, self.app.open_link = self.module.WebKit2.PolicyDecisionType, mock.MagicMock()
        for clicked in (False, True):
            decision = mock.MagicMock()
            action = decision.get_navigation_action.return_value
            action.is_user_gesture.return_value = clicked
            action.get_request.return_value.get_uri.return_value = 'https://example.com/'
            self.assertTrue(self.app.on_policy(None, decision, kinds.NEW_WINDOW_ACTION))
            decision.ignore.assert_called_once()
            self.assertEqual(self.app.open_link.call_count, int(clicked))

    def test_sharing_goes_on_after_the_first_window_closes(self):
        self.page('notes')
        maps = self.page('maps')
        self.app.windows['notes'].destroy()
        self.assertIs(self.page('calculator').kw['related_view'], maps)

    def test_close_others_keeps_the_window_that_asked(self):
        for tool in ('notes', 'maps', 'assistant'):
            page = self.page(tool)
        page.get_uri = lambda: self.module.URL
        self.app.on_message('assistant', page, 'close-others')
        for run in self.timers:
            run()
        self.assertEqual(list(self.app.windows), ['assistant'])

    def test_only_settings_opens_the_update_page_and_only_that_page(self):
        self.app.open_link = opened = mock.MagicMock()
        for tool, text in (('notes', 'get-update'), ('settings', 'get-update:https://example.com')):
            self.say(tool, text)
        opened.assert_not_called()
        self.say('settings', 'get-update')
        opened.assert_called_once_with('https://github.com/2amcases/veynor-os/releases/latest')

    def say(self, tool, text):
        page = self.page(tool)
        page.get_uri = lambda: self.module.URL
        self.app.on_message(tool, page, text)

    def test_the_wifi_password_never_shows_in_the_command(self):
        ran = []
        with mock.patch.object(self.module, 'run_cmd', side_effect=lambda args, *_: ran.append(args) or (0, '', '')), \
                mock.patch.object(self.module, 'wifi_join', return_value=(True, 'Connected to Home.')) as join:
            ok, _ = self.module.run_host_action({'do': 'wifi-connect', 'ssid': 'Home', 'password': 'correct horse'})
            self.module.run_host_action({'do': 'wifi-connect', 'ssid': 'Cafe'})
        self.assertTrue(ok)
        join.assert_called_once_with('Home', 'correct horse')
        self.assertEqual(ran, [['nmcli', 'device', 'wifi', 'connect', 'Cafe']])

    def test_only_a_device_that_paired_is_trusted(self):
        for said, trusted in (('Pairing successful', True), ('org.bluez.Error.AlreadyExists', True), ('Failed to pair', False)):
            ran = []
            with mock.patch.object(self.module, 'run_cmd', side_effect=lambda args, *_: ran.append(args) or (0, said, '')):
                ok, _ = self.module.run_host_action({'do': 'bt-pair', 'mac': 'AA:BB:CC:DD:EE:FF'})
            self.assertEqual(ok, trusted)
            self.assertEqual(['bluetoothctl', 'trust', 'AA:BB:CC:DD:EE:FF'] in ran, trusted)

    def test_admin_only_runs_a_file_nobody_else_can_change(self):
        safe = self.module.only_admin_can_change
        with tempfile.TemporaryDirectory() as folder:
            mine = Path(folder) / 'veynor-password-policy'
            mine.write_text('#!/bin/sh\n')
            self.assertFalse(safe(mine))
        self.assertFalse(safe(Path('/usr/local/lib/veynor/not-there')))
        self.assertTrue(safe(Path('/bin/ls')) or Path('/bin').is_symlink())
        self.assertFalse(str(self.module.Workspace.PASSWORD_POLICY).startswith(str(Path.home())))

    def test_only_the_top_page_can_give_commands(self):
        # An App Shop app runs in a locked frame, and WebKit lets frames use the same channel.
        def said(value, text=True):
            return types.SimpleNamespace(get_js_value=lambda: types.SimpleNamespace(is_string=lambda: text, to_string=lambda: value))
        signed = self.module.signed
        self.assertEqual(signed(said('abc123 close-others'), 'abc123'), 'close-others')
        self.assertEqual(signed(said('abc123 alerts:{"a": 1}'), 'abc123'), 'alerts:{"a": 1}')
        for value in ('close-others', 'native:firefox-esr.desktop', 'wrong close-others', 'undefined close-others', ' close-others', 'abc123', 'abc123 ', '', '\u00e9 close'):
            self.assertIsNone(signed(said(value), 'abc123'), value)
        self.assertIsNone(signed(said('abc123 close', text=False), 'abc123'))
        self.page('notes')
        self.app.on_message('notes', types.SimpleNamespace(get_uri=lambda: self.module.URL), None)
        self.assertIn('notes', self.app.windows)

    def test_every_window_gets_its_own_token_in_the_top_page_only(self):
        with mock.patch.object(self.module.secrets, 'token_hex', side_effect=['one', 'two']), \
                mock.patch.object(self.module, 'bridge_script', side_effect=lambda t: 'bridge ' + t):
            self.module.WebKit2.UserScript.reset_mock()
            self.page('notes')
            self.page('maps')
        calls = [c.args for c in self.module.WebKit2.UserScript.call_args_list if str(c.args[0]).startswith('bridge ')]
        self.assertEqual([c[0] for c in calls], ['bridge one', 'bridge two'])
        for c in calls:
            self.assertIs(c[1], self.module.WebKit2.UserContentInjectedFrames.TOP_FRAME)

    def test_a_closing_window_waits_until_its_page_has_saved(self):
        self.page('notes')
        window = self.app.windows['notes']
        self.app.close_window('notes')
        self.assertIn('notes', self.app.windows)          # hidden, still saving
        self.app.finish_closing('notes', window)           # the page answered
        self.assertNotIn('notes', self.app.windows)
        self.page('notes')
        again = self.app.windows['notes']
        for run in self.timers:
            run()                                          # the old window's time limit leaves the new one alone
        self.assertIs(self.app.windows['notes'], again)

    def test_opening_an_app_that_is_still_closing_keeps_it(self):
        self.page('notes')
        window = self.app.windows['notes']
        self.app.close_window('notes')
        self.app.open_tool('notes')
        self.app.finish_closing('notes', window)
        self.assertIs(self.app.windows['notes'], window)

    def test_a_stopped_engine_restarts_once_and_never_loops(self):
        page = self.page('notes')
        self.app.on_engine_stopped('notes', page)
        self.app.on_engine_stopped('notes', page)
        self.assertEqual(page.reloads, 1)

    def test_only_a_real_graphics_driver_counts(self):
        with tempfile.TemporaryDirectory() as folder:
            drm = Path(folder)
            self.assertFalse(self.module.has_gpu(drm))
            for number, driver, expected in ((128, 'virtio-pci', False), (129, 'i915', True)):
                (drm / driver).mkdir()
                node = drm / f'renderD{number}' / 'device'
                node.mkdir(parents=True)
                (node / 'driver').symlink_to(drm / driver)
                self.assertEqual(self.module.has_gpu(drm), expected)

    def test_saved_file_names_stay_inside_downloads(self):
        for given, wanted in (('a.json', 'a.json'), ('../../.bashrc', '_.._.bashrc'), ('.hidden', 'hidden'), ('', 'veynor-file'),
                              (None, 'veynor-file'), ('a\x00b/c.txt', 'a_b_c.txt'), ('...', 'veynor-file')):
            name = self.module.safe_file_name(given)
            self.assertEqual(name, wanted)
            self.assertEqual(Path(name).name, name)
        self.assertLess(len(self.module.safe_file_name('x' * 900 + '.json')), 140)
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / 'a.json').write_text('mine')
            self.assertEqual(self.module.free_path(folder, 'a.json').name, 'a (2).json')
            self.assertEqual(self.module.free_path(folder, 'b.json').name, 'b.json')

    def download(self, uri):
        d = mock.MagicMock()
        d.get_request.return_value.get_uri.return_value = uri
        self.app.on_download(None, d)
        return d, {c.args[0]: c.args[1] for c in d.connect.call_args_list}

    def test_only_veynors_own_files_can_be_saved(self):
        for uri in ('blob:null/123', 'https://example.com/a.zip', 'blob:https://example.com/1', 'file:///etc/passwd', ''):
            d, handlers = self.download(uri)
            d.cancel.assert_called_once()
            self.assertEqual(handlers, {})

    def test_a_saved_file_is_private_and_reported_once(self):
        with tempfile.TemporaryDirectory() as folder:
            self.module.downloads_folder = lambda: Path(folder)
            d, on = self.download('blob:' + self.module.URL + '1')
            on['decide-destination'](d, 'veynor-backup.json')
            path = Path(folder) / 'veynor-backup.json'
            d.set_destination.assert_called_once_with(path.as_uri())
            path.write_text('x')
            on['finished'](d)
            on['finished'](d)
            page = d.get_web_view.return_value
            self.assertEqual(page.evaluate_javascript.call_count, 1)
            self.assertIn('"ok": true', page.evaluate_javascript.call_args.args[0])
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)

    def test_a_failed_save_says_so_and_leaves_no_half_file(self):
        with tempfile.TemporaryDirectory() as folder:
            self.module.downloads_folder = lambda: Path(folder)
            d, on = self.download('blob:' + self.module.URL + '1')
            on['decide-destination'](d, 'a.json')
            (Path(folder) / 'a.json').write_text('half')
            on['failed'](d, None)
            on['finished'](d)
            self.assertFalse((Path(folder) / 'a.json').exists())
            self.assertIn('"ok": false', d.get_web_view.return_value.evaluate_javascript.call_args.args[0])
            self.assertEqual(d.get_web_view.return_value.evaluate_javascript.call_count, 1)


if __name__ == '__main__':
    unittest.main()
