"""Serves the Veynor web build from ./web to the Workspace window on 127.0.0.1 only.

veynor-workspace loads this file and runs ThreadingHTTPServer(('127.0.0.1', 47653), Handler) with
server.origin_host set. Only GET and HEAD; a request whose Host header is not that origin is refused
(stops other web pages from reading it through DNS rebinding). Unknown paths fall back to index.html
so app links like /#tool=notes work. /_veynor/news passes on Google News headlines, and nothing else.
"""
import http.server
import mimetypes
import os
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent / 'web'
ThreadingHTTPServer = http.server.ThreadingHTTPServer
mimetypes.add_type('text/javascript', '.js')
mimetypes.add_type('text/javascript', '.mjs')
mimetypes.add_type('application/wasm', '.wasm')
mimetypes.add_type('application/manifest+json', '.webmanifest')


NEWS = 'https://news.google.com/rss'
NEWS_MAX = 2_000_000


def news_feed(uri):
    """True for a Google News feed and nothing else, so this can't be used to reach other addresses."""
    return uri == NEWS or uri.startswith((NEWS + '?', NEWS + '/'))


class OnlyNews(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return super().redirect_request(req, fp, code, msg, headers, newurl) if news_feed(newurl) else None


def fetch_news(uri):
    request = urllib.request.Request(uri, headers={'User-Agent': 'Mozilla/5.0 (X11; Linux x86_64)'})
    with urllib.request.build_opener(OnlyNews).open(request, timeout=12) as answer:
        data = answer.read(NEWS_MAX + 1)
    if len(data) > NEWS_MAX:
        raise ValueError('too long')
    return data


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

    def do_GET(self):
        path, _, query = self.path.partition('?')
        if path != '/_veynor/news':
            super().do_GET()
            return
        uri = urllib.parse.parse_qs(query).get('feed', [''])[0]
        # Only Veynor's own page asks: another website's request carries its own address, or none we know.
        if not self.host_ok() or self.headers.get('Sec-Fetch-Site', 'same-origin') != 'same-origin' or not news_feed(uri):
            self.send_error(403)
            return
        try:
            data = fetch_news(uri)
        except (OSError, ValueError):
            self.send_error(502)
            return
        self.send_response(200)
        self.send_header('Content-Type', 'application/rss+xml; charset=utf-8')
        self.send_header('Content-Length', str(len(data)))
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        self.send_error(405)

    do_PUT = do_DELETE = do_PATCH = do_POST

    def log_message(self, *args):
        pass
