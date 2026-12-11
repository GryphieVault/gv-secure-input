#!/usr/bin/env python3
"""Convert the existing PYD1 pinyin blob to traditional-Chinese words.

Development-time only. The shipped app loads the resulting
`assets/pydict_tc.bin` with `include_bytes!`; it never needs OpenCC or
any network access.

Input : FMC_SDRAM_QSPI_Switched/CM7/Src/pinyin_phrase_dict.c
        (`pinyin_phrase_blob`, format PYD1: 20,000 entries)
Output: GV-common/gv-secure-input/assets/pydict_tc.bin

Licenses:
  - pinyin keys/frequencies: mozillazg/phrase-pinyin-data,
    mozillazg/pinyin-data and fxsjy/jieba, all MIT (see the C header).
  - simplified -> traditional conversion: OpenCC 1.1 `s2t.json`,
    Apache-2.0 (libopencc-data package). Used at generation time only.

The conversion keeps every pinyin key and rank; only the word text is
replaced. OpenCC may change a word's UTF-8 length, so offsets and
word_len are recomputed.

Usage:
  python3 tools/gen_pydict_tc.py \
      --c-file ../../../FMC_SDRAM_QSPI_Switched/CM7/Src/pinyin_phrase_dict.c \
      --out assets/pydict_tc.bin
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import hashlib
import re
import struct
import sys
from pathlib import Path


def load_opencc(config: str = "s2t.json"):
    name = ctypes.util.find_library("opencc") or "libopencc.so.1.1"
    lib = ctypes.CDLL(name)
    lib.opencc_open.restype = ctypes.c_void_p
    lib.opencc_open.argtypes = [ctypes.c_char_p]
    lib.opencc_convert_utf8.restype = ctypes.c_void_p
    lib.opencc_convert_utf8.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
    lib.opencc_convert_utf8_free.argtypes = [ctypes.c_void_p]
    lib.opencc_close.argtypes = [ctypes.c_void_p]

    handle = lib.opencc_open(config.encode())
    if not handle:
        raise RuntimeError(f"opencc_open({config!r}) failed")
    return lib, handle


def convert(lib, handle, text: str) -> str:
    raw = text.encode("utf-8")
    out = lib.opencc_convert_utf8(handle, raw, len(raw))
    if not out:
        raise RuntimeError(f"opencc_convert_utf8 failed for {text!r}")
    try:
        return ctypes.string_at(out).decode("utf-8")
    finally:
        lib.opencc_convert_utf8_free(out)


def parse_c_blob(text: str) -> bytes:
    m = re.search(r"pinyin_phrase_blob\s*\[\s*(\d+)\s*\]\s*=\s*\{(.*?)\};", text, re.S)
    if not m:
        raise SystemExit("pinyin_phrase_blob not found in the C file")
    declared = int(m.group(1))
    data = bytes(int(x, 16) for x in re.findall(r"0x([0-9A-Fa-f]{2})", m.group(2)))
    if len(data) != declared:
        raise SystemExit(f"blob length {len(data)} != declared {declared}")
    return data


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--c-file", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--config", default="s2t.json")
    args = ap.parse_args()

    blob = parse_c_blob(args.c_file.read_text(encoding="utf-8"))
    if blob[:4] != b"PYD1":
        raise SystemExit(f"bad magic {blob[:4]!r}")
    count = struct.unpack_from("<I", blob, 4)[0]
    data_off = struct.unpack_from("<I", blob, 8)[0]
    offsets = list(struct.unpack_from(f"<{count}I", blob, 12))
    if len(offsets) != count:
        raise SystemExit("short offset table")
    if data_off < 12 + 4 * count:
        raise SystemExit("data_off overlaps the offset table")

    lib, handle = load_opencc(args.config)
    records: list[bytes] = []
    changed = 0
    max_word_len = 0
    samples: list[tuple[str, str, str]] = []
    try:
        for i, off in enumerate(offsets):
            if off >= len(blob) - 4:
                raise SystemExit(f"record {i} offset {off} outside blob")
            key_len = blob[off]
            word_len = blob[off + 1]
            rank = struct.unpack_from("<H", blob, off + 2)[0]
            key = blob[off + 4 : off + 4 + key_len]
            word = blob[off + 4 + key_len : off + 4 + key_len + word_len]
            key_s = key.decode("ascii")
            word_s = word.decode("utf-8")
            word_tc = convert(lib, handle, word_s)
            if word_tc != word_s:
                changed += 1
            wb = word_tc.encode("utf-8")
            if len(wb) > 255:
                raise SystemExit(f"converted word too long: {word_s!r} -> {word_tc!r}")
            max_word_len = max(max_word_len, len(wb))
            records.append(bytes([len(key), len(wb)]) + struct.pack("<H", rank) + key + wb)
            if key_s in ("mima", "beifen", "dianhua", "zhongwen") and len(samples) < 8:
                samples.append((key_s, word_s, word_tc))
            if i and offsets[i] < offsets[i - 1]:
                raise SystemExit(f"offsets not sorted at record {i}")
    finally:
        lib.opencc_close(handle)

    new_data_off = 12 + 4 * count
    out = bytearray(b"PYD1")
    out += struct.pack("<II", count, new_data_off)
    out += struct.pack(f"<{count}I", *[0] * count)  # filled below
    offs = []
    for rec in records:
        offs.append(len(out))
        out += rec
    struct.pack_into(f"<{count}I", out, 12, *offs)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(out)

    print(f"records: {count}  changed by s2t: {changed}  max word bytes: {max_word_len}")
    for key, before, after in samples:
        print(f"  {key}: {before} -> {after}")
    print(f"wrote {len(out)} bytes to {args.out}")
    print(f"sha256: {hashlib.sha256(out).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
