#!/usr/bin/env bash
# Builds the static Orien website in web/ and deploys it atomically to
# https://orien.network on cyphers-vps.
#
# Usage, from the repo root:
#   bash deploy/site.sh

set -euo pipefail
cd "$(dirname "$0")/.."

HOST=root@cyphers-vps
DOMAIN=orien.network
WEB_ROOT=/var/www/$DOMAIN
RELEASE=$(date +%Y%m%d-%H%M%S)
SSH="ssh -o BatchMode=yes -o ConnectTimeout=10"

# The orien downloads are not in git: deploy/release.sh builds them into
# web/public/downloads. Deploying from a checkout without them would take
# them off the live site and break the installer.
if [ ! -f web/public/downloads/latest ]; then
    echo "web/public/downloads is missing here, so this deploy would break the orien installer." >&2
    echo "Deploy from the checkout that has it, or copy it in first." >&2
    exit 1
fi

# Nor may a deploy put up older downloads than the live ones. Every checkout
# keeps whatever downloads it last had, and on 19 December 2026 a deploy from
# one still holding 1.11.6 quietly took 1.11.7 off the site for a day. It may
# not drop a file the live downloads have either, such as an older HiveOS
# package, except the builds of another orien version, which release.sh
# replaces.
# ORIEN_DOWNLOADS_ROLLBACK=1 puts older downloads up on purpose.
older_than() {
    local IFS=. i
    local -a a=($1) b=($2)
    for ((i = 0; i < ${#a[@]} || i < ${#b[@]}; i++)); do
        ((10#${a[i]:-0} < 10#${b[i]:-0})) && return 0
        ((10#${a[i]:-0} > 10#${b[i]:-0})) && return 1
    done
    return 1
}
if [ "${ORIEN_DOWNLOADS_ROLLBACK:-0}" != 1 ]; then
    here=$(cat web/public/downloads/latest)
    # One login: the live version on the first line, then every live file.
    live_files=$($SSH "$HOST" "cd '$WEB_ROOT/current/downloads' 2>/dev/null || exit 0; cat latest 2>/dev/null || echo; find . -type f | sed 's|^\./||' | sort") || {
        echo "Could not read the live downloads on $HOST, so this deploy can't check it keeps them." >&2
        exit 1
    }
    if [ -n "$live_files" ]; then
        live=$(printf '%s\n' "$live_files" | head -1)
        live_files=$(printf '%s\n' "$live_files" | tail -n +2)
        if [ -n "$live" ] && older_than "$here" "$live"; then
            echo "web/public/downloads here holds orien $here, but the live site serves $live." >&2
            echo "This deploy would roll orien back. Copy the newest downloads in first (deploy/release.sh makes them)," >&2
            echo "or set ORIEN_DOWNLOADS_ROLLBACK=1 if you mean to go back to $here." >&2
            exit 1
        fi
        # Builds of another version of orien are the only ones it may drop.
        missing=$(cd web/public/downloads && printf '%s\n' "$live_files" \
            | grep -vE "^orien-[0-9][0-9.]*-[a-z0-9_-]+\.(tar\.gz|zip)\$" \
            | cat - <(printf '%s\n' "$live_files" | grep -F "orien-$here-" || true) \
            | while read -r file; do [ -z "$file" ] || [ -e "$file" ] || echo "$file"; done)
        if [ -n "$missing" ]; then
            echo "The live downloads have files this checkout lacks, so this deploy would take them off the site:" >&2
            printf '%s\n' "$missing" | sed 's/^/  /' >&2
            echo "Copy them into web/public/downloads first, or set ORIEN_DOWNLOADS_ROLLBACK=1 to drop them." >&2
            exit 1
        fi
    fi
fi

# The network map page loads the files web/src/lib/netviz.json names. They
# must be the ones in web/public/netviz/, or the map is a blank page. The
# map's publish-to-site.mjs writes both together; commit both together.
for netviz_file in $(grep -oE '"(js|css)": "/netviz/[^"]+"' web/src/lib/netviz.json | sed -E 's|.*/netviz/([^"]+)"|\1|'); do
    if [ ! -f "web/public/netviz/$netviz_file" ]; then
        echo "web/src/lib/netviz.json names /netviz/$netviz_file, which isn't in web/public/netviz/," >&2
        echo "so the network map would be blank. Commit the map's files and netviz.json together." >&2
        exit 1
    fi
done

# The marketplace, the swap board and the privacy page need the marketplace's
# server. MARKETPLACE=1 publishes them, with links to them in the menus;
# without it, they stay off the live site and out of the menus.
MARKETPLACE="${MARKETPLACE:-0}"

# The Portal (orien.network/portal/) is the wallet's pages in a browser. It is
# built fresh from apps/wallet/frontend each time, never kept in git.
echo "Building the Portal into web/public/portal-app/"
(cd apps/wallet/frontend && { [ -d node_modules ] || pnpm install --frozen-lockfile; } && pnpm build:portal)
if [ ! -s web/public/portal-app/portal.js ]; then
    echo "The Portal didn't build, so its link in the menu would lead nowhere." >&2
    exit 1
fi

echo "Building static site in web/"
(cd web && pnpm typecheck && NEXT_PUBLIC_MARKETPLACE="$MARKETPLACE" pnpm build)

if [ "$MARKETPLACE" != 1 ]; then
    rm -rf web/out/marketplace web/out/swap web/out/exchange web/out/privacy
    find web/out \( -name '*marketplace*' -o -name '*.swap.*' -o -name 'swap.*' -o -name '*.exchange.*' -o -name 'exchange.*' -o -name '*privacy*' \) -prune -exec rm -rf {} +
fi

echo "Uploading web/out/ to $HOST:$WEB_ROOT/releases/$RELEASE"
$SSH "$HOST" "mkdir -p '$WEB_ROOT/releases/$RELEASE'"
rsync -az --delete web/out/ "$HOST:$WEB_ROOT/releases/$RELEASE/"

$SSH "$HOST" bash -s -- "$DOMAIN" "$WEB_ROOT" "$RELEASE" <<'REMOTE'
set -euo pipefail
DOMAIN=$1
WEB_ROOT=$2
RELEASE=$3

chmod -R a+rX "$WEB_ROOT/releases/$RELEASE"
# Wallet app downloads and updates live outside the releases, so they
# survive every deploy; apps/wallet/release.sh fills the folder.
mkdir -p "$WEB_ROOT/wallet"
ln -sfn "$WEB_ROOT/wallet" "$WEB_ROOT/releases/$RELEASE/wallet"
# Large media, such as the introduction video, live outside the releases
# too, so a deploy neither uploads nor keeps three copies of them.
mkdir -p "$WEB_ROOT/media"
ln -sfn "$WEB_ROOT/media" "$WEB_ROOT/releases/$RELEASE/media"
ln -sfn "$WEB_ROOT/releases/$RELEASE" "$WEB_ROOT/current"

# Keep the three newest releases.
ls -1dt "$WEB_ROOT"/releases/* | tail -n +4 | xargs -r rm -rf
REMOTE

# First-time nginx + Let's Encrypt setup if the site is not enabled yet.
# Asked in words: a refused login must not pass for "not set up", or this
# would put a fresh config over the live one.
enabled=$($SSH "$HOST" "[ -e /etc/nginx/sites-enabled/$DOMAIN ] && echo yes || echo no") || {
    echo "Live, but could not check nginx on $HOST; it was left as it is." >&2
    enabled=unknown
}
if [ "$enabled" = no ]; then
    echo "Installing nginx site and provisioning TLS certificate for $DOMAIN"
    scp -q deploy/nginx-$DOMAIN.conf "$HOST:/etc/nginx/sites-available/$DOMAIN"
    $SSH "$HOST" "ln -sfn /etc/nginx/sites-available/$DOMAIN /etc/nginx/sites-enabled/$DOMAIN \
        && nginx -t && systemctl reload nginx \
        && certbot --nginx -d $DOMAIN -d www.$DOMAIN --non-interactive --agree-tos --redirect"
fi

echo "Live at https://$DOMAIN ($RELEASE)"
