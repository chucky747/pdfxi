# TASK-143: app-wide and frontend review findings

Card: `mxzl0y6e-0-g70w69`. The review of `32de74e` (TASK-143a and TASK-143b) filed BUG-143 to
BUG-216. BUG-217 to BUG-223 were found while fixing those. Each of the 81 findings has its own
card with an independent reviewer's ACCEPT.

[verify.log](verify.log) is the full project check on `35712ae`, the last commit of this work.

| BUG | Result | Commit | Evidence |
|---|---|---|---|
| 150 | cancel startup questions on tab departure | `64d262e` | [T-0585](../T-0585/review.md) |
| 154 | Convert never replaces an existing PDF | `a3372bc` | [T-0586](../T-0586/review.md) |
| 158 | numbered exports never replace page files | `bfed034` | [T-0590](../T-0590/review.md) |
| 180 | Remove protection keeps earlier copies | `b7dc374` | [T-0591](../T-0591/review.md) |
| 179 | Combine never replaces an input or existing PDF | `9736d35` | [T-0587](../T-0587/review.md) |
| 205 | Print sends only selected pages, copies once | `4b111f1` | [T-0588](../T-0588/review.md) |
| 155 | Redact and Sanitize verify the new copy | `da0ba8d` | [T-0589](../T-0589/review.md) |
| 202 | Sharing never erases another reviewer's comments | `5edb030` | [T-0594](../T-0594/review.md) |
| 160 | A signed return closes only its own request | `bacfd4a` | [T-0593](../T-0593/review.md) |
| 175 | Extract and Split never replace page files | `d224753` | [T-0592](../T-0592/review.md) |
| 217 | Protect never replaces a file open in any tab | `246b80c` | [T-0599](../T-0599/review.md) |
| 162 | Search snippets always keep the match | `127ae02` | [T-0598](../T-0598/review.md) |
| 166 | OCR words land on the scan on cropped and turned pages | `f224f15` | [T-0597](../T-0597/review.md) |
| 218 | find-files honours whole words | `959f6e6` | [T-0602](../T-0602/review.md) |
| 215 216 | Viewer tests remove the files they generate | `5c62bde` | [T-0601](../T-0601/review.md) |
| 187 188 | Side drawers draw once and stay inert behind a question | `65d5399` | [T-0595](../T-0595/review.md) |
| 207 144 210 | Shared review imports merge, run off the UI thread and show failures | `43183b6` | [T-0600](../T-0600/review.md) |
| 186 163 164 165 185 199 212 214 | Feature rows, guides and commands say what really works | `7182dd9` | [T-0603](../T-0603/review.md) |
| 169 170 | Resize handles keep the opposite corner and images can be replaced | `af5f9ae` | [T-0604](../T-0604/review.md) |
| 213 | Comment printing is tested and filters document text | `d8f09c2` | [T-0607](../T-0607/review.md) |
| 157 161 173 176 204 211 | Exports, mail links, OCR limits, page selection, crash check and hidden helpers | `d00887d` | [T-0609](../T-0609/review.md) |
| 143 145 146 149 159 203 221 | File lists scroll, read folders in the background and shared review keeps your comments | `37d3ac7` | [T-0606](../T-0606/review.md) |
| 167 168 171 172 181 182 183 220 | Form fields keep whole selections, sit on the page and stay in reach | `86b2ca8` | [T-0605](../T-0605/review.md) |
| 186 199 | Add the 32 accepted feature rows left out of 7182dd9 | `c5563e7` | [T-0603](../T-0603/review.md) |
| 156 184 | A signature result stays with its page and its document | `07eaf44` | [T-0610](../T-0610/review.md) |
| 206 208 209 | Print ranges can be changed and Find shows its progress | `921914e` | [T-0608](../T-0608/review.md) |
| 191 194 195 196 197 198 | Bar menus fit their labels and the window, and their tests measure the real thing | `409ff5d` | [T-0613](../T-0613/review.md) |
| 174 177 178 200 201 | Say when the viewer's own files were not saved, and keep what was not | `6aec40a` | [T-0611](../T-0611/review.md) |
| 192 | The bar menu test covers every Zoom label | `4ac31f3` | [T-0613](../T-0613/review.md) |
| 147 148 219 222 | Check every control helper, refuse damaged fonts, and keep typed choices | `61f1055` | [T-0614](../T-0614/review.md) |
| 151 152 153 189 | The Assistant disconnects cleanly, asks only usable models, and always opens | `108ac39` | [T-0612](../T-0612/review.md) |
| 190 223 | Every tab switch fades in, and short drawers stay off the bars | `77ee925` | [T-0616](../T-0616/review.md) |
| 193 | The operation, not the wording, decides whether a message is a failure | `35712ae` | [T-0615](../T-0615/review.md) |

## Stated limits

- Tests and pictures use the viewer's own drawing code with made-up files. No new version was
  packaged or installed, and nothing was pushed.
- Finished older tasks T-0557, T-0559 to T-0562 and T-0565 still hold claims. They belong to
  other sessions and were not released. `shell/session.rs` is one of the claimed files; see the
  limits of T-0615.
- After an import, "could not be imported" for part of the comments is shown in the neutral
  colour (reviewer note on BUG-193, not blocking). Other optional notes are on the cards.
