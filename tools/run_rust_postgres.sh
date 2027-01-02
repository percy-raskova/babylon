#!/usr/bin/env bash
# Validate the current Rust runtime in one owned, disposable PostgreSQL instance.
set -euo pipefail

REPO_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
readonly REPO_ROOT
readonly IMAGE="babylon-postgres-runtime:local"
readonly PREBUILT_IMAGE_ID="${BABYLON_POSTGRES_IMAGE_ID:-}"
export CARGO_BUILD_JOBS=8
readonly CARGO_BUILD_JOBS
# Internal handshake for the ignored Rust test. This runner forwards it only
# after it proves exact ownership of the random-canary container below.
readonly TEST_HARNESS_ACK="I_UNDERSTAND_THIS_DISPOSABLE_RUNTIME_DROPS_ITS_SCRATCH_DATABASES_AND_ROLES"
readonly LIVE_FOCUS="${BABYLON_POSTGRES_LIVE_FOCUS-runtime_smoke}"
die() {
  printf 'run_rust_postgres: %s\n' "$*" >&2
  exit 2
}

if [ "${1:-}" = --wayne-ordinary-prefix ]; then
  case "$#:${2:-}" in
    1:) unset BABYLON_WAYNE_WINDOW_DIAGNOSTIC ;;
    2:--window-diagnostic) export BABYLON_WAYNE_WINDOW_DIAGNOSTIC=1 ;;
    *) die "usage: --wayne-ordinary-prefix [--window-diagnostic]" ;;
  esac
  export BABYLON_WAYNE_PROFILE=ordinary-01 BABYLON_POSTGRES_LIVE_FOCUS=national_storage
  export BABYLON_NATIVE_MEASUREMENT_MODE=normal_play BABYLON_NATIONAL_STORAGE_PERIODS=10
  export BABYLON_NATIONAL_CAPTURE_MODE=playable-aid BABYLON_NATIONAL_STORAGE_QUALIFICATION=report-only
  export BABYLON_NATIONAL_SUCCESS_DISPOSITION=retain-ordinary BABYLON_NATIONAL_QUALIFY_TIMING=0
  BABYLON_STORAGE_REPORT_DIRECTORY="$(dirname -- "$REPO_ROOT")/qualification-27/ordinary-01/normal_play/evidence"
  export BABYLON_STORAGE_REPORT_DIRECTORY
  exec bash "$REPO_ROOT/tools/run_rust_postgres.sh"
fi
[ "${1:-}" != --window-diagnostic ] || die "window diagnostic requires --wayne-ordinary-prefix"
if [ "${BABYLON_WAYNE_WINDOW_DIAGNOSTIC+x}" = x ]; then
  if [ "$BABYLON_WAYNE_WINDOW_DIAGNOSTIC" != 1 ] ||
    [ "${BABYLON_WAYNE_PROFILE:-}" != ordinary-01 ] ||
    [ "${BABYLON_NATIVE_MEASUREMENT_MODE:-}" != normal_play ] ||
    [ "${BABYLON_NATIONAL_STORAGE_PERIODS:-}" != 10 ]; then
    die "window diagnostic requires the ordinary normal ten-period entry"
  fi
  # The internal shape still requires national_lock_entry's real flock/inode proof.
  if [ "$#" -ne 0 ] &&
    { [ "$#" -ne 2 ] || [ "${1:-}" != --national-lock-held ] || [ "${2:-}" != "$PPID" ]; }; then
    die "window diagnostic requires the ordinary normal ten-period entry"
  fi
fi
if [ "${1:-}" = --wayne-pair-next-locked ]; then
  [ "$#" = 2 ] || die "expected native workload"
  # shellcheck source=tools/postgres_national_lifecycle.sh disable=SC1091
  source "$REPO_ROOT/tools/postgres_national_lifecycle.sh"
  national_existing_game_guard
  cd "$REPO_ROOT"
  exec mise exec -- uv run --frozen python -m tools.devtools.national_native_pair next "$2"
fi
if [ "${1:-}" = --help ]; then
  printf '%s\n' 'Run an isolated PostgreSQL test with BABYLON_POSTGRES_LIVE_FOCUS.' \
    'For paired native qualification use --wayne-native-pair {smoke-01|walk-01}.' \
    'For a separately owned ordinary three-close prefix use --wayne-ordinary-prefix [--window-diagnostic].' \
    'Supply the released PostgreSQL image, host context and native expectation references.' \
    'The operator drives and restore-verifies both members in order.'
  exit 0
fi
if [ "${1:-}" = --wayne-native-pair ]; then
  [ "$#" = 2 ] || { echo "usage: --wayne-native-pair {smoke-01|walk-01}" >&2; exit 2; }
  case "$2" in smoke-01) periods=2;; walk-01) periods=10;; *) echo "unsupported native workload" >&2; exit 2;; esac
  [ "${BABYLON_NATIONAL_STORAGE_PERIODS:-$periods}" = "$periods" ] || { echo "requested native horizon differs" >&2; exit 2; }
  export BABYLON_WAYNE_PROFILE="$2" BABYLON_POSTGRES_LIVE_FOCUS=national_storage
  export BABYLON_NATIONAL_CAPTURE_MODE=playable-aid BABYLON_NATIONAL_STORAGE_PERIODS="$periods"
  export BABYLON_NATIONAL_STORAGE_QUALIFICATION=report-only BABYLON_NATIONAL_SUCCESS_DISPOSITION=retain-for-native BABYLON_NATIONAL_QUALIFY_TIMING=0
  cd "$REPO_ROOT"
  # shellcheck source=tools/postgres_national_lifecycle.sh disable=SC1091
  source "$REPO_ROOT/tools/postgres_national_lifecycle.sh"
  control="$(national_control_directory)"
  umask 077
  mkdir -p -- "$control"
  next_member() {
    flock --nonblock --close --conflict-exit-code 75 "$control/runner.lock" bash "$REPO_ROOT/tools/run_rust_postgres.sh" --wayne-pair-next-locked "$1"
  }
  next="$(next_member "$2")"
  case "$next" in normal_play|memory_capture) ;; complete) exit 0;; *) die "invalid pair disposition";; esac
  for mode in normal_play memory_capture; do
    if [ "$mode" = normal_play ] && [ "$next" = memory_capture ]; then continue; fi
    export BABYLON_NATIVE_MEASUREMENT_MODE="$mode"
    BABYLON_STORAGE_REPORT_DIRECTORY="$(mise exec -- uv run --frozen python -m tools.devtools.national_native_pair path "$2")"
    export BABYLON_STORAGE_REPORT_DIRECTORY
    bash "$REPO_ROOT/tools/run_rust_postgres.sh"
    campaign="$(cat "$BABYLON_STORAGE_REPORT_DIRECTORY/campaign")"
    bash "$REPO_ROOT/tools/run_rust_postgres.sh" --wayne-backup-retire "$campaign"
  done
  final="$(next_member "$2")"
  [ "$final" = complete ] || die "both retired native members required for final evaluation"
  exit 0
fi
if [ "${1:-}" = --wayne-backup-retire ] || [ "${1:-}" = --national-native-open ] || [ "${1:-}" = --national-native-lock-held ]; then
  # The hook does not follow external sources; this helper calls die indirectly.
  # shellcheck source=tools/postgres_national_lifecycle.sh disable=SC1091
  source "$REPO_ROOT/tools/postgres_national_lifecycle.sh"
  national_native_open "$@"
  exit "$?"
fi
if [ "$LIVE_FOCUS" != national_storage ] &&
    [ "${BABYLON_NATIONAL_SUCCESS_DISPOSITION-cleanup}" != cleanup ]; then
  printf 'run_rust_postgres: native retention requires national scope\n' >&2
  exit 2
fi
CANARY="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
readonly CANARY
readonly CONTAINER="babylon-runtime-pg-${CANARY:0:12}"
readonly RUNTIME_TEMPLATE="per281_runtime_template_${CANARY:0:12}"
VOLUME=""
OWNED=0
CONTAINER_ID=""
RUNTIME_TEMPLATE_CREATED=0

emit_runtime_logs() {
  [ "$OWNED" -eq 1 ] || return 0
  printf 'Rust runtime PostgreSQL log excerpt follows (last 200 lines):\n' >&2
  timeout --signal=TERM --kill-after=2s 10s \
    docker logs --timestamps --tail 200 "$CONTAINER_ID" >&2 || true
}

die_with_runtime_logs() {
  emit_runtime_logs
  die "$@"
}

if [ "${BABYLON_POSTGRES_IMAGE_ID+x}" = x ] &&
    [[ ! "$PREBUILT_IMAGE_ID" =~ ^sha256:[0-9a-f]{64}$ ]]; then
  die "BABYLON_POSTGRES_IMAGE_ID must be a complete sha256 image ID"
fi

case "$LIVE_FOCUS" in
  runtime_smoke | session_progress | reference_integrity | runtime | runtime_open | territory | archive | archive_publication | reader | money_journal | money_journal_shipped | reader_recovery | production_history | statewide_synthetic | statewide_qualified | organizer | city_pd | city_pd_witness | city_pd_pair | city_pd_atomic | city_pd_history | city_pd_nonwitness | county_review | adjusted_country | county_debt | class_graph | client | national_storage | organizer_allocation_atomic) ;;
  *) die "unsupported live focus: $LIVE_FOCUS" ;;
esac

# Only the three explicit allocation qualification profiles use a media bind.
if [ -n "${BABYLON_WAYNE_PROFILE:-}" ] || [ "$LIVE_FOCUS" = organizer_allocation_atomic ]; then
  # shellcheck source=tools/postgres_national_lifecycle.sh disable=SC1091
  source "$REPO_ROOT/tools/postgres_national_lifecycle.sh"
  case "$LIVE_FOCUS:${BABYLON_WAYNE_PROFILE:-}" in
    organizer_allocation_atomic:sql-01) umask 077; wayne_media reserve ;;
    national_storage:smoke-01 | national_storage:walk-01)
      case "${BABYLON_NATIVE_MEASUREMENT_MODE:-}" in normal_play|memory_capture) ;; *) die "explicit native measurement purpose required";; esac
      [ "${BABYLON_NATIONAL_CAPTURE_MODE:-}" = playable-aid ] &&
        [ "${BABYLON_NATIONAL_STORAGE_QUALIFICATION:-}" = report-only ] &&
        [ "${BABYLON_NATIONAL_SUCCESS_DISPOSITION:-}" = retain-for-native ] &&
        [ "${BABYLON_NATIONAL_QUALIFY_TIMING:-}" = 0 ] ||
        die "Wayne native profile requires its explicit playable capture and retention"
      ;;
    national_storage:ordinary-01)
      if [ "${BABYLON_NATIVE_MEASUREMENT_MODE:-}" != normal_play ] ||
        [ "${BABYLON_NATIONAL_STORAGE_PERIODS:-}" != 10 ] ||
        [ "${BABYLON_NATIONAL_CAPTURE_MODE:-}" != playable-aid ] ||
        [ "${BABYLON_NATIONAL_STORAGE_QUALIFICATION:-}" != report-only ] ||
        [ "${BABYLON_NATIONAL_SUCCESS_DISPOSITION:-}" != retain-ordinary ] ||
        [ "${BABYLON_NATIONAL_QUALIFY_TIMING:-}" != 0 ]; then
        die "ordinary prefix requires its independent normal-only capture and retention"
      fi
      ;;
    *) die "Wayne qualification profile does not match the requested workload" ;;
  esac
fi

if [ "$LIVE_FOCUS" = national_storage ]; then
  # The hook does not follow external sources.
  # shellcheck source=tools/postgres_national_lifecycle.sh disable=SC1091
  source "$REPO_ROOT/tools/postgres_national_lifecycle.sh"
  national_capture_selection
  if [ "$BABYLON_NATIONAL_CAPTURE_MODE" = playable-aid ] && [ -z "${BABYLON_WAYNE_PROFILE:-}" ]; then
    die "native qualification requires --wayne-native-pair smoke-01 or walk-01"
  fi
  national_lock_entry "$@"
  national_begin
fi

require_container_absent() {
  local context="$1"
  local inspect_status
  if timeout --signal=TERM --kill-after=2s 10s \
      docker container inspect "$CONTAINER" >/dev/null 2>&1; then
    die "task-owned container is present during $context"
  else
    inspect_status="$?"
  fi
  if [ "$inspect_status" -ne 1 ]; then
    die "task-owned container absence could not be verified during $context"
  fi
}

require_volume_absent() {
  local inspect_status
  if timeout --signal=TERM --kill-after=2s 10s \
      docker volume inspect "$VOLUME" >/dev/null 2>&1; then
    die "task-owned anonymous volume cleanup did not complete"
  else
    inspect_status="$?"
  fi
  if [ "$inspect_status" -ne 1 ]; then
    die "task-owned anonymous volume cleanup could not be verified"
  fi
}

claim_task_container() {
  local expected_container_id="$1"
  local identity
  local inspect_status=0
  identity="$(timeout --signal=TERM --kill-after=2s 10s \
    docker inspect --format '{{.Id}}|{{index .Config.Labels "babylon.disposable_runtime"}}' \
      "$CONTAINER")" || inspect_status="$?"
  [ "$inspect_status" -eq 0 ] || return 1
  local actual_container_id="${identity%%|*}"
  local actual_canary="${identity#*|}"
  [ "$actual_canary" = "$CANARY" ] || return 1
  if [ -n "$expected_container_id" ] &&
      [ "$actual_container_id" != "$expected_container_id" ]; then
    return 1
  fi
  [[ "$actual_container_id" =~ ^[0-9a-f]{64}$ ]] || return 1
  CONTAINER_ID="$actual_container_id"
  OWNED=1
}

# shellcheck disable=SC2329 # Invoked by the EXIT trap after ownership is proved.
cleanup_best_effort() {
  if [ -n "${BABYLON_WAYNE_PROFILE:-}" ]; then
    if [ "$LIVE_FOCUS" = national_storage ]; then national_failure_summary "${1:-1}" || true; fi
    printf 'Wayne qualification retained profile=%s container=%s id=%s status=%s\n'       "$BABYLON_WAYNE_PROFILE" "$CONTAINER" "$CONTAINER_ID" "${1:-1}" >&2
    return 0
  fi
  if [ "$LIVE_FOCUS" = national_storage ] && [ -e "${NATIONAL_RECORD:-/nonexistent}" ]; then
    national_failure_summary "${1:-${status:-1}}" || true
    printf 'National lifecycle status=failure-retained record=%s attempted_container=%s id=%s\n' "$NATIONAL_RECORD" "$CONTAINER" "$CONTAINER_ID" >&2
    return 0
  fi
  [ "$OWNED" -eq 1 ] || return 0
  # National failures retain the exact game and lease for diagnosis.
  [ "$LIVE_FOCUS" != national_storage ] || return 0
  timeout --signal=TERM --kill-after=5s 30s \
    docker rm --force --volumes "$CONTAINER_ID" >/dev/null 2>&1 || true
}

cleanup_checked() {
  if [ "$LIVE_FOCUS" = organizer_allocation_atomic ]; then
    [ "$status" -eq 0 ] || die "SQL witness failed; retain exact container, primary and clone"
    [ -s "$BABYLON_STORAGE_REPORT_DIRECTORY/retired-container.json" ] ||
      die "SQL witness lacks exact successful retirement evidence"
    return 0
  fi
  [ "$OWNED" -eq 1 ] || return 0
  if [ "$LIVE_FOCUS" = national_storage ]; then
    if [ "${BABYLON_WAYNE_PROFILE:-}" = ordinary-01 ]; then
      wayne_media retain-ordinary --container "$CONTAINER_ID" --exit-status "$status" ||
        die "ordinary preservation refused; inspect exact fixture, evidence and lease"
      return 0
    fi
    [ "$status" -eq 0 ] || die "national failure retains the exact game and lease for diagnosis"
    if [ "$NATIONAL_SUCCESS_DISPOSITION" = retain-for-native ]; then
      national_retain_success || die "national retention refused; exact target and lease preserved"
      return 0
    fi
    national_verify_disposable || die "national ownership/evidence refusal; exact target and lease preserved"
  fi
  timeout --signal=TERM --kill-after=5s 30s \
    docker rm --force --volumes "$CONTAINER_ID" >/dev/null
  require_container_absent "cleanup"
  if [ -n "$VOLUME" ]; then
    require_volume_absent
  fi
  OWNED=0
  if [ "$LIVE_FOCUS" = national_storage ]; then
    rm -- "$NATIONAL_RECORD"
  fi
}

wait_for_runtime() {
  local census="$REPO_ROOT/rust/crates/babylon-persistence/src/fixtures/fresh_schema_census.txt"
  local server postgis vector
  server="$(sed -n 's/^# provenance|postgres_server_version_num|//p' "$census")"
  postgis="$(sed -n 's/^# provenance|postgis_version|//p' "$census")"
  vector="$(sed -n 's/^# provenance|pgvector_version|//p' "$census")"
  [[ "$server" =~ ^17[0-9]{4}$ && "$postgis" =~ ^3[.][0-9]+[.][0-9]+$ &&
     "$vector" =~ ^[0-9]+[.][0-9]+[.][0-9]+$ ]] || die "invalid PostgreSQL census versions"
  local deadline=$((SECONDS + 90))
  local host_probe
  local remaining
  for _attempt in {1..90}; do
    remaining=$((deadline - SECONDS))
    if [ "$remaining" -le 0 ]; then
      break
    fi
    if [ "$(timeout --signal=TERM --kill-after=1s "${remaining}s" \
      docker exec "$CONTAINER" psql -qAt -U test -d template1 -c \
        "SELECT pg_catalog.current_setting('babylon.disposable_runtime', true) = '$CANARY' \
           AND pg_catalog.current_setting('server_version_num') = '$server' \
           AND (SELECT extversion = '$postgis' FROM pg_catalog.pg_extension WHERE extname = 'postgis') \
           AND (SELECT extversion = '$vector' FROM pg_catalog.pg_extension WHERE extname = 'vector')" \
        2>/dev/null || true)" = "t" ]; then
      host_probe="$(timeout --signal=TERM --kill-after=1s 1s \
        env -u PGHOSTADDR -u PGOPTIONS -u PGSERVICE -u PGSERVICEFILE \
          PGPASSWORD=test PGCONNECT_TIMEOUT=1 PGSSLMODE=disable \
        psql -X -w -qAt -F '|' -h 127.0.0.1 -p "$PORT" -U test -d postgres \
          -v ON_ERROR_STOP=1 \
          -c "SELECT 1, pg_catalog.current_setting('babylon.disposable_runtime', true)" \
          2>/dev/null || true)"
      if [ "$host_probe" = "1|$CANARY" ]; then
        return 0
      fi
    fi
    if [ "$SECONDS" -lt "$deadline" ]; then
      sleep 1
    fi
  done
  return 1
}

# Each heavy child has its own ceiling. Elapsed receipts measure the five-minute
# warm-runtime target; cold compilation has additional headroom, not a false SLA.
run_phase() {
  local label="$1" limit="$2" started="$SECONDS" status=0
  shift 2
  printf 'Rust PostgreSQL phase start: focus=%s phase=%s limit_seconds=%s\n' "$LIVE_FOCUS" "$label" "$limit"
  timeout --signal=TERM --kill-after=10s "${limit}s" "$@" || status=$?
  printf 'Rust PostgreSQL phase complete: focus=%s phase=%s elapsed_seconds=%s status=%s\n' \
    "$LIVE_FOCUS" "$label" "$((SECONDS - started))" "$status"
  return "$status"
}

production_history_tests() {
  run_phase production_history 600 cargo test -p babylon-persistence --test observer_material_live \
    staffing_history::production_history --locked -- --nocapture --ignored --test-threads=1
}

runtime_observation() {
  timeout --signal=TERM --kill-after=2s 10s \
    env -u PGHOSTADDR -u PGOPTIONS -u PGSERVICE -u PGSERVICEFILE \
      PGPASSWORD=test PGCONNECT_TIMEOUT=2 PGSSLMODE=disable \
    psql -X -w -qAt -h 127.0.0.1 -p "$PORT" -U test -d "$1" \
      -v ON_ERROR_STOP=1 -c "SELECT \
        (SELECT (pg_catalog.count(*) = 1 AND pg_catalog.bool_and(singleton AND pg_catalog.octet_length(schema_sha256) = 32 AND pg_catalog.octet_length(raw_attributes_sha256) = 32))::pg_catalog.text FROM babylon_meta.current_schema) \
        || '|' || (SELECT pg_catalog.count(*)::pg_catalog.text FROM babylon_meta.campaign) \
        || '|' || (pg_catalog.to_regclass('public.hex_spatial_map') IS NULL)::pg_catalog.text \
        || '|' || (pg_catalog.to_regclass('babylon_state.campaign_foundation') IS NOT NULL)::pg_catalog.text"
}

readonly CLEAN_RUNTIME="true|0|true|true"

create_runtime_template() {
  local observation
  observation="$(runtime_observation babylon_test)" || return
  [ "$observation" = "$CLEAN_RUNTIME" ] || die "runtime template source was not clean and Rust-active: $observation"
  timeout --signal=TERM --kill-after=2s 10s \
    env PGPASSWORD=test PGCONNECT_TIMEOUT=2 PGSSLMODE=disable \
    psql -X -w -qAt -h 127.0.0.1 -p "$PORT" -U test -d postgres \
      -v ON_ERROR_STOP=1 -c "CREATE DATABASE \"$RUNTIME_TEMPLATE\" OWNER test TEMPLATE babylon_test" || return
  RUNTIME_TEMPLATE_CREATED=1
  observation="$(runtime_observation "$RUNTIME_TEMPLATE")" || return
  [ "$observation" = "$CLEAN_RUNTIME" ] || die "runtime template clone was not clean and Rust-active: $observation"
}

verify_runtime_template_and_clone_cleanup() {
  local observation clone_count
  observation="$(runtime_observation "$RUNTIME_TEMPLATE")" || return
  [ "$observation" = "$CLEAN_RUNTIME" ] || return 1
  clone_count="$(timeout --signal=TERM --kill-after=2s 10s \
    env PGPASSWORD=test PGCONNECT_TIMEOUT=2 PGSSLMODE=disable \
    psql -X -w -qAt -h 127.0.0.1 -p "$PORT" -U test -d postgres \
      -v ON_ERROR_STOP=1 -c "SELECT pg_catalog.count(*) FROM pg_catalog.pg_database \
          WHERE datname LIKE 'per281_runtime_%' AND datname <> '$RUNTIME_TEMPLATE'")" || return
  [ "$clone_count" = "0" ] || return 1
  printf 'Rust runtime template isolated: database=%s authority=%s clones=%s\n' "$RUNTIME_TEMPLATE" "$observation" "$clone_count"
}

drop_runtime_template() {
  timeout --signal=TERM --kill-after=2s 10s \
    env PGPASSWORD=test PGCONNECT_TIMEOUT=2 PGSSLMODE=disable \
    psql -X -w -qAt -h 127.0.0.1 -p "$PORT" -U test -d postgres \
      -v ON_ERROR_STOP=1 -c "DROP DATABASE IF EXISTS \"$RUNTIME_TEMPLATE\" WITH (FORCE)" || return
  RUNTIME_TEMPLATE_CREATED=0
}

fresh_relation_count() {
  timeout --signal=TERM --kill-after=2s 10s \
    env PGPASSWORD=test PGCONNECT_TIMEOUT=2 PGSSLMODE=disable \
    psql -X -w -qAt -h 127.0.0.1 -p "$PORT" -U test -d babylon_test \
      -v ON_ERROR_STOP=1 -c "SELECT pg_catalog.count(*) FROM pg_catalog.pg_class AS relation \
        JOIN pg_catalog.pg_namespace AS namespace ON namespace.oid = relation.relnamespace \
        WHERE namespace.nspname NOT IN ('pg_catalog', 'information_schema') \
          AND namespace.nspname NOT LIKE 'pg_toast%'"
}

# shellcheck disable=SC2329 # Invoked by the INT, TERM, and HUP traps below.
on_signal() {
  local -r status="$1"
  trap - EXIT INT TERM HUP
  if [ "$OWNED" -eq 0 ]; then
    claim_task_container "" || true
  fi
  cleanup_best_effort "$status"
  exit "$status"
}

trap 'cleanup_best_effort "$?"' EXIT
trap 'on_signal 130' INT
trap 'on_signal 143' TERM
trap 'on_signal 129' HUP

[ "${#CANARY}" -eq 32 ] || die "canary generation failed"
command -v psql >/dev/null 2>&1 || die "psql client is required for host readiness proof"
require_container_absent "startup"

printf 'Rust runtime target: image=%s container=%s volume=anonymous port=dynamic-loopback\n' \
  "$IMAGE" "$CONTAINER"
if [ -z "$PREBUILT_IMAGE_ID" ]; then
  [ -z "${BABYLON_WAYNE_PROFILE:-}" ] || die "selected media run requires an inspected cached image"
  env DOCKER_BUILDKIT=1 \
    timeout --signal=TERM --kill-after=10s 180s \
    docker build --tag "$IMAGE" "$REPO_ROOT/docker/postgres"
fi
IMAGE_ID="$(timeout --signal=TERM --kill-after=2s 10s \
  docker image inspect --format '{{.Id}}' "$IMAGE")" ||
  die "PostgreSQL image tag could not be inspected"
readonly IMAGE_ID
[[ "$IMAGE_ID" =~ ^sha256:[0-9a-f]{64}$ ]] ||
  die "PostgreSQL image tag did not resolve to a complete sha256 image ID"
if [ -n "$PREBUILT_IMAGE_ID" ] && [ "$IMAGE_ID" != "$PREBUILT_IMAGE_ID" ]; then
  die "prebuilt PostgreSQL image ID does not match the expected tag"
fi

if [ "$LIVE_FOCUS" = national_storage ]; then national_record; fi
run_status=0
if [ -n "${BABYLON_WAYNE_PROFILE:-}" ]; then
  created_container_id="$(wayne_media create)" || run_status="$?"
else
created_container_id="$(timeout --signal=TERM --kill-after=5s 30s docker run --detach \
  --log-driver local --log-opt max-size=10m --log-opt max-file=2 \
  --name "$CONTAINER" \
  --label "babylon.disposable_runtime=$CANARY" \
  --publish 127.0.0.1::5432 \
  --mount type=volume,target=/var/lib/postgresql/data \
  --mount "type=bind,source=$REPO_ROOT/docker/postgres/postgresql.ci.conf,target=/etc/postgresql/postgresql.conf,readonly" \
  --mount "type=bind,source=$REPO_ROOT/docker/postgres/initdb,target=/docker-entrypoint-initdb.d,readonly" \
  --shm-size=1g \
  --env POSTGRES_USER=test \
  --env POSTGRES_PASSWORD=test \
  --env POSTGRES_DB=babylon_test \
  "$IMAGE_ID" postgres \
  -c config_file=/etc/postgresql/postgresql.conf \
  -c "babylon.disposable_runtime=$CANARY")" || run_status="$?"
fi
if [ "$run_status" -eq 0 ]; then
  claim_task_container "$created_container_id" ||
    die_with_runtime_logs "created container identity was not proved"
else
  claim_task_container "" || true
  die_with_runtime_logs "task-owned container did not start"
fi

if [ "$LIVE_FOCUS" = national_storage ]; then national_record; fi
inspect_status=0
if [ -n "${BABYLON_WAYNE_PROFILE:-}" ]; then
  VOLUME="${BABYLON_STORAGE_REPORT_DIRECTORY%/evidence}/pgdata"
else
VOLUME="$(timeout --signal=TERM --kill-after=2s 10s \
  docker inspect --format '{{range .Mounts}}{{if eq .Destination "/var/lib/postgresql/data"}}{{.Name}}{{end}}{{end}}' "$CONTAINER")" ||
  inspect_status="$?"
[ "$inspect_status" -eq 0 ] && [ -n "$VOLUME" ] ||
  die_with_runtime_logs "anonymous data volume identity was not resolved"
fi
if [ "$LIVE_FOCUS" = national_storage ]; then national_record; fi
port_status=0
published="$(timeout --signal=TERM --kill-after=2s 10s \
  docker port "$CONTAINER" 5432/tcp)" || port_status="$?"
[ "$port_status" -eq 0 ] || die_with_runtime_logs "dynamic loopback port was not resolved"
[[ "$published" =~ ^127\.0\.0\.1:([0-9]{1,5})$ ]] ||
  die_with_runtime_logs "published PostgreSQL target was not one IPv4 loopback port"
readonly PORT="${BASH_REMATCH[1]}"
[ "$((10#$PORT))" -ge 1 ] && [ "$((10#$PORT))" -le 65535 ] ||
  die_with_runtime_logs "dynamic loopback port was outside the valid range"

wait_for_runtime || die_with_runtime_logs "pinned PostgreSQL runtime was not ready within 90 seconds"

if [ -n "${BABYLON_WAYNE_PROFILE:-}" ]; then
  wayne_media physical --container "$CONTAINER_ID" || die "selected media cluster ownership refused"
fi

runtime_metadata="$(timeout --signal=TERM --kill-after=2s 10s \
  docker exec "$CONTAINER" psql -X -qAt -U test -d template1 -c \
    "SELECT (pg_catalog.current_setting('server_version_num')::pg_catalog.int4 / 10000)::pg_catalog.text \
      || '|' || pg_catalog.current_setting('server_version')")" ||
  die_with_runtime_logs "PostgreSQL runtime version was not observed"
readonly RUNTIME_MAJOR="${runtime_metadata%%|*}"
readonly RUNTIME_VERSION="${runtime_metadata#*|}"
case "$RUNTIME_MAJOR" in
  ''|*[!0-9]*) die_with_runtime_logs "PostgreSQL runtime major version was not numeric" ;;
esac
[ "$RUNTIME_MAJOR" = "17" ] || die_with_runtime_logs "PostgreSQL runtime major did not equal pinned version 17"
[ -n "$RUNTIME_VERSION" ] || die_with_runtime_logs "PostgreSQL runtime version was empty"

printf 'Rust runtime ready: container=%s volume=%s port=%s\n' \
  "$CONTAINER" "$VOLUME" "$PORT"
printf 'Rust runtime PostgreSQL: major=%s version=%s\n' \
  "$RUNTIME_MAJOR" "$RUNTIME_VERSION"
BOOTSTRAP_DSN="postgresql://test:test@127.0.0.1:$PORT/babylon_test"
readonly BOOTSTRAP_DSN
# Explicit environment admission reaches only tests confined to this container.
export BABYLON_POSTGRES_TEST_DSN="postgresql://test:test@127.0.0.1:$PORT/postgres"
export BABYLON_POSTGRES_DISPOSABLE_ACK="$TEST_HARNESS_ACK"
export BABYLON_POSTGRES_DISPOSABLE_CANARY="$CANARY"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/rust/target}"
export PATH="$CARGO_TARGET_DIR/debug:$PATH"
# Suppress inherited libpq service/target redirection for every host probe.
unset PGHOST PGHOSTADDR PGPORT PGDATABASE PGOPTIONS PGSERVICE PGSERVICEFILE PGSYSCONFDIR
status=0
if [ "$LIVE_FOCUS" != reference_integrity ] && [ "$LIVE_FOCUS" != national_storage ]; then
  cd "$REPO_ROOT/rust"
  run_phase runtime_build 600 cargo build -p babylon-persistence --bin babylon-runtime --locked || status=$?
  if [ "$status" -eq 0 ] && [ "$LIVE_FOCUS" = runtime_smoke ]; then
    before="$(fresh_relation_count)" || status=$?
    if [ "$status" -eq 0 ]; then
      hostile_status=0
      run_phase hostile_dsn 30 env \
        BABYLON_RUNTIME_DSN="${BOOTSTRAP_DSN}?options=-c%20search_path%3Dredirected%2Cpublic" \
        babylon-runtime bootstrap || hostile_status=$?
      [ "$hostile_status" -eq 1 ] || { printf 'options-bearing DSN did not produce an ordinary refusal: status=%s\n' "$hostile_status" >&2; status=1; }
      after="$(fresh_relation_count)" || status=$?
      [ "$after" = "$before" ] || { printf 'options-bearing DSN changed the fresh database before refusal\n' >&2; status=1; }
    fi
  fi
  if [ "$status" -eq 0 ]; then
    cd "$REPO_ROOT"
    run_phase fresh_bootstrap 180 env BABYLON_RUNTIME_DSN="$BOOTSTRAP_DSN" \
      PGHOST=host.invalid PGHOSTADDR=203.0.113.1 PGPORT=1 PGDATABASE=redirected \
      PGOPTIONS='-c search_path=redirected,public' PGSERVICE=redirected \
      PGSERVICEFILE=/nonexistent/babylon-pg-service.conf PGSYSCONFDIR=/nonexistent/babylon-pg-service.d \
      mise run db:bootstrap || status=$?
  fi
  if [ "$status" -eq 0 ]; then
    observation="$(runtime_observation babylon_test)" || status=$?
    [ "$observation" = "$CLEAN_RUNTIME" ] || { printf 'fresh bootstrap authority mismatch: %s\n' "$observation" >&2; status=1; }
  fi
  if [ "$status" -eq 0 ] && [ "$LIVE_FOCUS" != runtime_smoke ] && [ "$LIVE_FOCUS" != session_progress ]; then
    create_runtime_template || status=$?
    export BABYLON_RUNTIME_TEMPLATE_DB="$RUNTIME_TEMPLATE"
  fi
fi

if [ "$status" -eq 0 ]; then
  cd "$REPO_ROOT/rust"
  case "$LIVE_FOCUS" in
    organizer_allocation_atomic)
      cd "$REPO_ROOT"
      wayne_media released-head >/dev/null || die "SQL release HEAD changed before input capture"
      national_reproducibility || die "SQL fixture source and input capture failed"
      wayne_media sql --container "$CONTAINER_ID" || status=$?
      ;;
    national_storage)
      national_create_game
      if [ "$BABYLON_NATIONAL_CAPTURE_MODE" = playable-aid ]; then
        # Compile before the measured lifecycle. One admitted native pair owns
        # play and recovery; the existing evaluator still owns qualification.
        if [ -n "${BABYLON_WAYNE_PROFILE:-}" ]; then
          wayne_media pin-binaries --container "$CONTAINER_ID" || die "prebuilt native source/executable admission refused"
        fi
        BLAS=1 cargo build -p babylon-persistence -p babylon-client \
          --bin babylon-runtime --bin babylon-client --bin babylon-material-audit --bin babylon-economic-projections \
          --locked || status=$?
        if [ "$status" -eq 0 ]; then
          cd "$REPO_ROOT"
          mise exec -- uv run --frozen python -c \
            'from tools.devtools.national_native_runner import main; raise SystemExit(main())' \
            || status=$?
        fi
      else
        # Retain the small headless storage control as separate evidence.
        BLAS=1 cargo test -p babylon-persistence --test national_storage_encoded_measurement \
          actual_encoded_national_tick_measures_postgresql_growth_and_recovery \
          --locked -- --ignored --nocapture --test-threads=1 || status=$?
      fi
      if [ "$status" -eq 0 ] && [ "${BABYLON_WAYNE_PROFILE:-}" != ordinary-01 ]; then
        cd "$REPO_ROOT"
        national_measure || status=$?
      fi
      ;;
    runtime_smoke)
      cd "$REPO_ROOT"
      run_phase michigan_rollover 600 env BABYLON_RUNTIME_DSN="$BOOTSTRAP_DSN" mise run qa:michigan-rollover-smoke || status=$?
      ;;
    session_progress)
      # Exercise the actual protocol producer and launcher through distinct
      # session processes, recovery and the native committed-state reader. A cold build of the
      # client alone passes 600 seconds; that limit stopped this shard for seven weeks.
      run_phase session_client_build 1500 cargo build -p babylon-client --bin babylon-client --locked || status=$?
      if [ "$status" -eq 0 ]; then
        cd "$REPO_ROOT"
        run_phase session_progress 600 env BABYLON_RUNTIME_DSN="$BOOTSTRAP_DSN" \
          mise run play -- --smoke --no-build --preset standard || status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase session_progress_national 1200 env BABYLON_RUNTIME_DSN="$BOOTSTRAP_DSN" \
          mise run play -- --smoke --no-build --preset national-world || status=$?
      fi
      ;;
    reference_integrity)
      run_phase reference_integrity 900 cargo test -p babylon-persistence --lib \
        current_schema::live_tests:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      if [ "$status" -eq 0 ]; then
        run_phase reference_catalog 600 cargo test -p babylon-persistence --test reference_integrity \
          --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      ;;
    runtime_open)
      run_phase material_open 600 cargo test -p babylon-persistence --lib \
        runtime::live_tests::material_open:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      ;;
    runtime)
      run_phase runtime 600 cargo test -p babylon-persistence --lib \
        runtime::live_tests::live_ --locked -- --nocapture --ignored --test-threads=1 || status=$?
      if [ "$status" -eq 0 ]; then
        # The event storage controls clone their own database from the runtime template.
        run_phase event_storage 600 cargo test -p babylon-persistence --lib \
          event_storage::store:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase territory_storage 600 cargo test -p babylon-persistence --lib \
          runtime::live_tests::territory_controls:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase material_writer_bounds 180 env BABYLON_RUNTIME_DSN="$BOOTSTRAP_DSN" \
          cargo test -p babylon-persistence --lib \
          material_runtime::runtime::writer_bounds_tests::live_bounded_writer_verifies_authority_and_timeouts_in_read_only_transaction \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase material_open 600 cargo test -p babylon-persistence --lib \
          runtime::live_tests::material_open:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      ;;
    territory)
      run_phase territory_storage 600 cargo test -p babylon-persistence --lib \
        runtime::live_tests::territory_controls:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      if [ "$status" -eq 0 ]; then
        run_phase territory_commit_recovery 600 cargo test -p babylon-persistence --lib \
          runtime::live_tests::live_material_commit_loss_reconciles_only_the_complete_persisted_candidate \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      for territory_reader in exact_rows_require_the_matching_commit_marker full_observer_requires_every_view_and_preview_refuses_all_grant_paths; do
        [ "$status" -eq 0 ] || break
        run_phase "territory_$territory_reader" 600 cargo test -p babylon-persistence --test observer_material_live \
          "tick_components::$territory_reader" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      done
      ;;
    archive_publication)
      # A focused publication repair still uses the owned current-schema
      # template and checked cleanup. The full Archive gate remains separate.
      run_phase archive_short_publication 600 cargo test -p babylon-persistence --lib \
        archive_revision::worker::live_tests::short_publication:: \
        --locked -- --nocapture --ignored --test-threads=1 || status=$?
      if [ "$status" -eq 0 ]; then
        run_phase archive_publication_conflict 600 cargo test -p babylon-persistence --lib \
          archive_revision::worker::live_tests::revisions::live_revision_refuses_later_tick_and_conflicting_stage_without_partial_publication \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      for archive_producer in place_producer_live county_producer_live; do
        [ "$status" -eq 0 ] || break
        run_phase "$archive_producer" 600 cargo test -p babylon-persistence \
          --test "$archive_producer" --locked -- --nocapture --ignored --test-threads=1 || status=$?
      done
      ;;
    archive)
      # Current material fixtures commit real ticks. Bound each independent
      # acceptance group so one slow group cannot hide an unfinished later one.
      # A slow runner needs five minutes to build the tests, so the build has a clock of its own.
      run_phase archive_test_build 600 cargo test -p babylon-persistence --lib --no-run --locked || status=$?
      if [ "$status" -eq 0 ]; then
        run_phase archive_worker 600 cargo test -p babylon-persistence --lib \
          archive_revision::worker::live_tests:: --locked -- --nocapture --ignored \
          --skip ::bounds:: --skip ::revisions:: --skip ::wakeup:: \
          --skip ::organizer_capture:: --skip ::short_publication:: --skip ::checkpoint_membership:: --test-threads=1 || status=$?
      fi
      for archive_group in organizer_capture short_publication bounds revisions wakeup; do
        [ "$status" -eq 0 ] || break
        run_phase "archive_$archive_group" 600 cargo test -p babylon-persistence --lib \
          "archive_revision::worker::live_tests::$archive_group::" \
          --locked -- --nocapture --ignored --test-threads=1 || status=$?
      done
      for checkpoint_control in \
        live_shared_membership_preserves_checkpoint_boundary_and_historical_reads \
        live_changed_admission_refuses_even_when_later_full_set_is_unchanged \
        live_frozen_membership_refuses_missing_extra_base_reference_and_delta_corruption \
        live_checkpoint_page_failure_rolls_back_new_base_without_disturbing_history; do
        [ "$status" -eq 0 ] || break
        run_phase "archive_checkpoint_$checkpoint_control" 600 cargo test -p babylon-persistence --lib \
          "archive_revision::worker::live_tests::checkpoint_membership::$checkpoint_control" \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      done
      for archive_producer in place_producer_live county_producer_live; do
        [ "$status" -eq 0 ] || break
        run_phase "$archive_producer" 600 cargo test -p babylon-persistence \
          --test "$archive_producer" --locked -- --nocapture --ignored --test-threads=1 || status=$?
      done
      ;;
    money_journal)
      run_phase money_journal 1800 cargo test -p babylon-persistence \
        --test observer_material_live money_journal:: --locked -- --nocapture --ignored --test-threads=1 \
        --skip money_journal::the_shipped_game_keeps_the_view_of_work_done_without_a_good \
        --skip money_journal::the_shipped_game_keeps_the_records_of_work_done_without_a_good || status=$?
      if [ "$status" -eq 0 ]; then
        run_phase inspection_copy 600 cargo test -p babylon-persistence \
          --test observer_material_live inspection_copy:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      if [ "$status" -eq 0 ]; then
        # The ordinary organizer submits and advances with a live financial foreign-key check.
        run_phase financial_writer_concurrency 600 cargo test -p babylon-persistence \
          --test observer_material_live organizer::organizer_durable_ruling_failure_retry_earned_history_and_contact_recovery \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      ;;
    money_journal_shipped)
      # The shipped game's own view and records, two periods of a country of ten thousand workplaces: longer than the
      # group's other six tests together, so they run in a job of their own, each under the group's limit.
      for shipped_test in the_shipped_game_keeps_the_view_of_work_done_without_a_good \
          the_shipped_game_keeps_the_records_of_work_done_without_a_good; do
        [ "$status" -eq 0 ] || break
        run_phase "money_journal_$shipped_test" 1800 cargo test -p babylon-persistence \
          --test observer_material_live "money_journal::$shipped_test" --locked -- --nocapture --ignored --exact \
          --test-threads=1 || status=$?
      done
      ;;
    reader_recovery)
      # Bounded repairs and receipt authentication use the same owned roles,
      # template and cleanup as the full reader gate. Keep its default intact.
      run_phase reader_recovery 600 cargo test -p babylon-persistence \
        --test observer_material_live --locked -- --nocapture --ignored \
        --test-threads=2 \
        cold_restart_and_history_refuse_corrupt_or_missing_earlier_period_lookup \
        cached_history_refuses_earlier_receipt_corruption_and_preserves_the_cursor \
        held_staffing_history_survives_advance_reopen_and_does_not_mutate_authority \
        persisted_delivery_twins_reconcile_and_restart_at_dispatch_transit_and_arrival \
        live_material_observer_preserves_history_and_denies_preview_blob_authority \
        graph_reads_resolve_exact_ids_at_a_period_its_statistics_have_not_seen || status=$?
      ;;
    reader)
      for reader_suite in reader_role_live observer_material_live; do
        # Reader tests share role/environment state; observer tests own independent clones.
        reader_threads=1
        reader_limit=600
        # The observer suite's tests grew with the national country: 600 seconds end it with a third left.
        [ "$reader_suite" != observer_material_live ] || { reader_threads=4; reader_limit=1500; }
        run_phase "$reader_suite" "$reader_limit" cargo test -p babylon-persistence --test "$reader_suite" \
          --locked -- --nocapture --ignored --skip statewide:: --skip statewide_qualified:: \
          --skip staffing_history::production_history --skip organizer:: --skip money_journal:: --skip inspection_copy:: \
          --skip state_opponent_history:: --skip state_opponent_nonwitness:: --skip county_review_playthroughs:: \
          --skip class_graph::the_class_game_keeps_three_periods_and_reads_wayne_from_the_last_two \
          --skip county_debt:: \
          --skip support::live_michigan_all_county_cards_keep_public_source_and_quiet_restart_freshness \
          --test-threads="$reader_threads" || status=$?
        [ "$status" -eq 0 ] || break
      done
      # The all-county Michigan cards proof gets its own deadline. Once the two repaired
      # reader tests ran to their end, the ordinary reader deadline left it unfinished.
      if [ "$status" -eq 0 ]; then
        run_phase michigan_county_cards 600 cargo test -p babylon-persistence --test observer_material_live \
          support::live_michigan_all_county_cards_keep_public_source_and_quiet_restart_freshness \
          --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      # Full-prefix history corruption/reopen proofs get their own deadline.
      # Sharing the ordinary reader deadline left the 16-period proof unfinished.
      if [ "$status" -eq 0 ]; then
        production_history_tests || status=$?
      fi
      # The full synthetic campaign gets its own deadline after ordinary readers.
      ;&
    statewide_synthetic)
      if [ "$status" -eq 0 ]; then
        run_phase statewide_synthetic 600 cargo test -p babylon-persistence --test observer_material_live \
          statewide:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      fi
      ;;
    production_history)
      production_history_tests || status=$?
      ;;
    statewide_qualified)
      # Actual-source four-preset qualification is separate from routine reader checks.
      run_phase statewide_qualified 3600 cargo test -p babylon-persistence --test observer_material_live \
        statewide_qualified:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      ;;
    organizer)
      # Five whole games one after another: 752 to 828 seconds on a quiet machine, so 900 ended it on a busy one.
      run_phase organizer 1500 cargo test -p babylon-persistence --test observer_material_live \
        organizer:: --locked -- --nocapture --ignored --test-threads=1 || status=$?
      ;;
    city_pd_pair)
      pair_test=organizer::state_opponent::national_city_pd_matched_budget_controls_commit
      if selected="$(run_phase city_pd_pair_list 900 cargo test -p babylon-persistence --test observer_material_live "$pair_test" --locked -- --ignored --exact --list)"; then
        printf '%s\n' "$selected"
        selected_tests="$(printf '%s\n' "$selected" | grep -E ': test$' || true)"
        if [ "$selected_tests" != "$pair_test: test" ]; then
          printf 'Expected City PD pair test was not selected exactly once: %s\n' "$pair_test" >&2
          status=1
        fi
      else
        status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase city_pd_pair 3600 cargo test -p babylon-persistence --test observer_material_live "$pair_test" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      ;;
    city_pd_witness)
      witness_test=organizer::state_opponent::national_city_pd_committed_contact_and_paid_visit_survive_restart
      if selected="$(run_phase city_pd_witness_list 900 cargo test -p babylon-persistence --test observer_material_live "$witness_test" --locked -- --ignored --exact --list)"; then
        printf '%s\n' "$selected"
        selected_tests="$(printf '%s\n' "$selected" | grep -E ': test$' || true)"
        if [ "$selected_tests" != "$witness_test: test" ]; then
          printf 'Expected City PD witness test was not selected exactly once: %s\n' "$witness_test" >&2
          status=1
        fi
      else
        status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase city_pd_witness 1800 cargo test -p babylon-persistence --test observer_material_live "$witness_test" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      ;;
    city_pd)
      run_phase city_pd 1800 cargo test -p babylon-persistence --test observer_material_live \
        organizer::state_opponent::national_city_pd_committed_contact_and_paid_visit_survive_restart --locked -- --nocapture --ignored --test-threads=1 || status=$?
      ;&
    city_pd_atomic)
      if [ "$status" -eq 0 ]; then
        atomic_test=runtime::live_tests::city_pd_atomic::paid_visit_marker_failure_and_ambiguous_retry_are_atomic
        if selected="$(run_phase city_pd_atomic_list 900 cargo test -p babylon-persistence --lib "$atomic_test" --locked -- --ignored --exact --list)"; then
          printf '%s\n' "$selected"
          if ! printf '%s\n' "$selected" | grep -Fxq "$atomic_test: test"; then
            printf 'Expected atomic test was not selected: %s\n' "$atomic_test" >&2
            status=1
          fi
        else
          status=$?
        fi
        if [ "$status" -eq 0 ]; then
          run_phase city_pd_atomic 900 cargo test -p babylon-persistence --lib "$atomic_test" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
        fi
      fi
      ;;
    city_pd_history)
      history_test=state_opponent_history::national_city_pd_historical_encounter_corruption_is_refused
      if selected="$(run_phase city_pd_history_list 900 cargo test -p babylon-persistence --test observer_material_live "$history_test" --locked -- --ignored --exact --list)"; then
        printf '%s\n' "$selected"
        if ! printf '%s\n' "$selected" | grep -Fxq "$history_test: test"; then
          printf 'Expected historical encounter test was not selected: %s\n' "$history_test" >&2
          status=1
        fi
      else
        status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase city_pd_history 1800 cargo test -p babylon-persistence --test observer_material_live "$history_test" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      ;;
    city_pd_nonwitness)
      nonwitness_test=state_opponent_nonwitness::national_city_pd_paid_nonwitness_restricted_archive
      if selected="$(run_phase city_pd_nonwitness_list 900 cargo test -p babylon-persistence --test observer_material_live "$nonwitness_test" --locked -- --ignored --exact --list)"; then
        printf '%s\n' "$selected"
        if ! printf '%s\n' "$selected" | grep -Fxq "$nonwitness_test: test"; then
          printf 'Expected non-witness test was not selected: %s\n' "$nonwitness_test" >&2
          status=1
        fi
      else
        status=$?
      fi
      if [ "$status" -eq 0 ]; then
        run_phase city_pd_nonwitness 900 cargo test -p babylon-persistence --test observer_material_live "$nonwitness_test" --locked -- --nocapture --ignored --exact --test-threads=1 || status=$?
      fi
      ;;
    county_review)
      # Local only: four recorded playthroughs and a replay, about 40 minutes, one national
      # runtime at a time (a national runtime peaks near 4 GB). BABYLON_COUNTY_REVIEW_TEST=
      # county_review_playthroughs_smoke runs the short driver check (about 10 minutes).
      county_test="${BABYLON_COUNTY_REVIEW_TEST-county_review_playthroughs}"
      case "$county_test" in
        county_review_playthroughs | county_review_playthroughs_smoke) ;;
        *) die "unsupported county review test: $county_test" ;;
      esac
      run_phase county_review_playthroughs 3600 cargo test -p babylon-persistence \
        --test observer_material_live "county_review_playthroughs::$county_test" \
        --locked -- --ignored --nocapture --exact --test-threads=1 || status=$?
      ;;
    adjusted_country)
      # The adjusted national country in its own cloned database: created, three periods, reopened.
      run_phase adjusted_country 3600 cargo test -p babylon-persistence \
        --test observer_material_live adjusted_country::the_adjusted_country_is_created_played_and_reopened \
        --locked -- --ignored --nocapture --exact --test-threads=1 || status=$?
      ;;
    county_debt)
      # The shipped national game with its county's debt (ADR362) in its own cloned database: created by
      # the session's national-world preset, three periods, reopened after each.
      # The reader focus skips it: it is too long.
      run_phase county_debt 3600 cargo test -p babylon-persistence \
        --test observer_material_live county_debt::the_national_game_with_county_debt_is_created_played_and_reopened \
        --locked -- --ignored --nocapture --exact --test-threads=1 || status=$?
      ;;
    class_graph)
      # One county's class hypergraph (ADR342): the refusals on the Michigan control, one period
      # of the country with [class_hypergraph] on, and three periods of the class game; the last
      # two read back through the observer, the first refused as no longer kept.
      # The reader focus skips the class game: it is too long.
      run_phase class_graph 3600 cargo test -p babylon-persistence \
        --test observer_material_live class_graph:: \
        --locked -- --ignored --nocapture --test-threads=1 || status=$?
      ;;
    client)
      # A cold build of the client alone passes 900 seconds, so the test gets its own deadline.
      run_phase client_build 1500 cargo test -p babylon-client --test dossier_cli_live --locked --no-run || status=$?
      [ "$status" -ne 0 ] || run_phase client 900 cargo test -p babylon-client --test dossier_cli_live \
        --locked -- --nocapture --ignored --test-threads=1 || status=$?
      ;;
  esac
fi

if [ "$RUNTIME_TEMPLATE_CREATED" -eq 1 ] && [ "$LIVE_FOCUS" != organizer_allocation_atomic ]; then
  template_status=0
  verify_runtime_template_and_clone_cleanup || template_status=$?
  drop_runtime_template || template_status=$?
  if [ "$status" -eq 0 ] && [ "$template_status" -ne 0 ]; then status="$template_status"; fi
fi
[ "$status" -eq 0 ] || emit_runtime_logs
cleanup_checked
trap - EXIT INT TERM HUP
if [ "$LIVE_FOCUS" = national_storage ]; then
  if [ "${BABYLON_WAYNE_PROFILE:-}" = ordinary-01 ]; then
    printf 'Ordinary prefix fixture stopped and preserved; measurement exit=%s; no qualification or backup claim\n' "$status"
    exit "$status"
  fi
  if [ "$NATIONAL_SUCCESS_DISPOSITION" = retain-for-native ]; then
    printf 'National lifecycle status=retained member pending verified backup and pair evaluation\n'
    exit "$status"
  fi
  printf 'National lifecycle status=success-cleaned; storage acceptance is recorded separately in qualification.json\n'
fi
printf 'Rust PostgreSQL cleanup verified: container=%s volume=%s elapsed_seconds=%s status=%s\n' \
  "$CONTAINER" "$VOLUME" "$SECONDS" "$status"
exit "$status"
