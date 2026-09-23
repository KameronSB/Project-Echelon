# Bundled command-browser font

`NotoSans.ttf` is the unmodified Noto Sans variable font (`NotoSans[wdth,wght].ttf`) obtained on 2026-09-18 from [Google Fonts](https://github.com/google/fonts/tree/main/ofl/notosans).

Copyright 2022 The Noto Project Authors. Redistribution is under the **SIL Open Font License 1.1**, included in [OFL-NotoSans.txt](OFL-NotoSans.txt). No installed operating-system font is used. The original font bytes are embedded into the application so launching from another working directory does not lose the face. There are no new icon assets; existing echelon symbols and labelled controls are reused.

Source: `https://raw.githubusercontent.com/google/fonts/main/ofl/notosans/NotoSans%5Bwdth,wght%5D.ttf`

SHA-256: `BFB7BB691513F12E734DC346C03A03F784912432D7E3FA8E56EFCF906FE86B3D`

The [macro unit overview](../../docs/zoom-macro-unit-overview-v1.md) reuses this
embedded font for faction badges, formation fractions, paged breakdowns and
view controls. It adds no font or icon dependency and does not change these
font bytes or their licence. Keep compact labels readable at the shared UI
scale; view-mode controls use plain text rather than an unsupported arrow glyph.
