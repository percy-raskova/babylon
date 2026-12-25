# Papers and code that left the tree

A finished paper leaves the tree, and Git keeps it. When a document or a code comment names a
path that is not here, read it in the commit from this page:

```bash
git show 0a079d3df:reports/vol3-e2e-regression-raw-diff.txt    # one file
git ls-tree -r --name-only 0a079d3df design/                   # what a folder held
git log --oneline --all -- <path>                              # every change to a path
```

`0a079d3df` (25 December 2026) is part of `dev`. It is the last commit that holds every path below.
A path that changed after that day has its newer text in `git log`.

| What it was | Paths | Why it left |
| --- | --- | --- |
| Texts and pictures of other people | `ai/_inbox/sources/`, `ai/_inbox/archive/theory-of-the-party-ill-will.md`, `docs/examples/` | Not Babylon's to publish |
| Second copies | `ai/probability-math.md`, `ai/_inbox/math/babylon-events-2.md`, `ai/_inbox/math/formalism.md`, eight files in `ai/brainstorms/tensor/`, `ai/_inbox/post-v1.0.0/Untitled Document`, `ai/spec-prompts/frontend-spec.md`, one plan in `project/notes/shared/plans/` | The first copies stay: `ai/THE_FORMALISM.md`, `ai/_inbox/math/historical-event-atlas.md`, `project/research/melt-tvt/` and others |
| The goal of the July program | `ai/loop-goal.md` | The Director's rulings of December replaced it |
| Drawings of the web client | `.design-sync/`, `design/ui_kits/webapp_v2/`, `docs/043_*.md`, `output/demos/` | The web client is gone. The Bevy client is the game |
| A drawing of the organizer's screen | `design/organizer-workplace/` | The screen is built |
| Settings of tools that nobody runs here | `.understand-anything/`, `docs/puppeteer-config.json`, `docs/out.svg`, `docs/adr094-gates.md` | Unused |
| Old task lists and a second change log | `.github/project/`, `docs/CHANGELOG.md` | Linear owns tasks. `CHANGELOG.md` at the root is the live one |
| Specifications of the Python engine and the web client, 001 to 108 | `specs/` | The engine and the client are gone. 42 of the specs hold answers that the Director gave: read them with `git grep -n "→ A:" 0a079d3df -- specs/`. The 17 changes of a tie stay in `docs/gameplay/waiting/ideology-and-ties/`, and D261225-clauses-old-constitution-keep-home-old says where the clauses of the old Constitution live |
| Recordings of the Python engine, and the examples its tests read | `tests/baselines/` but for Michigan's two files, `tests/fixtures/projection/`, `tests/fixtures/vol3_*.json`, `tests/fixtures/test_data/` | The engine is gone, and no test read them |
| The first music scripts | `tools/fascist_soundtrack/`, `tools/audio/music/legacy/`, `tools/generate_theme.py`, `tools/generate_fascist_theme.py` | `tools/audio/music/generate_music.py` makes the soundtrack. The music files stay |
| Raw output behind old reports | folders in `reports/` that end in `-assets`, and the JSON, CSV, text and script files of `reports/`, `reports/country-*`, `reports/economy-repair-2026-11-20/` and `reports/household-units-2026-11-20/` | The reports keep the numbers that matter |
