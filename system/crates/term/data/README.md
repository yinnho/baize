# aginx-term Chinese Pinyin Dictionary (Full-Sentence Offline IME)

- `pinyin-dict.tsv.gz` (~500 KB gzip-compressed, embedded via `include_bytes!` in `../src/pinyin.rs`):
  55,000+ GB2312-renderable Mandarin characters and multi-character phrases with quantized
  log-frequency weights (`<space-separated pinyin>\t<word>\t<weight>`), enabling `<1ms`
  offline full-sentence Viterbi decoding, initials (`简拼`), and progressive phrase selection
  with zero external runtime files and zero C++ dependencies.
- `pinyin.tsv` (14 KB): legacy single-syllable baseline table preserved as provenance input.

Typing convention: `ü` is typed `v` (`nv` 女, `lv` 绿, `nve` 虐); after `j/q/x/y`, `ü` is `u`.

## Provenance (100% Permissive Apache-2.0 + MIT)

Generated deterministically by `system/scripts/gen-pinyin-dict.py`:

1. **AOSP Google Pinyin (`rawdict_utf16_65105_freq.txt`)** — Apache License 2.0
   (mirrored in Qt Virtual Keyboard `3rdparty/pinyin/data`): 65,105 characters & phrases with
   statistical corpus frequencies, filtered to simplified GB2312 entries.
2. **`mozillazg/pinyin-data` + Jun Da frequency list (`pinyin.tsv`)** — MIT License:
   single-character reading floor across all 413 Mandarin syllables.
3. **Curated modern 2020s / AI / `baize` supplement** — MIT License (authored in-repo inside
   `gen-pinyin-dict.py`): fills contemporary daily & developer terms (`白泽`, `微信`, `大模型`,
   `智能体`, `数独`, `微应用`, `输入法`, etc.).

Coverage constraint: strictly GB2312 level 1+2 hanzi so `agterm-cjk.otf` renders 100% of
candidates cleanly with zero missing-glyph tofu boxes.

Regenerate: `python3 system/scripts/gen-pinyin-dict.py`
