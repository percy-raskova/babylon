# Dependencies and Updates

What Babylon fetches, how each part is held in place, and how an agent keeps it current without the
Director (ADR401). `mise run check:pins` enforces the rules below in `mise run check` and in CI.

## The rules

1. **Name the exact thing.** A lock file, a full commit SHA, an image digest, or an address with a
   SHA-256. Never `latest`, `main` or a bare tag.
1. **A digest proves a file. It does not keep it.** Before you pin something, ask whether its
   publisher can delete it. If it can, ship the finished result or keep a copy. Never give a system
   package an exact version: Alpine and Debian delete old ones.
1. **The player's computer builds nothing.** The release run builds, scans and plays the finished
   parts. The download carries them.
1. **One pin, one place.** Read a version from its file. Do not write a second copy in a script, a
   hook or a test: each copy turns the next update red.
1. **If an update can arrive, Dependabot must see the file.** What it cannot see is on the monthly
   list below.

## What is fetched

| What | Where from | Held by | Can its publisher change or delete it? | Updated by |
| --- | --- | --- | --- | --- |
| Rust libraries | crates.io, one Git commit | `rust/Cargo.lock` | No for crates.io; the Git one can go | Dependabot, Thursday; the Git one by hand |
| Python libraries | PyPI | `uv.lock` | Rarely deleted | Dependabot, Monday |
| Python, uv, Node.js | GitHub, nodejs.org | `mise.lock` | Rarely | Monthly list |
| Rust toolchain | static.rust-lang.org | `rust/rust-toolchain.toml` | No | Monthly list |
| GitHub Actions | GitHub | Commit SHA | Can be deleted | Dependabot, Tuesday |
| Commit hooks | GitHub | Release tag, or `uv.lock` | Tags can move | Dependabot, monthly |
| Database base image | Docker Hub | Digest | Can be deleted | Dependabot, monthly |
| Database add-ons | GitHub archives | SHA-256 | Archive bytes can change | Monthly list |
| Database system packages | Alpine 3.24 | Nothing: each release takes every fix | Deletes old ones | Each release run |
| Build runner's packages | Ubuntu | Nothing, by design | Deletes old ones | Each run |
| Debian 13 test image | Docker Hub | Digest | Can be deleted | Monthly list |
| Reference data | This repository's releases | SHA-256 | No, it is ours | By hand |
| **Player:** the game and its database | This repository's releases | SHA-256 | No, it is ours | Each release |
| **Player:** Docker and desktop libraries | Debian or Ubuntu | `Depends`, by name | Keeps them for the release's life | The player's `apt` |
| **Player:** City PD's model and its program | Hugging Face, GitHub | Address of one revision, SHA-256 | Yes, so the `model-copies` release here keeps both (ADR402) | Never by itself (ADR391) |

## How an update arrives

Dependabot opens a pull request, CI tests it, and `dependabot-automerge.yml` merges a green minor or
patch update that is up to date with `dev`. It refuses an update that brings a new security alert, and it
cannot bring a branch up to date. An agent does the rest.

Every night at 07:00 UTC `nightly-release-run.yml` starts the whole release run on `dev`: it builds
and scans the database, installs the package on a clean Debian 13, fetches the model, plays a new
game and removes it. A red night opens or updates a pinned `nightly-red` issue. The tested package is
the run's `native-linux-x86_64` artifact.

## Upkeep: once a week

1. Read the open `nightly-red` issues. Fix the cause. Never raise a limit, skip a test or add an
   ignore to get green. An ignored vulnerability needs its reason and an end date in the ignore file.
1. Take the open Dependabot pull requests one at a time, security first. Merging one makes the
   others out of date.
   - Red: read the failed job. If a test holds a second copy of a version, remove the copy. If the
     update breaks the code, fix the code on that branch or in a pull request that contains it.
   - Behind: `gh api -X PUT repos/percy-raskova/babylon/pulls/N/update-branch`, then wait for CI.
   - Green and up to date: merge as `AGENTS.md` says.
   - A major version: read its changelog, then treat it like any other. Close it with a reason when
     the game must wait, and add the `ignore` row that says why.
1. Ask the Director only when the choice changes the game, costs money or publishes something.

## Upkeep: once a month

Dependabot cannot see these. Do them in one pull request, or say in it why one waits.

- **`override-dependencies` in `pyproject.toml`:** each row names the day it can go. Remove it then.
- **Python, uv, Node.js:** `.mise.toml`, then `mise lock`. Python also sets `.python-version`, and its
  SQLite must match `tools/build_reference_db.py`.
- **mise itself:** `min_version` in `.mise.toml`, and `version:` beside each `jdx/mise-action`.
- **cargo-nextest, cargo-deny, cargo-llvm-cov:** the `tool:` lines in the workflows, `.mise.toml` and
  `rust/.config/nextest.toml`.
- **Rust:** `rust/rust-toolchain.toml` and `rust/Cargo.toml`. The host policy in `.codex/host` names it
  too, and has its own release rules.
- **Database add-ons:** the three archives in `docker/postgres/Dockerfile`, and
  `docker/postgres/SOURCES.md`.
- **A new database base image:** Dependabot changes the digest. The server's exact version is also in
  the Dockerfile, both compose files, `docker/postgres/SOURCES.md` and the tests that
  `git grep -E '17\.11|170011'` finds.
- **The Debian 13 test image:** `DEBIAN_IMAGE` in `main.yml` and `debian-package.yml`.

City PD's model is not on the list. The game's odds were measured with that one file, so a new one is
a change to the game. When a pin does change, `model-copies.yml` adds the new file to our copy. Never
delete that release or an old file in it: installed games ask for them.
