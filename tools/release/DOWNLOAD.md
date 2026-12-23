# Download and run the Linux preview

Download `babylon-<version>-linux-x86_64.tar.gz` and its adjacent `.sha256`
file from this release. You lead an organization in Wayne County, Michigan, inside
a working national economy. Each turn is a four-week period. You organize
workplaces, call strikes, stand candidates and meet the police, and the
verdict comes at period 260. You can keep playing past it.

**Prerequisites:** Debian 13 or Ubuntu 24.04 x86_64 desktop (glibc 2.39+), Python 3.12+,
16 GB of memory, a working Vulkan graphics driver, and local Docker Engine with the
Docker Compose plugin. Docker must be usable by your account: `docker info` and
`docker compose version` should succeed. Other distributions are not qualified.

On Debian 13, `sudo apt-get install docker.io docker-compose` gives you both;
add your account with `sudo usermod -aG docker "$USER"` and sign in again.

Install any missing desktop libraries. The names are the same on both systems:

```sh
sudo apt-get install python3 libpq5 libasound2t64 libudev1 libwayland-client0 \
  libxkbcommon0 libxkbcommon-x11-0 libx11-6 libxi6 libxrandr2 libxcursor1 \
  libvulkan1 mesa-vulkan-drivers
```

Verify the archive with `sha256sum --check <downloaded-file>.tar.gz.sha256`,
extract it, open a terminal in the extracted directory, and run:

```sh
./babylon
```

The first launch downloads and builds the pinned PostgreSQL image and can take
several minutes. It needs internet access and several GB of free disk. Later
launches reuse that image and database. You need no checkout, Rust compiler,
mise, uv, pip installation, raw datasets, or separate asset download. The small
Python launcher dependency set is included; Rust owns simulation and persistence.

Choose **Continue** on the warning, then watch or skip the production card to
reach the start menu. **New Game** starts the main game: Wayne in the national
world. **Continue** enters the campaign that the launcher prepared or reopened
when it is ready. **Load Game** lists saves with **Open** and **Compare**
controls. **Michigan · organizer control** and **Observer Campaigns** are smaller
worlds for study, and **A test economy** is the smallest.

A new game takes about a minute to open. An interface tour opens the first time
and can be replayed from Settings.

## Your first turns

1. Read the period's news in the panel at the lower right. Scroll it to reach
   the boards. **All practices** lists the same boards first.
2. Open **Doctrine and the State** and declare the line that your organization
   follows. The line decides what your organization can do.
3. Choose one practice for the period. **Review choice** shows its terms, then
   **Confirm ruling** submits it. A draft submits nothing.
4. Press Enter to advance four weeks. The news says what happened.
5. Open **Where to organize** to see the county's workplaces and what a call would
   win at each. Draft a contact at one, and keep at it for some periods.
   **Agitate** raises how ready people there are to stop work.
6. Open **Where to strike** once your members work there. The first line for
   each workplace says the most that a call wins. A strike can last several
   periods, and the **Strike fund** pays the members who stop.
7. **Campaign**, **Election notice** and **Government** cover county elections.
   **Meet the State** opens when the police come.

**Settings** controls audio, interface size, and reduced motion.
**Quit** closes the game.

The start menu plays its own theme until you enter the campaign.
**Next in-game track** in Settings selects a recording for the campaign.

| Key | Action |
| --- | --- |
| Enter / Space | During play: advance one four-week period / play or pause |
| P / M | During play: production view / map |
| H | During play: history |
| [ / ] | During play: previous / next committed period |
| Escape | During play: return to the start menu |
| N on the title home page | New Game: Wayne organizer campaign |
| N / D in Observer Campaigns | New standard / delayed-delivery observer campaign |
| Q | Quit from the menu |

**Observer Campaigns** separates **Regional proofs**, **Statewide Michigan**, and
**Wayne maintenance**. Statewide offers baseline, freight constraint, packaging
shortage, and both constraints. Wayne maintenance offers baseline, labor
shortage, parts shortage, and both constraints.
New campaigns read `content/scenarios/michigan/defines.toml` and the adjacent
pinned statewide source files; existing campaigns retain their saved parameters
and routes. The initial window is 1366 × 768.

For a check without a window, run `./babylon --smoke`. It creates a campaign,
commits one period, restarts the runtime, reopens that state without reading the
defines file, and verifies it through the native reader. This does not test your GPU.

Saves live in the `saves` Docker volume belonging to the isolated Compose project
`babylon-preview-<uid>-<version-with-hyphens>`. The database binds an automatically
selected **loopback-only** port. Logs and the continuation pointer live under
`babylon-preview/<version>/` in your usual XDG state/data directories. Different
preview versions have independent saves; keep the old archive to revisit an
older release. There is no old-save migration.

Quitting allows the runtime to finish its transaction. Stop the database while
retaining saves with `./babylon --stop-database`; the next launch starts it again.
WAL durability stays enabled. Do not remove the Docker volume to retain campaigns.

`release.json` records the version, exact source commit/link, binary hashes, and
launcher dependency hashes. `sha256sum --check SHA256SUMS` verifies all extracted
files. Project, font, audio-rendering and Rust dependency notices are under
`notices/`; Python dependency notices are in their bundled `.dist-info` directories.
The original theme music is included with its author's distribution permission.
Road source attribution is in `content/scenarios/michigan/NOTICE`.

The adjacent `release-provenance.json` links this tested archive to the main
release commit and its GitHub qualification run. The source commit recorded
inside the archive has the same source tree as that main release.
