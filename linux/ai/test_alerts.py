#!/usr/bin/env python3
"""Tests for veynor-alerts. Shows no notification and sets no timer.   python3 linux/ai/test_alerts.py"""
import importlib.machinery
import importlib.util
import io
import json
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
loader = importlib.machinery.SourceFileLoader('alerts', str(Path(__file__).with_name('veynor-alerts')))
alerts = importlib.util.module_from_spec(importlib.util.spec_from_loader('alerts', loader))
loader.exec_module(alerts)
NOW = 1_800_000_000


def reminder(at, name='a', title='Call mom', quiet=0):
    return {'reminders': {'items': [{'id': name, 'at': at, 'title': title}], 'quiet': quiet}}


class PlanTest(unittest.TestCase):
    def test_due_is_shown_once_and_the_next_one_is_planned(self):
        data = {**reminder(NOW - 5), 'clock': {'items': [{'id': 'timer', 'at': NOW + 60, 'title': 'Timer finished'}], 'quiet': 0}}
        self.assertEqual(alerts.plan(data, NOW), ([('Reminder', 'Call mom')], NOW + 60))
        self.assertEqual(alerts.plan(data, NOW), ([], NOW + 60))
        self.assertEqual(alerts.plan(data, NOW + 61), ([('Clock', 'Timer finished')], None))

    def test_the_same_reminder_at_a_new_time_rings_again(self):
        data = reminder(NOW - 5)
        alerts.plan(data, NOW)
        data.update(reminder(NOW + 600))
        self.assertEqual(alerts.plan(data, NOW + 601)[0], [('Reminder', 'Call mom')])

    def test_focus_holds_reminders_but_never_alarms(self):
        data = {**reminder(NOW - 5, quiet=NOW + 300), 'clock': {'items': [{'id': 'x', 'at': NOW - 1, 'title': 'Alarm'}], 'quiet': 0}}
        self.assertEqual(alerts.plan(data, NOW), ([('Clock', 'Alarm')], NOW + 300))
        self.assertEqual(alerts.plan(data, NOW + 301)[0], [('Reminder', 'Call mom')])
        self.assertEqual(alerts.plan(reminder(NOW - 5, quiet=-1), NOW), ([], None))

    def test_calendar_events_ring_once_and_wait_for_focus(self):
        event = {'items': [{'id': 'e', 'at': NOW - 5, 'title': 'Dec 29, 3:00 PM · Dentist'}], 'quiet': 0}
        data = {'calendar': event, **reminder(NOW + 60)}
        self.assertEqual(alerts.plan(data, NOW), ([('Calendar', 'Dec 29, 3:00 PM · Dentist')], NOW + 60))
        self.assertEqual(alerts.plan(data, NOW), ([], NOW + 60))
        self.assertEqual(alerts.plan({'calendar': {**event, 'quiet': -1}}, NOW), ([], None))
        self.assertEqual(alerts.plan({'calendar': {'items': [], 'quiet': 0}}, NOW), ([], None))

    def test_very_old_ones_stay_quiet(self):
        self.assertEqual(alerts.plan(reminder(NOW - 8 * 86400), NOW), ([], None))

    def test_only_known_plain_fields_are_kept(self):
        for bad in (None, [], {}, {'source': '../x', 'items': []}, {'source': 'clock', 'items': 'no'}):
            self.assertIsNone(alerts.clean(bad))
        part = alerts.clean({'source': 'clock', 'quiet': 'soon', 'items': [
            {'id': 'a', 'at': NOW, 'title': 'line\n\x1b[31m' + 'x' * 500, 'run': 'rm'}, {'id': 1, 'at': NOW, 'title': 'x'},
            {'id': 'b', 'at': True, 'title': 'x'}, {'id': 'c', 'at': 1e30, 'title': 'x'}, 'text']})
        self.assertEqual(part['quiet'], 0)
        self.assertEqual([sorted(i) for i in part['items']], [['at', 'id', 'title']])
        self.assertEqual(len(part['items'][0]['title']), 120)
        self.assertTrue(part['items'][0]['title'].isprintable())


class SaveTest(unittest.TestCase):
    def test_one_window_never_erases_the_other_kind_and_the_file_is_private(self):
        with tempfile.TemporaryDirectory() as home:
            alerts.FILE = Path(home) / 'x' / 'alerts.json'
            runs = []
            with mock.patch.object(alerts.subprocess, 'run', lambda args, **_: runs.append(args)):
                for source in ('reminders', 'clock', 'calendar'):
                    text = json.dumps({'source': source, 'items': [{'id': 'a', 'at': 4e9, 'title': 'T'}], 'quiet': 0})
                    with mock.patch.object(sys, 'stdin', io.StringIO(text)):
                        self.assertEqual(alerts.main('save'), 0)
            data = json.loads(alerts.FILE.read_text())
            self.assertEqual((len(data['reminders']['items']), len(data['clock']['items']), len(data['calendar']['items'])), (1, 1, 1))
            self.assertEqual(stat.S_IMODE(os.stat(alerts.FILE).st_mode), 0o600)
            self.assertIn('--on-calendar=@4000000001', runs[-1])
            self.assertFalse(any('gdbus' in run for run in runs))


if __name__ == '__main__':
    unittest.main()
