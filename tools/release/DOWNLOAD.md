# Install and run Babylon on Linux

You lead an organization in Wayne County, Michigan, inside
a working national economy. Each turn is a four-week period. You organize
workplaces, call strikes, stand candidates and meet the police, and the
verdict comes at period 260. You can keep playing past it.

**You need:** a Debian 13 or Ubuntu 24.04 x86_64 desktop, 16 GB of memory and a
working Vulkan graphics driver. Other distributions are not qualified.

## Install

1. Download `babylon_<version>_amd64.deb` and its `.sha256` file. Check it with
   `sha256sum --check babylon_<version>_amd64.deb.sha256`.
2. Install it. `apt` also installs Docker, Python and the desktop libraries:

   ```sh
   sudo apt install ./babylon_<version>_amd64.deb
   ```

3. Give your account access to Docker, then sign out and sign in again. Anyone in
   the `docker` group can control the computer as root, so add only an account
   you trust with that. The installer does not do this for you:

   ```sh
   sudo usermod -aG docker "$USER"
   ```

4. Start **Babylon** from the applications menu, or run `babylon` in a terminal.

The game also comes as `babylon-<version>-linux-x86_64.tar.gz`, which needs no
installation. Extract it and run `./babylon` in its folder. Install what it needs
first: on Debian 13, `sudo apt install docker.io docker-cli docker-compose python3
ca-certificates libstdc++6 libgcc-s1
libpq5 libasound2t64 libudev1 libwayland-client0 libxkbcommon0 libxkbcommon-x11-0
libx11-6 libxi6 libxrandr2 libxcursor1 libgomp1 libssl3t64 libvulkan1
mesa-vulkan-drivers`.

The first launch fetches City PD's decision model (1.9 GB), which needs internet
access and can take several minutes. Then it hands Docker the game's database, which
came finished inside this download. Leave several GB of disk free. Later launches
reuse the model and the database. You need no checkout, Rust compiler,
mise, uv, pip installation, raw datasets, or separate asset download. The small
Python launcher dependency set is included; Rust owns simulation and persistence.

Choose **Continue** on the warning, then watch or skip the production card to
reach the start menu. **New Game** starts the main game: Wayne in the national
world. **Continue** reopens your last game, and stays
closed until you have one.
**Load game** lists your saved games, the one you planned in last at the top. Choose one, then **Open**
it. **New game · organize across Michigan** and **Games to watch** are smaller
worlds for study, and **A test economy** is the smallest.

A new game takes about a minute to open. An interface tour opens the first time
and can be replayed from Settings.

## Your first turns

1. Read the period's news in the panel at the lower right. Scroll it to reach
   the boards. **Everything we can do** lists the same boards first.
2. Open **Doctrine and the State** and declare the line that your organization
   follows. The line decides what your organization can do.
3. Choose one practice for the period. **Look over the plan** shows its terms, then
   **Confirm the plan** submits it. A draft submits nothing.
4. Press Enter to advance four weeks. The news says what happened.
5. Open **Where to organize** to see the county's workplaces and what a call would
   win at each. Draft a contact at one, and keep at it for some periods.
   **Agitate** raises how ready people there are to stop work.
6. Open **Where to strike** once your members work there. The first line for
   each workplace says the most that a call wins. A strike can last several
   periods, and the **Strike fund** pays the members who stop.
7. **Campaign**, **Election notice** and **Government** cover county elections.
   **Meet the State** opens when the police come.

The map and the pages show what your organization knows. Press K for the full
view of the same game: every workplace, trade and money flow in the country. The
first full view of a game takes a minute or more to load. Press K again to return.

City PD weighs which workplace to visit with a small decision model that runs on
your own computer. Nothing about your game leaves it. The model runs on the
graphics card when it can, or on the processor. **Settings** turns it off, picks
where it runs and says how it is doing. When the model is off, missing or too slow
for your computer, City PD goes through its cases in turn. A saved game keeps
every decision, so it opens the same without the model.

**Settings** controls audio, interface size, and reduced motion.
**Quit** closes the game.

The start menu plays its own theme until you enter the campaign.
**Next in-game track** in Settings selects a recording for the campaign.

| Key | Action |
| --- | --- |
| Enter / Space | During play: advance one four-week period / play or pause |
| P / M | During play: production view / map |
| H | During play: history |
| K | During play: what your organization knows / the full view of the whole economy |
| [ / ] | During play: previous / next committed period |
| Escape | During play: return to the start menu |
| N on the title home page | New Game: Wayne organizer campaign |
| N / D in Games to watch | New standard / delayed-delivery observer campaign |
| Q | Quit from the menu |

**Games to watch** separates **Regional proofs**, **Statewide Michigan**, and
**Wayne maintenance**. Statewide offers baseline, freight constraint, packaging
shortage, and both constraints. Wayne maintenance offers baseline, labor
shortage, parts shortage, and both constraints.
New campaigns read `content/scenarios/michigan/defines.toml` and the adjacent
pinned statewide source files; existing campaigns retain their saved parameters
and routes. The initial window is 1366 × 768.

## Mods

The first launch makes the folder `~/.local/share/babylon/mods` with a guide in
it. A new national game adds the rules of every `.bsl` file there. A saved game
keeps the rules that it started with.

## City PD's decision model

The first launch fetches two files into `~/.local/share/babylon/models`, checks
each against its pinned SHA-256 and shows how much has arrived. Press Ctrl+C there
to play without the model for now; the next launch goes on from where it stopped.
Every version of the game uses the same two files. Delete the folder to free the
disk.

- The model is **d1-2B** (`d1-2B-Q8_0.gguf`, 1.85 GB) by Liquid AI, from
  `huggingface.co/LiquidAI/d1-2B-GGUF`, under the LFM Open License v1.0. The use is
  free, with one limit: a company that takes in $10 million a year or more may not
  use the model commercially. The licence is in
  `notices/assets/licenses/d1-2B-LFM-Open-License-1.0.txt`.
- The program that runs it is **llama.cpp b13171** (37 MB), from
  `github.com/ggml-org/llama.cpp`, under the MIT licence.

If a publisher takes its file down or replaces it, the launch says so and fetches
an unchanged copy from the `model-copies` release of `github.com/percy-raskova/babylon`,
held to the same SHA-256.

## The database

Saves live in a PostgreSQL database that Docker runs on your computer. Its image is
part of this download: it was built, scanned for known vulnerabilities and played
before release, and your computer neither builds nor fetches one. Fixes to it come
with the next version of the game. `notices/docker/postgres/SOURCES.md` names its
parts, their licences and where their source is, and
`notices/database-image-packages.txt` lists every system package in it.

## Checks, saves and files

For a check without a window, run `babylon --smoke`. It creates a campaign,
commits one period, restarts the runtime, reopens that state without reading the
defines file, and verifies it through the native reader. This does not test your GPU.
Add `--decision-model` to fetch City PD's model first and require its answer.

Saves live in the `saves` Docker volume belonging to the isolated Compose project
`babylon-preview-<uid>-<version-with-hyphens>`. The database binds an automatically
selected **loopback-only** port. Logs and the continuation pointer live under
`babylon-preview/<version>/` in your usual XDG state/data directories. Different
versions have independent saves; reinstall the old version to revisit its
campaigns. There is no old-save migration.

Quitting allows the runtime to finish its transaction. Stop the database while
retaining saves with `babylon --stop-database`; the next launch starts it again.
WAL durability stays enabled.

## Remove the game or its saves

`sudo apt remove babylon` removes the game and its stopped database, and keeps
every save. Install the same version again to continue them.

To delete the saves for good, remove the game first, then list its volumes and
remove the ones you no longer want:

```sh
docker volume ls --filter name=babylon-preview
docker volume rm <volume-name>
```

Your mods, City PD's model, settings and logs stay in `~/.local/share/babylon`,
`~/.local/share/babylon-preview` and `~/.local/state/babylon-preview` until you
delete those folders.

The installed files are in `/usr/lib/babylon`. There `release.json` records the
version, exact source commit/link, binary hashes, and launcher dependency hashes.
In that folder, `sha256sum --check SHA256SUMS` verifies all files. Project, font,
audio-rendering and Rust dependency notices are under `notices/`; Python
dependency notices are in their bundled `.dist-info` directories. The original
theme music is included with its author's distribution permission. Road source
attribution is in `content/scenarios/michigan/NOTICE`.

The release's `release-provenance.json` links the tested downloads to the main
release commit and its GitHub qualification run. The source commit recorded
inside the downloads has the same source tree as that main release.
