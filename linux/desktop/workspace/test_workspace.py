#!/usr/bin/env python3
"""Lock, window-closing and printer tests for veynor-workspace, with a stand-in for GTK, WebKit and D-Bus.

  python3 linux/desktop/workspace/test_workspace.py
"""
import gc
import getpass
import http.client
import importlib.machinery
import importlib.util
import json
import os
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


class NightLightTest(unittest.TestCase):
    """Settings → Night light: who may ask, what may be asked, and that every question gets an answer."""
    HERE = {'DISPLAY': ':0', 'XDG_SESSION_TYPE': 'x11', 'XDG_CURRENT_DESKTOP': 'XFCE'}
    SET = {'do': 'set', 'mode': 'schedule', 'from': '21:00', 'to': '07:00', 'strength': 'low'}

    def setUp(self):
        self.module = load()
        self.module.LOCAL_HOST = True
        self.module.NIGHTLIGHT = Path(__file__)
        self.addCleanup(mock.patch.stopall)
        mock.patch.dict(os.environ, self.HERE).start()
        os.environ.pop('WAYLAND_DISPLAY', None)
        self.ran, self.code, self.said = [], 0, []
        self.answer = '{"mode": "on", "from": "21:00", "to": "07:00", "strength": "low", "state": "on"}'
        self.module.run_cmd = lambda args, *_: self.ran.append(args[1:]) or ((0, self.answer, '') if args[1] == 'status' else (self.code, '', ''))
        self.module.GLib.idle_add = lambda run, *args: run(*args)
        self.app = self.module.Workspace()
        self.app.context, self.app.device_key, self.app.native = object(), 'key', []

    def ask(self, message, tool='settings'):
        self.app.open_tool(tool)
        page = self.app.windows[tool].child
        page.get_uri = lambda: self.module.URL
        page.evaluate_javascript = lambda script, *_: self.said.append(json.loads(script.split('{detail: ', 1)[1].rsplit('}))', 1)[0]))
        before = len(self.said)
        self.app.on_message(tool, page, message)
        for _ in range(200):
            if len(self.said) > before:
                return self.said[-1]
            threading.Event().wait(.005)
            if self.app.night_worker is None:
                return None
        self.fail('no answer')

    def test_only_settings_is_heard(self):
        for tool in ('notes', 'launcher', 'app-shop'):
            self.assertIsNone(self.ask('nightlight-status', tool))
            self.assertIsNone(self.ask('nightlight-action:' + json.dumps(self.SET), tool))
        self.assertEqual(self.ran, [])

    def test_the_answers(self):
        self.assertEqual(self.ask('nightlight-status'), {**json.loads(self.answer), 'ok': None})
        self.assertEqual(self.ask('nightlight-action:' + json.dumps(self.SET))['ok'], True)
        self.assertEqual(self.ran, [['status'], ['set', 'schedule', '21:00', '07:00', 'low'], ['status']])
        self.code = 1
        self.assertEqual(self.ask('nightlight-action:{"do":"try","strength":"high"}')['ok'], False)
        self.answer = 'not json'
        self.assertEqual((self.said[-1]['ok'], self.ask('nightlight-action:{"do":"try-stop"}')['state']), (False, 'stopped'))

    def test_anything_else_is_refused(self):
        bad = [{**self.SET, 'mode': 'ON'}, {**self.SET, 'mode': ['on']}, {**self.SET, 'from': '24:00'}, {**self.SET, 'from': '21:00\n'}, {**self.SET, 'to': '--help'},
               {**self.SET, 'to': None}, {**self.SET, 'strength': 'max; reboot'}, {**self.SET, 'do': 'run'}, {'do': 'try'}, {'do': 'try', 'strength': 7}, [], 7, 'x']
        for req in bad:
            self.assertEqual(self.ask('nightlight-action:' + json.dumps(req))['ok'], False, req)
        self.assertEqual(self.ask('nightlight-action:{' + 'x' * 500)['ok'], False)
        self.assertEqual({tuple(r) for r in self.ran}, {('status',)})

    def test_only_an_xfce_session_on_x11_on_this_computer(self):
        here = self.module.night_light_here
        self.assertTrue(here(self.HERE))
        for change in ({'DISPLAY': ''}, {'DISPLAY': 'localhost:10.0'}, {'WAYLAND_DISPLAY': 'wayland-0'}, {'XDG_SESSION_TYPE': 'wayland'}, {'XDG_CURRENT_DESKTOP': 'ubuntu:GNOME'}, {'XDG_CURRENT_DESKTOP': ''}):
            self.assertFalse(here({**self.HERE, **change}), change)
        self.module.LOCAL_HOST = False
        self.assertFalse(here(self.HERE))
        self.ask('nightlight-status', 'settings') if self.app.night_worker else self.app.night_light(None)
        self.assertEqual(self.ran, [])
        self.module.LOCAL_HOST, self.module.NIGHTLIGHT = True, Path('/not/there')
        self.assertFalse(here(self.HERE))
        self.assertIn("'__veynorNightLight',{value:false}", self.module.night_light_script(False))


def lpstat(queue, head='is idle.  enabled since Sun Dec 27 17:00:00 2026', said='', alerts='none', about='Test Printer'):
    return (f'printer {queue} {head}\n' + (f'\t{said}\n' if said else '') + '\tForm mounted:\n\tContent types: any\n\tPrinter types: unknown\n'
            f'\tDescription: {about}\n\tAlerts: {alerts}\n\tLocation: \n\tConnection: direct\n')


class PrinterTest(unittest.TestCase):
    """Settings → Printers, with pretend commands and a pretend cups-pk-helper."""
    def setUp(self):
        m = self.module = load()
        m.LOCAL_HOST = True
        m.shutil = mock.MagicMock()
        m.shutil.which.side_effect = lambda tool: None if tool in self.missing else '/usr/bin/' + tool
        m.start_polkit_agent = lambda: self.did.append('agent')
        m.time = mock.MagicMock()
        m.socket = mock.MagicMock()
        m.socket.gethostname.return_value = 'mypc'
        m.printer_cmd = self.run_fake
        self.missing, self.did, self.ran, self.refuse = {'ipptool'}, [], [], None
        self.queues = {'Test_Printer': 'ipp://printer.local:8631/ipp/print', 'Office': 'implicitclass://Office/'}
        self.states, self.jobs, self.default, self.running = {}, '', 'Office', True
        self.dns = {'_ipp._tcp': '', '_ipps._tcp': ''}
        self.answers = {}
        self.optionless = False
        self.off, self.refusing, self.new_off, self.wakes = set(), set(), (False, False), 0
        bus = mock.MagicMock()
        bus.call_sync.side_effect = self.helper
        m.Gio.bus_get_sync = lambda *_: bus

    def run_fake(self, args, _timeout=10, _stdin=None):
        self.ran.append(args)
        if tuple(args[:1]) in self.answers:
            return self.answers[tuple(args[:1])]
        if args[0] == 'ippfind':
            return 0, self.dns[args[3]], ''
        if args[0] == 'lpoptions':
            if args[1] == '-d':
                self.default = args[2]
                return 0, '', ''
            return (1, '', 'lpoptions: Unable to get PPD file') if self.optionless else (0, 'PageSize/Media Size: *A4', '')
        if args == ['lpstat', '-r']:
            return 0, 'scheduler is running\n' if self.running else 'scheduler is not running\n', ''
        if args == ['lpstat', '-v']:
            return 0, ''.join(f'device for {q}: {u}\n' for q, u in self.queues.items()), ''
        if args == ['lpstat', '-d']:
            return 0, f'system default destination: {self.default}\n' if self.default else 'no system default destination\n', ''
        if args == ['lpstat', '-o']:
            return 0, self.jobs, ''
        if args[:2] == ['lpstat', '-a']:
            return 0, f'{args[2]} {"not " if args[2] in self.refusing else ""}accepting requests since Sun Dec 27 17:00:00 2026\n', ''
        if args[:3] == ['lpstat', '-l', '-p'] and args[3] in self.off:
            self.wakes -= 1
            if self.wakes == 0:      # CUPS finished setting it up by itself
                self.off.clear()
                self.refusing.clear()
            return 0, lpstat(args[3], 'disabled since Sun Dec 27 17:00:00 2026 -', 'Paused', 'paused'), ''
        if args[:3] == ['lpstat', '-l', '-p']:
            return 0, self.states.get(args[3], lpstat(args[3])), ''
        return 0, '', ''

    def helper(self, _name, _path, _iface, method, args, _reply, _flags, timeout, _cancel):
        self.assertGreaterEqual(timeout, 60_000)   # a person has to type a password
        if self.refuse and method in self.refuse:
            answer = self.refuse[method]
            if isinstance(answer, Exception):
                raise answer
            return Value((answer,))
        self.did.append((method, *args))
        if method == 'PrinterAdd':
            self.queues[args[0]] = args[1]
            self.off |= {args[0]} if self.new_off[0] else set()
            self.refusing |= {args[0]} if self.new_off[1] else set()
        if method == 'PrinterSetEnabled':
            self.off.discard(args[0])
        if method == 'PrinterSetAcceptJobs':
            self.refusing.discard(args[0])
        if method == 'PrinterDelete':
            del self.queues[args[0]]
        return Value(('',))

    def act(self, found=None, **req):
        return self.module.run_printer_action(req, {} if found is None else found)

    def state(self, **kw):
        return self.module.printer_state(lpstat('P', **kw), 'P')

    # reading
    def test_every_state_and_reason(self):
        stopped = 'disabled since Sun Dec 27 17:00:00 2026 -'
        for kw, state, problem in (
                ({}, 'ready', ''), ({'head': 'now printing P-3.  enabled since x'}, 'printing', ''),
                ({'head': 'is holding new jobs.  enabled since x'}, 'ready', ''),
                ({'head': stopped, 'said': 'Paused', 'alerts': 'paused'}, 'paused', ''),
                ({'head': 'now printing P-3.  enabled since x', 'said': 'The printer may not exist or is unavailable at this time.'}, 'printing', 'unreachable'),
                ({'alerts': 'offline-report'}, 'ready', 'unreachable'),
                ({'alerts': 'connecting-to-device'}, 'ready', ''), ({'alerts': 'media-low-report cups-waiting-for-job-completed'}, 'ready', ''),
                ({'head': stopped, 'alerts': 'media-empty-error paused'}, 'paused', 'paper'), ({'alerts': 'media-needed'}, 'ready', 'paper'),
                ({'alerts': 'toner-low-warning'}, 'ready', 'ink-low'), ({'alerts': 'marker-supply-low-report'}, 'ready', 'ink-low'),
                ({'alerts': 'marker-supply-low-warning,marker-supply-empty-error'}, 'ready', 'ink-empty'),
                ({'alerts': 'toner-low-warning media-jam-error'}, 'ready', 'attention'), ({'alerts': 'door-open'}, 'ready', 'attention'),
                ({'alerts': 'other-error', 'said': 'Tray 2 is missing'}, 'ready', 'attention')):
            got = self.state(**kw)
            self.assertEqual((got['state'], got['problem']), (state, problem), kw)
        self.assertEqual(self.state(alerts='media-jam-error')['detail'], 'media jam')
        self.assertEqual(self.state(alerts='other', said='Tray 2 is missing')['detail'], 'Tray 2 is missing')

    def test_empty_and_broken_answers(self):
        for text in ('', 'printer', 'lpstat: Bad file descriptor\n', 'printer Other is idle.\n', '\n\n'):
            self.assertIsNone(self.module.printer_state(text, 'P'), text)
        self.assertEqual(self.module.printer_state('printer P is idle.', 'P')['name'], 'P')
        self.queues, self.default = {}, ''
        state = self.module.printers_state({})
        self.assertEqual((state['service'], state['printers'], state['jobs']), ('', [], []))
        with mock.patch.object(self.module, 'printer_queues', return_value={'Gone': 'ipp://a/'}):
            self.states['Gone'] = ''
            self.assertEqual(self.module.printers_state({})['printers'], [])

    def test_commands_run_without_a_shell_and_odd_bytes_do_not_break_them(self):
        run = load().printer_cmd
        self.assertEqual(run(['printf', '%s', '$(id); `id` "x" \''])[:2], (0, '$(id); `id` "x" \''))
        self.assertEqual(run(['printf', '\\377a'])[:2], (0, '\ufffda'))
        self.assertEqual(run(['veynor-no-such-command'])[0], 127)
        self.assertEqual(run(['sleep', '5'], 0.1)[0], 124)
        self.assertEqual(run(['cat'], 5, 'hello')[1], 'hello')

    def test_the_list(self):
        me = getpass.getuser()
        self.jobs = (f'Test_Printer-12          {me}             1024   Sun Dec 27 17:00:00 2026\n'
                     'Test_Printer-13          someone          1024   Sun Dec 27 17:00:00 2026\n'
                     f'Gone-14                  {me}             1024   Sun Dec 27 17:00:00 2026\nnonsense\n')
        state = self.module.printers_state({})
        self.assertEqual([(p['queue'], p['address'], p['automatic'], p['default']) for p in state['printers']],
                         [('Test_Printer', 'printer.local:8631', False, False), ('Office', '', True, True)])
        self.assertEqual(state['jobs'], [{'id': 'Test_Printer-12', 'printer': 'Test_Printer'}])

    def test_a_password_in_an_address_is_never_shown(self):
        show = self.module.queue_address
        self.assertEqual(show('smb://chris:secret@server/printer'), 'server')
        self.assertEqual(show('ipp://chris:secret@10.0.0.5:631/x'), '10.0.0.5:631')
        self.assertEqual(show('usb://HP/LaserJet?serial=123'), 'USB cable')
        for here in ('localhost', '127.0.0.1', '[::1]', 'mypc.local', 'mypc'):
            self.assertIn('USB cable', show(f'ipp://{here}:60000/ipp/print'), here)
        for elsewhere in ('127.local', '127.0.0.1.local', 'localhost.local', '10.0.0.7', 'mypc.evil.local'):
            self.assertNotIn('USB', show(f'ipp://{elsewhere}:60000/ipp/print'), elsewhere)
        self.assertEqual(show('dnssd://Living%20Room._ipp._tcp.local/?uuid=1'), 'Living Room._ipp._tcp.local')
        self.assertEqual(show('ipp://[bad'), 'ipp')

    def test_stopped_or_missing_printing(self):
        self.running = False
        self.assertEqual(self.module.printers_state({})['service'], 'stopped')
        self.assertEqual(self.act(do='find'), ('stopped', ''))
        self.missing = {'ippfind'}
        self.assertEqual(self.module.printers_state({})['service'], 'missing')
        self.assertEqual(self.act(do='test', id='Test_Printer'), ('missing', ''))

    # searching
    def test_search_shows_twins_once_and_keeps_addresses_to_itself(self):
        one = 'ipp://hp.local:631/ipp/print\0HP | Living Room\0'
        self.dns = {'_ipp._tcp': one + 'ipp://b.local:631/ipp/print\0HP | Living Room\0', '_ipps._tcp': one.replace('ipp://', 'ipps://') + 'ipps://c.local:443/ipp\0Zed\0'}
        found = {}
        self.assertEqual(self.act(found, do='find'), ('found', '3'))
        self.assertEqual(sorted(p['uri'] for p in found.values()), ['ipp://b.local:631/ipp/print', 'ipp://hp.local:631/ipp/print', 'ipps://c.local:443/ipp'])
        self.assertTrue(all(len(key) == 16 for key in found))
        shown = self.module.printers_state(found)['found']
        self.assertEqual({tuple(sorted(f)) for f in shown}, {('address', 'id', 'known', 'name')})
        self.assertNotIn('://', json.dumps(shown))
        self.assertIsNotNone(self.module.printer_address('ipp://HP_Office.local/ipp'))
        old = next(iter(found))
        self.dns = {'_ipp._tcp': '', '_ipps._tcp': ''}
        self.assertEqual(self.act(found, do='find'), ('none-found', ''))
        self.assertEqual(self.act(found, do='add', id=old), ('old', ''))
        self.assertEqual([c for c in self.ran if c[0] not in ('lpstat', 'ippfind')], [])

    def test_a_search_that_did_not_work_is_not_called_empty(self):
        self.answers[('ippfind',)] = (1, '', 'ippfind: Unable to use mDNS\n')
        app, _page, said = self.window()
        app.printers_action('{"do":"find"}')
        self.assertEqual(said[-1]['reply']['code'], 'failed')
        self.assertIn('mDNS', said[-1]['reply']['detail'])

    def test_hostile_names_and_addresses(self):
        rlo, name = '\u202e', 'Real\nprinter Office disabled since\t\x1b[31m\u202e\u200b<img src=x onerror=alert(1)>' + 'x' * 200
        bad = ['file:///etc/passwd', 'http://a.local/', 'socket://a.local', 'ipp://user:pw@a.local/', 'ipp://a.local:99999/', 'ipp:///x', 'ipp://a b/', 'ipp://-o/',
               'ipp://a.local/\n--exec', 'ipp://\u0430.local/', 'ipp://a.local/' + 'x' * 600, 'ipp://mypc.local:631/printers/Mine', '', '-T']
        self.dns['_ipp._tcp'] = ''.join(f'{uri}\0Bad\0' for uri in bad) + f'ipp://ok.local/ipp\0{name}\0' + 'half'
        found = {}
        self.act(found, do='find')
        self.assertEqual([p['uri'] for p in found.values()], ['ipp://ok.local/ipp'])
        shown = next(iter(found.values()))['name']
        self.assertLessEqual(len(shown), 80)
        self.assertTrue(shown.isprintable() and rlo not in shown and '\u200b' not in shown)
        self.assertEqual(self.act(found, do='add', id=next(iter(found)))[0], 'added')
        queue = next(d for d in self.did if d[0] == 'PrinterAdd')[1]
        self.assertRegex(queue, r'^[A-Za-z0-9][A-Za-z0-9_]{0,40}$')
        # In the list of printers a line break in one name cannot change or add another printer.
        self.states[queue] = lpstat(queue, about='x\nprinter Office disabled since now -\n\tpaused')
        rows = {p['queue']: p['state'] for p in self.module.printers_state({})['printers']}
        self.assertEqual(rows, {'Test_Printer': 'ready', 'Office': 'ready', queue: 'ready'})

    def test_queue_names(self):
        make = self.module.queue_name
        self.assertEqual(make('HP LaserJet (2nd floor)'), 'HP_LaserJet_2nd_floor')
        self.assertEqual(make('Büro'), 'Buro')
        self.assertEqual(make('プリンター'), 'Printer')
        self.assertEqual(make('プリンター', ['printer', 'Printer_2']), 'Printer_3')
        for name in ('-o raw', '--help', '../../x', '', '___', '#/ ?'):
            self.assertRegex(make(name), r'^[A-Za-z0-9]')

    # changing
    def add(self, uri='ipp://new.local/ipp/print', name='New One'):
        return self.act({'id1': {'name': name, 'uri': uri}}, do='add', id='id1')

    def test_adding_uses_the_password_window_and_no_command(self):
        self.assertEqual(self.add(), ('added', 'New One'))
        self.assertEqual(self.did, ['agent', ('PrinterAdd', 'New_One', 'ipp://new.local/ipp/print', 'everywhere', 'New One', '')], 'one change, so one password')
        self.assertFalse([c for c in self.ran if c[0] in ('pkexec', 'sudo', 'lpadmin')])
        self.assertEqual(self.add(), ('known', ''))
        self.assertEqual(self.add(name='New One', uri='ipp://other.local/')[0], 'added')
        self.assertIn('New_One_2', self.queues)

    def test_only_the_steps_that_are_needed(self):
        on, take = ('PrinterSetEnabled', 'New_One', True), ('PrinterSetAcceptJobs', 'New_One', True, '')
        for new_off, wakes, steps in (((False, False), 0, []), ((True, False), 0, [on]), ((False, True), 0, [take]), ((True, True), 0, [on, take]), ((True, True), 2, [])):
            self.queues.pop('New_One', None)
            self.did.clear()
            self.off, self.refusing, self.new_off, self.wakes = set(), set(), new_off, wakes
            self.assertEqual(self.add(), ('added', 'New One'))
            self.assertEqual([d for d in self.did if d != 'agent'][1:], steps, (new_off, wakes))
        name = 'Test_Printer'
        for off, refusing, steps in ((0, 0, []), (1, 0, ['PrinterSetEnabled']), (0, 1, ['PrinterSetAcceptJobs']), (1, 1, ['PrinterSetEnabled', 'PrinterSetAcceptJobs'])):
            self.did.clear()
            self.wakes, self.off, self.refusing = 0, {name} if off else set(), {name} if refusing else set()
            shown = next(p for p in self.module.printers_state({})['printers'] if p['queue'] == name)
            self.assertEqual(shown['state'], 'paused' if off or refusing else 'ready', 'Resume is there when it helps')
            self.assertEqual(self.act(do='resume', id=name), ('resumed', ''))
            self.assertEqual(self.did, (['agent'] if steps else []) + [(s, name, True) + (('',) if 'Accept' in s else ()) for s in steps])

    def test_no_answer_from_linux_is_not_called_on(self):
        self.states = {'Test_Printer': '', 'New_One': ''}
        self.assertEqual(self.act(do='resume', id='Test_Printer')[0], 'failed')
        self.assertEqual(self.add()[0], 'added-off')
        self.assertEqual([d[0] for d in self.did if d != 'agent'], ['PrinterAdd'])

    def test_closing_the_second_password_window_still_says_the_printer_is_added(self):
        self.new_off, self.refuse = (True, False), {'PrinterSetEnabled': GLibError('NotPrivileged')}
        self.assertEqual(self.add(), ('added-off', ''))

    def test_a_printer_that_was_added_but_never_got_ready_is_not_called_added(self):
        self.optionless = True
        self.assertEqual(self.add(), ('half-added', ''))

    def test_the_printer_is_asked_before_the_person_is(self):
        self.missing = set()
        line = '        document-format-supported (1setOf mimeMediaType) = '
        for answer, code in (((0, line + 'application/postscript,application/octet-stream\n', ''), 'driver'),
                             ((1, '', 'ipptool: Unable to connect to "new.local" on port 631 - Host is down\n'), 'unreachable'), ((124, '', ''), 'unreachable'),
                             ((1, line + 'application/octet-stream,image/urf\n', ''), 'added'), ((1, 'something new', ''), 'added')):
            self.did.clear()
            self.queues.pop('New_One', None)
            self.answers[('ipptool',)] = answer
            self.assertEqual(self.add()[0], code)
            self.assertEqual('agent' in self.did, code == 'added')

    def test_what_the_password_window_and_the_system_answer(self):
        denied = GLibError('GDBus.Error:org.opensuse.CupsPkHelper.Mechanism.NotPrivileged: org.opensuse.cupspkhelper.mechanism.printer-remote-edit')
        for answer, code, detail in ((denied, 'password', ''), (GLibError('Timeout was reached'), 'password', ''), ('client-error-forbidden', 'password', ''),
                                     (GLibError('GDBus.Error:org.freedesktop.DBus.Error.ServiceUnknown: The name is not provided by any .service files'), 'missing', ''),
                                     (GLibError('GDBus.Error:org.x.Odd: it\nbroke\u202e ' + 'y' * 300), 'failed', None),
                                     ('client-error-not-found', 'failed', 'client-error-not-found'), ('Unable to connect to printer', 'unreachable', None)):
            self.refuse = {'PrinterAdd': answer, 'PrinterDelete': answer, 'PrinterSetDefault': answer, 'PrinterSetEnabled': answer}
            self.off = {'Test_Printer'}
            for got in (self.add(), self.act(do='remove', id='Test_Printer'), self.act(do='default', id='Test_Printer'), self.act(do='resume', id='Test_Printer')):
                self.assertEqual(got[0], code, answer)
                self.assertTrue(len(got[1]) <= 120 and got[1].isprintable())
                if detail is not None:
                    self.assertEqual(got[1], detail)
        self.assertIn('Test_Printer', self.queues)

    def test_default_resume_remove(self):
        self.assertEqual(self.act(do='default', id='Test_Printer'), ('default', ''))
        self.assertEqual(self.default, 'Test_Printer', 'also when this person had a default of their own')
        self.off = {'Test_Printer'}
        self.assertEqual(self.act(do='resume', id='Test_Printer'), ('resumed', ''))
        self.assertEqual(self.act(do='remove', id='Office'), ('automatic', ''))
        self.assertEqual(self.act(do='remove', id='Test_Printer'), ('removed', ''))
        self.assertEqual(self.act(do='remove', id='Test_Printer'), ('old', ''))
        self.assertEqual([d[0] for d in self.did if d != 'agent'], ['PrinterSetDefault', 'PrinterSetEnabled', 'PrinterDelete'])

    def test_test_page_and_cancel(self):
        self.assertEqual(self.act(do='test', id='Test_Printer'), ('sent', ''))
        self.assertEqual(self.ran[-1][:3], ['lp', '-d', 'Test_Printer'])
        self.answers[('lp',)] = (1, '', 'lp: Error - The printer or class does not exist.\n')
        self.assertEqual(self.act(do='test', id='Test_Printer'), ('failed', 'lp: Error - The printer or class does not exist.'))
        self.jobs = f'Test_Printer-12 {getpass.getuser()} 1024   Sun\nTest_Printer-13 someone 1024   Sun\n'
        self.assertEqual(self.act(do='cancel', id='Test_Printer-12'), ('cancelled', ''))
        self.assertEqual(self.ran[-1], ['cancel', 'Test_Printer-12'])
        self.answers[('cancel',)] = (1, '', "cancel: cancel-job failed: Job #12 is already canceled - can't cancel.\n")
        self.assertEqual(self.act(do='cancel', id='Test_Printer-12'), ('cancelled', ''))
        self.answers[('cancel',)] = (1, '', 'cancel: Forbidden\n')
        self.assertEqual(self.act(do='cancel', id='Test_Printer-12'), ('failed', 'cancel: Forbidden'))
        before = len([c for c in self.ran if c[0] == 'cancel'])
        self.act(do='cancel', id='Test_Printer-13')   # someone else's, or not there
        self.act(do='cancel', id='-a')
        self.assertEqual(len([c for c in self.ran if c[0] == 'cancel']), before)
        self.assertNotIn('agent', self.did)           # none of these needs a password

    def test_names_that_are_not_in_the_list_do_nothing(self):
        for do in ('add', 'test', 'default', 'resume', 'remove'):
            for bad in ('Nope', '-d', '', None, 7, ['Test_Printer'], 'ipp://evil.example/', 'Test_Printer\n'):
                self.assertEqual(self.act(do=do, id=bad), ('old', ''), (do, bad))
        self.assertEqual(self.did, [])
        self.assertEqual({c[0] for c in self.ran}, {'lpstat'})

    # the window
    def window(self, tool='settings'):
        app = self.module.Workspace()
        app.context, app.device_key, app.native = object(), 'key', []
        app.open_tool(tool)
        page = app.windows[tool].child
        page.get_uri = lambda: self.module.URL
        said = []
        page.evaluate_javascript = lambda script, *_: said.append(json.loads(script.split('{detail: ', 1)[1].rsplit('}))', 1)[0]))
        self.module.threading = types.SimpleNamespace(Lock=threading.Lock, Thread=lambda target, args=(), daemon=True: types.SimpleNamespace(
            start=lambda: target(*args), join=lambda: None))   # at once, instead of beside the window
        self.module.GLib.idle_add = lambda run, *args: run(*args)
        return app, page, said

    def test_only_settings_is_heard(self):
        for tool in ('notes', 'launcher', 'app-shop', 'assistant'):
            app, page, said = self.window(tool)
            app.printers_status = app.printers_action = mock.MagicMock()
            app.on_message(tool, page, 'printers-status')
            app.on_message(tool, page, 'printers-action:{"do":"find"}')
            app.printers_status.assert_not_called()
            self.assertEqual(said, [])

    def test_every_message_gets_an_answer_and_the_buttons_come_back(self):
        app, page, said = self.window()
        app.on_message('settings', page, 'printers-status')
        self.assertEqual((said[-1]['reply'], said[-1]['busy'], len(said[-1]['printers'])), (None, '', 2))
        for raw, code in (('{"do":"test","id":"Test_Printer"}', 'sent'), ('{"do":"test","id":"Nope"}', 'old'), ('{"do":"rm -rf"}', 'refused'), ('nonsense', 'refused'),
                          ('[]', 'refused'), ('{"do":["add"]}', 'refused'), ('{"do":"test","id":"' + 'x' * 2000 + '"}', 'refused')):
            app.on_message('settings', page, 'printers-action:' + raw)
            self.assertEqual((said[-1]['reply']['code'], said[-1]['busy']), (code, ''), raw)
        with mock.patch.object(self.module, 'run_printer_action', side_effect=RuntimeError('boom')):
            app.printers_action('{"do":"find"}')
        self.assertEqual((said[-1]['reply']['code'], said[-1]['reply']['detail'], said[-1]['busy']), ('failed', 'boom', ''))
        with mock.patch.object(self.module, 'printers_state', side_effect=RuntimeError('boom')):
            app.printers_action('{"do":"test","id":"Test_Printer"}')
        self.assertEqual((said[-1]['service'], said[-1]['reply']['code']), ('error', 'sent'))

    def test_one_change_at_a_time_and_a_window_opened_meanwhile_knows(self):
        app, page, said = self.window()

        def slow(_req, _found):
            app.on_message('settings', page, 'printers-status')
            self.assertEqual(said[-1]['busy'], 'add')
            app.on_message('settings', page, 'printers-action:{"do":"remove","id":"Test_Printer"}')
            self.assertEqual(said[-1]['reply']['code'], 'busy')
            return 'added', 'x'
        with mock.patch.object(self.module, 'run_printer_action', side_effect=slow):
            app.printers_action('{"do":"add","id":"1"}')
        self.assertEqual((said[-1]['busy'], said[-1]['reply']['code']), ('', 'added'))
        app.windows.clear()
        app.printers_status()   # Settings was closed: nothing to tell, and no crash

    def test_an_older_look_never_replaces_a_newer_one(self):
        app, _page, said = self.window()
        app.printers_tell(5, {'new': 1}, None)
        app.printers_tell(4, {'old': 1}, None)
        self.assertEqual(len(said), 1)
        app.printers_tell(4, {}, {'ok': True})
        self.assertEqual(len(said), 2)

    def test_in_the_mac_window_nothing_is_changed(self):
        self.module.LOCAL_HOST = False
        app, page, said = self.window()
        app.on_message('settings', page, 'printers-status')
        self.assertEqual(said[-1]['mode'], 'mac')
        app.on_message('settings', page, 'printers-action:{"do":"find"}')
        self.assertEqual(said[-1]['reply']['code'], 'refused')
        self.assertEqual(self.ran, [])

    def test_the_local_server_still_takes_no_commands(self):
        serve = importlib.util.module_from_spec(importlib.util.spec_from_file_location('serve', Path(__file__).with_name('serve.py')))
        serve.__spec__.loader.exec_module(serve)
        server = serve.ThreadingHTTPServer(('127.0.0.1', 0), serve.Handler)
        server.origin_host = f'127.0.0.1:{server.server_port}'
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for method in ('POST', 'PUT', 'DELETE'):
                c = http.client.HTTPConnection(server.origin_host, timeout=5)
                c.request(method, '/_veynor/printers', body='{"do":"find"}', headers={'Host': server.origin_host})
                self.assertGreaterEqual(c.getresponse().status, 400)
                c.close()
        finally:
            server.shutdown()
            server.server_close()


class KeysTest(unittest.TestCase):
    """Veynor Browser's own keys, and the check of the Super keys for Settings."""
    def setUp(self):
        self.module = load()
        self.module.Gdk.ModifierType.CONTROL_MASK, self.module.Gdk.ModifierType.MOD1_MASK = 4, 8
        self.module.Gdk.keyval_name = lambda name: name

    def press(self, name, state, tab=True):
        browser = self.module.Browser.__new__(self.module.Browser)
        did = []
        view = types.SimpleNamespace(get_zoom_level=lambda: 1, set_zoom_level=lambda z: did.append(f'zoom {z:.1f}'),
                                     go_back=lambda: did.append('back'), go_forward=lambda: did.append('forward'))
        browser.view = lambda: view if tab else None
        browser.tabs = types.SimpleNamespace(get_n_pages=lambda: 3 if tab else 0, get_current_page=lambda: 0 if tab else -1,
                                             set_current_page=lambda n: did.append(f'tab {n}'))
        browser.entry = types.SimpleNamespace(grab_focus=lambda: did.append('address'))
        browser.new_tab, browser.reload = lambda: did.append('new'), lambda: did.append('reload')
        browser.start_find, browser.toggle_mark = lambda: did.append('find'), lambda: did.append('mark')
        browser.close_tab = lambda v: did.append('close')
        return browser.on_key(None, types.SimpleNamespace(state=state, keyval=name)), did

    @staticmethod
    def before(key, ctrl, alt, tab):
        """What on_key of 0.8.0 did, written down from there."""
        key = key.lower()
        letters = {'t': 'new', 'w': 'close', 'l': 'address', 'r': 'reload', 'f': 'find', 'd': 'mark'}
        if ctrl and not alt and key in letters:
            return True, [letters[key]] if tab or key != 'w' else []
        if ctrl and key in ('tab', 'iso_left_tab') and tab:
            return True, ['tab 2' if key == 'iso_left_tab' else 'tab 1']
        if ctrl and key in ('plus', 'equal', 'kp_add') and tab:
            return True, ['zoom 1.1']
        if ctrl and key in ('minus', 'kp_subtract') and tab:
            return True, ['zoom 0.9']
        if ctrl and key == '0' and tab:
            return True, ['zoom 1.0']
        if alt and key in ('left', 'right') and tab:
            return True, ['back' if key == 'left' else 'forward']
        return (True, ['reload']) if key == 'f5' else (False, [])

    def test_every_key_does_what_it_did(self):
        names = [*'abcdefghijklmnopqrstuvwxyzTWLRFD0123456789', 'Tab', 'ISO_Left_Tab', 'plus', 'equal', 'KP_Add', 'minus', 'KP_Subtract',
                 'KP_0', 'Left', 'Right', 'Up', 'KP_Left', 'F4', 'F5', 'F6', 'Return', 'Escape']
        for name in names:
            for state in range(16):   # shift 1, caps lock 2, ctrl 4, alt 8
                for tab in (True, False):
                    self.assertEqual(self.press(name, state, tab), self.before(name, bool(state & 4), bool(state & 8), tab), (name, state, tab))
        self.assertEqual(self.press(None, 4), (False, []))

    def ask(self, keys, vhand=True):
        ran = []
        def run(args, *_):
            ran.append(args)
            return (0, ''.join(f'{path:<45} {runs}\n' for path, runs in keys.items()), '') if keys else (1, '', 'Channel "xfce4-keyboard-shortcuts" does not exist')
        with tempfile.TemporaryDirectory() as home:
            hand = Path(home) / 'vhand'
            if vhand:
                hand.write_text('')
            with mock.patch.object(self.module, 'run_cmd', side_effect=run), mock.patch.object(self.module.Workspace, 'HAND_BIN', hand):
                return self.module.super_keys(), ran

    def ours(self):
        return {path: runs for path, runs in self.module.SUPER_KEYS.values()}

    def test_a_super_key_counts_only_while_it_is_veynors(self):
        yes = {'left': True, 'right': True, 'pause': True, 'undo': True}
        self.assertEqual(self.ask(self.ours())[0], yes)
        self.assertEqual(self.ask({})[0], dict.fromkeys(yes, False))
        self.assertEqual(self.ask(self.ours(), vhand=False)[0], {**yes, 'undo': False})
        for name, (path, _) in self.module.SUPER_KEYS.items():
            self.assertEqual(self.ask({**self.ours(), path: 'firefox'})[0], {**yes, name: False})
            other = path.replace('/xfwm4/', '/commands/') if '/xfwm4/' in path else path.replace('/commands/', '/xfwm4/')
            self.assertEqual(self.ask({**self.ours(), other: 'firefox'})[0], {**yes, name: False}, 'also given to something else')

    def test_an_arrow_does_not_count_when_another_key_has_the_same_action(self):
        yes = {'left': True, 'right': True, 'pause': True, 'undo': True}
        for other in ('<Super>KP_Left', '<Primary><Alt>Left'):   # Xfce's own number pad key, or one of the person
            self.assertEqual(self.ask({'/xfwm4/custom/' + other: 'tile_left_key', **self.ours()})[0], {**yes, 'left': False})
        self.assertEqual(self.ask({'/xfwm4/custom/<Super>KP_Right': 'tile_right_key', **self.ours()})[0], {**yes, 'right': False})
        # Xfce's list of defaults is not in use, and other actions don't matter.
        self.assertEqual(self.ask({**self.ours(), '/xfwm4/default/<Super>KP_Left': 'tile_left_key', '/xfwm4/custom/<Super>KP_Home': 'tile_up_left_key',
                                   '/commands/custom/<Super>x': self.ours()['/commands/custom/<Super>g']})[0], yes)

    def test_a_look_that_failed_is_no_answer(self):
        for broken in ((1, '', 'timed out after 5 seconds'), (1, '', '')):
            with mock.patch.object(self.module, 'run_cmd', return_value=broken), self.assertRaises(OSError):
                self.module.super_keys()

    def test_the_check_only_reads(self):
        for keys in (self.ours(), {}):
            self.assertEqual(self.ask(keys)[1], [['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-l', '-v']])

    def test_the_answer_goes_to_the_window_that_asked_and_carries_only_yes_and_no(self):
        app = self.module.Workspace()
        app.windows = {'settings': mock.MagicMock(), 'notes': mock.MagicMock()}
        started, asked = [], []
        page = types.SimpleNamespace(get_uri=lambda: self.module.URL)
        state = {'left': True, 'right': False, 'pause': True, 'undo': False}
        self.module.super_keys = lambda *args: asked.append(args) or state
        self.module.GLib.idle_add = lambda run, *args: run(*args)
        with mock.patch.object(self.module.threading, 'Thread', side_effect=lambda target, **_: types.SimpleNamespace(start=lambda: started.append(target))):
            for text in ('keys-ask:/commands/custom/x', 'keys-ask ', 'keys-ask;id', None):
                app.on_message('settings', page, text)
            app.on_message('settings', types.SimpleNamespace(get_uri=lambda: 'https://evil.example'), 'keys-ask')
            self.assertEqual(started, [])
            app.on_message('settings', page, 'keys-ask')
            app.on_message('settings', page, 'keys-ask')
            self.assertEqual(len(started), 1, 'one look at a time')
            started.pop()()
            said = app.windows['settings'].get_child().evaluate_javascript
            self.assertEqual(said.call_args.args[0], f"window.dispatchEvent(new CustomEvent('veynor-keys', {{detail: {json.dumps(state)}}}))")
            app.windows['notes'].get_child().evaluate_javascript.assert_not_called()
            self.assertEqual(asked, [()])
            # A look that fails says nothing, and the next question is heard again.
            def broken():
                raise RuntimeError('no')
            self.module.super_keys = broken
            app.on_message('settings', page, 'keys-ask')
            with self.assertRaises(RuntimeError):
                started.pop()()
            self.assertEqual(said.call_count, 1)
            app.on_message('settings', page, 'keys-ask')
            self.assertEqual(len(started), 1)


if __name__ == '__main__':
    unittest.main()
