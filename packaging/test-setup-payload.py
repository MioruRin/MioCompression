"""Compare our Inno Setup 7 solid LZMA2 payload to this build without running Setup.

This deliberately targets the current unencrypted x64 recipe. A different
compressor, filter, chunk size or file order requires reviewing the check.
"""
import argparse
import hashlib
import lzma
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
FILES = (
    "packforge/target/release/MioCompression.exe",
    "packforge/native/x64/7z.dll",
    "packforge/native/LICENSE-7-Zip.txt",
    "menu/target/release/MioCompressionMenu.dll",
    "packforge/res/StoreLogo.png",
    "packforge/res/Square150x150Logo.png",
    "packforge/res/Square44x44Logo.png",
    "packforge/res/miocompression.ico",
)


def restore_pe(data):
    # Inno's x86 call/jump filter runs in 64 KiB blocks. Restore the low 24
    # bits relative to the following instruction and undo the sign transform.
    image = bytearray(data)
    for start in range(0, len(data), 65536):
        end = min(start + 65536, len(data))
        cursor = start
        for match in re.finditer(rb"[\xe8\xe9]", data[start:max(start, end - 4)]):
            at = start + match.start() + 1
            if at <= cursor:
                continue
            cursor = at + 4
            if data[at + 3] not in (0, 255):
                continue
            relative = (int.from_bytes(data[at:at+3], "little") - cursor) & 0xffffff
            image[at:at+3] = relative.to_bytes(3, "little")
            if relative & 0x800000:
                image[at+3] ^= 255
    return image


def verify(setup):
    buf = setup.read_bytes()
    pos = buf.index(b"zlb\x1a") + 4
    prop = buf[pos]
    if prop > 32:
        raise ValueError("Unexpected LZMA2 dictionary size")
    dictionary = (2 + (prop & 1)) << (11 + (prop >> 1))
    decoder = lzma.LZMADecompressor(format=lzma.FORMAT_RAW,
                                    filters=[{"id": lzma.FILTER_LZMA2, "dict_size": dictionary}])
    files = [ROOT / name for name in FILES]
    total = sum(path.stat().st_size for path in files)
    payload = decoder.decompress(buf[pos+1:], max_length=total + 1)
    if not decoder.eof or len(payload) != total:
        raise ValueError("Incomplete or unexpected solid payload")
    offset = 0
    for path in files:
        expected = path.read_bytes()
        data = payload[offset:offset+len(expected)]
        offset += len(expected)
        if path.suffix.lower() in (".exe", ".dll"):
            data = restore_pe(data)
        if expected != data:
            raise ValueError(f"Payload mismatch for {path.name}")
        print("PASS", path.name, len(data), hashlib.sha256(data).hexdigest())
    print("PASS", setup.name, len(buf), hashlib.sha256(buf).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("setup", type=Path, help="Local installer from the current build")
    verify(parser.parse_args().setup)
