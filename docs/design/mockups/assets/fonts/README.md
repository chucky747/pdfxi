# Mockup fonts (self-hosted)

These WOFF2 files are the latin subsets served by Google Fonts for the
families used by the PDFXI redesign mockups. They are vendored here so every
mockup renders with no network access and no external stylesheet (the in-app
browser CSP blocks remote fonts).

| File | Family | Weights used | Source |
| --- | --- | --- | --- |
| `geist-latin.woff2` | Geist | 400, 500, 600 | Google Fonts CSS: `family=Geist:wght@400;500;600` |
| `jetbrains-mono-latin.woff2` | JetBrains Mono | 400, 500 | Google Fonts CSS: `family=JetBrains+Mono:wght@400;500` |

Both families are licensed under the SIL Open Font License 1.1. The license
texts are beside the fonts as `OFL-Geist.txt` and `OFL-JetBrainsMono.txt`,
taken from the official Google Fonts repository (`google/fonts`, directories
`ofl/geist` and `ofl/jetbrainsmono`).

To refresh a file: request the Google Fonts CSS for the family and weights
with a modern browser user agent, pick the `@font-face` block whose
`unicode-range` starts at `U+0000-00FF` (the latin subset), and download its
`src` URL. Keep the matching OFL text beside it. No absolute paths are needed;
the files are referenced relatively from `../tokens.css`.
