# Install and run Babylon on Linux

You lead an organization in Wayne County, Michigan, inside
a working national economy. Each turn is a four-week period. You organize
workplaces, call strikes, stand candidates and meet the police, and the
verdict comes at period 260. You can keep playing past it.

**You need:** a Debian 13 or Ubuntu 24.04 x86_64 desktop, 16 GB of memory and a
working Vulkan graphics driver. Other distributions are not qualified.

## Install

The instructions below describe the new setup. As of January 1, 2027,
the separate wizard and the extra copy of the narrator model await publication.

Download `babylon_<version>_amd64.deb` and its `.sha256` from the same
Babylon release. Open a terminal in the download folder. Set `version` to
the number on your package. The commands use 0.6.0 as an example.

```sh
version=0.6.0
sha256sum --check "babylon_${version}_amd64.deb.sha256"
```

Stop if the check fails. Choose one way to install the game.

### Direct install

`apt` installs the game, Docker, Python and the desktop libraries.

```sh
sudo apt install "./babylon_${version}_amd64.deb"
```

### Optional setup wizard

When the release includes `babylon-setup-<version>.pyz`, put it and its
`.sha256` beside the matching Debian package. The wizard needs
`python3-tk`, `pkexec` and a desktop with a `Polkit` agent.
`pulseaudio-utils` adds sound. Run the wizard as your regular user.

```sh
sha256sum --check "babylon-setup-${version}.pyz.sha256" &&
  /usr/bin/python3 -I "babylon-setup-${version}.pyz"
```

Add `--preview` to the Python command to try the screens without installation
or changes to your settings. Clear **Setup sounds** before **Next** for silence.
**Install** checks the package and asks the system for permission to run `apt`.
Setup checks the installed files before it saves your choices.

### Start Babylon

Your account needs access to Docker. If you add an account to the `docker`
group, it can control the computer as root. Setup leaves group membership
alone. If you trust the account with that access, run the following command,
then sign out and sign in again.

```sh
sudo usermod -aG docker "$USER"
```

The **Babylon** menu entry runs `babylon --from-menu`. With no saved choices,
it opens Setup first. **Skip both downloads** keeps the factual reports
and turns off both models. You can also select the two models separately.
Run `babylon --setup` to change your choices later.

From a terminal, `babylon` starts without models if you have no saved choices.
It uses your choices on later launches. You can override them for one run.

| Command | What it does |
| --- | --- |
| `BABYLON_NO_MODELS=1 babylon` | Runs without either model, even if you have the files. |
| `BABYLON_OFFLINE=1 babylon` | Allows the models you selected if they are on disk. Stops model downloads. |

### Run from the archive

The game also comes as `babylon-<version>-linux-x86_64.tar.gz`, which needs no
installation. Extract it and run `./babylon` in its folder. Install what it needs
first: on Debian 13, `sudo apt install docker.io docker-cli docker-compose python3
ca-certificates libstdc++6 libgcc-s1
libpq5 libasound2t64 libudev1 libwayland-client0 libxkbcommon0 libxkbcommon-x11-0
libx11-6 libxi6 libxrandr2 libxcursor1 libgomp1 libssl3t64 libvulkan1
mesa-vulkan-drivers`.

For the setup screen with the archive, install `python3-tk` and run
`./babylon --setup`. The archive and the package use the same choices for
your account. The first launch gives Docker the database image from the
download. Keep space free for the image and your saves.

## Start a campaign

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

## Optional local models

Setup saves your choices in `~/.config/babylon/setup.json`. All versions
use `~/.local/share/babylon/models`. Absolute values of `XDG_CONFIG_HOME`
and `XDG_DATA_HOME` replace `~/.config` and `~/.local/share`, respectively.
Setup downloads no models. The game checks each download against its SHA-256.

For **Local narration and headlines**, the game uses Liquid AI’s LFM3-1.7B
(`LFM3-1.7B-Q4_K_M.gguf`, about 1.1 GB). The download runs in the
background. The narrator needs a `Vulkan` GPU with room for the model.
Factual reports remain available if it cannot start.

The organizing board reports workplace strike calls and withdrawals.
It also reports when you call or end a rent strike. Open the receipt
to see what happened.
**Our organization in the wiki** lists the dated sources. Check the
original period for a saved headline. Narration never changes your save.

For **City PD decisions**, the game uses Liquid AI’s d1-2B
(`d1-2B-Q8_0.gguf`, about 1.9 GB). This download runs before play.
Press Ctrl+C during the download to skip it for now. The next launch
can resume it. **Settings** controls how City PD uses the model.
Clear **City PD decisions** in Setup to keep the game from opening
its model files at all.

The two models share **llama.cpp** (37 MB). Selecting either model
lets the game download this program once.

The LFM Open License v1.0 covers the two models. Read section 5 of
`notices/assets/licenses/d1-2B-LFM-Open-License-1.0.txt` for the limits on
commercial use. The MIT license for llama.cpp is in
`notices/assets/licenses/llama.cpp-MIT.txt`.

If the narrator publisher returns HTTP 404 or 410, the game tries the
`model-copies` release at `github.com/percy-raskova/babylon`.
It requires the same SHA-256. You can play while the model is unavailable.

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
The check runs without models by default. To test the City PD model,
add `--decision-model`. The model must give an answer for this check to pass.

Saves live in the `saves` Docker volume belonging to the isolated Compose project
`babylon-preview-v2-<uid>-<version-with-hyphens>`. The database binds an automatically
selected **loopback-only** port. Logs and the continuation pointer live under
`babylon-preview/v2/<version>/` in your usual XDG state and data directories.
The PostgreSQL 17.12 build starts with a fresh database even if an earlier
preview used the same game version. Setup leaves earlier saves alone.

Quitting allows the runtime to finish its transaction. Stop the database while
retaining saves with `babylon --stop-database`; the next launch starts it again.
WAL durability stays enabled.

## Remove the game or its saves

`sudo apt remove babylon` removes the game and its stopped database, and keeps
every save. Reinstall the same build to continue them.

To delete the saves for good, remove the game first, then list its volumes and
remove the ones you no longer want:

```sh
docker volume ls --filter name=babylon-preview
docker volume rm <volume-name>
```

Your setup choices stay in `~/.config/babylon/setup.json`.
Your mods, models, settings and logs stay in `~/.local/share/babylon`,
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
