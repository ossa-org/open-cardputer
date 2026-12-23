"""Tests of scripts/flash.sh and scripts/image.py with made-up files and fake tools. No device and
no port are touched: the tools on the path are scripts that only write down what they were given."""

import os
import stat
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
FLASH = os.path.join(HERE, "flash.sh")
sys.path.insert(0, HERE)
import image  # noqa: E402


def entry(name, kind, sub, offset, size, flags=0):
    return b"\xaa\x50" + struct.pack("<BBII", kind, sub, offset, size) + name.ljust(16, b"\0") + struct.pack("<I", flags)


def merged(flags=0, app=b"APP" * 100):
    data = bytearray(b"\xff" * image.APP_AT)
    data[0:4] = b"BOOT"
    table = entry(b"nvs", 1, 2, 0x9000, 0x6000) + entry(b"phy_init", 1, 1, 0xF000, 0x1000)
    table += entry(b"factory", 0, 0, 0x10000, 0x300000, flags)
    data[image.TABLE_AT : image.TABLE_AT + len(table)] = table
    return bytes(data) + app


class Parts(unittest.TestCase):
    def test_no_part_touches_nvs(self):
        pieces = image.parts(merged())
        self.assertEqual([(n, a) for n, a, _ in pieces], [("bootloader", 0), ("partitions", 0x8000), ("app", 0x10000)])
        for _, address, body in pieces:
            self.assertFalse(address < image.NVS_TO and address + len(body) > image.NVS_FROM)
        self.assertEqual(pieces[1][2], merged()[0x8000:0x9000])
        self.assertEqual(pieces[2][2], b"APP" * 100)

    def test_a_big_bootloader_would_touch_nvs(self):
        with self.assertRaises(image.ImageError):
            image.parts(merged()[:0x8000] + b"\0" * 0x9000)

    def test_what_is_not_an_image_is_refused(self):
        for data in (b"", b"nonsense" * 10000, b"\xaa\x50"):
            with self.assertRaises(image.ImageError):
                image.parts(data)

    def test_the_flag_of_a_partition_says_encrypted(self):
        self.assertFalse(image.encrypted(merged()))
        self.assertTrue(image.encrypted(merged(flags=1)))


class Flash(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.bin = os.path.join(self.dir.name, "bin")
        os.mkdir(self.bin)
        self.log = os.path.join(self.dir.name, "log")

    def tearDown(self):
        self.dir.cleanup()

    def tool(self, name):
        path = os.path.join(self.bin, name)
        with open(path, "w") as file:
            file.write(f'#!/bin/sh\necho "$@" >> "{self.log}"\n')
        os.chmod(path, os.stat(path).st_mode | stat.S_IEXEC)

    def image(self, name, **kw):
        path = os.path.join(self.dir.name, name)
        with open(path, "wb") as file:
            file.write(merged(**kw))
        return path

    def run_flash(self, *args, env=None, tools=("espflash",)):
        for tool in tools:
            self.tool(tool)
        environment = {"PATH": f"{self.bin}:/usr/bin:/bin", "HOME": self.dir.name, **(env or {})}
        return subprocess.run([FLASH, *args], capture_output=True, text=True, env=environment)

    def calls(self):
        if not os.path.exists(self.log):
            return []
        with open(self.log) as file:
            return file.read().splitlines()

    def test_an_update_writes_three_parts_and_not_nvs(self):
        done = self.run_flash(self.image("a.bin"), "/dev/null-port")
        self.assertEqual(done.returncode, 0, done.stderr)
        calls = self.calls()
        self.assertEqual(len(calls), 3)
        addresses = [call.split()[-2] for call in calls]
        self.assertEqual(addresses, ["0x0", "0x8000", "0x10000"])
        self.assertTrue(all("--port /dev/null-port" in call for call in calls))
        self.assertIn("NVS", done.stderr)

    def test_the_first_flash_writes_everything_and_says_it_erases(self):
        path = self.image("a.bin")
        done = self.run_flash("--first", path)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.calls(), [f"write-bin --chip esp32s3 0x0 {path}"])
        self.assertIn("erased", done.stderr)

    def test_an_encrypted_image_is_refused_whatever_it_is_called(self):
        for name in ("open-cardputer.bin", "innocent.img"):
            for args in ((), ("--first",)):
                done = self.run_flash(*args, self.image(name, flags=1))
                self.assertEqual(done.returncode, 3, done.stderr)
                self.assertIn("burn eFuses", done.stderr)
        self.assertEqual(self.calls(), [])

    def test_no_variable_lets_an_encrypted_image_through(self):
        done = self.run_flash(
            self.image("s.bin", flags=1),
            env={"OPEN_CARDPUTER_SECURE": "burn-fuses-i-understand"},
        )
        self.assertEqual(done.returncode, 3, done.stderr)
        self.assertEqual(self.calls(), [])

    def test_the_cut_parts_are_removed_on_every_path(self):
        temporary = os.path.join(self.dir.name, "tmp")
        os.mkdir(temporary)
        for tools in (("espflash",), ("uvx",)):
            for name in os.listdir(self.bin):
                os.remove(os.path.join(self.bin, name))
            done = self.run_flash(self.image("a.bin"), env={"TMPDIR": temporary}, tools=tools)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(os.listdir(temporary), [])
        self.tool("espflash")
        failing = os.path.join(self.bin, "espflash")
        with open(failing, "w") as file:
            file.write("#!/bin/sh\nexit 5\n")
        done = self.run_flash(self.image("b.bin"), env={"TMPDIR": temporary}, tools=())
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(os.listdir(temporary), [])

    def test_what_cannot_be_read_is_refused(self):
        path = os.path.join(self.dir.name, "junk.bin")
        with open(path, "wb") as file:
            file.write(b"junk" * 100)
        self.assertEqual(self.run_flash(path).returncode, 2)
        self.assertEqual(self.run_flash(os.path.join(self.dir.name, "missing.bin")).returncode, 2)
        self.assertEqual(self.calls(), [])

    def test_uvx_runs_esptool_when_nothing_else_is_there(self):
        done = self.run_flash(self.image("a.bin"), "PORT", tools=("uvx",))
        self.assertEqual(done.returncode, 0, done.stderr)
        (call,) = self.calls()
        self.assertTrue(call.startswith("--from esptool esptool --chip esp32s3 --port PORT write_flash 0x0 "), call)
        self.assertIn(" 0x8000 ", call)
        self.assertIn(" 0x10000 ", call)

    def test_without_any_tool_it_says_so(self):
        done = self.run_flash(self.image("a.bin"), tools=())
        self.assertEqual(done.returncode, 3)
        self.assertIn("uv", done.stderr)


if __name__ == "__main__":
    unittest.main()
