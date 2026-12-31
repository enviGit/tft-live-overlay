"""Renders assets/icon.svg into icon.ico and icon-64.rgba with headless Edge."""

import pathlib
import struct
import subprocess
import sys
import tempfile
import zlib

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# The picture that the program draws by itself.
INSIDE = 64


def render(tmp: pathlib.Path, size: int) -> bytes:
    svg = (ASSETS / ("icon-small.svg" if size <= 32 else "icon.svg")).read_text("utf-8")
    page = tmp / f"{size}.html"
    page.write_text(
        f"<style>*{{margin:0}}svg{{display:block;width:{size}px;height:{size}px}}</style>{svg}", "utf-8"
    )
    out = tmp / f"{size}.png"
    subprocess.run(
        [EDGE, "--headless", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
         f"--user-data-dir={tmp / 'profile'}", "--default-background-color=00000000",
         f"--window-size={size},{size}", f"--screenshot={out}", page.as_uri()],
        check=True, capture_output=True, timeout=60,
    )
    data = out.read_bytes()
    if struct.unpack(">II", data[16:24]) != (size, size):
        sys.exit(f"wrong size for {size}")
    return data


def pixels(png: bytes) -> bytes:
    """RGBA of an 8-bit PNG without interlacing."""
    at, packed, (width, height, depth, kind) = 8, b"", struct.unpack(">IIBB", png[16:26])
    channels = {2: 3, 6: 4}[kind]
    assert depth == 8
    while at < len(png):
        length, name = struct.unpack(">I4s", png[at:at + 8])
        packed += png[at + 8:at + 8 + length] if name == b"IDAT" else b""
        at += length + 12
    raw, stride = zlib.decompress(packed), width * channels
    above, out = bytearray(stride), bytearray()
    for row in range(height):
        start = row * (stride + 1)
        how, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b, c = above[i], above[i - channels] if i >= channels else 0
            near = min((a, b, c), key=lambda one: abs(a + b - c - one))
            line[i] = (line[i] + [0, a, b, (a + b) // 2, near][how]) % 256
        for column in range(width):
            pixel = line[column * channels:(column + 1) * channels]
            out += pixel if channels == 4 else pixel + b"\xff"
        above = line
    return bytes(out)


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as name:
    images = [render(pathlib.Path(name), size) for size in SIZES]

offset = 6 + 16 * len(images)
header, body = struct.pack("<HHH", 0, 1, len(images)), b""
for size, data in zip(SIZES, images):
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset + len(body))
    body += data
(ASSETS / "icon.ico").write_bytes(header + body)
(ASSETS / f"icon-{INSIDE}.rgba").write_bytes(pixels(images[SIZES.index(INSIDE)]))
print("icon.ico", len(header + body), "bytes")
