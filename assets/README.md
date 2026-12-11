# Embedded IME data

## `pydict_tc.bin`

The traditional-Chinese pinyin dictionary used by the self-written IME.
It is compiled into the binary with `include_bytes!`; the app never
downloads dictionaries or fonts.

- Format: `PYD1`, 30,873 entries (20,000 phrases + 10,873 single characters), 588,184 bytes.
  `magic "PYD1" | u32 count | u32 data_off | u32 offsets[count]`,
  records `{u8 key_len, u8 word_len, u16 rank, key[], word[]}`.
- Source: `FMC_SDRAM_QSPI_Switched/CM7/Src/pinyin_phrase_dict.c`'s
  `pinyin_phrase_blob`, already used by KeePassMCU. Its phrase words are
  simplified, so `tools/gen_pydict_tc.py` converts each word with OpenCC
  `s2t.json` at development time and rewrites the blob with traditional
  words. Keys and ranks are unchanged.
- Single characters: the phrase list has none, so `tools/add_single_chars.py`
  merges per-syllable characters from KeePassMCU's
  `lv_ime_pinyin_dict_u5.c` (best first, kept as `rank`) and drops
  simplified-only characters using OpenCC `STCharacters.txt` (Apache-2.0).
  Provenance: Unicode Unihan, jieba (MIT), OpenCC; see KeePassMCU
  `AI/LICENSE_AUDIT.md`. The script is idempotent (re-running replaces the
  single characters).
- Current output SHA-256 (phrases + single chars):
  `2d53c8a12fc9e618fdce85ee5d7f0de3676a6022066a2e26d74328fd6ecc243d`.
  Phrase-only blob it was built from: `da4e1e6593460bf668df63c935d7cde41c823f61fb6bb915b5eef54998d9f171`.

### Licenses / attribution

- Pinyin keys and frequency data:
  - `mozillazg/phrase-pinyin-data` — MIT
  - `mozillazg/pinyin-data` — MIT
  - `fxsjy/jieba` (`dict.txt`) — MIT
- Simplified-to-traditional conversion data: OpenCC 1.1 `s2t.json`
  (`libopencc-data`) — Apache-2.0. Used only by the generation script;
  no OpenCC code or data ships in this crate.
- The blob itself is a derived database of the above data. Keep the
  attribution with any distribution.

## Font (not stored here yet)

The GUI bundles `NotoSansCJKtc-Regular.otf` (16,435,884 bytes, SIL Open
Font License 1.1) from
`FMC_SDRAM_QSPI_Switched/tools/u5/data/NotoSansCJKtc-Regular.otf`.
It will be copied under `q100-pc/assets/` with its OFL text when the GUI
font loading is implemented; it is not needed by this library crate.
