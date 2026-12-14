#!/usr/bin/env python3
"""A tiny fake Immich v3 server for testing the calendar without a real Immich.

    python3 tools/mock-immich/mock_immich.py [port]     # default 2283

Sign in with test@example.com / test. Needs Pillow (pip install pillow).
Assets: landscape JPEGs, a portrait JPEG stored sideways with EXIF orientation 6,
and a "HEIC" whose original can't be decoded but whose fullsize is a JPEG.
"""
import io
import json
import re
import sys
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from PIL import Image, ImageDraw

EMAIL, PASSWORD = "test@example.com", "test"
USER = {"id": str(uuid.uuid4()), "name": "Test Person", "email": EMAIL}
ALBUM = str(uuid.uuid4())
PERSON = str(uuid.uuid4())
TOKENS: set[str] = set()
KEYS: dict[str, dict] = {}  # secret -> {id, name}

COLOURS = ["#e76f51", "#2a9d8f", "#e9c46a", "#264653", "#f4a261", "#8ecae6"]


def jpeg(w: int, h: int, colour: str, label: str, orientation: int | None = None) -> bytes:
    img = Image.new("RGB", (w, h), colour)
    d = ImageDraw.Draw(img)
    d.ellipse((w * 0.3, h * 0.3, w * 0.7, h * 0.7), fill="white")
    d.text((w * 0.05, h * 0.05), label, fill="black", font_size=max(20, h // 12))
    buf = io.BytesIO()
    exif = Image.Exif()
    if orientation:
        exif[0x0112] = orientation
    img.save(buf, "JPEG", quality=85, exif=exif.tobytes())
    return buf.getvalue()


def make_assets() -> dict[str, dict]:
    out = {}
    for i, c in enumerate(COLOURS):
        aid = str(uuid.uuid4())
        month = i * 2 + 1
        out[aid] = {"id": aid, "originalFileName": f"IMG_{i}.jpg", "originalMimeType": "image/jpeg",
                    "localDateTime": f"2026-{month:02d}-15T12:00:00.000Z", "width": 3000, "height": 2000,
                    "bytes": jpeg(3000, 2000, c, f"Photo {i}"), "album": True, "person": i % 2 == 0}
    # Portrait photo stored sideways: pixels are 2000x3000 landscape, EXIF says rotate 90° CW.
    aid = str(uuid.uuid4())
    out[aid] = {"id": aid, "originalFileName": "PORTRAIT.jpg", "originalMimeType": "image/jpeg",
                "localDateTime": "2026-04-10T12:00:00.000Z", "width": 3000, "height": 2000,
                "bytes": jpeg(3000, 2000, "#9b5de5", "Portrait (EXIF 6)", orientation=6), "album": True, "person": True}
    aid = str(uuid.uuid4())
    out[aid] = {"id": aid, "originalFileName": "IMG_HEIC.heic", "originalMimeType": "image/heic",
                "localDateTime": "2026-12-20T12:00:00.000Z", "width": 4032, "height": 3024,
                "bytes": b"not really heic", "fullsize": jpeg(4032, 3024, "#00bbf9", "HEIC fullsize"),
                "album": False, "person": True}
    return out


ASSETS = make_assets()


def small(data: bytes, size: int) -> bytes:
    img = Image.open(io.BytesIO(data))
    from PIL import ImageOps
    img = ImageOps.exif_transpose(img)
    img.thumbnail((size, size))
    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=80)
    return buf.getvalue()


def public(a: dict) -> dict:
    return {k: v for k, v in a.items() if k not in ("bytes", "fullsize", "album", "person")}


class H(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        sys.stderr.write("mock-immich: " + fmt % args + "\n")

    def send(self, code: int, body, ctype="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self) -> dict:
        n = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(n) or b"{}")

    def authed(self, need_key=False) -> bool:
        key = self.headers.get("x-api-key")
        tok = (self.headers.get("Authorization") or "").removeprefix("Bearer ")
        ok = key in KEYS or (not need_key and tok in TOKENS)
        if not ok:
            self.send(401, {"message": "Authentication required"})
        return ok

    def do_GET(self):
        p = self.path.split("?")[0]
        q = self.path.partition("?")[2]
        if p == "/api/server/ping":
            return self.send(200, {"res": "pong"})
        if p == "/api/server/version":
            return self.send(200, {"major": 3, "minor": 4, "patch": 2})
        if not self.authed():
            return
        if p == "/api/users/me":
            return self.send(200, USER)
        if p == "/api/api-keys":
            return self.send(200, [{"id": k["id"], "name": k["name"]} for k in KEYS.values()])
        if p == "/api/albums":
            n = sum(1 for a in ASSETS.values() if a["album"])
            return self.send(200, [{"id": ALBUM, "albumName": "Family 2026", "assetCount": n, "albumThumbnailAssetId": next(iter(ASSETS))}])
        if p == "/api/people":
            return self.send(200, {"people": [{"id": PERSON, "name": "Grandma"}, {"id": str(uuid.uuid4()), "name": ""}], "total": 2})
        m = re.fullmatch(r"/api/assets/([0-9a-f-]+)(/thumbnail|/original)?", p)
        if m and m.group(1) in ASSETS:
            a = ASSETS[m.group(1)]
            if not m.group(2):
                return self.send(200, public(a))
            if m.group(2) == "/original":
                return self.send(200, a["bytes"], a["originalMimeType"])
            size = re.search(r"size=(\w+)", q)
            size = size.group(1) if size else "thumbnail"
            src = a.get("fullsize", a["bytes"])
            if size == "fullsize":
                return self.send(200, src if "fullsize" in a else small(src, 4000), "image/jpeg")
            return self.send(200, small(src, 1440 if size == "preview" else 250), "image/jpeg")
        self.send(404, {"message": "Not found"})

    def do_POST(self):
        p = self.path.split("?")[0]
        if p == "/api/auth/login":
            b = self.body()
            if b.get("email") == EMAIL and b.get("password") == PASSWORD:
                t = uuid.uuid4().hex
                TOKENS.add(t)
                return self.send(201, {"accessToken": t, "userId": USER["id"], "userEmail": EMAIL, "name": USER["name"]})
            return self.send(401, {"message": "Incorrect email or password"})
        if p == "/api/auth/logout":
            TOKENS.discard((self.headers.get("Authorization") or "").removeprefix("Bearer "))
            return self.send(200, {"successful": True})
        if p in ("/api/search/metadata", "/api/search/smart"):
            if not self.authed(need_key=True):
                return
            b = self.body()
            items = [a for a in ASSETS.values()
                     if (not b.get("albumIds") or a["album"]) and (not b.get("personIds") or a["person"])
                     and (not b.get("takenAfter") or a["localDateTime"] >= b["takenAfter"])
                     and (not b.get("takenBefore") or a["localDateTime"] < b["takenBefore"])]
            return self.send(200, {"assets": {"items": [public(a) for a in items], "total": len(items), "count": len(items), "nextPage": None}})
        if p == "/api/api-keys":
            if not self.authed():
                return
            b = self.body()
            secret, kid = uuid.uuid4().hex, str(uuid.uuid4())
            KEYS[secret] = {"id": kid, "name": b.get("name"), "permissions": b.get("permissions")}
            return self.send(201, {"id": kid, "name": b.get("name"), "secret": secret, "apiKey": {"id": kid}})
        self.send(404, {"message": "Not found"})

    def do_DELETE(self):
        m = re.fullmatch(r"/api/api-keys/([0-9a-f-]+)", self.path)
        if m and self.authed():
            for s, k in list(KEYS.items()):
                if k["id"] == m.group(1):
                    del KEYS[s]
            return self.send(204, b"")


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 2283
    print(f"mock Immich on http://127.0.0.1:{port}  (sign in: {EMAIL} / {PASSWORD})", flush=True)
    ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
