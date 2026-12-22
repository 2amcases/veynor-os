#!/usr/bin/env python3
"""Mac status for the Veynor VM: Wi-Fi, Bluetooth, battery and sound, read-only.

The VM asks http://192.168.64.1:5010/host-status and gets JSON signed with the shared link key
(HMAC-SHA256 in the X-Veynor-Sig header), the same key the hand tracker uses. Nothing here
changes a Mac setting. Listens only on the VM network address, never on Wi-Fi.
  python3 mac/host-status.py [--bind 192.168.64.1] [--port 5010] [--parent PID]
--parent: stop when that process ends (run-mac.sh passes the hand tracker's PID).
"""
import argparse
import hashlib
import hmac
import http.server
import json
import os
import re
import subprocess
import sys
import threading
import time

KEY_PATH = os.path.expanduser('~/.config/veynor-hand/link.key')
REFRESH_S = 15


def run(args, timeout=12):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=timeout).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ''


def read_profiler():
    text = run(['system_profiler', 'SPAirPortDataType', 'SPBluetoothDataType', '-json', '-detailLevel', 'mini'])
    try:
        return json.loads(text)
    except ValueError:
        return {}


def wifi_from(data):
    for iface in (data.get('SPAirPortDataType') or [{}])[0].get('spairport_airport_interfaces', []):
        if iface.get('_name') != 'en0':
            continue
        status = iface.get('spairport_status_information', '')
        current = iface.get('spairport_current_network_information') or {}
        name = current.get('_name')
        if not isinstance(name, str) or not name or name.startswith('<'):
            name = None   # macOS hides the name without Location access; we do not ask for it
        return {'on': status != 'spairport_status_off', 'connected': status == 'spairport_status_connected', 'name': name}
    return None


def bluetooth_from(data):
    bt = (data.get('SPBluetoothDataType') or [{}])[0]
    if not bt:
        return None
    on = (bt.get('controller_properties') or {}).get('controller_state') == 'attrib_on'
    names = lambda key: [next(iter(d)) for d in bt.get(key) or [] if isinstance(d, dict) and d]
    connected = names('device_connected')
    return {'on': on, 'connected': connected[:12], 'paired': len(connected) + len(names('device_not_connected'))}


def battery():
    text = run(['pmset', '-g', 'batt'], timeout=5)
    m = re.search(r'(\d+)%;\s*([^;]+);', text)
    source = 'battery' if "'Battery Power'" in text else 'power adapter' if 'AC Power' in text else None
    if not m:
        return {'percent': None, 'charging': False, 'source': source}
    state = m.group(2).strip()
    return {'percent': int(m.group(1)), 'charging': state in ('charging', 'charged', 'finishing charge'), 'source': source}


def sound():
    text = run(['osascript', '-e', 'get volume settings'], timeout=5)
    vol = re.search(r'output volume:(\d+|missing value)', text)
    muted = 'output muted:true' in text
    out = None
    audio = run(['system_profiler', 'SPAudioDataType', '-json', '-detailLevel', 'mini'])
    try:
        for group in json.loads(audio).get('SPAudioDataType', []):
            for item in group.get('_items', []):
                if item.get('coreaudio_default_audio_output_device') == 'spaudio_yes':
                    out = item.get('_name')
    except ValueError:
        pass
    level = int(vol.group(1)) if vol and vol.group(1).isdigit() else None
    return {'volume': level, 'muted': muted, 'output': out}


class State:
    body = b'{}'
    lock = threading.Lock()


def collect():
    data = read_profiler()
    status = {'v': 1, 't': int(time.time()), 'host': 'Mac', 'wifi': wifi_from(data),
              'bluetooth': bluetooth_from(data), 'battery': battery(), 'sound': sound()}
    return json.dumps(status, separators=(',', ':'), ensure_ascii=False).encode()


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--bind', default='192.168.64.1')
    p.add_argument('--port', type=int, default=5010)
    p.add_argument('--parent', type=int, default=0)
    a = p.parse_args()
    try:
        key = bytes.fromhex(open(KEY_PATH).read().strip())
        assert len(key) == 32
    except (OSError, ValueError, AssertionError):
        print(f'host-status: no valid link key at {KEY_PATH}', file=sys.stderr)
        return 1

    def refresh():
        while True:
            body = collect()
            with State.lock:
                State.body = body
            for _ in range(REFRESH_S):
                if a.parent and not alive(a.parent):
                    os._exit(0)
                time.sleep(1)

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != '/host-status':
                self.send_error(404)
                return
            with State.lock:
                body = State.body
            sig = hmac.new(key, body, hashlib.sha256).hexdigest()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('X-Veynor-Sig', sig)
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *args):
            pass

    State.body = collect()
    threading.Thread(target=refresh, daemon=True).start()
    try:
        server = http.server.ThreadingHTTPServer((a.bind, a.port), Handler)
    except OSError as e:
        print(f'host-status: cannot listen on {a.bind}:{a.port} ({e}); is the VM running?', file=sys.stderr)
        return 1
    print(f'host-status: sharing Mac Wi-Fi, Bluetooth, battery and sound with the VM on {a.bind}:{a.port}', file=sys.stderr)
    server.serve_forever()


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


if __name__ == '__main__':
    sys.exit(main())
