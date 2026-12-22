import http.client
import runpy
import unittest
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread

adapter = runpy.run_path(str(Path(__file__).with_name('desktop-gestures.py')))


class GestureAdapterTest(unittest.TestCase):
    def test_frames_accept_only_pointer_coordinates_and_left_click_intent(self):
        read_frame = adapter['read_frame']
        frame = {'kind': 'frame', 'point': {'x': 0, 'y': 1}, 'click': True}
        self.assertEqual(read_frame(frame), ({'x': 0, 'y': 1}, True))
        self.assertEqual(read_frame({**frame, 'point': None, 'click': False}), (None, False))
        for invalid in (
            {**frame, 'point': {'x': -1, 'y': 1}},
            {**frame, 'point': {'x': float('nan'), 'y': 1}},
            {**frame, 'point': {'x': True, 'y': 1}},
            {**frame, 'click': 'true'},
            {**frame, 'command': 'keys'},
        ):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                read_frame(invalid)

    def test_the_local_server_only_serves_assets(self):
        with TemporaryDirectory() as directory:
            Path(directory, 'index.html').write_text('Gesture Control')
            handler = partial(adapter['Assets'], directory=directory)
            with ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
                thread = Thread(target=server.serve_forever)
                thread.start()
                conn = http.client.HTTPConnection('127.0.0.1', server.server_port, timeout=2)
                try:
                    conn.request('GET', '/index.html')
                    reply = conn.getresponse()
                    self.assertEqual(reply.status, 200)
                    self.assertIn("frame-ancestors 'none'", reply.getheader('Content-Security-Policy'))
                    self.assertEqual(reply.read(), b'Gesture Control')
                    conn.request('GET', '/index.html', headers={'Host': 'different-origin.invalid'})
                    reply = conn.getresponse()
                    self.assertEqual(reply.status, 403)
                    reply.read()
                    conn.request('POST', '/gesture', body='{"kind":"frame"}')
                    reply = conn.getresponse()
                    self.assertEqual(reply.status, 501)
                    reply.read()
                finally:
                    conn.close()
                    server.shutdown()
                    thread.join()


if __name__ == '__main__':
    unittest.main()
