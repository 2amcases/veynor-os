#!/usr/bin/python3
"""Undo install-launchers.py:  python3 rollback-launchers.py <backup-dir>

Removes the entries it created, puts every backed-up file back (old Workspace launchers,
the dock entry) and restores the dock V's items. Notes and WebKit data are never touched.
"""
import os
import json
import shutil
import subprocess
import sys
from pathlib import Path

backup = Path(sys.argv[1])
manifest = json.loads((backup / 'manifest.json').read_text())
for path in manifest['created']:
    Path(path).unlink(missing_ok=True)
for path, saved in manifest['restore'].items():
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(saved, path)
items = manifest.get('dock_items')
if items:
    args = ['xfconf-query', '-c', 'xfce4-panel', '-p', '/plugins/plugin-81/items']
    for item in items:
        args += ['-t', 'string', '-s', item.strip()]
    subprocess.run(args + ['-a'], check=True)   # -a: keep it an array, as the panel expects
shortcut = manifest.get('shortcut')
if isinstance(shortcut, str):
    # Backups from before the shortcut could replace an existing Veynor binding.
    subprocess.run(['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-p', shortcut, '-r'], check=False)
elif isinstance(shortcut, dict):
    args = ['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-p', shortcut['path']]
    current = subprocess.run(args, capture_output=True, text=True)
    if current.returncode == 0 and current.stdout.rstrip('\n') == shortcut['installed']:
        previous = shortcut['previous']
        subprocess.run(args + (['-r'] if previous is None else ['-s', previous]), check=True)
undo = manifest.get('undo_shortcut')
if isinstance(undo, dict):
    args = ['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-p', undo['path']]
    current = subprocess.run(args, capture_output=True, text=True)
    if current.returncode == 0 and current.stdout.rstrip('\n') == undo['installed']:
        subprocess.run(args + ['-r'], check=True)
if os.environ.get('VEYNOR_PANEL_RESTART') != 'no':  # the caller restarts it once itself
    subprocess.run(['xfce4-panel', '-r'], check=False)
print('Veynor menu entries removed and previous launchers restored.')
