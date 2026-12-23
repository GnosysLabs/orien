#!/usr/bin/env bash
# Builds the Orien miner image for x86 and ARM servers from the Linux builds
# of orien published on orien.network and the network's genesis file, and
# pushes it to oriennetwork/miner. The builds must match their checksums, and
# the checksums must carry the Orien release key's signature, checked with the
# key in this repo (deploy/verify-release), so a taken-over website cannot
# put a program into the image. Needs Rust.
#
#   deploy/docker.sh          build and push
#   deploy/docker.sh --load   build for this machine only, to try locally

set -euo pipefail
cd "$(dirname "$0")/.."

SITE=https://orien.network/downloads
IMAGE=oriennetwork/miner
ORIEN=$(curl -fsS "$SITE/latest")
[[ "$ORIEN" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "$SITE/latest is not a version number" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp docker/miner/Dockerfile docker/miner/entrypoint.sh "$work/"
cp web/public/network/genesis.json "$work/genesis.json"
curl -fsS "$SITE/SHA256SUMS" -o "$work/SHA256SUMS"
curl -fsS "$SITE/SHA256SUMS.sig" -o "$work/SHA256SUMS.sig"
cargo run --quiet --release --locked --manifest-path deploy/verify-release/Cargo.toml -- "$work/SHA256SUMS" ||
    { echo "the published checksums are not signed with the Orien release key" >&2; exit 1; }
for pair in amd64:x86_64 arm64:arm64; do
    arch=${pair%%:*} build="orien-$ORIEN-linux-${pair##*:}.tar.gz"
    curl -fsS "$SITE/$build" -o "$work/$build"
    expected=$(grep " $build\$" "$work/SHA256SUMS" | cut -d ' ' -f 1)
    actual=$(shasum -a 256 "$work/$build" | cut -d ' ' -f 1)
    [ -n "$expected" ] && [ "$expected" = "$actual" ] || { echo "$build does not match its signed checksum" >&2; exit 1; }
    mkdir -p "$work/builds/$arch"
    tar -xzf "$work/$build" -C "$work/builds/$arch" orien
    rm "$work/$build"
done
rm "$work/SHA256SUMS" "$work/SHA256SUMS.sig"

if [ "${1:-}" = "--load" ]; then
    docker buildx build --load -t "$IMAGE:test" "$work"
else
    docker buildx build --platform linux/amd64,linux/arm64 --push \
        --label org.opencontainers.image.source=https://github.com/GnosysLabs/orien \
        --label org.opencontainers.image.description="Orien miner: mine ORN on any Linux server" \
        -t "$IMAGE:$ORIEN" -t "$IMAGE:latest" "$work"
fi
