"""Tests of scripts/probe.py. No real port is opened: a pseudo terminal stands in for the device."""

import os
import pty
import struct
import sys
import threading
import tty
import unittest
import zlib

sys.path.insert(0, os.path.dirname(__file__))
import probe  # noqa: E402

FIXTURE = os.path.join(
    os.path.dirname(__file__), "..", "crates", "board", "tests", "data", "probe-frame.bin"
)


def expected(x, y):
    if y < 10:
        return 0xF800
    if x < 8:
        return 0x001F
    return 0xFFFF if (x + y) % 17 == 0 else 0


class Frames(unittest.TestCase):
    def test_the_fixture_of_the_encoder_decodes(self):
        with open(FIXTURE, "rb") as file:
            width, height, pixels = probe.decode_frame(file.read())
        self.assertEqual((width, height), (240, 135))
        for y in range(height):
            for x in range(width):
                self.assertEqual(pixels[y * width + x], expected(x, y))

    def test_a_broken_frame_is_refused(self):
        with open(FIXTURE, "rb") as file:
            data = bytearray(file.read())
        data[-1] ^= 1
        with self.assertRaises(probe.FrameError):
            probe.decode_frame(bytes(data))
        with self.assertRaises(probe.FrameError):
            probe.decode_frame(b"nonsense")
        with self.assertRaises(probe.FrameError):
            probe.decode_frame(bytes(data[:30]))

    def test_the_png_holds_the_pixels(self):
        data = probe.png(2, 1, [0xF800, 0x001F])
        self.assertTrue(data.startswith(b"\x89PNG\r\n\x1a\n"))
        at = data.index(b"IDAT")
        (length,) = struct.unpack(">I", data[at - 4 : at])
        raw = zlib.decompress(data[at + 4 : at + 4 + length])
        self.assertEqual(raw, b"\x00" + b"\xff\x00\x00" + b"\x00\x00\xff")


class Device(unittest.TestCase):
    def test_a_shot_goes_through_a_line(self):
        master, slave = pty.openpty()
        tty.setraw(slave)
        with open(FIXTURE, "rb") as file:
            frame = file.read()

        def answer():
            os.read(master, 100)
            os.write(master, f"ok {probe.MARKER} 240x135\n".encode() + frame)

        thread = threading.Thread(target=answer)
        thread.start()
        line = probe.Line(slave)
        try:
            width, height, pixels = probe.shot(line)
        finally:
            thread.join()
            os.close(master)
            os.close(slave)
        self.assertEqual((width, height, len(pixels)), (240, 135, 240 * 135))

    def test_mem_is_asked_and_answered_on_a_line(self):
        master, slave = pty.openpty()
        tty.setraw(slave)
        answer = b"ok mem free=1 largest=2 lowest=3 ui=4 net=5 main=6 wifi=up\n"

        def reply():
            self.assertEqual(os.read(master, 100), b"mem\n")
            os.write(master, answer)

        thread = threading.Thread(target=reply)
        thread.start()
        line = probe.Line(slave)
        try:
            self.assertEqual(probe.ask(line, "mem"), answer.decode().strip())
        finally:
            thread.join()
            os.close(master)
            os.close(slave)

    def test_no_port_is_opened_without_a_name(self):
        with self.assertRaises(SystemExit):
            probe.main(["ping"])


if __name__ == "__main__":
    unittest.main()
