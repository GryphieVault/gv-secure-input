# gv-secure-input (library)

Offline secure-input building blocks shared by GV desktop clients.

- `ime`: self-written pinyin → traditional-Chinese candidates from the
  embedded `PYD1` blob. No OS IME, no network, no runtime dictionary.
- `keyboard`: an on-screen keyboard model whose character keys are
  reshuffled for each showing while the special keys stay at fixed
  positions.

The first consumer is `GV-Q100/GV-Q100-chat/q100-pc`; its secure composer
(egui) lives in `q100-pc/src/secure_composer.rs`. A standalone
Secure-Event-Input window remains the macOS follow-up.

The composer accepts physical ASCII and on-screen keys, uses the engine's
candidate pages, sends with Enter (committing a composition first), adds a
line with Shift+Enter, filters clipboard/OS-IME events, and strips egui's
copy/PRIMARY-selection output. The Noto CJK TC font is bundled by
`q100-pc`, not this crate.

## Build and test

```
cargo test --offline
```

`assets/pydict_tc.bin` is generated at development time by
`tools/gen_pydict_tc.py` (see `assets/README.md` for sources and
licenses). The shipped crate only reads the embedded blob.
