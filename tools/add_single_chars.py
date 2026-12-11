#!/usr/bin/env python3
"""Add single-character (traditional) entries to the PYD1 phrase dictionary.

Development-time only. `assets/pydict_tc.bin` was built from a phrase list
and contains no single characters, so typing `tai` could never offer 太 and
`le` never 了. This merges per-syllable character lists into the blob.

Inputs
  --blob   assets/pydict_tc.bin (PYD1, phrases only; rewritten in place)
  --c-file FMC_SDRAM_QSPI_Switched/CM7/Src/lv_ime_pinyin_dict_u5.c
           rows of  { "tai", "太臺檯颱台..." },  best character first
  --st     OpenCC STCharacters.txt (Apache-2.0), used to drop characters that
           exist only as simplified forms, so the IME offers traditional only

Character data provenance (Unicode Unihan, jieba MIT, OpenCC Apache-2.0) is
audited in the KeePassMCU repo's AI/LICENSE_AUDIT.md.

Ordering: records keep the blob's rule (sorted by key). Within a key, the
character's `rank` is its position in the source list, so the lookup's
"exact key, shortest key, rank" ordering shows common characters first.

Usage:
  python3 tools/add_single_chars.py --blob assets/pydict_tc.bin \
      --c-file ../../../FMC_SDRAM_QSPI_Switched/CM7/Src/lv_ime_pinyin_dict_u5.c \
      --st ../../../FMC_SDRAM_QSPI_Switched/tools/u5/data/STCharacters.txt
"""
from __future__ import annotations

import argparse, hashlib, re, struct, sys
from pathlib import Path


def read_blob(path):
    d = Path(path).read_bytes()
    if d[:4] != b"PYD1":
        sys.exit("not a PYD1 blob")
    n, _off = struct.unpack("<II", d[4:12])
    offs = struct.unpack(f"<{n}I", d[12:12 + 4 * n])
    recs = []
    for o in offs:
        kl, wl, rank = struct.unpack("<BBH", d[o:o + 4])
        recs.append((d[o + 4:o + 4 + kl].decode(), d[o + 4 + kl:o + 4 + kl + wl].decode(), rank))
    return recs


def write_blob(path, recs):
    recs = sorted(recs, key=lambda r: (r[0], r[2], r[1]))
    n = len(recs)
    data_off = 12 + 4 * n
    body, offs = bytearray(), []
    for k, w, rank in recs:
        kb, wb = k.encode(), w.encode()
        assert len(kb) < 256 and len(wb) < 256
        offs.append(data_off + len(body))
        body += struct.pack("<BBH", len(kb), len(wb), rank) + kb + wb
    Path(path).write_bytes(b"PYD1" + struct.pack("<II", n, data_off)
                           + struct.pack(f"<{n}I", *offs) + bytes(body))


def simplified_only(st_path):
    """Characters that appear as a simplified form with no self-mapping."""
    out = set()
    for line in Path(st_path).read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        src, _, dst = line.partition("\t")
        if len(src) == 1 and src not in dst.split():
            out.add(src)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--blob", required=True)
    ap.add_argument("--c-file", required=True)
    ap.add_argument("--st", required=True)
    a = ap.parse_args()

    recs = [r for r in read_blob(a.blob) if len(r[1]) > 1]  # idempotent: drop old singles
    phrase_count = len(recs)
    drop = simplified_only(a.st)
    row = re.compile(r'\{\s*"([a-z]+)"\s*,\s*"([^"]*)"\s*\}')
    added = dropped = 0
    for line in Path(a.c_file).read_text(encoding="utf-8").splitlines():
        m = row.search(line)
        if not m or not m.group(2):
            continue
        key, chars, seen, pos = m.group(1), m.group(2), set(), 0
        for c in chars:
            if c in seen:
                continue
            seen.add(c)
            if c in drop:
                dropped += 1
                continue
            recs.append((key, c, pos))
            pos += 1
            added += 1
    write_blob(a.blob, recs)
    sha = hashlib.sha256(Path(a.blob).read_bytes()).hexdigest()
    print(f"phrases {phrase_count} + single chars {added} (simplified-only dropped {dropped}) "
          f"= {len(recs)} entries; {Path(a.blob).stat().st_size} bytes; sha256 {sha}")


if __name__ == "__main__":
    main()
