#!/usr/bin/env python3
"""Serve a local T-022 listening pack and save listener responses."""
import argparse
import errno
import ipaddress
import json
import os
import re
import shutil
import stat
import uuid
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit

MAX_RESULTS_BYTES = 2 * 1024 * 1024
AUDIO_PATH = re.compile(r"/audio/([A-Za-z0-9_-]+\.wav)")

PAGE = r"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Piano listening test</title>
<style>
:root { color-scheme: light dark; font: 16px/1.5 system-ui, sans-serif; }
body { margin: 0; background: light-dark(#f5f4ed, #171918); color: light-dark(#202c26,#e9efe9); }
main { max-width: 46rem; margin: auto; padding: 2rem 1rem 4rem; }
h1,h2 { line-height: 1.15; }
section { border: 1px solid light-dark(#8a9b91,#687b70); border-radius: .6rem; padding: 1rem 1.25rem; margin: 1rem 0; }
button,input { font: inherit; }
button { min-height: 2.75rem; border-radius: .35rem; padding: .3rem .8rem; cursor: pointer; }
button[aria-pressed=true] { background: light-dark(#225440,#b9e8d0); color: light-dark(white,#12251c); }
button:disabled { cursor: default; }
.controls { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; margin: .75rem 0; }
label { display: block; margin: .5rem 0; }
input[type=text] { box-sizing: border-box; display: block; width: min(100%, 22rem); padding: .25rem .4rem; }
input[type=range] { width: 100%; accent-color: light-dark(#225440,#b9e8d0); }
#volume { width: 9rem; }
.scale { font-size: .85rem; display: flex; flex-wrap: wrap; justify-content: space-between; gap: .45rem; }
.status { min-height: 1.5em; }
</style>
</head>
<body><main>
<h1>Piano listening test</h1>
<p>Use headphones in a quiet room. Start at a low volume, then set a comfortable level and keep it fixed across trials.</p>
<section aria-label="Listener setup">
<label>Listener ID <input id="listener" type="text" maxlength="120" autocomplete="off"></label>
<label>Headphones and setup <input id="setup" type="text" maxlength="500"></label>
<label>Playback volume <input id="volume" type="range" min="0" max="1" step=".01" value=".4"></label>
</section>
<section id="trial" aria-label="Current trial"><p>Loading listening pack…</p></section>
<div class="controls">
<button id="save" disabled>Submit results</button>
<button id="download" disabled>Download JSON backup</button>
</div>
<p class="status" id="status" role="status"></p>
<script>
"use strict";
const byId = id => document.getElementById(id);
const trial = byId("trial"), status = byId("status");
const save = byId("save"), download = byId("download");
const responses = { abx: [], mushra: [] };
let manifest, items = [], index = 0, ctx, volume, buffers = [], voices = [];
let offset = 0, started = 0, duration = 0, selected = 0, audition = new Set();
let auditionTimer, loadVersion = 0, isReady = false, goNext, playbackButtons = [], toggle;
const selections = new Map();

function element(tag, value, into = trial) {
  const node = document.createElement(tag);
  node.textContent = value;
  into.append(node);
  return node;
}
function button(label, action, into = trial) {
  const node = element("button", label, into);
  node.type = "button";
  node.onclick = action;
  return node;
}
async function request(path, options) {
  const response = await fetch(path, options);
  if (!response.ok) throw new Error("Request failed (" + response.status + ")");
  return response;
}
function stop() {
  clearTimeout(auditionTimer);
  if (!voices.length) return;
  offset = (offset + Math.max(0, ctx.currentTime - started)) % duration;
  voices.forEach(({source, gain}) => { source.stop(); source.disconnect(); gain.disconnect(); });
  voices = [];
}
function refreshPlayback() {
  playbackButtons.forEach((b, i) => b.setAttribute("aria-pressed", i === selected && voices.length > 0));
  if (toggle) toggle.textContent = voices.length ? "Pause" : "Play";
}
function markAudition() {
  clearTimeout(auditionTimer);
  auditionTimer = setTimeout(() => {
    audition.add(selected);
    if (goNext) goNext();
  }, 350);
}
async function play(i, version) {
  try {
    await ctx.resume();
    if (version !== loadVersion || !isReady) return;
    selected = i;
    if (!voices.length) {
      started = ctx.currentTime + 0.02;
      voices = buffers.map((buffer, j) => {
        const source = ctx.createBufferSource(), gain = ctx.createGain();
        source.buffer = buffer;
        source.loop = true;
        source.loopEnd = duration;
        gain.gain.value = j === i ? 1 : 0;
        source.connect(gain).connect(volume);
        source.start(started, offset);
        return {source, gain};
      });
    } else {
      const now = ctx.currentTime;
      voices.forEach(({gain}, j) => {
        gain.gain.cancelScheduledValues(now);
        gain.gain.setTargetAtTime(j === i ? 1 : 0, now, .001);
      });
    }
    refreshPlayback();
    markAudition();
  } catch (error) {
    status.textContent = error.message;
  }
}
function togglePlayback() {
  if (!isReady) return;
  if (voices.length) { stop(); refreshPlayback(); }
  else play(selected, loadVersion);
}
async function load(paths) {
  isReady = false;
  const version = ++loadVersion;
  if (!ctx) {
    ctx = new AudioContext();
    volume = ctx.createGain();
    volume.gain.value = Number(byId("volume").value);
    volume.connect(ctx.destination);
  }
  status.textContent = "Loading audio…";
  try {
    const decoded = await Promise.all(paths.map(async path => {
      const response = await request(path);
      return ctx.decodeAudioData(await response.arrayBuffer());
    }));
    if (version !== loadVersion) return;
    buffers = decoded;
    duration = Math.min(...buffers.map(buffer => buffer.duration));
    if (!(duration > 0)) throw new Error("One or more clips are empty.");
    isReady = true;
    playbackButtons.forEach(b => b.disabled = false);
    toggle.disabled = false;
    status.textContent = "";
  } catch (error) {
    if (version === loadVersion) status.textContent = "Audio could not be loaded. " + error.message;
  }
}
function show() {
  stop();
  isReady = false;
  audition = new Set();
  offset = 0;
  selected = 0;
  goNext = null;
  trial.replaceChildren();
  if (index >= items.length) {
    element("h2", "Listening complete");
    element("p", "Enter your listener ID and setup, then submit or download your results.");
    save.disabled = download.disabled = items.length === 0;
    return;
  }
  const {kind, item} = items[index];
  const abx = kind === "abx";
  element("h2", (abx ? "ABX" : "MUSHRA") + " · " + (index + 1) + " of " + items.length);
  const scene = item.dataset === "maestro" ?
    "Concert-hall performance. The recording includes room acoustics." : "Dry isolated note.";
  element("p", abx ? "Listen to A, B and X. Decide whether X matches A or B." : scene);
  if (!abx) element("p", "Use Ref as the 100-point comparison. Audition each clip and judge its similarity to Ref.");
  const label = i => String.fromCharCode(65 + i);
  const names = abx ? ["A", "B", "X"] : ["Ref", ...item.clips.map((_, i) => label(i))];
  const controls = element("div", "");
  controls.className = "controls";
  playbackButtons = names.map((name, i) => button(name, () => play(i, loadVersion), controls));
  toggle = button("Play", togglePlayback, controls);
  [...playbackButtons, toggle].forEach(b => b.disabled = true);
  refreshPlayback();
  element("p", "Shortcuts 1, 2, 3 and Space for play or pause.");
  const choices = element("div", "");
  choices.className = "controls";
  const values = {};
  const decisionButtons = [];
  if (abx) {
    for (const choice of ["a", "b"]) {
      decisionButtons.push(button("X is " + choice.toUpperCase(), () => {
        selections.set(item.id, choice);
        goNext();
      }, choices));
    }
  } else {
    const scale = element("div", "");
    scale.className = "scale";
    for (const text of ["0–20 Bad", "20–40 Poor", "40–60 Fair", "60–80 Good", "80–100 Excellent"]) {
      element("span", text, scale);
    }
    item.clips.forEach((clip, i) => {
      const row = element("label", label(i) + " · ");
      const output = element("output", "50", row);
      const slider = element("input", "", row);
      slider.type = "range";
      slider.min = 0; slider.max = 100; slider.value = 50;
      slider.setAttribute("aria-label", "Rating for clip " + label(i));
      const update = () => {
        output.value = slider.value;
        values[clip] = Number(slider.value);
        goNext();
      };
      slider.oninput = update;
      slider.onchange = update;
      slider.onpointerup = update;
    });
  }
  const reminder = element("p", "");
  reminder.setAttribute("role", "status");
  const next = button("Record answer and continue", () => {
    responses[kind].push(abx ? {trial: item.id, choice: selections.get(item.id)} :
                               {block: item.id, ratings: {...values}});
    index += 1;
    show();
  });
  goNext = () => {
    const heard = names.every((_, i) => audition.has(i));
    const choice = selections.get(item.id);
    decisionButtons.forEach((b, i) => b.setAttribute("aria-pressed", choice === ["a", "b"][i]));
    const answered = abx ? choice !== undefined : Object.keys(values).length === item.clips.length;
    next.disabled = !heard || !answered;
    reminder.textContent = !heard ? "Still to audition: " + names.filter((_, i) => !audition.has(i)).join(", ") :
                           !answered ? (abx ? "Choose A or B." : "Set a rating for every clip.") : "";
  };
  goNext();
  load(abx ? [item.a, item.b, item.x] : [item.ref, ...item.clips.map(id => item.audio[id])]);
}
function payload() {
  const listener = byId("listener").value.trim();
  if (!listener) { byId("listener").focus(); throw new Error("Enter a listener ID."); }
  return {run_id: manifest.run_id, listener, setup: byId("setup").value.trim(), ...responses};
}
byId("volume").oninput = () => {
  if (volume) volume.gain.setValueAtTime(Number(byId("volume").value), ctx.currentTime);
};
document.addEventListener("keydown", event => {
  if (event.repeat || event.altKey || event.ctrlKey || event.metaKey ||
      event.target.closest("input, textarea, select, [contenteditable=true]") || !isReady) return;
  if (["1", "2", "3"].includes(event.key) && Number(event.key) <= buffers.length) {
    event.preventDefault();
    play(Number(event.key) - 1, loadVersion);
  } else if (event.code === "Space" && (!event.target.closest("button") ||
             event.target === toggle || playbackButtons.includes(event.target))) {
    event.preventDefault();
    togglePlayback();
  }
});
save.onclick = async () => {
  try {
    save.disabled = true;
    const body = JSON.stringify(payload());
    const response = await request("/results", {method: "POST", headers: {"Content-Type": "application/json"}, body});
    status.textContent = "Saved " + (await response.json()).file;
  } catch (error) {
    status.textContent = error.message;
    save.disabled = false;
  }
};
download.onclick = () => {
  try {
    const url = URL.createObjectURL(new Blob([JSON.stringify(payload(), null, 2)], {type: "application/json"}));
    const a = document.createElement("a");
    a.href = url; a.download = "listening-results.json"; a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  } catch (error) { status.textContent = error.message; }
};
(async () => {
  try {
    manifest = await (await request("/manifest.json")).json();
    items = ["abx", "mushra"].flatMap(kind => manifest[kind].map(item => ({kind, item})));
    show();
  } catch (error) {
    trial.textContent = "Could not load pack. " + error.message;
  }
})();
</script>
</main></body></html>""".encode()


def create_server(pack_dir, host="127.0.0.1", port=0):
    """Serve only the embedded UI, public manifest and regular audio files."""
    root = Path(pack_dir).resolve(strict=True)
    if not root.is_dir():
        raise ValueError("pack directory is required")

    class Handler(BaseHTTPRequestHandler):
        def setup(self):
            self.request.settimeout(15)
            super().setup()

        def respond(self, status, content_type, data):
            self.headers_for(status, content_type, len(data))
            self.wfile.write(data)

        def headers_for(self, status, content_type, size):
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(size))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Content-Security-Policy",
                             "default-src 'none'; script-src 'unsafe-inline'; "
                             "style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")
            self.end_headers()

        def valid_host(self):
            try:
                request = urlsplit("//" + self.headers.get("Host", ""))
                bound, port = self.server.server_address[:2]
                if request.port not in (None, port) or request.username or request.path:
                    return False
                if request.hostname in (host, bound):
                    return True
                return request.hostname == "localhost" and ipaddress.ip_address(bound).is_loopback
            except ValueError:
                return False

        def serve_file(self, name, content_type, audio=False):
            # Open relative to directory descriptors and refuse symbolic links at both levels.
            directory = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                if audio:
                    sub = os.open("audio", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                                  dir_fd=directory)
                    os.close(directory)
                    directory = sub
                fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
                with os.fdopen(fd, "rb") as stream:
                    info = os.fstat(stream.fileno())
                    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                        self.send_error(HTTPStatus.NOT_FOUND)
                        return
                    self.headers_for(HTTPStatus.OK, content_type, info.st_size)
                    shutil.copyfileobj(stream, self.wfile)
            finally:
                os.close(directory)

        def do_GET(self):
            if not self.valid_host():
                self.send_error(HTTPStatus.FORBIDDEN)
                return
            try:
                path = unquote(urlsplit(self.path).path, errors="strict")
            except (UnicodeError, ValueError):
                self.send_error(HTTPStatus.BAD_REQUEST)
                return
            if path == "/":
                self.respond(HTTPStatus.OK, "text/html; charset=utf-8", PAGE)
                return
            audio = AUDIO_PATH.fullmatch(path)
            try:
                if path == "/manifest.json":
                    self.serve_file("manifest.json", "application/json; charset=utf-8")
                elif audio:
                    self.serve_file(audio[1], "audio/wav", audio=True)
                else:
                    self.send_error(HTTPStatus.NOT_FOUND)
            except (FileNotFoundError, PermissionError, NotADirectoryError):
                self.send_error(HTTPStatus.NOT_FOUND)
            except OSError as error:
                # A symlink or disconnected client is handled without exposing a local path.
                if error.errno == errno.ELOOP:
                    self.send_error(HTTPStatus.NOT_FOUND)
                elif not isinstance(error, (BrokenPipeError, ConnectionResetError, TimeoutError)):
                    raise

        def do_POST(self):
            if not self.valid_host():
                self.send_error(HTTPStatus.FORBIDDEN)
                return
            if self.path != "/results":
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            if self.headers.get_content_type() != "application/json":
                self.send_error(HTTPStatus.UNSUPPORTED_MEDIA_TYPE)
                return
            lengths = self.headers.get_all("Content-Length", [])
            if (len(lengths) != 1 or not re.fullmatch(r"[0-9]{1,10}", lengths[0])
                    or self.headers.get("Transfer-Encoding") is not None):
                self.send_error(HTTPStatus.BAD_REQUEST)
                return
            length = int(lengths[0])
            if length > MAX_RESULTS_BYTES:
                remaining = min(length, MAX_RESULTS_BYTES * 2)
                while remaining > 0:
                    chunk = self.rfile.read(min(65536, remaining))
                    if not chunk:
                        break
                    remaining -= len(chunk)
                self.close_connection = True
                self.send_error(HTTPStatus.REQUEST_ENTITY_TOO_LARGE)
                return
            try:
                data = self.rfile.read(length)
                if len(data) != length:
                    raise ValueError("truncated results")
                payload = json.loads(data.decode("utf-8"))
                if (not isinstance(payload, dict) or not isinstance(payload.get("listener"), str)
                        or not payload["listener"].strip() or not isinstance(payload.get("abx"), list)
                        or not isinstance(payload.get("mushra"), list)
                        or not isinstance(payload.get("setup", ""), str)):
                    raise ValueError("invalid results")
                encoded = json.dumps(payload, allow_nan=False, indent=2).encode("utf-8") + b"\n"
            except (ValueError, RecursionError, TimeoutError):
                self.send_error(HTTPStatus.BAD_REQUEST)
                return
            listener = re.sub(r"[^A-Za-z0-9_-]+", "_", payload["listener"])[:40].strip("_-")
            name = f"results_{listener or 'listener'}_{uuid.uuid4().hex}.json"
            try:
                with (root / name).open("xb") as file:
                    file.write(encoded)
            except OSError:
                self.send_error(HTTPStatus.INTERNAL_SERVER_ERROR)
                return
            self.respond(HTTPStatus.OK, "application/json",
                         json.dumps({"ok": True, "file": name}).encode("utf-8"))

    return ThreadingHTTPServer((host, port), Handler)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack_dir")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    args = parser.parse_args()
    with create_server(args.pack_dir, args.host, args.port) as server:
        print(f"Listening test at http://{args.host}:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
