#!/bin/sh
# Source-only contract for repository recognition and the bounded host policy.
set -eu

unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR CARGO_BUILD_JOBS
unset CODEX_RUST_SCOPE_ACTIVE CODEX_RUST_CARGO_DISPATCHER
unset CODEX_RUST_HOST_DRY_RUN CODEX_RUST_SCCACHE_BOOTSTRAP

test_path="$(readlink -f -- "$0")"
host_dir="$(dirname -- "$(dirname -- "$test_path")")"
dispatcher="$host_dir/cargo"
temporary_root="$(mktemp -d "${TMPDIR:-/tmp}/nnsims-host-policy.XXXXXX")"
export HOST_CONTRACT_BUDGET_ROOT="$temporary_root/budget"
# Lane b's root and the host's owners file: the staged policy names these.
export HOST_CONTRACT_LANE_B_ROOT="$temporary_root/budget-b"
export HOST_CONTRACT_LANE_B_OWNERS="$temporary_root/lane-b.owners"
trap 'rm -rf -- "$temporary_root"' EXIT HUP INT TERM

fail() {
  echo "host policy contract: $*" >&2
  exit 1
}

make_repository() {
  repository_path="$1"
  repository_remote="$2"
  mkdir -p "$repository_path"
  git -C "$repository_path" init --quiet
  git -C "$repository_path" remote add origin "$repository_remote"
}

dry_run() {
  repository_path="$1"
  shift
  dry_run_status=0
  if dry_run_output="$({
    cd "$repository_path"
    CODEX_RUST_HOST_DRY_RUN=1 \
      CODEX_RUST_CACHE_ROOT="${CODEX_RUST_CACHE_ROOT:-$temporary_root/cache}" \
      CODEX_RUST_TOOLS_ROOT="${CODEX_RUST_TOOLS_ROOT:-$temporary_root/tools}" \
      "$dispatcher" "$@"
  })"; then
    fail "dispatcher inspection mode returned a false-green status"
  else
    dry_run_status="$?"
  fi
  [ "$dry_run_status" -eq 88 ] || return "$dry_run_status"
  printf '%s\n' "$dry_run_output"
}

assert_line() {
  output="$1"
  expected="$2"
  printf '%s\n' "$output" | grep -Fqx "$expected" ||
    fail "missing '$expected' in:\n$output"
}

# Every route that carries a Cargo job count: the environment, each -j and
# --jobs spelling, a config or environment alias, and Cargo config build.jobs.
# The unquoted expansion of a spelling separates an option from its value.
assert_jobs_admitted() {
  admitted_repository="$1"
  admitted_jobs="$2"
  mkdir -p "$admitted_repository/.cargo"
  admitted_output="$(CARGO_BUILD_JOBS="$admitted_jobs" dry_run "$admitted_repository" check)" ||
    fail "CARGO_BUILD_JOBS=$admitted_jobs was refused in $admitted_repository"
  assert_line "$admitted_output" "jobs=$admitted_jobs"
  for admitted_spelling in "-j" "-j " "--jobs " "--jobs="; do
    admitted_arguments="$admitted_spelling$admitted_jobs"
    # shellcheck disable=SC2086
    dry_run "$admitted_repository" test $admitted_arguments >/dev/null ||
      fail "'$admitted_arguments' was refused in $admitted_repository"
    printf '%s\n' '[alias]' "bounded = \"check $admitted_arguments\"" \
      >"$admitted_repository/.cargo/config.toml"
    dry_run "$admitted_repository" bounded >/dev/null ||
      fail "a Cargo config alias with '$admitted_arguments' was refused in $admitted_repository"
    rm -f -- "$admitted_repository/.cargo/config.toml"
    CARGO_ALIAS_BOUNDED="check $admitted_arguments" dry_run "$admitted_repository" bounded >/dev/null ||
      fail "an environment Cargo alias with '$admitted_arguments' was refused in $admitted_repository"
  done
  printf '%s\n' '[build]' "jobs = $admitted_jobs" >"$admitted_repository/.cargo/config.toml"
  dry_run "$admitted_repository" check >/dev/null ||
    fail "Cargo config build.jobs = $admitted_jobs was refused in $admitted_repository"
  rm -f -- "$admitted_repository/.cargo/config.toml"
}

# A refusal must name the repository's own limit, not merely fail.
assert_refusal_names_limit() {
  grep -Fq "the $1-job host limit" "$temporary_root/jobs-refusal" ||
    fail "$2 was not refused at the $1-job limit: $(cat "$temporary_root/jobs-refusal")"
}

assert_jobs_refused() {
  refused_repository="$1"
  refused_jobs="$2"
  refused_limit="$3"
  mkdir -p "$refused_repository/.cargo"
  if CARGO_BUILD_JOBS="$refused_jobs" dry_run "$refused_repository" check \
    >/dev/null 2>"$temporary_root/jobs-refusal"; then
    fail "CARGO_BUILD_JOBS=$refused_jobs escaped the $refused_limit-job ceiling"
  fi
  assert_refusal_names_limit "$refused_limit" "CARGO_BUILD_JOBS=$refused_jobs"
  for refused_spelling in "-j" "-j " "--jobs " "--jobs="; do
    refused_arguments="$refused_spelling$refused_jobs"
    # shellcheck disable=SC2086
    if dry_run "$refused_repository" test $refused_arguments \
      >/dev/null 2>"$temporary_root/jobs-refusal"; then
      fail "'$refused_arguments' escaped the $refused_limit-job ceiling"
    fi
    assert_refusal_names_limit "$refused_limit" "'$refused_arguments'"
    printf '%s\n' '[alias]' "over = \"check $refused_arguments\"" \
      >"$refused_repository/.cargo/config.toml"
    if dry_run "$refused_repository" over >/dev/null 2>"$temporary_root/jobs-refusal"; then
      fail "a Cargo config alias with '$refused_arguments' escaped the $refused_limit-job ceiling"
    fi
    assert_refusal_names_limit "$refused_limit" "a config alias with '$refused_arguments'"
    rm -f -- "$refused_repository/.cargo/config.toml"
    if CARGO_ALIAS_OVER="check $refused_arguments" \
      dry_run "$refused_repository" over >/dev/null 2>"$temporary_root/jobs-refusal"; then
      fail "an environment Cargo alias with '$refused_arguments' escaped the $refused_limit-job ceiling"
    fi
    assert_refusal_names_limit "$refused_limit" "an environment alias with '$refused_arguments'"
  done
  printf '%s\n' '[build]' "jobs = $refused_jobs" >"$refused_repository/.cargo/config.toml"
  if dry_run "$refused_repository" check >/dev/null 2>"$temporary_root/jobs-refusal"; then
    fail "Cargo config build.jobs = $refused_jobs escaped the $refused_limit-job ceiling"
  fi
  assert_refusal_names_limit "$refused_limit" "build.jobs = $refused_jobs"
  rm -f -- "$refused_repository/.cargo/config.toml"
}

nnsims_repository="$temporary_root/nnsims"
babylon_repository="$temporary_root/babylon"
unmanaged_repository="$temporary_root/unmanaged"
make_repository "$nnsims_repository" https://github.com/percy-raskova/nnsims.git
make_repository "$babylon_repository" git@github.com:percy-raskova/babylon.git
make_repository "$unmanaged_repository" https://example.invalid/unmanaged.git
mkdir -p "$babylon_repository/rust"
mkdir -p "$temporary_root/tools/sccache/0.17.0"
printf '%s\n' '#!/bin/sh' 'printf "%s\n" "sccache 0.16.0"' \
  >"$temporary_root/tools/sccache/0.17.0/sccache"
chmod 755 "$temporary_root/tools/sccache/0.17.0/sccache"

for recognized_remote in \
  https://github.com/percy-raskova/nnsims \
  https://github.com/percy-raskova/nnsims.git \
  git@github.com:percy-raskova/nnsims \
  git@github.com:percy-raskova/nnsims.git \
  ssh://git@github.com/percy-raskova/nnsims \
  ssh://git@github.com/percy-raskova/nnsims.git; do
  git -C "$nnsims_repository" remote set-url origin "$recognized_remote"
  recognized_output="$(dry_run "$nnsims_repository" check)"
  assert_line "$recognized_output" repository=nnsims
done
git -C "$nnsims_repository" remote set-url origin https://github.com/percy-raskova/nnsims.git

nnsims_output="$(dry_run "$nnsims_repository" test --release)"
assert_line "$nnsims_output" repository=nnsims
assert_line "$nnsims_output" slice=codex-rust-nnsims.slice
assert_line "$nnsims_output" "cache=$temporary_root/cache/sccache/nnsims/0.17.0-p2"
assert_line "$nnsims_output" "socket=$temporary_root/cache/sccache-server/nnsims-0.17.0-p2.sock"
assert_line "$nnsims_output" "wrapper=$temporary_root/tools/sccache/0.17.0/bin/sccache"
assert_line "$nnsims_output" "target=$nnsims_repository/target"
assert_line "$nnsims_output" jobs=4

babylon_output="$(dry_run "$babylon_repository" check)"
assert_line "$babylon_output" repository=babylon
assert_line "$babylon_output" slice=codex-rust-babylon.slice
assert_line "$babylon_output" "cache=$temporary_root/cache/sccache/babylon/0.17.0-p2"
assert_line "$babylon_output" "socket=$temporary_root/cache/sccache-server/babylon-0.17.0-p2.sock"
assert_line "$babylon_output" "target=$babylon_repository/rust/target"
assert_line "$babylon_output" jobs=8

[ "$(dry_run "$unmanaged_repository" metadata)" = unmanaged ] ||
  fail "an unrelated repository did not fall through"
: >"$unmanaged_repository/Cargo.toml"
[ "$(dry_run "$nnsims_repository" --manifest-path "$unmanaged_repository/Cargo.toml" check)" = unmanaged ] ||
  fail "an unrelated manifest inherited the caller's managed repository"
[ "$(dry_run "$nnsims_repository" -C "$unmanaged_repository" check)" = unmanaged ] ||
  fail "an unrelated effective directory inherited the caller's managed repository"

contaminated_directory_output="$({
  GIT_DIR="$nnsims_repository/.git" \
    GIT_WORK_TREE="$nnsims_repository" \
    dry_run "$babylon_repository" -C "$babylon_repository" check
})"
assert_line "$contaminated_directory_output" repository=babylon
contaminated_config_output="$({
  GIT_CONFIG_COUNT=1 \
    GIT_CONFIG_KEY_0=remote.origin.url \
    GIT_CONFIG_VALUE_0=https://github.com/percy-raskova/nnsims.git \
    dry_run "$babylon_repository" check
})"
assert_line "$contaminated_config_output" repository=babylon
legacy_config_output="$({
  GIT_CONFIG=/dev/null dry_run "$babylon_repository" check
})"
assert_line "$legacy_config_output" repository=babylon

outside_repository="$temporary_root/outside"
mkdir -p "$outside_repository"
: >"$nnsims_repository/Cargo.toml"
manifest_output="$(dry_run "$outside_repository" --manifest-path "$nnsims_repository/Cargo.toml" check)"
assert_line "$manifest_output" repository=nnsims
assert_line "$manifest_output" "target=$nnsims_repository/target"
directory_output="$(dry_run "$outside_repository" -C "$babylon_repository" check)"
assert_line "$directory_output" repository=babylon
assert_line "$directory_output" "target=$babylon_repository/rust/target"

managed_manifest_link="$outside_repository/nnsims-Cargo.toml"
ln -s "$nnsims_repository/Cargo.toml" "$managed_manifest_link"
linked_manifest_output="$(dry_run "$outside_repository" --manifest-path "$managed_manifest_link" check)"
assert_line "$linked_manifest_output" repository=nnsims
assert_line "$linked_manifest_output" "target=$nnsims_repository/target"
unmanaged_manifest_link="$nnsims_repository/unmanaged-Cargo.toml"
ln -s "$unmanaged_repository/Cargo.toml" "$unmanaged_manifest_link"
[ "$(dry_run "$nnsims_repository" --manifest-path "$unmanaged_manifest_link" check)" = unmanaged ] ||
  fail "a symlinked unrelated manifest inherited the caller's managed repository"

shared_target="$temporary_root/shared-target"
mkdir -p "$shared_target"
ln -s "$shared_target" "$nnsims_repository/target"
if dry_run "$nnsims_repository" check >/dev/null 2>&1; then
  fail "a symlinked NNSims target escaped the per-worktree boundary"
fi
rm -f -- "$nnsims_repository/target"
ln -s "$shared_target" "$babylon_repository/rust/target"
if dry_run "$babylon_repository" check >/dev/null 2>&1; then
  fail "a symlinked Babylon target escaped the per-worktree boundary"
fi
rm -f -- "$babylon_repository/rust/target"

mkdir -p "$nnsims_repository/.cargo"
printf '%s\n' '[alias]' 'bounded = "check -j4"' \
  >"$nnsims_repository/.cargo/config.toml"
dry_run "$nnsims_repository" bounded >/dev/null
printf '%s\n' '[alias]' 'over = "check --jobs 32"' \
  >"$nnsims_repository/.cargo/config.toml"
if dry_run "$nnsims_repository" over >/dev/null 2>&1; then
  fail "a Cargo config alias escaped the four-job ceiling"
fi
printf '%s\n' '[alias]' \
  "other = \"check --manifest-path $babylon_repository/Cargo.toml\"" \
  >"$nnsims_repository/.cargo/config.toml"
if dry_run "$nnsims_repository" other >/dev/null 2>&1; then
  fail "a Cargo config alias selected another repository manifest"
fi
rm -f -- "$nnsims_repository/.cargo/config.toml"
if CARGO_ALIAS_OVER='check --jobs 32' \
  dry_run "$nnsims_repository" over >/dev/null 2>&1; then
  fail "an environment Cargo alias escaped the four-job ceiling"
fi
if CARGO_ALIAS_OTHER="check -C $babylon_repository" \
  dry_run "$nnsims_repository" other >/dev/null 2>&1; then
  fail "an environment Cargo alias selected another repository directory"
fi

nnsims_two_jobs="$(CARGO_BUILD_JOBS=2 dry_run "$nnsims_repository" check)"
assert_line "$nnsims_two_jobs" jobs=2

if dry_run "$nnsims_repository" test -j5 >/dev/null 2>&1; then
  fail "-j5 escaped the four-job ceiling"
fi
if dry_run "$nnsims_repository" test --jobs 5 >/dev/null 2>&1; then
  fail "--jobs 5 escaped the four-job ceiling"
fi
if CARGO_BUILD_JOBS=5 dry_run "$nnsims_repository" check >/dev/null 2>&1; then
  fail "CARGO_BUILD_JOBS=5 escaped the four-job ceiling"
fi
dry_run "$nnsims_repository" test -j4 >/dev/null
assert_jobs_admitted "$nnsims_repository" 4
assert_jobs_refused "$nnsims_repository" 5 4
assert_jobs_admitted "$babylon_repository" 8
assert_jobs_refused "$babylon_repository" 9 8
if dry_run "$nnsims_repository" test --config build.jobs=5 >/dev/null 2>&1; then
  fail "caller-supplied --config escaped the managed Cargo boundary"
fi
dry_run "$nnsims_repository" test -- --config build.jobs=5 >/dev/null
if dry_run "$nnsims_repository" test --target-dir "$temporary_root/shared-target" >/dev/null 2>&1; then
  fail "caller-supplied --target-dir value escaped the per-worktree target boundary"
fi
if dry_run "$nnsims_repository" test --target-dir="$temporary_root/shared-target" >/dev/null 2>&1; then
  fail "caller-supplied --target-dir=value escaped the per-worktree target boundary"
fi
dry_run "$nnsims_repository" test -- --target-dir "$temporary_root/child-argument" >/dev/null
for prohibited_target_environment in \
  CARGO_TARGET_DIR \
  CARGO_BUILD_TARGET_DIR \
  CARGO_BUILD_BUILD_DIR; do
  if (
    export "$prohibited_target_environment=$temporary_root/shared-target"
    dry_run "$nnsims_repository" check
  ) >/dev/null 2>&1; then
    fail "$prohibited_target_environment escaped the per-worktree target boundary"
  fi
done

long_cache_root="$temporary_root/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
if CODEX_RUST_CACHE_ROOT="$long_cache_root" \
  dry_run "$nnsims_repository" check >/dev/null 2>&1; then
  fail "an overlong sccache Unix socket path was accepted"
fi

dry_run_false_green_status=0
if (
  cd "$nnsims_repository"
  CODEX_RUST_HOST_DRY_RUN=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$temporary_root/tools" \
    "$dispatcher" check >/dev/null
); then
  fail "an inherited dry-run flag made a managed Cargo gate exit zero"
else
  dry_run_false_green_status="$?"
fi
[ "$dry_run_false_green_status" -eq 88 ] ||
  fail "dispatcher inspection mode exited $dry_run_false_green_status instead of 88"

# Exercise the already-scoped path without invoking Cargo or systemd. The fake
# real-Cargo proxy observes the exact process boundary after exec.
managed_host="$temporary_root/managed-host"
managed_dispatcher="$managed_host/cargo"
managed_result="$temporary_root/managed-result"
managed_tools="$temporary_root/managed-tools"
mkdir -p "$managed_host/real" "$managed_tools/sccache/0.17.0/bin"
install -m 755 "$dispatcher" "$managed_dispatcher"
install -m 644 "$host_dir/cargo-config.py" "$managed_host/cargo-config.py"
install -m 644 "$host_dir/policy.sh" "$managed_host/policy.sh"
printf '%s\n' \
  '#!/bin/sh' \
  'case "${1:-}" in' \
  '  --version) printf "%s\n" "sccache 0.17.0" ;;' \
  '  --show-stats)' \
  '    printf "cache=%s\nsocket=%s\n" "${SCCACHE_DIR:-}" "${SCCACHE_SERVER_UDS:-}"' \
  '    ;;' \
  '  *) exit 70 ;;' \
  'esac' \
  >"$managed_tools/sccache/0.17.0/bin/sccache"
chmod 755 "$managed_tools/sccache/0.17.0/bin/sccache"
printf '%s\n' \
  '#!/bin/sh' \
  'set -eu' \
  '{' \
  '  printf "cwd=%s\n" "$PWD"' \
  '  printf "jobs=%s\n" "${CARGO_BUILD_JOBS:-unset}"' \
  '  printf "target=%s\n" "${CARGO_TARGET_DIR:-unset}"' \
  '  printf "build_dir=%s\n" "${CARGO_BUILD_BUILD_DIR:-unset}"' \
  '  printf "rustc_wrapper=%s\n" "${RUSTC_WRAPPER+set}"' \
  '  printf "workspace_wrapper=%s\n" "${RUSTC_WORKSPACE_WRAPPER+set}"' \
  '  printf "cargo_wrapper=%s\n" "${CARGO_BUILD_RUSTC_WRAPPER+set}"' \
  '  printf "cargo_workspace_wrapper=%s\n" "${CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER+set}"' \
  '  printf "managed_dispatcher=%s\n" "${CODEX_RUST_CARGO_DISPATCHER:-unset}"' \
  '  printf "cache=%s\n" "${SCCACHE_DIR:-unset}"' \
  '  printf "socket=%s\n" "${SCCACHE_SERVER_UDS:-unset}"' \
  '  printf "cache_size=%s\n" "${SCCACHE_CACHE_SIZE:-unset}"' \
  '  for observed_argument in "$@"; do printf "<%s>\n" "$observed_argument"; done' \
  '} >"$HOST_CONTRACT_RESULT"' \
  'if [ "${HOST_CONTRACT_REENTER:-0}" = 1 ]; then' \
  '  reentry_status=0' \
  '  CODEX_RUST_HOST_DRY_RUN=1 "$CODEX_RUST_CARGO_DISPATCHER" check >"$HOST_CONTRACT_REENTRY_RESULT" || reentry_status="$?"' \
  '  [ "$reentry_status" -eq 88 ] || exit "$reentry_status"' \
  'fi' \
  'if [ "${HOST_CONTRACT_SIGNAL:-}" = TERM ]; then kill -TERM "$$"; fi' \
  'exit "${HOST_CONTRACT_EXIT:-0}"' \
  >"$managed_host/real/cargo"
chmod 755 "$managed_host/real/cargo"

# A caller-exported recursion flag is not evidence of the selected repository's
# scope membership. This contract itself runs in NNSims's slice, so selecting
# Babylon proves the exact dispatcher refuses the mismatched real cgroup before
# the fixture substitutes an NNSims membership record for the positive path.
if (
  cd "$babylon_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" check
) >/dev/null 2>&1; then
  fail "a stale scope-active flag bypassed the selected repository slice"
fi
managed_cgroup="$temporary_root/managed-cgroup"
printf '0::/user.slice/codex-rust.slice/codex-rust-nnsims.slice/run-test.scope\n' \
  >"$managed_cgroup"
grep -Fqx 'cgroup_membership_file=/proc/self/cgroup' "$managed_dispatcher" ||
  fail "the dispatcher does not name the kernel cgroup membership file"
sed -i \
  "s|cgroup_membership_file=/proc/self/cgroup|cgroup_membership_file=$managed_cgroup|" \
  "$managed_dispatcher"

if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" check
) >/dev/null 2>&1; then
  fail "an inherited sccache-bootstrap flag disabled the wrapper for an ordinary command"
fi
if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" install --locked --force --version =0.17.0 \
      --root "$managed_tools/sccache/not-0.17.0" sccache
) >/dev/null 2>&1; then
  fail "a malformed sccache-bootstrap command disabled the wrapper"
fi
(
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" install --locked --force --version =0.17.0 \
      --root "$managed_tools/sccache/0.17.0" sccache
)
grep -Fqx '<build.rustc-wrapper="">' "$managed_result" ||
  fail "the exact pinned sccache bootstrap did not disable its self-wrapper"
grep -Fqx '<install>' "$managed_result" ||
  fail "the exact pinned sccache bootstrap did not reach Cargo"

budget_fixture="$managed_tools/cargo-worktree-budget/0.1.0/cargo-worktree-budget"
mkdir -p "$(dirname -- "$budget_fixture")"
cat > "$budget_fixture" <<'BUDGET'
#!/bin/sh
set -eu
[ "$1" = --root ] && [ "$2" = "$HOST_CONTRACT_BUDGET_ROOT" ] || exit 64
[ "$3" = --owner ] && [ "$4" = "$HOST_CONTRACT_BABYLON" ] || exit 64
[ "$5" = --target-dir ] && [ "$6" = "$HOST_CONTRACT_BABYLON/rust/target" ] || exit 64
[ "$7" = --mount ] && mountpoint -q "$8" || exit 64
[ "$9" = --budget-bytes ] && [ "${10}" = 68719476736 ] || exit 64
[ "${11}" = --reserve-bytes ] && [ "${12}" = 42949672960 ] || exit 64
[ "${13}" = run ] && [ "${14}" = -- ] || exit 64
shift 14
printf 'admitted\n' >> "$HOST_CONTRACT_ADMISSIONS"
export CARGO_WORKTREE_BUDGET_SESSION=fixture
export CARGO_BUILD_BUILD_DIR="$HOST_CONTRACT_BUDGET_ROOT/slot/build"
exec "$@"
BUDGET
chmod +x "$budget_fixture"
fixture_digest="$(sha256sum < "$budget_fixture" | cut -d' ' -f1)"
sed -i "s/^CODEX_RUST_BUDGET_SHA256=.*/CODEX_RUST_BUDGET_SHA256=$fixture_digest/" "$managed_host/policy.sh"
export HOST_CONTRACT_BABYLON="$babylon_repository"
export HOST_CONTRACT_ADMISSIONS="$temporary_root/admissions"
printf '0::/user.slice/codex-rust.slice/codex-rust-babylon.slice/run-test.scope\n' \
  >"$managed_cgroup"
if (
  cd "$babylon_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" +1.97.1 install --locked --force --version =0.17.0 \
      --root "$managed_tools/sccache/0.17.0" sccache
) >/dev/null 2>&1; then
  fail "Babylon accepted a bootstrap toolchain other than its pinned +1.99.1"
fi
(
  cd "$babylon_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" +1.99.1 install --locked --force --version =0.17.0 \
      --root "$managed_tools/sccache/0.17.0" sccache
)
grep -Fqx '<+1.99.1>' "$managed_result" ||
  fail "Babylon's exact pinned bootstrap selector did not reach Cargo"
grep -Fqx '<build.rustc-wrapper="">' "$managed_result" ||
  fail "Babylon's exact pinned bootstrap did not disable its self-wrapper"
run_babylon() (
  cd "$babylon_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" "$@"
)
[ "$(wc -l < "$HOST_CONTRACT_ADMISSIONS")" -eq 1 ] || fail "bootstrap missed its lease"
run_babylon metadata --locked --no-deps
run_babylon --quiet metadata --no-deps
run_babylon --color never metadata
[ "$(wc -l < "$HOST_CONTRACT_ADMISSIONS")" -eq 1 ] || fail "metadata switched the warm owner"
run_babylon test metadata
run_babylon nextest run --profile ci
[ "$(wc -l < "$HOST_CONTRACT_ADMISSIONS")" -eq 3 ] || fail "nextest escaped its lease"
assert_line "$(cat "$managed_result")" "jobs=8"
assert_line "$(cat "$managed_result")" "target=$babylon_repository/rust/target"
assert_line "$(cat "$managed_result")" "build_dir=$HOST_CONTRACT_BUDGET_ROOT/slot/build"
assert_line "$(cat "$managed_result")" "rustc_wrapper=set"
assert_line "$(cat "$managed_result")" "cache=$temporary_root/cache/sccache/babylon/0.17.0-p2"
coverage_build="$HOST_CONTRACT_BUDGET_ROOT/slot/build/llvm-cov-target"
coverage_target="$babylon_repository/rust/target/llvm-cov-target"
CARGO_WORKTREE_BUDGET_SESSION=fixture CARGO_BUILD_BUILD_DIR="$coverage_build" \
  run_babylon clean --target-dir "$coverage_target"
assert_line "$(cat "$managed_result")" "build_dir=$coverage_build"
if CARGO_WORKTREE_BUDGET_SESSION=fixture CARGO_BUILD_BUILD_DIR="$coverage_build" \
  run_babylon clean --target-dir "$temporary_root/other" >/dev/null 2>&1; then
  fail "nested coverage admitted an arbitrary target"
fi
if CARGO_BUILD_BUILD_DIR="$coverage_build" run_babylon clean --target-dir "$coverage_target" >/dev/null 2>&1; then
  fail "caller selected coverage paths outside a session"
fi
printf '0::/user.slice/codex-rust.slice/codex-rust-nnsims.slice/run-test.scope\n' \
  >"$managed_cgroup"

(
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    RUSTC_WRAPPER=stale \
    RUSTC_WORKSPACE_WRAPPER=stale \
    CARGO_BUILD_RUSTC_WRAPPER=stale \
    CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=stale \
    "$managed_dispatcher" +1.99.1 check "argument with spaces" -- -j99
)
grep -Fqx "cwd=$nnsims_repository" "$managed_result" ||
  fail "the dispatcher changed the caller's working directory"
grep -Fqx 'jobs=4' "$managed_result" ||
  fail "the dispatcher did not pin the inner Cargo job count"
grep -Fqx "target=$nnsims_repository/target" "$managed_result" ||
  fail "the dispatcher did not pin the worktree-local target directory"
grep -Fqx "build_dir=$nnsims_repository/target" "$managed_result" ||
  fail "the dispatcher did not pin Cargo's build directory to the worktree-local target"
grep -Fqx "managed_dispatcher=$managed_dispatcher" "$managed_result" ||
  fail "the dispatcher did not publish its path for nested Cargo tools"
for cleared_wrapper in \
  rustc_wrapper \
  workspace_wrapper \
  cargo_wrapper \
  cargo_workspace_wrapper; do
  grep -Fqx "$cleared_wrapper=" "$managed_result" ||
    fail "the dispatcher preserved inherited $cleared_wrapper state"
done
grep -Fqx "<build.rustc-wrapper=\"$managed_tools/sccache/0.17.0/bin/sccache\">" "$managed_result" ||
  fail "the dispatcher did not pin the compiler wrapper"
grep -Fqx '<env.SCCACHE_DIR="'"$temporary_root"'/cache/sccache/nnsims/0.17.0-p2">' "$managed_result" ||
  fail "the dispatcher did not override the NNSims cache directory"
grep -Fqx '<env.SCCACHE_SERVER_UDS="'"$temporary_root"'/cache/sccache-server/nnsims-0.17.0-p2.sock">' "$managed_result" ||
  fail "the dispatcher did not override the NNSims server socket"
grep -Fqx '<env.SCCACHE_CACHE_SIZE="10G">' "$managed_result" ||
  fail "the dispatcher did not override the cache-size ceiling"
grep -Fqx '<env.SCCACHE_CLIENT_SIDE="0">' "$managed_result" ||
  fail "the dispatcher did not keep client-side mode disabled"
first_forwarded_argument="$(grep '^<' "$managed_result" | sed -n '1p')"
[ "$first_forwarded_argument" = '<+1.99.1>' ] ||
  fail "the rustup toolchain selector was not Cargo's leading argument"
grep -Fqx 'cache=unset' "$managed_result" ||
  fail "the dispatcher preserved an inherited cache directory"
grep -Fqx 'socket=unset' "$managed_result" ||
  fail "the dispatcher preserved an inherited server socket"
grep -Fqx 'cache_size=unset' "$managed_result" ||
  fail "the dispatcher preserved an inherited cache-size setting"
grep -Fqx '<check>' "$managed_result" ||
  fail "the dispatcher lost the Cargo subcommand"
grep -Fqx '<argument with spaces>' "$managed_result" ||
  fail "the dispatcher changed an argument containing spaces"
grep -Fqx '<-j99>' "$managed_result" ||
  fail "the dispatcher interpreted a child argument after --"

managed_reentry_result="$temporary_root/managed-reentry-result"
(
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    HOST_CONTRACT_REENTER=1 \
    HOST_CONTRACT_REENTRY_RESULT="$managed_reentry_result" \
    "$managed_dispatcher" check
)
assert_line "$(sed -n '1p' "$managed_reentry_result")" repository=nnsims
grep -Fqx "target=$nnsims_repository/target" "$managed_reentry_result" ||
  fail "nested Cargo could not re-enter with the dispatcher's own target environment"

if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" --manifest-path "$unmanaged_repository/Cargo.toml" check
) >/dev/null 2>&1; then
  fail "nested managed Cargo carried its target and cache into an unmanaged manifest"
fi
if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" -C "$unmanaged_repository" check
) >/dev/null 2>&1; then
  fail "nested managed Cargo carried its target and cache into an unmanaged directory"
fi

symlink_cache="$temporary_root/symlink-cache"
mkdir -p "$symlink_cache/sccache" "$symlink_cache/shared-cache" \
  "$symlink_cache/sccache-server"
ln -s "$symlink_cache/shared-cache" "$symlink_cache/sccache/nnsims"
if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$symlink_cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" check
) >/dev/null 2>&1; then
  fail "a symlinked compiler-cache namespace crossed the repository boundary"
fi

(
  cd "$unmanaged_repository"
  HOST_CONTRACT_RESULT="$managed_result" \
    CARGO_BUILD_JOBS=9 \
    RUSTC_WRAPPER=preserved \
    "$managed_dispatcher" --config build.jobs=9 check "unmanaged argument"
)
grep -Fqx "cwd=$unmanaged_repository" "$managed_result" ||
  fail "unmanaged Cargo changed its working directory"
grep -Fqx 'jobs=9' "$managed_result" ||
  fail "the dispatcher changed an unmanaged job request"
grep -Fqx 'rustc_wrapper=set' "$managed_result" ||
  fail "the dispatcher changed an unmanaged wrapper environment"
grep -Fqx 'managed_dispatcher=unset' "$managed_result" ||
  fail "the dispatcher injected managed state into an unrelated repository"
grep -Fqx '<--config>' "$managed_result" ||
  fail "the dispatcher consumed unmanaged Cargo configuration"
grep -Fqx '<unmanaged argument>' "$managed_result" ||
  fail "the dispatcher changed an unmanaged argument"

if (
  cd "$nnsims_repository"
  CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    HOST_CONTRACT_EXIT=37 \
    "$managed_dispatcher" check
) >/dev/null 2>&1; then
  fail "the dispatcher hid the real Cargo proxy's failure status"
else
  managed_status="$?"
fi
[ "$managed_status" -eq 37 ] ||
  fail "the dispatcher changed exit 37 to $managed_status"

managed_signal_status="$(
  {
    set +e
    (
      cd "$nnsims_repository"
      CODEX_RUST_SCOPE_ACTIVE=1 \
        CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
        CODEX_RUST_TOOLS_ROOT="$managed_tools" \
        HOST_CONTRACT_RESULT="$managed_result" \
        HOST_CONTRACT_SIGNAL=TERM \
        "$managed_dispatcher" check
    ) >/dev/null 2>&1
    printf '%s\n' "$?"
  } 2>/dev/null
)"
[ "$managed_signal_status" -eq 143 ] ||
  fail "the dispatcher changed SIGTERM into status $managed_signal_status"

worktree_environment="$(dirname -- "$host_dir")/scripts/worktree-env.sh"
expected_compose_suffix="$(printf '%s' "$nnsims_repository" | sha256sum | cut -c 1-12)"
worktree_output="$(
  cd "$nnsims_repository"
  CODEX_WORKTREE_PATH="$nnsims_repository" sh -c \
    '. "$1"; printf "project=%s\nport=%s\n" "$COMPOSE_PROJECT_NAME" "$POSTGRES_HOST_PORT"' \
    sh "$worktree_environment"
)"
assert_line "$worktree_output" "project=nnsims_codex_$expected_compose_suffix"
assert_line "$worktree_output" 'port=0'
contaminated_worktree_output="$(
  cd "$nnsims_repository"
  GIT_DIR="$babylon_repository/.git" \
    GIT_WORK_TREE="$babylon_repository" \
    sh -c '. "$1"; printf "project=%s\n" "$COMPOSE_PROJECT_NAME"' \
      sh "$worktree_environment"
)"
assert_line "$contaminated_worktree_output" "project=nnsims_codex_$expected_compose_suffix"
if (
  cd "$nnsims_repository"
  CODEX_WORKTREE_PATH="$babylon_repository" sh -c '. "$1"' sh "$worktree_environment"
) >/dev/null 2>&1; then
  fail "the action environment accepted a stale worktree identity"
fi

cache_stats="$({
  CODEX_RUST_HOST_DRY_RUN=1 \
  CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    "$(dirname -- "$host_dir")/scripts/sccache-stats.sh"
})"
assert_line "$cache_stats" "cache=$temporary_root/cache/sccache/nnsims/0.17.0-p2"
assert_line "$cache_stats" "socket=$temporary_root/cache/sccache-server/nnsims-0.17.0-p2.sock"
assert_line "$cache_stats" 'slice=codex-rust-nnsims.slice'

# Each unit is exact: its version marker, description, accounting, and limits.
assert_slice_unit() {
  slice_unit="$1"
  shift
  expected_unit="$(printf '%s\n' \
    '# Managed by nnsims .codex/host/install.sh (policy v15).' \
    '[Unit]' "$1" '' '[Slice]' \
    CPUAccounting=yes MemoryAccounting=yes IOAccounting=yes TasksAccounting=yes)"
  shift
  expected_unit="$expected_unit
$(printf '%s\n' "$@")"
  [ "$(cat "$host_dir/systemd/$slice_unit")" = "$expected_unit" ] ||
    fail "$slice_unit differs from its policy v15 limits"
}
assert_slice_unit codex-rust.slice \
  'Description=Aggregate budget for Codex Rust repositories' \
  CPUQuota=800% MemoryHigh=20G MemoryMax=24G MemorySwapMax=4G IOWeight=500 TasksMax=1024
assert_slice_unit codex-rust-nnsims.slice \
  'Description=NNSims Rust build budget' \
  CPUQuota=400% MemoryHigh=10G MemoryMax=12G MemorySwapMax=2G IOWeight=500 TasksMax=512
assert_slice_unit codex-rust-babylon.slice \
  'Description=Babylon Rust build budget' \
  CPUQuota=800% MemoryHigh=16G MemoryMax=20G MemorySwapMax=2G IOWeight=500 TasksMax=512
grep -Fq 'CODEX_RUST_SCOPE_ACTIVE' "$dispatcher" ||
  fail "the nested-Cargo recursion guard disappeared"
grep -Fq 'codex_rust_process_is_in_slice "$slice" "$cgroup_membership_file"' "$dispatcher" ||
  fail "the recursion guard no longer validates the current repository slice"
grep -Fq 'build.rustc-wrapper' "$dispatcher" ||
  fail "the dispatcher no longer pins the compiler wrapper"
grep -Fq 'refusing an unbounded build' "$dispatcher" ||
  fail "recognized repositories no longer fail closed"

fake_systemctl="$temporary_root/systemctl"
printf '%s\n' \
  '#!/bin/sh' \
  'case "$*" in' \
  '  *--property=FragmentPath*) exit 0 ;;' \
  '  *) printf "%s\n" infinity ;;' \
  'esac' \
  >"$fake_systemctl"
chmod 755 "$fake_systemctl"
sed -i "s|/usr/bin/systemctl|$fake_systemctl|g" "$managed_host/policy.sh"
if (
  cd "$nnsims_repository"
  CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$managed_tools" \
    HOST_CONTRACT_RESULT="$managed_result" \
    "$managed_dispatcher" check
) >/dev/null 2>&1; then
  fail "a missing slice unit was admitted as an unbounded implicit slice"
fi

# The dispatcher admits a loaded slice only at its exact governed values. This
# fake manager reports the installed fragment and a property table.
slice_host="$temporary_root/slice-host"
slice_systemctl="$temporary_root/slice-systemctl"
slice_table="$temporary_root/slice-table"
mkdir -p "$slice_host/systemd"
cp -- "$host_dir/systemd/"*.slice "$slice_host/systemd/"
cat >"$slice_systemctl" <<'SYSTEMCTL'
#!/bin/sh
set -eu
[ "$1" = --user ] && [ "$2" = show ] && [ "$5" = --value ] || exit 2
property="${4#--property=}"
if [ "$property" = FragmentPath ]; then
  printf '%s\n' "$HOST_CONTRACT_SLICE_HOST/systemd/$3"
  exit 0
fi
awk -v key="$3:$property" '$1 == key { print $2; found = 1 } END { exit !found }' \
  "$HOST_CONTRACT_SLICE_TABLE"
SYSTEMCTL
chmod 755 "$slice_systemctl"
sed "s|/usr/bin/systemctl|$slice_systemctl|g" "$host_dir/policy.sh" >"$slice_host/policy.sh"
write_slice_table() {
  printf '%s\n' \
    'codex-rust.slice:CPUQuotaPerSecUSec 8s' \
    'codex-rust.slice:MemoryHigh 21474836480' \
    'codex-rust.slice:MemoryMax 25769803776' \
    'codex-rust.slice:MemorySwapMax 4294967296' \
    'codex-rust.slice:IOWeight 500' \
    'codex-rust.slice:TasksMax 1024' \
    "codex-rust-nnsims.slice:CPUQuotaPerSecUSec $1" \
    'codex-rust-nnsims.slice:MemoryHigh 10737418240' \
    'codex-rust-nnsims.slice:MemoryMax 12884901888' \
    'codex-rust-nnsims.slice:MemorySwapMax 2147483648' \
    'codex-rust-nnsims.slice:IOWeight 500' \
    'codex-rust-nnsims.slice:TasksMax 512' \
    "codex-rust-babylon.slice:CPUQuotaPerSecUSec $2" \
    "codex-rust-babylon.slice:MemoryHigh $3" \
    "codex-rust-babylon.slice:MemoryMax $4" \
    'codex-rust-babylon.slice:MemorySwapMax 2147483648' \
    'codex-rust-babylon.slice:IOWeight 500' \
    'codex-rust-babylon.slice:TasksMax 512' \
    >"$slice_table"
}
slice_policy_admits() (
  HOST_CONTRACT_SLICE_HOST="$slice_host"
  HOST_CONTRACT_SLICE_TABLE="$slice_table"
  export HOST_CONTRACT_SLICE_HOST HOST_CONTRACT_SLICE_TABLE
  . "$slice_host/policy.sh"
  codex_rust_slice_matches_policy "$1" "$slice_host"
)
write_slice_table 4s 8s 17179869184 21474836480
for governed_slice in codex-rust.slice codex-rust-nnsims.slice codex-rust-babylon.slice; do
  slice_policy_admits "$governed_slice" ||
    fail "the dispatcher refused $governed_slice at its exact policy v15 values"
done
write_slice_table 4s 4s 10737418240 12884901888
if slice_policy_admits codex-rust-babylon.slice; then
  fail "the dispatcher admitted a Babylon slice still loaded at the v13 limits"
fi
write_slice_table 8s 8s 17179869184 21474836480
if slice_policy_admits codex-rust-nnsims.slice; then
  fail "the dispatcher admitted an NNSims slice at Babylon's eight-CPU quota"
fi

# Policy v15 adds lane b. Which lane a checkout leases is host data: the owners
# file lists, one a line, the physical root of each checkout that leases lane b.
# These fixtures write only the owners file and lane root the staged policy names.
lane_owners="$HOST_CONTRACT_LANE_B_OWNERS"
lane_a_build="$HOST_CONTRACT_BUDGET_ROOT/slot/build"
lane_b_build="$HOST_CONTRACT_LANE_B_ROOT/slot/build"
babylon_root="$(cd -- "$babylon_repository" && pwd -P)"
lane_b_mount="$(. "$host_dir/policy.sh"; printf '%s\n' "$CODEX_RUST_BABYLON_LANE_B_MOUNT")"
[ "$(. "$host_dir/policy.sh"; printf '%s\n' "$CODEX_RUST_BABYLON_LANE_B_OWNERS")" = "$lane_owners" ] ||
  fail "the staged policy does not name the fixture's owners file"
[ "$(. "$host_dir/policy.sh"; printf '%s\n' "$CODEX_RUST_LANE_OWNERS_MAX_BYTES")" = 4096 ] ||
  fail "the owners file bound is not 4096 bytes"

rm -f -- "$lane_owners"
assert_line "$(dry_run "$babylon_repository" check)" "build_dir=$lane_a_build"

# Lines are compared byte for byte, never parsed: none of these names the root.
set -- '# lane b' '' "# $babylon_root" "$babylon_root/" "$(printf '%s\r' "$babylon_root")" \
  "${babylon_root%?}" "${babylon_root}x" "${babylon_root#/}" " $babylon_root" "$babylon_root " \
  "$(dirname -- "$babylon_root")" "$babylon_root/rust"
for lane_line in "$@"; do
  printf '%s\n' "$lane_line" >"$lane_owners"
  lane_output="$(dry_run "$babylon_repository" check)" ||
    fail "an owners line that does not name the checkout was refused: '$lane_line'"
  assert_line "$lane_output" "build_dir=$lane_a_build"
done

printf '%s\n' '# lane b owners' '' "$nnsims_repository" "$babylon_root" >"$lane_owners"
lane_output="$(dry_run "$babylon_repository" check)"
assert_line "$lane_output" repository=babylon
assert_line "$lane_output" slice=codex-rust-babylon.slice
assert_line "$lane_output" "cache=$temporary_root/cache/sccache/babylon/0.17.0-p2"
assert_line "$lane_output" "socket=$temporary_root/cache/sccache-server/babylon-0.17.0-p2.sock"
assert_line "$lane_output" "target=$babylon_repository/rust/target"
assert_line "$lane_output" "build_dir=$lane_b_build"
assert_line "$lane_output" jobs=8
printf '%s\n%s' '# the last line has no newline' "$babylon_root" >"$lane_owners"
assert_line "$(dry_run "$babylon_repository" check)" "build_dir=$lane_b_build"
printf '%s\n' "$babylon_root" >"$lane_owners"
lane_padding=$((4095 - $(wc -c <"$lane_owners")))
{ head -c "$lane_padding" /dev/zero | tr '\0' '#'; printf '\n'; } >>"$lane_owners"
[ "$(wc -c <"$lane_owners")" -eq 4096 ] || fail "the bounded owners fixture is not 4096 bytes"
assert_line "$(dry_run "$babylon_repository" check)" "build_dir=$lane_b_build"

# Anything but a readable regular file within the bound fails closed, for a
# listed checkout and an unlisted one alike, and the refusal names the file.
assert_lane_refused() {
  if dry_run "$babylon_repository" check >/dev/null 2>"$temporary_root/lane-refusal"; then
    fail "$1 was admitted"
  else
    lane_status="$?"
  fi
  [ "$lane_status" -eq 69 ] ||
    fail "$1 exited $lane_status instead of 69: $(cat "$temporary_root/lane-refusal")"
  grep -Fq -- "$lane_owners" "$temporary_root/lane-refusal" ||
    fail "the refusal of $1 does not name the owners file: $(cat "$temporary_root/lane-refusal")"
}
printf '#' >>"$lane_owners"
assert_lane_refused "an owners file one byte over the bound"
rm -f -- "$lane_owners"
printf '%s\n' "$babylon_root" >"$temporary_root/lane-owners-target"
ln -s "$temporary_root/lane-owners-target" "$lane_owners"
assert_lane_refused "a symlinked owners file"
rm -f -- "$lane_owners"
mkdir "$lane_owners"
assert_lane_refused "an owners directory"
rmdir -- "$lane_owners"
printf '%s\n' "$babylon_root" >"$lane_owners"
chmod 000 "$lane_owners"
if [ ! -r "$lane_owners" ]; then
  assert_lane_refused "an unreadable owners file"
fi
chmod 600 "$lane_owners"
rm -f -- "$lane_owners"

# Lane a is policy v14 byte for byte. One host directory receives each bundle
# in turn, so the dispatcher's path, the fakes and the caller's environment are
# the same; the recorders capture every argument and the whole environment
# that reaches systemd-run, the budget program and the real Cargo.
[ "$(sha256sum <"$HOST_CONTRACT_V14" | cut -d' ' -f1)" = a120d39b881656a2db7b84a0ea00506e057dbdd7f4bb958a9d0ea867525e686e ] ||
  fail "v14 archive differs from the original release fixture"
record_v14_source="$temporary_root/record-v14-source"
mkdir -p "$record_v14_source"
tar -xzf "$HOST_CONTRACT_V14" -C "$record_v14_source"
grep -Fqx 'CODEX_RUST_HOST_POLICY_VERSION=14' "$record_v14_source/policy.sh" ||
  fail "the v14 fixture is not policy v14"
# Like the live bundle, v14 takes the fixture's mount, budget root and digest.
awk -v fixture="$host_dir/policy.sh" '
  BEGIN {
    while ((getline line < fixture) > 0) {
      if (line ~ /^CODEX_RUST_(BABYLON_MOUNT|BUDGET_ROOT|BUDGET_SHA256)=/) {
        name = line
        sub(/=.*/, "", name)
        host[name] = line
      }
    }
  }
  {
    name = $0
    sub(/=.*/, "", name)
    if (name in host) { print host[name]; replaced++ } else { print }
  }
  END { if (replaced != 3) exit 1 }
' "$record_v14_source/policy.sh" >"$temporary_root/record-v14-policy.sh" ||
  fail "the v14 fixture policy lacks its host-specific storage lines"

record_tools="$temporary_root/record-tools"
record_bin="$temporary_root/record-bin"
record_host="$temporary_root/record-host"
record_cgroup="$temporary_root/record-cgroup"
record_file="$temporary_root/record"
mkdir -p "$record_tools/sccache/0.17.0/bin" "$record_tools/cargo-worktree-budget/0.1.0" "$record_bin"
cp -- "$managed_tools/sccache/0.17.0/bin/sccache" "$record_tools/sccache/0.17.0/bin/sccache"
for recorder in budget cargo systemd-run; do
  {
    printf '%s\n' '#!/bin/sh' 'set -eu' '{'
    printf '  printf "[%%s]\\n" %s\n' "$recorder"
    printf '%s\n' \
      '  for recorded_argument in "$@"; do printf "<%s>\n" "$recorded_argument"; done' \
      '  env | LC_ALL=C sort | sed "s/^/env /"' \
      '} >>"$HOST_CONTRACT_RECORD"'
    case "$recorder" in
      budget)
        printf '%s\n' \
          'while [ "$#" -gt 0 ] && [ "$1" != -- ]; do shift; done' \
          'shift' \
          'exec "$@"'
        ;;
      systemd-run)
        printf '%s\n' \
          'while [ "$#" -gt 0 ]; do case "$1" in --*) shift ;; *) break ;; esac; done' \
          'exec /usr/bin/env CODEX_RUST_SCOPE_ACTIVE=1 "$@"'
        ;;
    esac
  } >"$temporary_root/record-$recorder"
  chmod 755 "$temporary_root/record-$recorder"
done
cp -- "$temporary_root/record-budget" "$record_tools/cargo-worktree-budget/0.1.0/cargo-worktree-budget"
cp -- "$temporary_root/record-systemd-run" "$record_bin/systemd-run"
record_budget_digest="$(sha256sum <"$temporary_root/record-budget" | cut -d' ' -f1)"
printf '0::/user.slice/codex-rust.slice/codex-rust-babylon.slice/run-test.scope\n' >"$record_cgroup"

install_record_bundle() {
  rm -rf -- "$record_host"
  mkdir -p "$record_host/real" "$record_host/systemd"
  install -m 755 "$1/cargo" "$record_host/cargo"
  install -m 644 "$1/cargo-config.py" "$record_host/cargo-config.py"
  install -m 644 "$2" "$record_host/policy.sh"
  cp -- "$1/systemd/"*.slice "$record_host/systemd/"
  install -m 755 "$temporary_root/record-cargo" "$record_host/real/cargo"
  sed -i "s|^cgroup_membership_file=/proc/self/cgroup$|cgroup_membership_file=$record_cgroup|" \
    "$record_host/cargo"
  grep -Fqx "cgroup_membership_file=$record_cgroup" "$record_host/cargo" ||
    fail "the recorded dispatcher does not name the kernel cgroup membership file"
  sed -i -e "s|^CODEX_RUST_BUDGET_SHA256=.*|CODEX_RUST_BUDGET_SHA256=$record_budget_digest|" \
    -e "s|/usr/bin/systemctl|$slice_systemctl|g" "$record_host/policy.sh"
}
record_dispatch() (
  cd "$babylon_repository"
  exec /usr/bin/env CODEX_RUST_CACHE_ROOT="$temporary_root/cache" \
    CODEX_RUST_TOOLS_ROOT="$record_tools" HOST_CONTRACT_RECORD="$record_file" \
    HOST_CONTRACT_SLICE_HOST="$record_host" HOST_CONTRACT_SLICE_TABLE="$slice_table" \
    PATH="$record_bin:$PATH" "$@"
)
record_scenario() {
  printf '== %s\n' "$1" >>"$record_file"
  shift
  record_status=0
  record_dispatch "$@" >>"$record_file" 2>&1 || record_status="$?"
  printf 'status=%s\n' "$record_status" >>"$record_file"
}
# $1 is the lane's build directory, $2 names the record.
record_scenarios() {
  rm -f -- "$record_file"
  record_scenario 'dry run' CODEX_RUST_HOST_DRY_RUN=1 "$record_host/cargo" check
  record_scenario 'dry run with two jobs' CODEX_RUST_HOST_DRY_RUN=1 CARGO_BUILD_JOBS=2 \
    "$record_host/cargo" test --release
  record_scenario 'scoped check' CODEX_RUST_SCOPE_ACTIVE=1 "$record_host/cargo" check --locked
  record_scenario 'scoped toolchain test' CODEX_RUST_SCOPE_ACTIVE=1 \
    "$record_host/cargo" +1.99.1 test -j 4 -- --nocapture
  record_scenario 'scoped metadata' CODEX_RUST_SCOPE_ACTIVE=1 "$record_host/cargo" metadata --no-deps
  record_scenario 'scoped nested coverage' CODEX_RUST_SCOPE_ACTIVE=1 \
    CARGO_WORKTREE_BUDGET_SESSION=fixture CARGO_BUILD_BUILD_DIR="$1/llvm-cov-target" \
    "$record_host/cargo" clean --target-dir "$babylon_repository/rust/target/llvm-cov-target"
  record_scenario 'scoped sccache bootstrap' CODEX_RUST_SCOPE_ACTIVE=1 CODEX_RUST_SCCACHE_BOOTSTRAP=1 \
    "$record_host/cargo" +1.99.1 install --locked --force --version =0.17.0 \
    --root "$record_tools/sccache/0.17.0" sccache
  record_scenario 'unscoped build' "$record_host/cargo" build -p babylon-persistence
  record_scenario 'refused target' "$record_host/cargo" check --target-dir "$temporary_root/elsewhere"
  record_scenario 'refused build directory' CARGO_BUILD_BUILD_DIR="$temporary_root/elsewhere" \
    "$record_host/cargo" check
  mv -f -- "$record_file" "$temporary_root/record-$2"
}
write_slice_table 4s 8s 17179869184 21474836480

install_record_bundle "$record_v14_source" "$temporary_root/record-v14-policy.sh"
record_scenarios "$lane_a_build" v14
# Five routes are leased: two scoped commands, nested coverage, the sccache
# bootstrap and the unscoped build. Metadata and dry runs reach no lease.
for recorded_boundary in '1 [systemd-run]' '5 [budget]' '6 [cargo]' '2 status=64' '2 status=88'; do
  [ "$(grep -Fcx -- "${recorded_boundary#* }" "$temporary_root/record-v14")" -eq "${recorded_boundary%% *}" ] ||
    fail "the v14 record lacks ${recorded_boundary#* }: $(cat "$temporary_root/record-v14")"
done
grep -Fqx "env CARGO_BUILD_BUILD_DIR=$lane_a_build/llvm-cov-target" "$temporary_root/record-v14" ||
  fail "the v14 record lacks the nested coverage build directory"
install_record_bundle "$host_dir" "$host_dir/policy.sh"
record_scenarios "$lane_a_build" v15-without-owners
cmp -s "$temporary_root/record-v14" "$temporary_root/record-v15-without-owners" ||
  fail "without an owners file, lane a differs from policy v14:
$(diff "$temporary_root/record-v14" "$temporary_root/record-v15-without-owners" || true)"
printf '%s\n' '# lane b owners' '' "# $babylon_root" "$babylon_root/" "$(printf '%s\r' "$babylon_root")" \
  "${babylon_root%?}" "${babylon_root#/}" "$nnsims_repository" >"$lane_owners"
record_scenarios "$lane_a_build" v15-unlisted
cmp -s "$temporary_root/record-v14" "$temporary_root/record-v15-unlisted" ||
  fail "an unlisted checkout's lane a differs from policy v14:
$(diff "$temporary_root/record-v14" "$temporary_root/record-v15-unlisted" || true)"
if record_dispatch CODEX_RUST_SCOPE_ACTIVE=1 CARGO_WORKTREE_BUDGET_SESSION=fixture \
  CARGO_BUILD_BUILD_DIR="$lane_b_build/llvm-cov-target" "$record_host/cargo" clean \
  --target-dir "$babylon_repository/rust/target/llvm-cov-target" >/dev/null 2>&1; then
  fail "lane a admitted lane b's nested coverage directory"
fi

# Lane b differs from v14 only where the lane names its directory: written back
# as lane a's, the whole record is v14's. Every route reaches the lane's root.
printf '%s\n' '# lane b owners' "$babylon_root" >"$lane_owners"
record_scenarios "$lane_b_build" v15-listed
for lane_record in v14 v15-listed; do
  grep -v '^env HOST_CONTRACT_LANE_B_ROOT=' "$temporary_root/record-$lane_record" |
    sed "s|$HOST_CONTRACT_LANE_B_ROOT|$HOST_CONTRACT_BUDGET_ROOT|g" >"$temporary_root/compare-$lane_record"
done
cmp -s "$temporary_root/compare-v14" "$temporary_root/compare-v15-listed" ||
  fail "lane b differs from policy v14 beyond its own directory:
$(diff "$temporary_root/compare-v14" "$temporary_root/compare-v15-listed" || true)"
if grep -Fq -- "$HOST_CONTRACT_BUDGET_ROOT/" "$temporary_root/record-v15-listed"; then
  fail "a lane b route still names lane a's directory"
fi
# Five budget calls, and systemd-run carries the unscoped one's arguments.
[ "$(grep -Fx -A1 -- '<--root>' "$temporary_root/record-v15-listed" | grep -Fcx -- "<$HOST_CONTRACT_LANE_B_ROOT>")" -eq 6 ] ||
  fail "the budget program did not receive lane b's root on every leased route"
[ "$(grep -Fx -A1 -- '<--mount>' "$temporary_root/record-v15-listed" | grep -Fcx -- "<$lane_b_mount>")" -eq 6 ] ||
  fail "the budget program did not receive lane b's mount on every leased route"
grep -Fqx "build_dir=$lane_b_build" "$temporary_root/record-v15-listed" ||
  fail "the dry run does not show lane b's build directory"
grep -Fqx "env CARGO_BUILD_BUILD_DIR=$lane_b_build/llvm-cov-target" "$temporary_root/record-v15-listed" ||
  fail "nested coverage did not reach Cargo in lane b's coverage directory"
grep -Fqx "env CARGO_LLVM_COV_BUILD_DIR=$lane_b_build/llvm-cov-target" "$temporary_root/record-v15-listed" ||
  fail "coverage tools were not given lane b's coverage directory"
if record_dispatch CODEX_RUST_SCOPE_ACTIVE=1 CARGO_WORKTREE_BUDGET_SESSION=fixture \
  CARGO_BUILD_BUILD_DIR="$lane_a_build/llvm-cov-target" "$record_host/cargo" clean \
  --target-dir "$babylon_repository/rust/target/llvm-cov-target" >/dev/null 2>&1; then
  fail "lane b admitted lane a's nested coverage directory"
fi

# Lane b's build path must be physical, on lane b's own mount, which must be a
# mountpoint. Lane a keeps today's checks and never consults lane b's mount.
cp -- "$record_host/policy.sh" "$temporary_root/record-policy.sh"
set_lane_b_mount() {
  sed "s|^CODEX_RUST_BABYLON_LANE_B_MOUNT=.*|CODEX_RUST_BABYLON_LANE_B_MOUNT=$1|" \
    "$temporary_root/record-policy.sh" >"$record_host/policy.sh"
  grep -Fqx "CODEX_RUST_BABYLON_LANE_B_MOUNT=$1" "$record_host/policy.sh" ||
    fail "the staged policy does not define lane b's mount"
}
assert_lane_storage_refused() {
  if record_dispatch "$@" >/dev/null 2>"$temporary_root/lane-storage"; then
    fail "lane b admitted storage that $lane_storage_reason"
  fi
  grep -Fq -- "$lane_storage_message" "$temporary_root/lane-storage" ||
    fail "lane b storage that $lane_storage_reason was refused for another reason: $(cat "$temporary_root/lane-storage")"
}
mkdir "$temporary_root/unmounted-lane"
set_lane_b_mount "$temporary_root/unmounted-lane"
lane_storage_reason="is not a mountpoint"
lane_storage_message="requires the mounted $temporary_root/unmounted-lane volume"
assert_lane_storage_refused CODEX_RUST_HOST_DRY_RUN=1 "$record_host/cargo" check
set_lane_b_mount /
lane_storage_reason="lies on another mount"
lane_storage_message="cargo: $lane_b_build/llvm-cov-target requires the mounted / volume"
assert_lane_storage_refused CODEX_RUST_HOST_DRY_RUN=1 "$record_host/cargo" check
cp -- "$temporary_root/record-policy.sh" "$record_host/policy.sh"
ln -s "$temporary_root" "$temporary_root/lane-link"
lane_storage_reason="resolves through a symlink"
lane_storage_message="requires a physical path"
assert_lane_storage_refused HOST_CONTRACT_LANE_B_ROOT="$temporary_root/lane-link/budget-b" \
  CODEX_RUST_HOST_DRY_RUN=1 "$record_host/cargo" check
rm -f -- "$lane_owners"
set_lane_b_mount "$temporary_root/unmounted-lane"
lane_a_storage="$(record_dispatch CODEX_RUST_HOST_DRY_RUN=1 "$record_host/cargo" check || true)"
assert_line "$lane_a_storage" "build_dir=$lane_a_build"
cp -- "$temporary_root/record-policy.sh" "$record_host/policy.sh"

# Where user namespaces are permitted, lane b's root lies on a mount of its own,
# so the budget program's --mount names lane b's volume and not lane a's.
if unshare --user --map-root-user --mount true 2>/dev/null; then
  lane_volume="$temporary_root/lane-b-volume"
  mkdir -p "$lane_volume"
  set_lane_b_mount "$lane_volume"
  printf '%s\n' "$babylon_root" >"$lane_owners"
  rm -f -- "$record_file"
  unshare --user --map-root-user --mount sh -eu -c '
    mount -t tmpfs tmpfs "$1"
    cd "$2"
    shift 2
    exec /usr/bin/env "$@"
  ' sh "$lane_volume" "$babylon_repository" \
    HOST_CONTRACT_LANE_B_ROOT="$lane_volume/budget-b" CODEX_RUST_SCOPE_ACTIVE=1 \
    CODEX_RUST_CACHE_ROOT="$temporary_root/cache" CODEX_RUST_TOOLS_ROOT="$record_tools" \
    HOST_CONTRACT_RECORD="$record_file" "$record_host/cargo" check >/dev/null ||
    fail "lane b on a mount of its own was refused"
  grep -Fx -A1 -- '<--mount>' "$record_file" | grep -Fqx -- "<$lane_volume>" ||
    fail "the budget program did not receive lane b's own mount: $(cat "$record_file")"
  grep -Fx -A1 -- '<--root>' "$record_file" | grep -Fqx -- "<$lane_volume/budget-b>" ||
    fail "the budget program did not receive lane b's root on its own mount"
  grep -Fqx "env CARGO_BUILD_BUILD_DIR=$lane_volume/budget-b/slot/build" "$record_file" ||
    fail "Cargo did not receive lane b's build directory on its own mount"
  cp -- "$temporary_root/record-policy.sh" "$record_host/policy.sh"
  rm -f -- "$lane_owners"
fi

echo "host policy contract: PASS"
