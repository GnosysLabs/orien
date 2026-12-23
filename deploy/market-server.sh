#!/usr/bin/env bash
# The server half of deploy/market.sh. It runs on cyphers-vps as root,
# detached from SSH, so a dropped connection can never leave the Market
# stopped halfway. Progress goes to stdout (market.sh shows it as it
# happens), and the outcome, one word, to $STAGE/result:
#
#   ok           the new program is live and answering
#   same         that exact program was already live; nothing changed
#   rolled-back  the new program didn't come up healthy, so the old one is back
#   down         the old program didn't come back either: look now
#   failed       stopped before changing anything
#   busy         another deploy was running
#
#   market-server.sh deploy   STAGE COMMIT REF SHA256 BY
#   market-server.sh rollback STAGE - - - BY
#
# Nothing here touches /var/lib/orien-market except one new database backup
# beside market.db; the exchange-closed allowlist is compared before and after
# all the same, and put back if it ever differs.
#
# That folder belongs to the service's user, who could leave a link in it to
# any file on the server. So root never opens a file there: as_market does, as
# that user, and links are refused. What must pass between the folder and
# $STAGE, which only root may enter, goes through a pipe that root opens.

set -uo pipefail

MODE=$1 STAGE=$2 COMMIT=$3 REF=$4 WANT=$5 BY=$6

SERVICE=orien-market
BIN=/usr/local/bin/orien-market
DATA=/var/lib/orien-market
DB=$DATA/market.db
CLOSED=$DATA/exchange-closed
SALE_KEY=/etc/orien-market/sale-key
RECORD=/usr/local/lib/orien-market/deployed
HISTORY=/var/log/orien-market-deploys.log
# A page that only needs the server and its database, so a slow validator
# can't make a good deploy look broken.
HEALTH=http://127.0.0.1:7200/api/market/listings
# Backups kept of the program and of the database.
KEEP=5

# Somewhere every user may stand, whichever folder this was started from.
cd / || exit 1

say() { printf '%s  %s\n' "$(date -u +%H:%M:%S)" "$*"; }
finish() {
    echo "$1" > "$STAGE/result"
    rm -f "$STAGE/orien-market.new"
    exit "${2:-0}"
}
note_history() { printf '%s %s by=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*" "$BY" >> "$HISTORY"; }
sum() { sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }
# Runs a command as the service's user, without the lock this script holds.
as_market() { runuser -u "$SERVICE" -- env HOME=/nonexistent "$@" 9>&-; }
# Prints a file from the service's folder, if it is a plain file.
read_data() { [ -f "$1" ] && [ ! -L "$1" ] && as_market timeout 20 cat -- "$1" < /dev/null; }
main_pid() { systemctl show -p MainPID --value "$SERVICE" 2>/dev/null; }

restarts() { systemctl show -p NRestarts --value "$SERVICE" 2>/dev/null || echo 0; }

# healthy SHA256 SECONDS: within that time the service runs the program with
# that checksum, it answers, and five seconds later it is still the same
# process (so it isn't crashing and restarting) and still answers. A program
# that crashes twice in a row is given up on at once.
healthy() {
    local want=$1 until=$((SECONDS + $2)) pid first
    first=$(restarts)
    while [ $SECONDS -lt $until ]; do
        if [ $(($(restarts) - ${first:-0})) -ge 2 ]; then
            say "it keeps crashing"
            return 1
        fi
        pid=$(main_pid)
        if [ "${pid:-0}" != 0 ] && [ "$(sum "/proc/$pid/exe")" = "$want" ] &&
            curl -fsS -m 5 -o /dev/null "$HEALTH" 2>/dev/null; then
            sleep 5
            if [ "$(main_pid)" = "$pid" ] && curl -fsS -m 5 -o /dev/null "$HEALTH" 2>/dev/null; then
                return 0
            fi
        fi
        sleep 1
    done
    return 1
}

# install_program FILE: swaps it in atomically and restarts the service.
install_program() {
    install -m 755 "$1" "$BIN.next" && mv -f "$BIN.next" "$BIN" && systemctl restart "$SERVICE"
}

journal_since() { journalctl -u "$SERVICE" --since "@$1" -n "$2" --no-pager -o cat 2>/dev/null | sed 's/^/      | /'; }

# Writes the allowlist beside its place and moves it over what is there, which
# replaces a link rather than following it.
put_back_closed() {
    # shellcheck disable=SC2016
    as_market sh -c 'umask 077 && new=$(mktemp "$1.XXXXXX") && cat > "$new" && chmod "$2" "$new" && mv -fT "$new" "$1"' \
        sh "$CLOSED" "$CLOSED_MODE" < "$STAGE/exchange-closed"
}

# The exchange allowlist must come through exactly as it was.
keep_closed_file() {
    if [ -e "$STAGE/exchange-closed" ]; then
        if read_data "$CLOSED" | cmp -s "$STAGE/exchange-closed" -; then
            say "exchange-closed kept as it was ($(grep -c . "$STAGE/exchange-closed") lines)"
        elif put_back_closed; then
            say "exchange-closed had changed during the deploy, so it was put back as it was"
        else
            say "exchange-closed had changed during the deploy and couldn't be put back: look now ($STAGE/exchange-closed is the copy)"
        fi
    elif [ -e "$CLOSED" ] || [ -L "$CLOSED" ]; then
        say "note: exchange-closed appeared during the deploy (the exchange is now closed); left in place"
    fi
}

prune() {
    # shellcheck disable=SC2012
    ls -1t "$BIN".bak-* 2>/dev/null | tail -n +$((KEEP + 1)) | xargs -r rm -f
    # shellcheck disable=SC2012
    # shellcheck disable=SC2016
    as_market sh -c 'ls -1t "$1".before-* 2>/dev/null | tail -n "+$2" | xargs -r rm -f' sh "$DB" $((KEEP + 1)) < /dev/null
    # shellcheck disable=SC2012
    ls -1dt "$(dirname "$STAGE")"/*/ 2>/dev/null | tail -n +11 | xargs -r rm -rf
}

exec 9> /run/orien-market-deploy.lock
flock -n 9 || { say "another Market deploy is running on the server"; finish busy 75; }

for tool in curl flock runuser sha256sum systemctl timeout; do
    command -v "$tool" > /dev/null || { say "$tool is missing on the server"; finish failed 1; }
done
[ -x "$BIN" ] || { say "$BIN isn't there"; finish failed 1; }

id "$SERVICE" > /dev/null 2>&1 || { say "there is no user $SERVICE on the server"; finish failed 1; }
for file in "$DB" "$DB-wal" "$CLOSED"; do
    [ ! -L "$file" ] || { say "$file is a link, which it should never be: look into it first"; finish failed 1; }
done

if [ -e "$CLOSED" ]; then
    CLOSED_MODE=$(stat -c %a "$CLOSED")
    read_data "$CLOSED" > "$STAGE/exchange-closed" ||
        { rm -f "$STAGE/exchange-closed"; say "couldn't read exchange-closed as $SERVICE"; finish failed 1; }
fi
OLD=$(sum "$BIN")
WAS=$(cut -d' ' -f1 "$RECORD" 2>/dev/null)
WAS=${WAS:-unknown}

if [ "$MODE" = rollback ]; then
    # The newest backup that isn't the live program itself (after an
    # automatic rollback, the newest backup is).
    BAK=''
    BACK=''
    # shellcheck disable=SC2012
    while read -r candidate; do
        BACK=$(sum "$candidate")
        [ "$BACK" = "$OLD" ] || { BAK=$candidate; break; }
    done < <(ls -1t "$BIN".bak-* 2>/dev/null)
    [ -n "$BAK" ] || { say "no backup that differs from the live program"; finish failed 1; }
    TO=$(grep -F " backup=$BAK " "$HISTORY" 2>/dev/null | grep -F ' deployed ' | tail -1 | sed -n 's/.* was=\([^ ]*\).*/\1/p')
    TO=${TO:-unknown}
    say "putting back $(basename "$BAK") (commit $TO)"
    STARTED=$(date +%s)
    install_program "$BAK"
    if healthy "$BACK" 60; then
        printf '%s rollback %s\n' "$TO" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$RECORD"
        note_history "rolled-back commit=$TO from=$WAS backup=$BAK"
        say "$(basename "$BAK") is live and answering"
        keep_closed_file
        finish ok 0
    fi
    say "$(basename "$BAK") didn't come up healthy. Last lines from the service:"
    journal_since "$STARTED" 20
    note_history "rollback-failed commit=$TO from=$WAS backup=$BAK"
    keep_closed_file
    finish down 3
fi

# The uploaded program: whole, and able to run here at all.
NEW=$STAGE/orien-market.new
[ "$(sum "$NEW")" = "$WANT" ] || { say "the uploaded program is damaged (checksum differs)"; finish failed 1; }
chmod 755 "$NEW"
"$NEW" --help > /dev/null 2>&1 || { say "the new program doesn't run on this server"; "$NEW" --help 2>&1 | head -3; finish failed 1; }

# Every option the service file passes, the new program must know: it stops at
# once on one it doesn't.
KNOWN=$("$NEW" --help 2>&1)
while read -r option; do
    grep -qE -- "^ +(-[a-zA-Z], )?$option( |$)" <<< "$KNOWN" ||
        { say "the service file passes $option, which this program doesn't know: take it out of /etc/systemd/system/$SERVICE.service first, then systemctl daemon-reload"; finish failed 1; }
done < <(systemctl show -p ExecStart --value "$SERVICE" 2>/dev/null | grep -oE -- '(^| )--[a-z][a-z0-9-]*' | tr -d ' ' | sort -u)

if [ "$OLD" = "$WANT" ]; then
    say "this exact program is already live; nothing to do"
    printf '%s %s %s\n' "$COMMIT" "$REF" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$RECORD"
    finish same 0
fi

# The key the Market seals the secrets of locked sell orders with. Made once,
# here, never replaced, and in no backup: with a copy of the database but not
# this, nobody can hand out their ORN. Without it the Market lists none.
if [ ! -e "$SALE_KEY" ] && [ ! -L "$SALE_KEY" ]; then
    if (umask 077 && head -c 32 /dev/urandom | od -An -vtx1 | tr -d ' \n' > "$SALE_KEY.new") &&
        [ "$(wc -c < "$SALE_KEY.new")" -eq 64 ] && chown "$SERVICE:" "$SALE_KEY.new" && chmod 400 "$SALE_KEY.new" &&
        mv -nT "$SALE_KEY.new" "$SALE_KEY"; then
        say "made the key locked sell orders are sealed with ($SALE_KEY)"
    else
        rm -f "$SALE_KEY.new"
        say "couldn't make $SALE_KEY"
        finish failed 1
    fi
fi

# Backups: the program as orien-market.bak-YYYYMMDD<letter>, the database as
# market.db.before-<commit>-<time>.
DAY=$(date -u +%Y%m%d)
BAK=
for letter in a b c d e f g h i j k l m n o p q r s t u v w x y z; do
    [ -e "$BIN.bak-$DAY$letter" ] || { BAK=$BIN.bak-$DAY$letter; break; }
done
[ -n "$BAK" ] || { say "26 backups today already; clear some first"; finish failed 1; }
cp -p "$BIN" "$BAK" || { say "couldn't back up the program"; finish failed 1; }
say "program backed up as $(basename "$BAK")"

DBBAK=$DB.before-${COMMIT:0:8}-$(date -u +%Y%m%d-%H%M%S)
if [ -e "$DBBAK" ] || [ -L "$DBBAK" ]; then
    say "$DBBAK is already there; clear it first"
    finish failed 1
fi
STARTED=$(date +%s)
if command -v sqlite3 > /dev/null; then
    # SQLite's own backup: a consistent copy while the Market keeps running.
    (umask 077 && as_market sqlite3 -cmd ".timeout 20000" "$DB" ".backup '$DBBAK'" < /dev/null) ||
        { as_market rm -f "$DBBAK"; say "couldn't back up the database"; finish failed 1; }
    say "database backed up as $(basename "$DBBAK") ($(du -h "$DBBAK" | cut -f1))"
    say "installing $COMMIT ($REF)"
    install_program "$NEW"
else
    # Without the sqlite3 tool, copy the database while the Market is stopped.
    systemctl stop "$SERVICE"
    # cp -P copies a link as a link, never what it points to.
    (umask 077 && as_market cp -P "$DB" "$DBBAK" && { [ ! -e "$DB-wal" ] || as_market cp -P "$DB-wal" "$DBBAK-wal"; }) ||
        { say "couldn't back up the database; starting the old program again"; systemctl start "$SERVICE"; finish failed 1; }
    say "database backed up as $(basename "$DBBAK") (copied while stopped)"
    say "installing $COMMIT ($REF)"
    install_program "$NEW"
fi

if healthy "$WANT" 60; then
    say "new program is live and answering ($((SECONDS))s on the server)"
    printf '%s %s %s\n' "$COMMIT" "$REF" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$RECORD"
    note_history "deployed commit=$COMMIT ref=$REF was=$WAS backup=$BAK db=$DBBAK"
    keep_closed_file
    if curl -fsS -m 15 -o /dev/null http://127.0.0.1:7200/api/market/validators 2>/dev/null; then
        say "validators list answers too"
    else
        say "note: the validators list didn't answer (it asks the validators; not a deploy problem by itself)"
    fi
    journal_since "$STARTED" 6
    prune
    finish ok 0
fi

say "the new program didn't come up healthy within 60s. Last lines from the service:"
journal_since "$STARTED" 15
say "putting back $(basename "$BAK")"
install_program "$BAK"
if healthy "$OLD" 60; then
    say "old program is back and answering"
    note_history "rolled-back commit=$COMMIT ref=$REF back-to=$WAS backup=$BAK db=$DBBAK"
    keep_closed_file
    finish rolled-back 2
fi
say "the old program didn't come back healthy either. Last lines from the service:"
journal_since "$STARTED" 25
say "if the new program changed the database, the copy from before is $DBBAK:"
say "  systemctl stop $SERVICE && runuser -u $SERVICE -- sh -c 'umask 077 && cp $DBBAK $DB && rm -f $DB-wal $DB-shm' && systemctl start $SERVICE"
note_history "rollback-failed commit=$COMMIT ref=$REF back-to=$WAS backup=$BAK db=$DBBAK"
keep_closed_file
finish down 3
