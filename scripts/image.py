#!/usr/bin/env python3
"""Reads and cuts the merged image of the firmware. Only files are read; no device is touched.

    scripts/image.py info IMAGE            prints `plain` or `encrypted`, and refuses what it cannot read
    scripts/image.py cut IMAGE DIRECTORY   writes the three parts of an update and prints their addresses

The merged image is the whole flash from 0x0. An update must not touch NVS (0x9000 to 0xF000), where
the Wi-Fi and the pairing are kept, so it is cut into the bootloader, the partition table and the
program. The image is called encrypted when its partition table says that any partition is
encrypted, which is what the build with flash encryption writes, whatever the file is named.
"""

import os
import struct
import sys

TABLE_AT = 0x8000
TABLE_SIZE = 0x1000
APP_AT = 0x10000
NVS_FROM = 0x9000
NVS_TO = 0xF000
MAGIC = b"\xaa\x50"
ENCRYPTED = 1


class ImageError(Exception):
    pass


def table(data):
    """The partitions of an image: tuples of (name, type, subtype, offset, size, flags)."""
    if data[:2] == MAGIC:
        start = 0
    elif len(data) > TABLE_AT + 2 and data[TABLE_AT : TABLE_AT + 2] == MAGIC:
        start = TABLE_AT
    else:
        raise ImageError("no partition table")
    out = []
    for at in range(start, start + TABLE_SIZE, 32):
        entry = data[at : at + 32]
        if len(entry) < 32 or entry[:2] != MAGIC:
            break
        kind, sub, offset, size = struct.unpack_from("<BBII", entry, 2)
        (flags,) = struct.unpack_from("<I", entry, 28)
        out.append((entry[12:28].rstrip(b"\0").decode("ascii", "replace"), kind, sub, offset, size, flags))
    if not out:
        raise ImageError("empty partition table")
    return out


def encrypted(data):
    return any(flags & ENCRYPTED for *_, flags in table(data))


def parts(data):
    """The pieces of an update as (name, address, bytes)."""
    if data[:2] == MAGIC or len(data) <= APP_AT:
        raise ImageError("not a merged image")
    table(data)
    pieces = [
        ("bootloader", 0, data[:TABLE_AT]),
        ("partitions", TABLE_AT, data[TABLE_AT : TABLE_AT + TABLE_SIZE]),
        ("app", APP_AT, data[APP_AT:]),
    ]
    for name, address, body in pieces:
        if address < NVS_TO and address + len(body) > NVS_FROM:
            raise ImageError(f"{name} would touch NVS")
    return pieces


def main(argv):
    if len(argv) >= 2 and argv[0] == "info":
        try:
            with open(argv[1], "rb") as file:
                print("encrypted" if encrypted(file.read()) else "plain")
        except (ImageError, OSError) as error:
            print(f"cannot read {argv[1]}: {error}", file=sys.stderr)
            return 1
        return 0
    if len(argv) == 3 and argv[0] == "cut":
        try:
            with open(argv[1], "rb") as file:
                pieces = parts(file.read())
        except (ImageError, OSError) as error:
            print(f"cannot cut {argv[1]}: {error}", file=sys.stderr)
            return 1
        for name, address, body in pieces:
            path = os.path.join(argv[2], name + ".bin")
            with open(path, "wb") as out:
                out.write(body)
            print(f"{address:#x} {path}")
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
