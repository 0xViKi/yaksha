#!/usr/bin/env python3
"""Search a memory dump, or a running Linux process, for the markers of memory-lab.

    python3 scan.py lab/markers.txt DUMP_FILE
    python3 scan.py lab/markers.txt --pid 1234

Each line of the markers file is a name, a space and the secret. A name that starts with
`hex:` means the secret is raw bytes, such as a key.
"""
import pathlib
import sys

CHUNK = 64 * 1024 * 1024


def process_memory(pid):
    """Yield every readable part of a Linux process."""
    with open(f"/proc/{pid}/maps") as maps, open(f"/proc/{pid}/mem", "rb", 0) as memory:
        for line in maps:
            span, permissions = line.split()[:2]
            if "r" not in permissions:
                continue
            start, end = (int(x, 16) for x in span.split("-"))
            try:
                memory.seek(start)
                yield memory.read(end - start)
            except (OSError, ValueError, OverflowError):
                continue  # Kernel areas such as [vvar] cannot be read.


def file_chunks(path):
    """Yield a file in overlapping chunks, so nothing is missed at a boundary."""
    with open(path, "rb") as dump:
        tail = b""
        while chunk := dump.read(CHUNK):
            yield tail + chunk
            tail = chunk[-1024:]


def main():
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    markers = {}
    for line in pathlib.Path(sys.argv[1]).read_text().splitlines():
        name, secret = line.split(" ", 1)
        if name.startswith("hex:"):
            markers[name[4:]] = [bytes.fromhex(secret)]
        else:
            markers[name] = [secret.encode(), secret.encode("utf-16-le")]
    source = process_memory(sys.argv[3]) if sys.argv[2] == "--pid" else file_chunks(sys.argv[2])
    found, size = {name: 0 for name in markers}, 0
    for block in source:
        size += len(block)
        for name, forms in markers.items():
            found[name] += sum(block.count(form) for form in forms)
    if size == 0:
        sys.exit("Nothing could be read, so this says nothing.")
    print(f"searched {size / 1e6:.0f} MB")
    for name, hits in found.items():
        print(f"{name:20} {hits} hits" if hits else f"{name:20} none")


if __name__ == "__main__":
    main()
