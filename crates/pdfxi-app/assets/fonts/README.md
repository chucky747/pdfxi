# Viewer fonts

These static TrueType faces are embedded in the PDFXI viewer binary by
`crates/pdfxi-app/src/design.rs` (`design::typography`) through relative
`include_bytes!` paths. No installed font or runtime path is used, and the mockup
files under `docs/design/mockups/assets/fonts/` are not read by the app.

| File | Family / weight | Source |
| --- | --- | --- |
| `Geist-Regular.ttf` | Geist 400 | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-Regular.ttf` |
| `Geist-Medium.ttf` | Geist 500 | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-Medium.ttf` |
| `Geist-SemiBold.ttf` | Geist 600 | `https://github.com/vercel/geist-font`, `fonts/Geist/ttf/Geist-SemiBold.ttf` |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono 400 | `https://github.com/JetBrains/JetBrainsMono`, `fonts/ttf/JetBrainsMono-Regular.ttf` |
| `JetBrainsMono-Medium.ttf` | JetBrains Mono 500 | `https://github.com/JetBrains/JetBrainsMono`, `fonts/ttf/JetBrainsMono-Medium.ttf` |

Both families are licensed under the SIL Open Font License 1.1. The upstream
licence texts are kept beside the fonts as `OFL-Geist.txt` and
`OFL-JetBrainsMono.txt`, and `NOTICE` names the bundled faces.

SHA-256 of the committed files (T-0579):

```text
85a1c6b18a6b0a06dfe9fd4f6d6a5d4979f74ec861eaef4bc7868b5492b8a117  Geist-Regular.ttf
3a3b36f0d0b981f4857f7f00eeef4a5ee123605575d362ab31ee7c19e3d11f2f  Geist-Medium.ttf
b9f52322d6d20a7ff1e7fe1310ff12ec851aebb83d24f8b4f1d4149298f489b2  Geist-SemiBold.ttf
e6fd0d7e91550b3ed2b735d4312474362c4716edc4fc0577a0f61ed782d5aed1  JetBrainsMono-Regular.ttf
d16e6dc99672734698d629705f617c79f6eb6040f5113efe3a145204dc988109  JetBrainsMono-Medium.ttf
021caa749f89fecd7c2e40a50499de29e84d2bc19251659b47d499c2fbfffc17  OFL-Geist.txt
a76abf002c49097d146e86740a3105a5d00450b1592e820a1109a8c5680cd697  OFL-JetBrainsMono.txt
```

To refresh a face, download the same upstream file, replace it, update the
hash above and rerun the `design::tests` typography tests. Keep the matching
licence text beside it.
