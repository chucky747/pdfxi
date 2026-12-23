# BUG-162 - Search snippets keep the match

`find-files` cut the snippet at 40 bytes on each side of the first match. When a
cut fell inside a multibyte character, such as an accented letter, the whole
snippet came back empty.

The snippet is now built from the match outwards: up to 40 whole characters on
each side. Only that context is trimmed, never the match, and line breaks become
spaces.

- `snippets_keep_the_match_beside_multibyte_text` puts 2, 3 and 4 byte characters
  at and around both ends of the window and checks the exact context length.
- `snippets_are_one_line_and_trim_only_the_context` checks trimming.
- `find_files_snippets_survive_accented_text` runs the real command on the card's
  own example and on a line of accented letters before the match.

`focused.log` records the runs. This is command-line output only, so there is no
visual review. A combining accent is a separate character and can still be parted
from its letter at the far end of the context. `--whole-word` being ignored by
this command was found here and is BUG-218.
