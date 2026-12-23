"""Package the runtime PNG and its sips thumbnails in a macOS ICNS container."""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


def record(code, data):
    return struct.pack(">4sI", code, len(data) + 8) + data


def icon(source):
    sizes = {16: b"icp4", 32: b"icp5", 64: b"icp6", 128: b"ic07",
             256: b"ic08", 512: b"ic09", 1024: b"ic10"}
    retina = {32: b"ic11", 64: b"ic12", 256: b"ic13", 512: b"ic14"}
    chunks = []
    with tempfile.TemporaryDirectory() as folder:
        for size, code in sizes.items():
            path = source
            if size != 1024:
                path = Path(folder) / f"{size}.png"
                subprocess.run(["sips", "-z", str(size), str(size), source, "--out", path],
                               check=True, stdout=subprocess.DEVNULL)
            png = path.read_bytes()
            if struct.unpack_from(">II", png, 16) != (size, size):
                raise ValueError(f"Unexpected icon dimensions for {path}")
            chunks.append(record(code, png))
            if size in retina:
                chunks.append(record(retina[size], png))
    return record(b"icns", b"".join(chunks))


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(icon(Path("assets/Halfgrain.png")))
