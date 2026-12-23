# BUG-218 - find-files honours whole words

`pdfxi_text::search` took the whole-word option and never read it, so
`find-files --query cat --whole-word` also counted "category". Only `find-files`
calls this function. The `search` command uses `SearchIndex` and the viewer has its
own function with the same rule; both were right.

`search` now rejects a match with a letter, digit or underscore on either side,
through the same `is_word_char` rule as `SearchIndex`.

- `whole_words_mean_the_same_in_search_and_in_the_index` compares both on one
  text with punctuation, digits, underscores, accented letters and Japanese.
- `find_files_honors_whole_word` runs the real command on two PDFs: 3 matches
  without the option, 1 with it. Before the fix it was 3 both times.

`focused.log` records the runs. Command-line output only, so there is no visual
review.
