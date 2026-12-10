# Spec-driven tests of T-022's `scripts/listening-test.py` HTTP server, written from the
# specification before the implementation exists: this file has not been run against a
# passing implementation. Standard library only.
#
# Run with: python3 scripts/test_listening_test.py   (or `python3 -m unittest`)
import http.client
import importlib.util
import json
import os
import re
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT = REPO_ROOT / "scripts" / "listening-test.py"

spec = importlib.util.spec_from_file_location("listening_test", SCRIPT)
listening_test = importlib.util.module_from_spec(spec)
spec.loader.exec_module(listening_test)

SECRET = "sys_measured_secret"
OTHER_SECRET = "sys_physical_secret"

# Minimal RIFF/WAVE header + a few samples; the server must serve the bytes verbatim.
CLIP_BYTES = (
    b"RIFF" + (36).to_bytes(4, "little") + b"WAVE"
    b"fmt " + (16).to_bytes(4, "little") + (1).to_bytes(2, "little")
    + (1).to_bytes(2, "little") + (48000).to_bytes(4, "little")
    + (96000).to_bytes(4, "little") + (2).to_bytes(2, "little")
    + (16).to_bytes(2, "little") + b"data" + (0).to_bytes(4, "little")
)


class ListeningTestServerTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.pack_dir = Path(self.tmp.name)
        (self.pack_dir / "audio").mkdir()
        (self.pack_dir / "audio" / "clip.wav").write_bytes(CLIP_BYTES)
        manifest = {"run_id": "test-run", "abx": [], "mushra": []}
        (self.pack_dir / "manifest.json").write_text(json.dumps(manifest))
        answer_key = {"A": SECRET, "B": OTHER_SECRET}
        (self.pack_dir / "answer_key.json").write_text(json.dumps(answer_key))

        self.server = listening_test.create_server(
            str(self.pack_dir), host="127.0.0.1", port=0
        )
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)
        self.tmp.cleanup()

    def get(self, path):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        conn.request("GET", path)
        resp = conn.getresponse()
        body = resp.read()
        headers = dict(resp.getheaders())
        conn.close()
        return resp.status, headers, body

    def post(self, path, body, content_type="application/json"):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        conn.request(
            "POST",
            path,
            body=body,
            headers={"Content-Type": content_type, "Content-Length": str(len(body))},
        )
        resp = conn.getresponse()
        data = resp.read()
        headers = dict(resp.getheaders())
        conn.close()
        return resp.status, headers, data

    def pack_files(self):
        return {p.name for p in self.pack_dir.iterdir()}

    # 1. The index page is a self-contained Web Audio ABX/MUSHRA client.
    def test_index_page(self):
        status, headers, body = self.get("/")
        self.assertEqual(status, 200)
        self.assertIn("text/html", headers.get("Content-Type", ""))
        text = body.decode("utf-8", errors="replace")
        self.assertIn("AudioContext", text)          # Web Audio
        self.assertIn("ABX", text)
        self.assertIn("MUSHRA", text)
        # No external scripts or stylesheets: the page must be fully self-contained.
        external = re.findall(
            r'<(?:script|link)\b[^>]*(?:src|href)\s*=\s*["\']https?://', text, re.IGNORECASE
        )
        self.assertEqual(external, [])

    # 2. The manifest is served as JSON and matches the file on disk exactly.
    def test_manifest_json(self):
        status, headers, body = self.get("/manifest.json")
        self.assertEqual(status, 200)
        self.assertIn("application/json", headers.get("Content-Type", ""))
        on_disk = json.loads((self.pack_dir / "manifest.json").read_text())
        self.assertEqual(json.loads(body.decode("utf-8")), on_disk)

    # 3. Audio files are served byte-identical with an audio content type.
    def test_audio_clip(self):
        status, headers, body = self.get("/audio/clip.wav")
        self.assertEqual(status, 200)
        self.assertIn("audio/", headers.get("Content-Type", ""))
        self.assertEqual(body, CLIP_BYTES)

    # 4. The answer key is never served.
    def test_answer_key_blocked(self):
        status, headers, body = self.get("/answer_key.json")
        self.assertIn(status, (403, 404))
        self.assertNotIn(SECRET.encode(), body)
        self.assertNotIn(OTHER_SECRET.encode(), body)

    # 5. Path traversal and forbidden files never return 200 or leak the secret.
    def test_path_traversal_blocked(self):
        os.symlink(
            "../answer_key.json", str(self.pack_dir / "audio" / "link.wav")
        )
        paths = [
            "/audio/../answer_key.json",
            "/audio/%2e%2e/answer_key.json",
            "/..%2fanswer_key.json",
            "/audio/nonexistent.wav",
            "/audio/link.wav",
        ]
        for path in paths:
            with self.subTest(path=path):
                status, headers, body = self.get(path)
                self.assertIn(status, (400, 403, 404))
                self.assertNotIn(SECRET.encode(), body)
                self.assertNotIn(OTHER_SECRET.encode(), body)

    # 6. A valid results submission is stored directly inside the pack dir.
    def test_post_results_ok(self):
        payload = {"listener": "Alice", "setup": "HD650", "abx": [], "mushra": []}
        status, headers, body = self.post("/results", json.dumps(payload).encode())
        self.assertEqual(status, 200)
        resp = json.loads(body.decode("utf-8"))
        self.assertTrue(resp.get("ok"))
        saved = self.pack_dir / resp["file"]
        self.assertEqual(saved.parent, self.pack_dir)   # directly inside pack_dir
        self.assertTrue(saved.is_file())
        self.assertEqual(json.loads(saved.read_text()), payload)

    # 7. A traversal listener name is sanitized into a safe filename.
    def test_post_results_traversal_listener(self):
        payload = {
            "listener": "../../evil",
            "setup": "HD650",
            "abx": [],
            "mushra": [],
        }
        status, headers, body = self.post("/results", json.dumps(payload).encode())
        self.assertEqual(status, 200)
        resp = json.loads(body.decode("utf-8"))
        saved = self.pack_dir / resp["file"]
        self.assertEqual(saved.parent, self.pack_dir)   # never outside pack_dir
        self.assertTrue(saved.is_file())
        # Nothing escaped: no "evil" file next to the pack dir.
        self.assertFalse((self.pack_dir.parent / "evil").exists())

    # 8. Invalid submissions are rejected without writing anything.
    def test_post_results_rejected(self):
        big = b"x" * (2 * 1024 * 1024 + 1)               # > 2 MB
        cases = [
            b"{not json",                                    # invalid JSON
            json.dumps({"listener": "Bob"}).encode(),        # missing abx/mushra
            json.dumps({"listener": "Bob", "abx": []}).encode(),          # missing mushra
            json.dumps({"listener": "Bob", "mushra": []}).encode(),       # missing abx
            json.dumps({"abx": [], "mushra": []}).encode(),               # missing listener
            big,                                             # oversized body
        ]
        for payload in cases:
            with self.subTest(payload=payload[:40]):
                before = self.pack_files()
                status, headers, body = self.post("/results", payload)
                self.assertIn(status, (400, 413))
                self.assertEqual(self.pack_files(), before)  # no file written


if __name__ == "__main__":
    unittest.main()
