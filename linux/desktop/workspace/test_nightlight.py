#!/usr/bin/env python3
"""Tests for veynor-nightlight, with pretend screens kept in a file. Changes no real screen.

  python3 linux/desktop/workspace/test_nightlight.py
"""
import importlib.machinery
import importlib.util
import json
import os
import signal
import stat
import subprocess
import sys
import tempfile
import time
import types
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
SCRIPT = str(Path(__file__).with_name('veynor-nightlight'))


def load():
    loader = importlib.machinery.SourceFileLoader('nightlight', SCRIPT)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader('nightlight', loader))
    loader.exec_module(module)
    return module


class FileScreens:
    """Like X: the tables stay when the program that set them has ended."""
    def __init__(self, path):
        self.path, self.writes, self.wire = path, 0, None

    def all(self):
        return json.loads(Path(self.path).read_text())

    def put(self, tables):
        part = f'{self.path}.{os.getpid()}'
        Path(part).write_text(json.dumps(tables))
        os.replace(part, self.path)

    def sizes(self):
        with open(self.path + '.looks', 'a') as f:
            f.write('x')
        return {k: len(t[0]) for k, t in self.all().items() if not k.endswith('off')}

    def read(self, k):
        return self.all().get(k)

    def write(self, k, table):
        self.writes += 1
        self.put({**self.all(), k: table})

    # X tells about plugged and changed screens. Here: one byte in a pipe with a name, written by event().
    def listen(self):
        if not os.path.exists(self.path + '.events'):
            os.mkfifo(self.path + '.events')
        self.wire = os.open(self.path + '.events', os.O_RDWR | os.O_NONBLOCK)
        return self.wire

    def drain(self):
        try:
            return bool(os.read(self.wire, 99))
        except BlockingIOError:
            return False

    def event(self):
        wire = os.open(self.path + '.events', os.O_WRONLY | os.O_NONBLOCK)
        os.write(wire, b'x')
        os.close(wire)


# The real program in a process of its own, on the pretend screens.
CHILD = '''
import sys
sys.path.insert(0, {here!r})
import test_nightlight as t
m = t.load()
m.Screens = lambda: t.FileScreens({screens!r})
m.systemctl = lambda *a, **k: 0
m.SETTLING, m.SOON = {settling}
sys.exit(m.main(sys.argv[1:]))
'''


class Base(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.env = {'HOME': f'{self.dir.name}/home', 'XDG_RUNTIME_DIR': f'{self.dir.name}/run'}
        for d in self.env.values():
            os.makedirs(d)
        with mock.patch.dict(os.environ, self.env):
            self.m = load()
        self.did = []
        self.m.systemctl = lambda *a, **k: self.did.append(a) or 0
        self.x = FileScreens(f'{self.dir.name}/screens.json')
        self.flat = self.m.plain(256)
        self.x.put({'1': self.flat})
        self.profile = [[round(v * f) for v in line] for line, f in zip(self.flat, (1, .97, .93))]

    def light(self):
        return self.m.Light(self.x)

    def child(self, *args, settling=(60, 5), **kw):
        code = CHILD.format(here=str(Path(__file__).parent), screens=self.x.path, settling=settling)
        return subprocess.Popen([sys.executable, '-c', code, *args], env={**os.environ, **self.env}, stderr=subprocess.PIPE, **kw)

    def wait_for(self, right, seconds=30):   # a busy computer may take long to start a program
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if right():
                return
            time.sleep(.02)
        self.fail('did not happen in time')

    def at(self, now):
        self.m.time = types.SimpleNamespace(monotonic=lambda: now, localtime=time.localtime, sleep=lambda _s: None)

    def is_warm(self, strength='medium', base=None):
        return self.x.read('1') == self.m.warm(base or self.flat, strength)


class TimeTest(Base):
    def test_the_schedule(self):
        s, h = {'from': '21:00', 'to': '07:00'}, 3600
        for now, on, wait in ((20 * h, False, h), (21 * h, True, 10 * h), (23 * h, True, 8 * h), (0, True, 7 * h), (7 * h - 1, True, 1), (7 * h, False, 14 * h)):
            self.assertEqual(self.m.scheduled(s, now), (on, wait), now)
        self.assertEqual(self.m.scheduled({'from': '08:30', 'to': '09:00'}, 8 * h + 1800), (True, 1800))
        self.assertEqual(self.m.scheduled({'from': '08:30', 'to': '09:00'}, 9 * h), (False, 23 * h + 1800))

    def test_it_follows_the_clock_on_the_wall_also_when_that_jumps(self):
        light, s = self.light(), {'mode': 'schedule', 'from': '02:30', 'to': '03:15', 'strength': 'low'}
        for clock, state in (('01:59', 'waiting'), ('03:00', 'on'), ('03:15', 'waiting'), ('02:40', 'on'), ('02:00', 'waiting')):   # forward, back, set by hand
            self.m.clock = lambda c=clock: self.m.seconds(c)
            self.assertEqual(self.m.step(light, s)[0], state, clock)
            self.assertEqual(self.x.read('1') == self.flat, state == 'waiting')

    def test_bad_settings_are_refused_and_a_broken_file_means_off(self):
        ok = ('schedule', '21:00', '07:00', 'medium')
        self.assertEqual(self.m.set_to('schedule', '21:00', '21:00', 'low'), 2)
        for i, bad in ((0, 'On'), (0, ''), (1, '24:00'), (1, '9:00'), (1, '21:60'), (1, '21-00'), (2, '٠٧:٠٠'), (2, '07:00\n'), (3, 'max'), (3, '')):
            args = list(ok)
            args[i] = bad
            self.assertEqual(self.m.set_to(*args), 2, args)
        self.assertFalse(os.path.exists(self.m.CONFIG))
        os.makedirs(os.path.dirname(self.m.CONFIG))
        for text in ('', '{', '[]', '7', '[' * 200000, '{"mode": "on"}', '{"mode": ["on"], "from": "21:00", "to": "07:00", "strength": "low"}', '{"mode":"on","from":"21:00","to":"21:00","strength":"low"}'):
            Path(self.m.CONFIG).write_text(text)
            self.assertEqual(self.m.load()['mode'], 'off', text)

    def test_the_setting_is_private_and_survives(self):
        self.m.start = lambda: 0
        self.assertEqual(self.m.set_to('schedule', '20:15', '06:45', 'high'), 0)
        self.assertEqual(stat.S_IMODE(os.stat(self.m.CONFIG).st_mode), 0o600)
        with mock.patch.dict(os.environ, self.env):
            self.assertEqual(load().load(), {'mode': 'schedule', 'from': '20:15', 'to': '06:45', 'strength': 'high'})
        with mock.patch.object(self.m.os, 'replace', side_effect=OSError('full')):
            self.assertRaises(OSError, self.m.set_to, 'on', '20:15', '06:45', 'low')
        self.assertEqual(self.m.load()['strength'], 'high')
        self.assertEqual(os.listdir(os.path.dirname(self.m.CONFIG)), ['night-light.json'])


class ColourTest(Base):
    def test_it_never_multiplies_twice_and_goes_back_exactly(self):
        for before in (self.flat, self.profile):
            self.x.put({'1': before})
            light = self.light()
            for strength in ('low', 'low', 'high', 'medium', 'medium'):
                self.assertEqual(light.show(strength), 'on')
                self.assertTrue(self.is_warm(strength, before), strength)
            self.light().show('high')                      # a new process, on a screen that is warm already
            self.assertTrue(self.is_warm('high', before))
            self.light().hide()
            self.assertEqual(self.x.read('1'), before)
            self.assertFalse(os.path.exists(light.file))

    def test_a_screen_that_is_right_is_not_written_again(self):
        light = self.light()
        light.show('medium')
        writes = self.x.writes
        for _ in range(5):
            light.show('medium')
        self.assertEqual(self.x.writes, writes)

    def test_two_screens_with_their_own_tables_and_sizes(self):
        big = self.m.plain(1024)
        self.x.put({'1': self.profile, '2': big})
        light = self.light()
        light.show('low')
        self.assertEqual(self.x.all(), {'1': self.m.warm(self.profile, 'low'), '2': self.m.warm(big, 'low')})
        self.x.put({**self.x.all(), '3': big})              # another one plugged in
        light.show('low')
        light.hide()
        self.assertEqual(self.x.all(), {'1': self.profile, '2': big, '3': big})

    def test_a_screen_that_is_switched_off_does_not_stay_warm(self):
        two = {'1': self.flat, '2': self.profile}
        for ending in ('off while it is away', 'still on when it comes back'):
            self.x.put(two)
            light, away = self.light(), set()
            self.x.sizes = lambda: {k: len(t[0]) for k, t in self.x.all().items() if k not in away}
            light.show('medium')
            away.add('2')                                   # X keeps the table of a screen that is off
            if ending.startswith('off'):
                light.hide()
                self.assertEqual(self.x.all(), two)
            else:
                light.show('medium')
                self.assertEqual(self.x.read('2'), self.profile)
                self.assertEqual(list(json.loads(Path(light.file).read_text())), ['1'])
                away.clear()
                self.assertEqual(light.show('medium'), 'on')
                self.assertEqual(self.x.read('2'), self.m.warm(self.profile, 'medium'))
                light.hide()
                self.assertEqual(self.x.all(), two)

    def test_a_table_that_was_reset_is_warmed_again(self):
        self.x.put({'1': self.profile})
        light = self.light()
        light.show('medium')
        for reset in (self.flat, self.profile):             # standby, or the colour profile loaded again
            self.x.put({'1': reset})
            self.assertEqual(light.show('medium'), 'on')
            self.assertTrue(self.is_warm('medium', self.profile))
        self.x.put({'1': self.m.plain(1024)})               # the screen was set up anew
        light.show('medium')
        light.hide()
        self.assertEqual(self.x.read('1'), self.m.plain(1024))

    def test_it_does_not_fight_another_program(self):
        other = [[round(v * f) for v in line] for line, f in zip(self.flat, (1, .6, .3))]
        light = self.light()
        light.show('medium')
        self.x.put({'1': other})
        writes = self.x.writes
        for _ in range(3):
            self.assertEqual(light.show('medium'), 'other')
        light.hide()
        self.light().hide()
        self.assertEqual((self.x.read('1'), self.x.writes), (other, writes))
        self.assertEqual(self.light().show('medium'), 'other', 'a warm table is never taken for the normal one')
        self.x.put({'1': self.flat})                        # it was turned off
        self.assertEqual(self.light().show('medium'), 'on')

    def test_a_colour_profile_loaded_just_after_login_is_kept(self):
        light, on = self.light(), {**self.m.DEFAULT, 'mode': 'on', 'strength': 'low'}
        now = 1000
        while now < 1055:                                   # it looks often enough to see it in time
            self.at(now)
            state, wait = self.m.step(light, on)
            self.assertEqual((state, wait), ('on', 5))
            now += wait
        self.x.put({'1': self.profile})
        self.at(now + 5)
        self.assertEqual(self.m.step(light, on)[0], 'on')
        self.assertTrue(self.is_warm('low', self.profile))
        second = [self.flat[0], [v * 9 // 10 for v in self.flat[1]], self.flat[2]]
        self.x.put({'1': second})                              # once, not again and again
        self.assertEqual(light.show('low'), 'other')
        self.x.put({'1': self.m.warm(self.profile, 'low')})
        light.hide()
        self.assertEqual(self.x.read('1'), self.profile)
        light = self.light()
        for now in range(2000, 2070, 5):
            self.at(now)
            light.show('low')
        self.assertEqual(self.m.step(light, on)[1], 60, 'then it is quiet')
        self.x.put({'1': self.flat[::1][:2] + [[v * 9 // 10 for v in self.flat[2]]]})
        self.at(2130)
        self.assertEqual(light.show('low'), 'other', 'long after the start it is another program')

    def test_a_screensaver_that_fades_the_screen(self):
        fade = lambda t, f: [[int(v * f) for v in line] for line in t]
        self.x.put({'1': fade(self.profile, .1)})           # turned on while the screen is dark
        self.at(100)
        light = self.light()
        self.assertEqual(light.show('low'), 'on')
        self.assertEqual((self.x.writes, light.saved, light.soon()), (0, {}, True), 'the dark table is not taken for the normal one')
        self.x.put({'1': self.profile})
        light.show('low')
        ours = self.x.read('1')
        self.x.put({'1': fade(ours, .5)})                   # it fades while the light is on
        writes = self.x.writes
        self.assertEqual((light.show('low'), self.x.writes), ('on', writes))
        self.assertFalse(light.hide(), 'and at this moment it is time to end')
        self.assertTrue(os.path.exists(light.file))
        self.x.put({'1': fade(ours, .97)})                  # the very start of a fade, and a strength that is over
        self.assertEqual((light.show('high'), light.hide(), self.x.writes), ('on', False, writes))
        self.assertEqual(self.m.step(light, self.m.DEFAULT), ('off', 5), 'it does not leave before the colours are back')
        self.x.put({'1': ours})
        self.assertIsNone(self.m.step(light, self.m.DEFAULT))
        self.assertEqual(self.x.read('1'), self.profile)
        light.show('low')
        self.x.put({'1': fade(ours, .5)})
        light.hide()
        self.x.put({'1': ours})                             # the screensaver puts back what it found: our warm table
        self.assertTrue(self.light().hide())
        self.assertEqual(self.x.read('1'), self.profile)
        # Darker for good (xrandr --brightness): kept, and warmed on top.
        half = fade(self.flat, .6)
        self.x.put({'1': half})
        light = self.light()
        light.show('low')
        self.at(140)
        self.assertEqual(light.show('low'), 'on')
        self.assertTrue(self.is_warm('low', half))

    def test_the_note_of_what_was_there_is_gone(self):
        light = self.light()
        light.show('high')
        os.unlink(light.file)
        self.light().hide()
        self.assertEqual(self.x.read('1'), self.flat)
        self.light().show('high')
        Path(light.file).write_text(json.dumps({'1': [[1], 'x'], 'x': self.flat, '-1': self.flat, '9' * 40: self.flat}))
        again = self.light()
        self.assertEqual(again.show('low'), 'on')
        self.assertTrue(self.is_warm('low'), 'plain is the base, not the warm table')
        again.hide()
        self.assertEqual(self.x.read('1'), self.flat)

    def test_nothing_changes_when_the_note_cannot_be_written(self):
        with mock.patch.object(self.m.os, 'replace', side_effect=OSError('full')):
            self.assertRaises(OSError, self.light().show, 'medium')
        self.assertEqual(self.x.read('1'), self.flat)

    def test_screens_that_cannot(self):
        self.x.put({'1': [[], [], []]})
        self.assertEqual(self.light().show('low'), 'cannot')
        self.assertEqual(self.m.status(self.x)['state'], 'cannot')
        self.x.put({})
        self.assertEqual(self.light().show('low'), 'cannot')
        self.x.put({'1': self.flat})
        self.x.write = lambda _k, _t: setattr(self.x, 'writes', self.x.writes + 1)      # takes it, and nothing happens
        light = self.light()
        self.assertEqual([light.show('low'), light.show('low')], ['cannot', 'cannot'])
        self.assertEqual(self.x.writes, 2, 'it does not keep trying')
        self.at(time.monotonic() + 70)
        self.assertFalse(light.soon())

    def test_numbers_that_a_driver_rounds_are_still_ours(self):
        light = self.light()
        light.show('medium')
        self.x.put({'1': [[v // 256 * 257 for v in line] for line in self.x.read('1')]})
        self.assertEqual(self.light().show('medium'), 'on')
        self.light().hide()
        self.assertEqual(self.x.read('1'), self.flat)


class BackTest(Base):
    """Normal colours always come back, whatever ended the program."""
    def running(self, mode='on', **kw):
        self.m.write_json(self.m.CONFIG, {'mode': mode, 'from': '21:00', 'to': '07:00', 'strength': 'medium'})
        p = self.child('run', **kw)
        self.addCleanup(lambda: (p.poll() is None and p.kill(), p.wait(), p.stderr.close()))
        return p

    def reset(self):
        # What systemd does after the service ended, however it ended (ExecStopPost).
        p = self.child('reset')
        self.assertEqual((p.wait(30), p.stderr.read()), (0, b''))
        p.stderr.close()

    def test_stopped_by_systemd_or_at_logout(self):
        p = self.running()
        self.wait_for(self.is_warm)
        p.send_signal(signal.SIGTERM)
        self.assertEqual(p.wait(30), 0)
        self.assertEqual(self.x.read('1'), self.flat)

    def test_killed_with_minus_nine(self):
        self.x.put({'1': self.profile})
        p = self.running()
        self.wait_for(lambda: self.is_warm('medium', self.profile))
        p.kill()
        p.wait()
        self.assertTrue(self.is_warm('medium', self.profile), 'X keeps the table: nothing goes back by itself')
        self.reset()
        self.assertEqual(self.x.read('1'), self.profile)
        self.reset()
        self.assertEqual(self.x.read('1'), self.profile)

    def test_crashed_in_the_middle(self):
        p = self.running()
        self.wait_for(self.is_warm)
        Path(self.x.path).write_text('not json')            # makes the next look fail
        p.send_signal(signal.SIGHUP)
        self.assertNotEqual(p.wait(30), 0, 'a crash is a failure, so systemd starts it again')
        self.x.put({'1': self.m.warm(self.flat, 'medium')})
        self.reset()
        self.assertEqual(self.x.read('1'), self.flat)

    def test_off_ends_the_service_and_resets_by_itself(self):
        p = self.running()
        self.wait_for(self.is_warm)
        self.m.write_json(self.m.CONFIG, {**self.m.DEFAULT, 'mode': 'off'})
        p.send_signal(signal.SIGHUP)
        self.assertEqual(p.wait(30), 0)
        self.assertEqual(self.x.read('1'), self.flat)

    def test_off_also_works_without_a_running_service(self):
        self.light().show('high')
        with mock.patch.object(self.m, 'Screens', lambda: self.x):
            self.assertEqual(self.m.set_to('off', '21:00', '07:00', 'high'), 0)
        self.assertEqual(self.x.read('1'), self.flat)
        self.assertIn(('stop', self.m.UNIT), self.did)

    def test_try_ends_by_itself_and_leaves_nothing_running(self):
        self.m.write_json(f'{self.m.RUN}/try.json', {'strength': 'high', 'until': time.monotonic() + 6})
        p = self.running('off')
        self.wait_for(lambda: self.is_warm('high'))
        self.wait_for(lambda: (self.m.read_json(f'{self.m.RUN}/state.json') or {}).get('state') == 'try')
        self.assertEqual(p.wait(30), 0)
        self.assertEqual(self.x.read('1'), self.flat)

    def test_try_goes_back_to_the_chosen_strength(self):
        self.m.write_json(f'{self.m.RUN}/try.json', {'strength': 'high', 'until': time.monotonic() + 6})
        self.running('on')
        self.wait_for(lambda: self.is_warm('high'))
        self.wait_for(self.is_warm)

    def test_an_old_or_odd_try_is_ignored(self):
        for t in ({'strength': 'high', 'until': time.monotonic() - 1}, {'strength': 'high', 'until': time.monotonic() + 999}, {'strength': 'x', 'until': 1}, {'strength': 'low', 'until': 10 ** 400}, [], None):
            self.m.write_json(f'{self.m.RUN}/try.json', t)
            self.assertEqual(self.m.trying(), (None, 0), t)

    def test_escape_ends_try(self):
        self.m.write_json(f'{self.m.RUN}/try.json', {'strength': 'high', 'until': time.monotonic() + 9})
        self.light().show('high')
        with mock.patch.object(self.m, 'Screens', lambda: self.x):
            self.assertEqual(self.m.try_stop(), 0)
        self.assertEqual((self.x.read('1'), self.m.trying()), (self.flat, (None, 0)))

    def test_a_new_setting_reaches_the_running_service(self):
        p = self.running()
        self.wait_for(self.is_warm)
        self.m.systemctl = lambda *a, **k: (p.send_signal(signal.SIGHUP) if a[0] == 'reload' else None) or 0
        self.assertEqual(self.m.set_to('on', '21:00', '07:00', 'low'), 0)
        self.assertTrue(self.is_warm('low'), 'the answer comes after the change')

    def test_a_new_resolution_that_is_reset_twice(self):
        def quiet():                                        # settled: the next look is a minute away
            before = os.path.getsize(self.x.path + '.looks')
            time.sleep(1.5)
            return os.path.getsize(self.x.path + '.looks') == before
        self.running(settling=(4, .3))
        self.wait_for(self.is_warm)
        self.wait_for(quiet)
        self.x.put({'1': self.m.plain(1024)})               # the resolution changes, and X says so
        self.x.event()
        self.wait_for(lambda: self.x.read('1') == self.m.warm(self.m.plain(1024), 'medium'))
        self.x.put({'1': self.m.plain(1024)})               # and once more, without a word
        self.wait_for(lambda: self.x.read('1') == self.m.warm(self.m.plain(1024), 'medium'))
        self.wait_for(quiet)                                # and then it is quiet again

    def test_a_screen_change_does_not_make_another_program_welcome(self):
        light, on = self.light(), {**self.m.DEFAULT, 'mode': 'on', 'strength': 'low'}
        for now in range(100, 170, 5):
            self.at(now)
            light.show('low')
        self.assertEqual(self.m.step(light, on)[1], 60)
        self.at(500)
        light.show('low')
        light.changed = 500
        self.assertEqual(self.m.step(light, on), ('on', 5))
        self.x.put({'1': self.profile})
        self.assertEqual(light.show('low'), 'other')
        self.at(561)
        self.assertFalse(light.soon())

    def test_it_looks_only_now_and_then(self):
        self.running()
        self.wait_for(self.is_warm)
        time.sleep(.3)
        looks = lambda: os.path.getsize(self.x.path + '.looks')
        before = looks()
        time.sleep(2)
        self.assertEqual(looks(), before)

    def test_off_with_a_full_disk_still_gives_normal_colours(self):
        self.light().show('high')
        replace = os.replace
        with mock.patch.object(self.m, 'Screens', lambda: self.x), \
                mock.patch.object(self.m.os, 'replace', side_effect=lambda a, b: replace(a, b) if 'night-light' not in b else (_ for _ in ()).throw(OSError('full'))):
            self.assertEqual(self.m.set_to('off', '21:00', '07:00', 'high'), 1, 'and it says that something went wrong')
        self.assertEqual(self.x.read('1'), self.flat)
        self.assertIn(('stop', self.m.UNIT), self.did)

    def test_notes_from_a_desktop_that_has_ended_are_dropped(self):
        def gone():
            raise OSError('no X11 screen here')
        for display, kept in (({'DISPLAY': ':0'}, False), ({}, True)):   # without DISPLAY it is a text console: X may still run
            self.light().show('high')
            with mock.patch.dict(os.environ, display), mock.patch.object(self.m, 'Screens', gone), mock.patch.object(self.m.sys, 'stderr'):
                if not display:
                    os.environ.pop('DISPLAY', None)
                self.assertEqual(self.m.reset(), 0)
            self.assertEqual(os.path.exists(self.m.BEFORE), kept)

    def test_only_started_at_login_when_it_was_left_on(self):
        self.assertEqual(self.m.main(['login']), 0)
        self.assertEqual(self.did, [])
        self.m.write_json(self.m.CONFIG, {**self.m.DEFAULT, 'mode': 'schedule'})
        self.m.systemctl = lambda *a, **k: self.did.append(a) or (1 if a[0] == 'is-active' else 0)
        self.m.write_json(f'{self.m.RUN}/state.json', {'state': 'waiting', 'for': [self.m.load(), None]})
        with mock.patch.dict(os.environ, {'DISPLAY': ':0', 'XAUTHORITY': '/x'}):
            self.assertEqual(self.m.main(['login']), 0)
        self.assertEqual(self.did[0], ('import-environment', 'DISPLAY', 'XAUTHORITY'))
        self.assertIn(('start', self.m.UNIT), self.did)

    def test_status(self):
        self.assertEqual(self.m.status(self.x), {**self.m.DEFAULT, 'state': 'off'})
        self.m.write_json(self.m.CONFIG, {**self.m.DEFAULT, 'mode': 'on'})
        self.assertEqual(self.m.status(self.x)['state'], 'stopped')
        self.m.write_json(f'{self.m.RUN}/state.json', {'state': 'other', 'for': 1})
        self.assertEqual(self.m.status(self.x)['state'], 'other')
        self.m.systemctl = lambda *a, **k: 3
        self.assertEqual(self.m.status(self.x)['state'], 'stopped', 'an old note does not count when nothing runs')


class WordsTest(unittest.TestCase):
    def test_no_claims(self):
        root = Path(__file__).resolve().parents[3]
        for name in ('linux/desktop/workspace/veynor-nightlight', 'src/apps/NightLightSettings.vey', 'src/kernel/nightLight.vey'):
            text = (root / name).read_text().lower().replace('time.sleep', '')
            for word in ('sleep', 'health', 'eyes', 'eye ', 'blue light', 'strain', 'melatonin', 'tired'):
                self.assertNotIn(word, text, f'{word} in {name}')


if __name__ == '__main__':
    unittest.main()
