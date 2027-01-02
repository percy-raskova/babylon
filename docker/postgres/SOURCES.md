# What the database image holds, and where its source is

The game's download carries this image finished, so its parts travel with the game. Each part keeps
its own license.

| Part | License | Source |
| --- | --- | --- |
| `PostgreSQL 17.12` | `PostgreSQL License` | <https://ftp.postgresql.org/pub/source/v17.12/> |
| PostGIS 3.7.0 | GPL-2.0-or-later | <https://download.osgeo.org/postgis/source/> |
| h3-pg 4.5.0 and H3 4.5.0 | Apache-2.0 | <https://github.com/postgis/h3-pg>, <https://github.com/uber/h3> |
| pgvector 0.8.5 | PostgreSQL License | <https://github.com/pgvector/pgvector> |
| Alpine Linux 3.24 packages | named for each package | <https://gitlab.alpinelinux.org/alpine/aports> |

`database-image-packages.txt`, beside this file in a download, names each Alpine package, its exact
version, the source package in braces and its license. In the source repository above, the branch
`3.24-stable` holds the recipe and the address of the source for each.

The base image is `postgis/postgis`, built from <https://github.com/postgis/docker-postgis>.
Babylon's own recipe is `docker/postgres/Dockerfile` at the commit that `release.json` names.
