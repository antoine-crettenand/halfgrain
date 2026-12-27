"""Package the runtime PNG and its sips thumbnails in a macOS ICNS container."""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


def record(code, data):
    return struct.pack(">4sI", code, len(data) + 8) + data


def sips(source, output, *options):
    subprocess.run(["sips", *options, source, "--out", output],
                   check=True, stdout=subprocess.DEVNULL)


def small_icon(source, output, size):
    # macOS decodes the 16 and 32 pt non-Retina slots as colour and mask
    # records. Let sips encode them and discard its per-file header and index.
    sips(source, output, "-z", str(size), str(size), "-s", "format", "icns")
    data = output.read_bytes()
    if data[:4] != b"icns":
        raise ValueError(f"Invalid icon for {size} pt")
    records = data[8:]
    if records.startswith(b"TOC "):
        records = records[struct.unpack_from(">I", records, 4)[0]:]
    return records


def icon(source):
    sizes = {32: [b"ic11"], 64: [b"ic12"], 128: [b"ic07"],
             256: [b"ic08", b"ic13"], 512: [b"ic09", b"ic14"], 1024: [b"ic10"]}
    chunks = []
    with tempfile.TemporaryDirectory() as folder:
        # Fit the 824 px face to 26/32 and 52/64 px at small Dock sizes.
        small = Path(folder) / "small.png"
        sips(source, small, "-c", "1014", "1014")
        for size in (16, 32):
            chunks.append(small_icon(small, Path(folder) / f"{size}.icns", size))
        for size, codes in sizes.items():
            path = source
            if size != 1024:
                path = Path(folder) / f"{size}.png"
                sips(small if size <= 64 else source, path, "-z", str(size), str(size))
            png = path.read_bytes()
            if struct.unpack_from(">II", png, 16) != (size, size):
                raise ValueError(f"Unexpected icon dimensions for {path}")
            chunks.extend(record(code, png) for code in codes)
    return record(b"icns", b"".join(chunks))


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(icon(Path("assets/Halfgrain.png")))
