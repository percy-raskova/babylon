#!/usr/bin/env bash
# Write a built and scanned database image to one folder for the download (ADR401): the image, named by
# its own digest, and the list of the Alpine packages in it with their versions, sources and licences.
# The local copy goes, so whoever plays the download next takes the image out of it.

set -euo pipefail

readonly BUILT="$1"
readonly OUTPUT="$2"

id="$(docker image inspect --format '{{.Id}}' "$BUILT")"
[[ "$id" =~ ^sha256:[0-9a-f]{64}$ ]] || {
  echo "save_database_image: $BUILT has no complete image digest" >&2
  exit 1
}
digest="${id#sha256:}"
name="babylon-postgres:${digest:0:16}"
mkdir -p "$OUTPUT"
docker run --rm --network none --entrypoint apk "$BUILT" list --installed |
  LC_ALL=C sort > "$OUTPUT/database-image-packages.txt"
grep --quiet '^musl-' "$OUTPUT/database-image-packages.txt"
docker image tag "$BUILT" "$name"
docker image save "$name" | gzip --no-name > "$OUTPUT/database-image.tar.gz"
docker image rm "$name" "$BUILT" > /dev/null
echo "$name"
