"""Convert the native registration probe's P6 screenshots to lossless PNG.

Uses only Python's standard library and never modifies the input screenshots.
The accepted format is exactly the bounded RGB format written by the probe.
"""
from __future__ import annotations

import argparse
from pathlib import Path
import struct
import zlib


ROOT = Path(__file__).resolve().parent.parent


def repository_path(argument: str) -> Path:
    path = (ROOT / argument).resolve()
    if not path.is_relative_to(ROOT):
        raise ValueError("capture paths must stay within the repository")
    return path


def png_chunk(kind: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + kind
        + data
        + struct.pack(">I", zlib.crc32(kind + data))
    )


def convert(source: Path, destination: Path) -> None:
    with source.open("rb") as handle:
        if handle.readline() != b"P6\n":
            raise ValueError(f"{source}: expected native RGB P6 screenshot")
        width, height = map(int, handle.readline().split())
        if not (0 < width <= 8192 and 0 < height <= 8192):
            raise ValueError(f"{source}: unsupported screenshot dimensions")
        if handle.readline() != b"255\n":
            raise ValueError(f"{source}: expected eight-bit RGB screenshot")
        pixels = handle.read(width * height * 3 + 1)
    if len(pixels) != width * height * 3:
        raise ValueError(f"{source}: screenshot payload size differs from header")
    stride = width * 3
    rows = b"".join(
        b"\0" + pixels[start:start + stride]
        for start in range(0, len(pixels), stride)
    )
    image = (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + png_chunk(b"IDAT", zlib.compress(rows))
        + png_chunk(b"IEND", b"")
    )
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(image)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "directory", nargs="?",
        default="map-generation/output/northern-italy-v3/registration",
    )
    parser.add_argument("--output-directory")
    arguments = parser.parse_args()
    source = repository_path(arguments.directory)
    target = repository_path(arguments.output_directory) if arguments.output_directory else source
    paths = sorted(source.glob("**/*.ppm"))
    if not paths:
        raise ValueError(f"{source}: no native capture PPM screenshots")
    for path in paths:
        destination = (target / path.relative_to(source)).with_suffix(".png")
        convert(path, destination)
        print(destination.relative_to(ROOT))


if __name__ == "__main__":
    main()
