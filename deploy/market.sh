#!/usr/bin/env bash
# Deploys the Orien Market server (crates/market) to cyphers-vps in one go.
#
#   deploy/market.sh                 deploy origin/main
#   deploy/market.sh <commit>        deploy that commit or branch (pushed to GitHub)
#   deploy/market.sh --build-only    build and test only; no server touched
#   deploy/market.sh --rollback      put the program from before the last deploy back
#
# What it does, as fast as it can:
#   1. Checks out the commit in a clean copy of its own, and builds it for
#      Linux in a build folder kept between deploys, so only what changed is
#      rebuilt. The Market's tests run at the same time, in their own folder
#      (and are skipped for a commit whose tests already passed here).
#   2. Logs in to the server once (retrying refused logins) and reuses that
#      one connection for everything. It refuses to deploy a commit that
#      lacks code the live Market runs, so one deploy can't undo another's.
#   3. Uploads the program while the tests finish. Once they pass, the
#      server backs up the live program and the database, installs, restarts,
#      and checks the new program answers. If it doesn't within a minute, the
#      old program goes back by itself.
#
# Options:
#   --force   deploy even if the commit isn't on GitHub, or the live Market has
#             code it lacks, or nobody recorded which commit is live
#
# Exit status: 0 live, 1 stopped before the server changed, 2 rolled back
# (the old program is live), 3 the old program didn't come back either.
#
# Needs cargo-zigbuild and zig, as deploy/release.sh does. The build folders
# live in ~/Library/Caches/orien-deploy on a Mac (ORIEN_DEPLOY_CACHE moves
# them; deleting them only makes the next build a cold one). The server and
# its login can be changed with ORIEN_MARKET_HOST (default root@cyphers-vps).
#
# On the server, deploy/market-server.sh does the installing; it keeps the
# newest 5 of each backup:
#   /usr/local/bin/orien-market.bak-YYYYMMDD<letter>   the program before
#   /var/lib/orien-market/market.db.before-<commit>-<time>
#   /usr/local/lib/orien-market/deployed               which commit is live
#   /var/log/orien-market-deploys.log                  every deploy and rollback

set -euo pipefail
cd "$(dirname "$0")/.."

HOST=${ORIEN_MARKET_HOST:-root@cyphers-vps}
TARGET=x86_64-unknown-linux-gnu
GLIBC=2.31
if [ "$(uname)" = Darwin ]; then
    CACHE=${ORIEN_DEPLOY_CACHE:-$HOME/Library/Caches/orien-deploy}
else
    CACHE=${ORIEN_DEPLOY_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/orien-deploy}
fi
SRC=$CACHE/market-src
PASSED=$CACHE/market-tests-passed
STAGES=/var/tmp/orien-market-deploy

MODE=deploy
FORCE=0
REF=
while [ $# -gt 0 ]; do
    case $1 in
        --build-only) MODE=build ;;
        --rollback) MODE=rollback ;;
        --force) FORCE=1 ;;
        -h | --help) sed -n '2,/^$/s/^# \{0,1\}//p' "$0"; exit 0 ;;
        -*) echo "unknown option $1 (see --help)" >&2; exit 64 ;;
        *) [ -z "$REF" ] || { echo "one commit at a time" >&2; exit 64; }; REF=$1 ;;
    esac
    shift
done
REF=${REF:-origin/main}

T0=$SECONDS
step() { printf '[%4s] %s\n' "$(elapsed)" "$*"; }
elapsed() { local s=$((SECONDS - T0)); if [ $s -ge 60 ]; then echo "$((s / 60))m$((s % 60))s"; else echo "${s}s"; fi; }
die() { printf '[%4s] STOPPED: %s\n' "$(elapsed)" "$*" >&2; exit 1; }

# One deploy at a time from this computer: they share the build folders.
mkdir -p "$CACHE"
LOCK=$CACHE/market.lock
if ! mkdir "$LOCK" 2> /dev/null; then
    other=$(cat "$LOCK/pid" 2> /dev/null || true)
    if [ -n "$other" ] && kill -0 "$other" 2> /dev/null; then
        die "another Market deploy is running on this computer (process $other)"
    fi
    rm -rf "$LOCK" && mkdir "$LOCK"
fi
echo $$ > "$LOCK/pid"

LOGS=$CACHE/logs/market-$(date +%Y%m%d-%H%M%S)
mkdir -p "$LOGS"
{ ls -1dt "$CACHE"/logs/market-* 2> /dev/null || true; } | tail -n +21 | while read -r old; do rm -rf "$old"; done

SOCK=/tmp/orien-market-deploy-$$.sock
SSH_OPTS=(-o ControlPath="$SOCK" -o ControlMaster=no -o BatchMode=yes -o ConnectTimeout=15
    -o ServerAliveInterval=15 -o ServerAliveCountMax=4)
BUILD_PID=
TEST_PID=

stop_job() {
    [ -n "$1" ] || return 0
    pkill -TERM -P "$1" 2> /dev/null || true
    kill -TERM "$1" 2> /dev/null || true
}
cleanup() {
    stop_job "$BUILD_PID"
    stop_job "$TEST_PID"
    [ ! -S "$SOCK" ] || ssh -o ControlPath="$SOCK" -O exit "$HOST" 2> /dev/null || true
    rm -rf "$LOCK"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# Logs in once; everything after rides on this one connection. Logins to
# the server are sometimes refused for no reason, so it tries a few times.
connect() {
    local try
    for try in 1 2 3 4 5 6; do
        if ssh -o ControlPath="$SOCK" -o ControlMaster=yes -o ControlPersist=yes -o Compression=yes \
            -o BatchMode=yes -o ConnectTimeout=15 -fN "$HOST" 2> "$LOGS/ssh.err"; then
            return 0
        fi
        step "login to $HOST failed (try $try of 6): $(tail -1 "$LOGS/ssh.err")"
        sleep $((try * 2))
    done
    return 1
}
# remote COMMAND: runs on the server; if the connection itself failed, logs
# in again and retries. Only for commands that are safe to run twice.
remote() {
    local try rc=0
    for try in 1 2 3; do
        ssh "${SSH_OPTS[@]}" "$HOST" "$@" && return 0 || rc=$?
        [ $rc = 255 ] || return $rc
        ssh "${SSH_OPTS[@]}" -O check "$HOST" 2> /dev/null || connect || return 255
    done
    return $rc
}
upload() {
    local try
    for try in 1 2 3; do
        scp -q "${SSH_OPTS[@]}" "$@" && return 0
        ssh "${SSH_OPTS[@]}" -O check "$HOST" 2> /dev/null || connect || return 1
    done
    return 1
}

# Starts market-server.sh on the server, detached, and shows its progress
# until it finishes. Prints nothing else; its outcome is in $STAGE/result.
run_on_server() {
    local args shown=0 try line
    args=$(printf '%q ' "$@")
    remote "mkdir '$STAGE/started' 2>/dev/null || exit 0
        setsid nohup bash '$STAGE/market-server.sh' $args > '$STAGE/log' 2>&1 < /dev/null &
        echo \$! > '$STAGE/pid'" || die "couldn't start the install on the server"
    for try in 1 2 3 4 5; do
        # Follows the log until the installer exits; on a dropped connection,
        # picks up where it left off (the installer carries on regardless).
        if ssh "${SSH_OPTS[@]}" "$HOST" "while [ ! -s '$STAGE/pid' ]; do sleep 0.2; done
            tail -n +$((shown + 1)) -f --pid=\$(cat '$STAGE/pid') '$STAGE/log'" | while IFS= read -r line; do
            printf '        server: %s\n' "$line"
            echo "$line" >> "$LOGS/server.log"
        done; then
            return 0
        fi
        shown=$(grep -c '' "$LOGS/server.log" 2> /dev/null || true)
        shown=${shown:-0}
        sleep 2
        ssh "${SSH_OPTS[@]}" -O check "$HOST" 2> /dev/null || connect || true
    done
    die "lost the connection to the server while it installed; it carries on there: see $STAGE/log"
}

finish_with() {
    local result
    result=$(remote "cat '$STAGE/result' 2>/dev/null") || result=unknown
    case $result in
        ok) step "LIVE: $1 in $(elapsed)"; exit 0 ;;
        same) step "already live: $1 (nothing changed) in $(elapsed)"; exit 0 ;;
        rolled-back) step "ROLLED BACK: the new program wasn't healthy, so the old one is live again"; exit 2 ;;
        down) step "DOWN: the old program didn't come back either. See the lines above"; exit 3 ;;
        busy) die "another deploy was running on the server; nothing changed" ;;
        failed) die "the server stopped before changing anything (see above)" ;;
        *) die "no outcome from the server; check $STAGE/log there" ;;
    esac
}

ID=$(date -u +%Y%m%d-%H%M%S)-$$
STAGE=$STAGES/$ID
WHO="$(id -un)@$(hostname -s)"

if [ "$MODE" = rollback ]; then
    step "logging in to $HOST"
    connect || die "couldn't log in to $HOST"
    remote "mkdir -p -m 700 '$STAGE'" || die "couldn't reach the server"
    upload deploy/market-server.sh "$HOST:$STAGE/" || die "couldn't upload the installer"
    run_on_server rollback "$STAGE" - - - "$WHO"
    finish_with "the program from before the last deploy"
fi

# The commit, exactly as on GitHub.
step "fetching from GitHub"
git fetch --quiet origin || step "warning: couldn't fetch from GitHub; using what is here"
SHA=$(git rev-parse --verify --quiet "$REF^{commit}") || die "no commit called $REF"
SHORT=${SHA:0:8}
if [ -z "$(git branch -r --contains "$SHA" 2> /dev/null | head -1)" ]; then
    [ "$FORCE" = 1 ] || die "$SHORT isn't on GitHub. Push it first, so what runs live can always be found (or --force)"
    step "warning: $SHORT isn't on GitHub (--force)"
fi
step "$MODE $SHORT ($REF): $(git log -1 --format=%s "$SHA")"

# A clean copy of that commit, always in the same place, so the build folder
# stays valid: only the files that differ from last time are touched.
if [ ! -e "$SRC/.git" ]; then
    [ ! -e "$SRC" ] || die "$SRC is in the way (not a git checkout); move it aside"
    git worktree prune
    git worktree add --detach --quiet "$SRC" "$SHA"
fi
git -C "$SRC" cat-file -e "$SHA^{commit}" 2> /dev/null || git -C "$SRC" fetch --quiet origin "$SHA"
git -C "$SRC" checkout --detach --force --quiet "$SHA"
git -C "$SRC" clean -fdxq

step "building for Linux and testing, side by side (logs in $LOGS)"
# Release, but compiled in parallel pieces and incrementally: a change to the
# Market rebuilds about 4x faster than with the release profile's single
# piece and link-time optimisation. The server waits on SQLite and the
# network; its heavy lifting (SQLite, OpenSSL, RandomX) is C and C++, which
# these settings don't touch. Set here rather than in Cargo.toml, so any
# commit builds the same way, old ones too.
(cd "$SRC" && CARGO_TARGET_DIR="$CACHE/market-target" CARGO_PROFILE_RELEASE_LTO=false \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_INCREMENTAL=true \
    exec cargo zigbuild --locked --release --target "$TARGET.$GLIBC" -p orien-market) > "$LOGS/build.log" 2>&1 &
BUILD_PID=$!
TESTED=0
if grep -qx "$SHA" "$PASSED" 2> /dev/null; then
    TESTED=1
    step "tests already passed for $SHORT here; not running them again"
else
    # Without debug info, the tests' build folder is a fraction of the size.
    (cd "$SRC" && CARGO_TARGET_DIR="$CACHE/market-test" CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
        exec cargo test --locked -p orien-market --no-fail-fast) > "$LOGS/test.log" 2>&1 &
    TEST_PID=$!
fi

if [ "$MODE" = deploy ]; then
    step "logging in to $HOST"
    connect || die "couldn't log in to $HOST"
    # What the server runs now, and whether there's room for the backups.
    facts=$(remote "echo live=\$(cut -d' ' -f1 /usr/local/lib/orien-market/deployed 2>/dev/null)
        echo unit=\$(sha256sum /etc/systemd/system/orien-market.service 2>/dev/null | cut -d' ' -f1)
        echo free=\$(df -Pm /var/lib/orien-market | awk 'NR==2 {print \$4}')
        echo db=\$(du -m /var/lib/orien-market/market.db 2>/dev/null | cut -f1)") || die "couldn't reach the server"
    fact() { echo "$facts" | sed -n "s/^$1=//p"; }
    LIVE=$(fact live)
    [ "$LIVE" != unknown ] || LIVE=
    if [ -z "$LIVE" ]; then
        [ "$FORCE" = 1 ] || die "the server has no record of which commit is live (last deployed by hand), so this can't check that $SHORT keeps everything it runs. Check by hand, then use --force"
        step "warning: no record of the live commit (--force)"
    elif ! git cat-file -e "$LIVE^{commit}" 2> /dev/null && ! git fetch --quiet origin "$LIVE" 2> /dev/null; then
        [ "$FORCE" = 1 ] || die "the live commit ${LIVE:0:8} isn't on GitHub or here, so this can't check $SHORT keeps it (--force to deploy anyway)"
        step "warning: live commit ${LIVE:0:8} unknown here (--force)"
    elif ! git merge-base --is-ancestor "$LIVE" "$SHA"; then
        step "the live Market (${LIVE:0:8}) has commits that $SHORT lacks:"
        git log --oneline --no-decorate "$SHA..$LIVE" | head -10 | sed 's/^/          /' || true
        [ "$FORCE" = 1 ] || die "deploying $SHORT would take them off the server. Merge them into it and push, or use --force"
        step "deploying anyway (--force)"
    else
        step "live is ${LIVE:0:8}; $SHORT keeps all of it ($(git rev-list --count "$LIVE..$SHA") new commits)"
    fi
    if [ "$(fact unit)" != "$(shasum -a 256 deploy/orien-market.service | cut -d' ' -f1)" ]; then
        step "note: the server's orien-market.service differs from deploy/orien-market.service; leaving it as it is"
    fi
    free=$(fact free) db=$(fact db)
    [ "${free:-0}" -gt $((${db:-0} + 200)) ] || die "only ${free:-?} MB free on the server for a ${db:-?} MB database backup"
fi

if ! wait "$BUILD_PID"; then
    BUILD_PID=
    tail -25 "$LOGS/build.log" >&2
    die "the build failed (full log: $LOGS/build.log)"
fi
BUILD_PID=
PROGRAM=$CACHE/market-target/$TARGET/release/orien-market
SUM=$(shasum -a 256 "$PROGRAM" | cut -d' ' -f1)
step "built ($(du -m "$PROGRAM" | cut -f1) MB)"

if [ "$MODE" = deploy ]; then
    # Upload while the tests finish; nothing is installed until they pass.
    mkdir -p "$LOGS/upload"
    cp "$PROGRAM" "$LOGS/upload/orien-market.new"
    cp deploy/market-server.sh "$LOGS/upload/"
    remote "mkdir -p -m 700 '$STAGE'" || die "couldn't reach the server"
    upload "$LOGS/upload/orien-market.new" "$LOGS/upload/market-server.sh" "$HOST:$STAGE/" || die "the upload failed"
    rm -rf "$LOGS/upload"
    step "uploaded"
fi

if [ "$TESTED" = 0 ]; then
    if wait "$TEST_PID"; then
        TEST_PID=
        echo "$SHA" >> "$PASSED"
        step "tests passed ($(sed -n 's/^test result: ok\. \([0-9]*\) passed.*/\1/p' "$LOGS/test.log" | awk '{n += $1} END {print n + 0}'))"
    else
        TEST_PID=
        grep -E '^test .* FAILED$|^---- |panicked at' "$LOGS/test.log" | head -20 >&2 || true
        tail -5 "$LOGS/test.log" >&2
        [ "$MODE" != deploy ] || remote "rm -rf '$STAGE'" || true
        die "tests failed, so nothing was deployed (full log: $LOGS/test.log)"
    fi
fi

if [ "$MODE" = build ]; then
    step "built and tested $SHORT in $(elapsed): $PROGRAM"
    exit 0
fi

run_on_server deploy "$STAGE" "$SHA" "$REF" "$SUM" "$WHO"
finish_with "$SHORT ($REF) on $HOST"
