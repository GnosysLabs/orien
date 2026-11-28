# Orien miner

Mine ORN, the Orien cryptocurrency, on any Linux server, x86 or ARM.

```
docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS
```

It mines on every core, starts again after a restart, and keeps itself up to date with each release signed with the Orien release key.

- Use half the processor: add `--cpu 50` after the address (a percentage), or `--threads 4` for a number of cores.
- See how it's doing: `docker logs -f orien`
- Stop mining: `docker rm -f orien`

It needs about 2.5 GB of memory for full speed; with less, it mines in a slower mode.

No ORN address yet? Get Orien Wallet at https://orien.network/try/ and copy the address it shows.

More: https://orien.network/advanced/#docker · Source: https://github.com/GnosysLabs/orien/tree/main/docker/miner
