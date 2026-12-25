+++
date = "2026-12-14"
topics = ["wiki", "performance"]
how = "typed"
said = ["pull everything from in-memory then, since that's where the state lies for the game"]
where = "docs/superpowers/plans/2026-12-14-wiki-tooltips-and-live-pages.md; once the file is gone, read it in commit 0a079d3df"
+++
# Wiki cards read the game in memory

A card reads what the client already holds, and not the database, wherever the client holds it.
