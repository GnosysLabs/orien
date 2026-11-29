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
if ! $SSH "$HOST" "[ -e /etc/nginx/sites-enabled/$DOMAIN ]"; then
    echo "Installing nginx site and provisioning TLS certificate for $DOMAIN"
    scp -q deploy/nginx-$DOMAIN.conf "$HOST:/etc/nginx/sites-available/$DOMAIN"
    $SSH "$HOST" "ln -sfn /etc/nginx/sites-available/$DOMAIN /etc/nginx/sites-enabled/$DOMAIN \
        && nginx -t && systemctl reload nginx \
        && certbot --nginx -d $DOMAIN -d www.$DOMAIN --non-interactive --agree-tos --redirect"
fi

echo "Live at https://$DOMAIN ($RELEASE)"
