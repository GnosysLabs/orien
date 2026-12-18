#!/bin/sh
# Mines for the ORN address given, with any of `orien mine`'s options after it.
if [ -z "$1" ] || [ "$1" = "--help" ]; then
    echo "Give the ORN address to be paid: docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS"
    echo "Options after the address: --cpu PERCENT or --threads N to use less of the processor."
    echo "Add --pair YOUR_CODE to show this machine in Orien Wallet's Your rigs (the code is under Mining, Your rigs, Add a rig)."
    exit 1
fi
case "$1" in
    *[!0-9a-fA-F]*) echo "That is not an ORN address (64 letters and digits, 0-9 and a-f): $1"; exit 1 ;;
esac
[ ${#1} -eq 64 ] || { echo "That is not an ORN address (64 letters and digits, 0-9 and a-f): $1"; exit 1; }
exec /opt/orien/orien mine "$@"
