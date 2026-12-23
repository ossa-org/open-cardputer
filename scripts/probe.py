#!/usr/bin/env python3
"""The other end of the test build (cargo feature `probe`, scripts/build.sh --probe).

    scripts/probe.py --port /dev/cu.usbmodemXXXX ping
    scripts/probe.py --port PORT key down
    scripts/probe.py --port PORT type "hello"
    scripts/probe.py --port PORT shot screen.png
    scripts/probe.py --port PORT mem
    scripts/probe.py --port PORT tls home.local:8443
    scripts/probe.py selftest

The port is always named by the person; nothing here looks for one. The device never gives out a
key, a token or a Wi-Fi password, and the picture of the screen where a password is typed is grey.
Only the standard library is used.
"""

import argparse
import os
import select
import struct
import sys
import termios
import time
import zlib

MAGIC = b"OCPROBE1"
MARKER = "open-cardputer-probe"
KEYS = ("up", "down", "left", "right", "ok", "tab", "esc", "del")


class FrameError(Exception):
    pass


def decode_frame(data):
    """Reads a frame and gives `(width, height, pixels)`, the pixels as RGB565 numbers."""
    if not data.startswith(MAGIC):
        raise FrameError("no magic")
    head = len(MAGIC)
    if len(data) < head + 8:
        raise FrameError("short head")
    width, height, length = struct.unpack_from("<HHI", data, head)
    start = head + 8
    if len(data) < start + length + 4:
        raise FrameError("short frame")
    payload = data[start : start + length]
    (crc,) = struct.unpack_from("<I", data, start + length)
    if zlib.crc32(payload) != crc:
        raise FrameError("bad crc")
    if length % 3:
        raise FrameError("bad payload")
    pixels = []
    for at in range(0, length, 3):
        count, pixel = struct.unpack_from("<BH", payload, at)
        pixels.extend([pixel] * count)
    if len(pixels) != width * height:
        raise FrameError("wrong size")
    return width, height, pixels


def rgb(pixel):
    r, g, b = (pixel >> 11) & 31, (pixel >> 5) & 63, pixel & 31
    return bytes(((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)))


def png(width, height, pixels):
    """A PNG of the picture, 8 bits a channel."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for pixel in pixels[y * width : (y + 1) * width]:
            rows += rgb(pixel)

    def chunk(kind, body):
        crc = zlib.crc32(kind + body)
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", crc)

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", head)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


class Line:
    """A serial line opened by the name that the person gave."""

    def __init__(self, fd):
        self.fd = fd

    @classmethod
    def open(cls, path):
        fd = os.open(path, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
        try:
            attributes = termios.tcgetattr(fd)
            attributes[0] = 0
            attributes[1] = 0
            attributes[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
            attributes[3] = 0
            termios.tcsetattr(fd, termios.TCSANOW, attributes)
        except termios.error:
            pass
        return cls(fd)

    def write(self, data):
        view = memoryview(data)
        while view:
            _, ready, _ = select.select([], [self.fd], [], 2)
            if not ready:
                raise TimeoutError("write")
            view = view[os.write(self.fd, view) :]

    def read(self, count, timeout):
        out = b""
        end = time.monotonic() + timeout
        while len(out) < count:
            left = end - time.monotonic()
            if left <= 0:
                raise TimeoutError("read")
            ready, _, _ = select.select([self.fd], [], [], left)
            if ready:
                out += os.read(self.fd, count - len(out))
        return out

    def read_line(self, timeout):
        out = b""
        while not out.endswith(b"\n"):
            out += self.read(1, timeout)
        return out.decode("utf-8", "replace").strip()

    def close(self):
        os.close(self.fd)


def ask(line, command, timeout=5):
    line.write(command.encode() + b"\n")
    answer = line.read_line(timeout)
    if not answer.startswith("ok") or (command == "ping" and MARKER not in answer):
        raise SystemExit("device answered: " + answer)
    return answer


def shot(line):
    ask(line, "shot")
    head = line.read(len(MAGIC) + 8, 5)
    (length,) = struct.unpack_from("<I", head, len(MAGIC) + 4)
    rest = line.read(length + 4, 10)
    return decode_frame(head + rest)


def selftest():
    width, height = 4, 2
    pixels = [0xF800, 0xF800, 0x07E0, 0x001F, 0, 0, 0xFFFF, 0xFFFF]
    payload = b"".join(struct.pack("<BH", 1, p) for p in pixels)
    data = (
        MAGIC
        + struct.pack("<HHI", width, height, len(payload))
        + payload
        + struct.pack("<I", zlib.crc32(payload))
    )
    assert decode_frame(data) == (width, height, pixels)
    assert png(width, height, pixels).startswith(b"\x89PNG")
    print("ok")


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--port")
    parser.add_argument("command", choices=["ping", "key", "type", "shot", "mem", "tls", "selftest"])
    parser.add_argument("argument", nargs="?")
    args = parser.parse_args(argv)
    if args.command == "selftest":
        return selftest()
    if not args.port:
        parser.error("--port is needed")
    if args.command in ("key", "type", "shot", "tls") and not args.argument:
        parser.error(args.command + " needs an argument")
    if args.command == "key" and args.argument not in KEYS:
        parser.error("key is one of " + ", ".join(KEYS))
    line = Line.open(args.port)
    try:
        if args.command == "shot":
            width, height, pixels = shot(line)
            with open(args.argument, "wb") as out:
                out.write(png(width, height, pixels))
            print(f"saved {args.argument} {width}x{height}")
        elif args.command in ("ping", "mem"):
            print(ask(line, args.command))
        else:
            print(ask(line, f"{args.command} {args.argument}", 15))
    finally:
        line.close()


if __name__ == "__main__":
    main(sys.argv[1:])
