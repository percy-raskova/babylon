# County background text: CC BY-SA 4.0

The files in this folder are not part of the game's CC0 content. They hold text adapted
from the English Wikipedia, and they are licensed under the Creative Commons
Attribution-ShareAlike 4.0 International licence:
<https://creativecommons.org/licenses/by-sa/4.0/>.

- **Source:** each county's article on the English Wikipedia. The two `counties-*.json` files name, for
  every county, the article's title, the revision the text was read from and its address.
- **Authors:** the Wikipedia contributors to each article; the history of each article,
  at its address, lists them.
- **Changes:** only the first sentences of each article's lead are kept, and the empty
  brackets that removed pronunciations leave are dropped. In the game, each county page
  frames the text with the game's own and credits the article, its revision and this licence.
- **Share-alike:** anyone who adapts this text must license the adaptation under CC BY-SA
  4.0 or a compatible licence.

The two `counties-*.json` files are written by `tools/import_county_wikipedia.py` (Director ruling of
2026-12-14: county wiki text is adapted from Wikipedia as a separately credited set).
`articles.json` keeps which article stands for each county's FIPS code, as Wikidata's
FIPS property (P882) gave it.
