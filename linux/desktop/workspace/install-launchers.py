#!/usr/bin/python3
"""Put every Veynor app and tool in the native XFCE menu, from the app registry.

  python3 install-launchers.py linux-launchers.json <empty-backup-dir>

linux-launchers.json comes from tools/linux-launchers.vey. This script:
  * writes one menu entry per registry app/tool (veynor-app-<id>.desktop) in a "Veynor"
    submenu; Settings and Gesture Control also go in the XFCE Settings Manager and on the desktop
  * points the dock V (panel plugin 81) at Smart Search
  * hides the old Workspace launchers (nothing is deleted without a backup)
Installs the matching window host. Undo with rollback-launchers.py <backup-dir>.
Notes, WebKit data and web builds are not touched.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from xml.etree import ElementTree as ET

HOME = Path.home()
APPS = Path(os.environ.get('XDG_DATA_HOME') or HOME / '.local/share') / 'applications'
# Debian's xfce-applications.menu has no <DefaultMergeDirs/>, so a user menu file that
# includes the system one (MergeFile type="parent") adds the Veynor submenu.
MENU = Path(os.environ.get('XDG_CONFIG_HOME') or HOME / '.config') / 'menus/xfce-applications.menu'
DIRECTORY = APPS.parent / 'desktop-directories/veynor.directory'
DESKTOP = Path(subprocess.run(['xdg-user-dir', 'DESKTOP'], capture_output=True, text=True).stdout.strip() or HOME / 'Desktop')
DOCK = MENU.parent.parent / 'xfce4/panel/launcher-81'
DOCK_PROPERTY = '/plugins/plugin-81/items'
HOST_SOURCE = Path(__file__).with_name('veynor-workspace')
LAUNCHER = HOME / '.local/bin/veynor-workspace'
ICON = HOME / '.local/share/veynor-linux/mark.png'
OLD_LAUNCHERS = ['veynor-workspace.desktop', 'universal-veynor.desktop']             # hidden from the menu
OLD_TOOL_ENTRIES = ['veynor-workspace-search.desktop', 'veynor-workspace-notes.desktop',
                    'veynor-workspace-gesture-lab.desktop', 'veynor-workspace-settings.desktop']  # replaced
SETTINGS_CATEGORIES = {'settings': 'X-XFCE-PersonalSettings;', 'gesture-lab': 'X-XFCE-HardwareSettings;'}
TOOL_ICONS = {'browser': 'web-browser', 'notes': 'accessories-text-editor', 'gesture-lab': 'input-mouse', 'settings': 'preferences-system'}
WINDOW_CLASSES = {'browser': 'VeynorBrowser', 'search': 'VeynorSmartSearch', 'notes': 'VeynorNotes', 'gesture-lab': 'VeynorGestureControl'}
SHORTCUT = '/commands/custom/<Super>g'  # cancel and pause desktop gestures
UNDO_SHORTCUT = '/commands/custom/<Super>z'  # undo the last gesture window action


def icon_for(tool):
    """Each app has its own icon. Before the look is installed (or in an old download), the shared V."""
    name = f'veynor-{tool}'
    drawn = [HOME / '.local/share/veynor-linux/look/icons/hicolor/scalable/apps', APPS.parent / 'icons/hicolor/scalable/apps']
    return name if any((d / f'{name}.svg').is_file() for d in drawn) else TOOL_ICONS.get(tool, ICON)


def clean(text):
    return ' '.join(str(text).replace(';', ',').split())[:200]


def entry(launcher):
    tool = launcher['id']
    categories = 'X-Veynor;'
    if tool in SETTINGS_CATEGORIES:
        categories += 'Settings;DesktopSettings;X-XFCE-SettingsDialog;' + SETTINGS_CATEGORIES[tool]
    lines = ['[Desktop Entry]', 'Type=Application', 'Name=' + clean(launcher['name']),
             'Comment=' + clean(launcher['comment']), f'Exec="{LAUNCHER}" {tool}',
             f'Icon={icon_for(tool)}', 'Terminal=false', 'Categories=' + categories,
             'Keywords=' + ';'.join(clean(k) for k in launcher['keywords'] if k) + ';',
             'StartupNotify=true', 'StartupWMClass=' + WINDOW_CLASSES.get(tool, 'veynor-workspace'),
             'X-Veynor-Tool=' + tool]
    if tool == 'browser':   # it opens web links from other programs too
        lines[4] += ' %u'
        lines.append('MimeType=x-scheme-handler/http;x-scheme-handler/https;')
    return '\n'.join(lines) + '\n'


def write(path, text, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + '.tmp')
    tmp.write_text(text)
    os.chmod(tmp, mode)
    tmp.replace(path)


def menu_contents():
    if MENU.exists():
        parser = ET.XMLParser(target=ET.TreeBuilder(insert_comments=True, insert_pis=True))
        menu = ET.parse(MENU, parser=parser).getroot()
        if menu.tag != 'Menu':
            raise ValueError(f'Expected an XFCE Menu in {MENU}')
    else:
        menu = ET.Element('Menu')
        ET.SubElement(menu, 'Name').text = 'Xfce'
        ET.SubElement(menu, 'MergeFile', type='parent').text = '/etc/xdg/menus/xfce-applications.menu'
    section = next((item for item in menu.findall('Menu') if item.findtext('Name') == 'Veynor'), None)
    if section is None:
        section = ET.SubElement(menu, 'Menu')
        ET.SubElement(section, 'Name').text = 'Veynor'
    if section.find('Directory') is None:
        ET.SubElement(section, 'Directory').text = 'veynor.directory'
    if not any(category.text == 'X-Veynor' for category in section.findall('Include/Category')):
        ET.SubElement(ET.SubElement(section, 'Include'), 'Category').text = 'X-Veynor'
    return ('<!DOCTYPE Menu PUBLIC "-//freedesktop//DTD Menu 1.0//EN" '
            '"http://www.freedesktop.org/standards/menu-spec/menu-1.0.dtd">\n'
            + ET.tostring(menu, encoding='unicode') + '\n')


def main():
    launchers = json.loads(Path(sys.argv[1]).read_text())
    backup = Path(sys.argv[2]).resolve()
    backup.mkdir(parents=True, exist_ok=True)
    if any(backup.iterdir()):
        sys.exit('backup directory must be empty')
    host = HOST_SOURCE.read_text()
    ids = [l['id'] for l in launchers]
    if not all(re.fullmatch(r'[a-z0-9-]{1,40}', i) for i in ids) or len(set(ids)) != len(ids):
        sys.exit('Invalid launcher IDs')
    if not {'search', 'notes', 'gesture-lab'}.issubset(ids):
        sys.exit('The launcher list must include Smart Search, Notes, and Gesture Control')
    new_menu = menu_contents()
    entries = [(APPS / f'veynor-app-{item["id"]}.desktop', entry(item)) for item in launchers]
    os.umask(0o077)

    # Back up everything this touches.
    saved = backup / 'files'
    saved.mkdir()
    manifest = {'created': [], 'restore': {}, 'dock_items': None}
    def keep(path):
        if path.exists() and str(path) not in manifest['restore']:
            dest = saved / str(len(manifest['restore']))
            shutil.copy2(path, dest)
            manifest['restore'][str(path)] = str(dest)
    for name in OLD_LAUNCHERS + OLD_TOOL_ENTRIES:
        keep(APPS / name)
    for path in [LAUNCHER, MENU, DIRECTORY] + sorted(APPS.glob('veynor-app-*.desktop')) + sorted(DOCK.glob('*.desktop')):
        keep(path)
    items = subprocess.run(['xfconf-query', '-c', 'xfce4-panel', '-p', DOCK_PROPERTY],
                           capture_output=True, text=True)
    manifest['dock_items'] = [l for l in items.stdout.splitlines()[2:] if l.strip()] if items.returncode == 0 else None

    manifest_file = backup / 'manifest.json'

    def save_manifest():
        write(manifest_file, json.dumps(manifest, indent=1), 0o600)

    def managed_write(path, contents, mode=0o644):
        keep(path)
        manifest['created'].append(str(path))
        save_manifest()
        write(path, contents, mode)

    save_manifest()
    print(f'Rollback backup: {backup}', flush=True)

    # Keep the installed window host and its registry entries on the same revision.
    managed_write(LAUNCHER, host, 0o755)
    for path, contents in entries:
        managed_write(path, contents)
    managed_write(DIRECTORY, '[Desktop Entry]\nType=Directory\nName=Veynor\nComment=Veynor apps and tools\n'
                  f'Icon={ICON}\n')
    managed_write(MENU, new_menu)

    # Settings and Gesture Control on the desktop (trusted, so XFCE runs them on double-click).
    for tool in sorted(SETTINGS_CATEGORIES):
        src = APPS / f'veynor-app-{tool}.desktop'
        if src.exists() and DESKTOP.is_dir():
            dest = DESKTOP / f'veynor-{tool}.desktop'
            managed_write(dest, src.read_text(), 0o755)
            digest = hashlib.sha256(dest.read_bytes()).hexdigest()
            subprocess.run(['gio', 'set', '-t', 'string', str(dest), 'metadata::xfce-exe-checksum', digest], check=False)

    # Retire the separate Workspace launchers: hidden from the menu, files kept (backed up).
    for name in OLD_LAUNCHERS:
        path = APPS / name
        if path.exists():
            text = path.read_text()
            if 'NoDisplay=true' not in text:
                write(path, text.rstrip('\n') + '\nNoDisplay=true\n')
    for name in OLD_TOOL_ENTRIES:
        (APPS / name).unlink(missing_ok=True)

    # Plugin 81 belongs to the Veynor dock in the preview image.
    if manifest['dock_items']:
        search = APPS / 'veynor-app-search.desktop'
        managed_write(DOCK / search.name, search.read_text())
        subprocess.run(['xfconf-query', '-c', 'xfce4-panel', '-p', DOCK_PROPERTY,
                        '-t', 'string', '-s', search.name, '-a'], check=True)
        print('Dock V opens Smart Search.')
    else:
        print('The Veynor dock launcher (plugin 81) is missing or empty. Smart Search is available in the app menu.')

    # Upgrade only our former toggle. Leave any user binding at this key alone.
    shortcut_args = ['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-p', SHORTCUT]
    current = subprocess.run(shortcut_args, capture_output=True, text=True)
    previous = current.stdout.rstrip('\n') if current.returncode == 0 else None
    legacy = f'"{LAUNCHER}" gesture-toggle'
    pause = f'"{LAUNCHER}" gesture-cancel-and-pause'
    if previous in (None, legacy):
        manifest['shortcut'] = {'path': SHORTCUT, 'previous': previous, 'installed': pause}
        save_manifest()
        create = ['-n', '-t', 'string'] if previous is None else []
        subprocess.run(shortcut_args + create + ['-s', pause], check=True)
    elif previous != pause:
        print(f'Super+G is already bound ({previous}); use the Pause controls in Gesture Settings.')

    # Super+Z for gesture undo, only if nothing else uses that key. Rollback removes it.
    undo_args = ['xfconf-query', '-c', 'xfce4-keyboard-shortcuts', '-p', UNDO_SHORTCUT]
    undo_now = subprocess.run(undo_args, capture_output=True, text=True)
    undo_cmd = f'"{LAUNCHER}" gesture-undo'
    if undo_now.returncode != 0:
        manifest['undo_shortcut'] = {'path': UNDO_SHORTCUT, 'previous': None, 'installed': undo_cmd}
        save_manifest()
        subprocess.run(undo_args + ['-n', '-t', 'string', '-s', undo_cmd], check=True)
    elif undo_now.stdout.rstrip('\n') != undo_cmd:
        print('Super+Z is already bound; use Undo in Gesture Control instead.')

    subprocess.run(['update-desktop-database', str(APPS)], check=False)
    if os.environ.get('VEYNOR_PANEL_RESTART') != 'no':  # the caller restarts it once itself
        subprocess.run(['xfce4-panel', '-r'], check=False)
    print(f'{len(launchers)} Veynor menu entries installed. Backup: {backup}')


if __name__ == '__main__':
    main()
