"""Serves the Veynor web build from ./web to the Workspace window on 127.0.0.1 only.

veynor-workspace loads this file and runs ThreadingHTTPServer(('127.0.0.1', 47653), Handler) with
server.origin_host set. Only GET and HEAD; a request whose Host header is not that origin is refused
(stops other web pages from reading it through DNS rebinding). Unknown paths fall back to index.html
so app links like /#tool=notes work.
"""
import http.server
import mimetypes
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent / 'web'
ThreadingHTTPServer = http.server.ThreadingHTTPServer
mimetypes.add_type('text/javascript', '.js')
mimetypes.add_type('text/javascript', '.mjs')
mimetypes.add_type('application/wasm', '.wasm')
mimetypes.add_type('application/manifest+json', '.webmanifest')


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(ROOT), **kwargs)

    def host_ok(self):
        want = getattr(self.server, 'origin_host', None)
        return want is None or self.headers.get('Host', '') == want

    def resolve(self):
        path = self.path.split('?', 1)[0].split('#', 1)[0]
        target = (ROOT / path.lstrip('/')).resolve()
        if target != ROOT and ROOT not in target.parents:
            return None
        if target.is_dir():
            target = target / 'index.html'
        return target if target.is_file() else ROOT / 'index.html'

    def send_head(self):
        if not self.host_ok():
            self.send_error(403)
            return None
        target = self.resolve()
        if target is None or not target.is_file():
            self.send_error(404)
            return None
        f = open(target, 'rb')
        self.send_response(200)
        self.send_header('Content-Type', mimetypes.guess_type(target.name)[0] or 'application/octet-stream')
        self.send_header('Content-Length', str(os.fstat(f.fileno()).st_size))
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Cache-Control', 'no-cache' if target.name == 'index.html' else 'max-age=31536000, immutable')
        self.end_headers()
        return f

    def do_POST(self):
        self.send_error(405)

    do_PUT = do_DELETE = do_PATCH = do_POST

    def log_message(self, *args):
        pass
