"""Writes THIRD-PARTY-LICENSES.txt: what the image of the device is built from, with the texts of the
licences. With --check it only compares. A licence that is not on the list of accepted ones fails.

    python3 -I scripts/licenses.py [--check]
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUTPUT = os.path.join(ROOT, "THIRD-PARTY-LICENSES.txt")
FIRMWARE = os.path.join(ROOT, "firmware")
TARGET = "xtensa-esp32s3-espidf"
RULE = "=" * 80
ALLOWED = {
    "0BSD",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
}
IDF = "https://github.com/espressif/esp-idf/tree/v5.5.1"
# What comes into the image without Cargo: name, licence, address, file with the text.
OTHERS = [
    ("ESP-IDF 5.5.1, with the libraries of the radio", "Apache-2.0", IDF, "firmware/licenses/apache-2.0.txt"),
    ("FreeRTOS", "MIT", "https://github.com/FreeRTOS/FreeRTOS-Kernel", "firmware/licenses/freertos.txt"),
    ("Inter", "OFL-1.1", "https://github.com/rsms/inter", "crates/face/fonts/OFL.txt"),
    ("Lucide icons", "ISC AND MIT", "https://github.com/lucide-icons/lucide", "crates/face/LICENSE-ICONS.txt"),
    ("lwIP", "BSD-3-Clause", "https://savannah.nongnu.org/projects/lwip", "firmware/licenses/lwip.txt"),
    ("Mbed TLS", "Apache-2.0", "https://github.com/Mbed-TLS/mbedtls", "firmware/licenses/apache-2.0.txt"),
    ("Mozilla CA certificates", "MPL-2.0", "https://curl.se/docs/caextract.html", None),
    ("newlib", "several, all in its text", "https://sourceware.org/newlib", "firmware/licenses/newlib.txt"),
    ("Rust standard library", "MIT OR Apache-2.0", "https://github.com/rust-lang/rust", "firmware/licenses/apache-2.0.txt"),
    ("wpa_supplicant", "BSD-3-Clause", "https://w1.fi/wpa_supplicant", "firmware/licenses/wpa_supplicant.txt"),
]


def allowed(expression):
    """Reads an SPDX expression: one side of OR is enough, both sides of AND are needed."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))

    def either():
        result = both()
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            right = both()
            result = result or right
        return result

    def both():
        result = single()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            right = single()
            result = result and right
        return result

    def single():
        if not tokens:
            return False
        token = tokens.pop(0)
        if token == "(":
            result = either()
            if tokens:
                tokens.pop(0)
            return result
        if tokens and tokens[0] == "WITH":
            del tokens[:2]
        return token in ALLOWED

    return either()


def read(path):
    with open(path, encoding="utf-8", errors="replace") as file:
        return file.read().replace("\r\n", "\n").strip()


def texts_in(folder):
    names = sorted(os.listdir(folder))
    wanted = [name for name in names if re.match(r"(licen[cs]e|copying|notice|unlicense)", name, re.I)]
    paths = [os.path.join(folder, name) for name in wanted]
    return [text for text in (read(path) for path in paths if os.path.isfile(path)) if text]


def crates():
    """Every crate that is linked into the image, or into the one with the made-up home."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    command += ["--features", "demo", "--filter-platform", TARGET]
    data = json.loads(subprocess.run(command, cwd=FIRMWARE, check=True, stdout=subprocess.PIPE).stdout)
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    used, waiting = set(), [data["resolve"]["root"]]
    while waiting:
        one = waiting.pop()
        if one in used:
            continue
        used.add(one)
        for dependency in nodes[one]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    for package in data["packages"]:
        folder = os.path.dirname(package["manifest_path"])
        own = package["source"] is None
        if package["id"] in used and not own:
            yield (
                f"{package['name']} {package['version']}",
                package["license"] or "",
                package["repository"] or f"https://crates.io/crates/{package['name']}",
                texts_in(folder),
            )


def main():
    parts = list(crates())
    refused = [(name, licence) for name, licence, _, _ in parts if not allowed(licence)]
    for name, licence in refused:
        print(f'{name}: "{licence}" is not on the list of accepted licences', file=sys.stderr)
    if refused:
        return 1
    for name, licence, home, path in OTHERS:
        parts.append((name, licence, home, [read(os.path.join(ROOT, path))] if path else []))
    parts.sort(key=lambda part: (part[0].lower(), part[0]))
    by_text = {}
    for name, _, _, texts in parts:
        for text in texts:
            by_text.setdefault(text, []).append(name)
    lines = [
        "The image of Open Cardputer is built from the parts below. Each stays under its own licence.",
        "The licence texts that came with the parts follow the list.",
        "",
    ]
    lines += [f"{name}\n  {licence}\n  {home}" for name, licence, home, _ in parts]
    lines += [f"\n{RULE}\n{', '.join(names)}\n{RULE}\n\n{text}" for text, names in by_text.items()]
    content = "\n".join(lines) + "\n"
    if "--check" in sys.argv[1:]:
        if not os.path.exists(OUTPUT) or open(OUTPUT, encoding="utf-8").read() != content:
            print("THIRD-PARTY-LICENSES.txt is out of date. Run python3 -I scripts/licenses.py.", file=sys.stderr)
            return 1
    else:
        with open(OUTPUT, "w", encoding="utf-8", newline="\n") as file:
            file.write(content)
    silent = [name for name, _, _, texts in parts if not texts]
    print(f"{len(parts)} parts, {len(by_text)} texts, without a text of their own: {', '.join(silent) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
