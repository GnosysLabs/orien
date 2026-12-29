# Validator connectivity and participation

A reply to Market proves that one client connected from one network. It does not measure the share of all wallets that can connect. The directory uses the statements included in each checkpoint to measure participation over the last 24 checkpoints. A validator that downloads a checkpoint later does not get credit for contributing to it.

## Check a running validator

Run this on the validator host under the account that runs the service. The running node and the command both need a build with health reporting.

```sh
orien validator health
```

Use `orien validator health --data /home/orien/data` for a specific node. Give it the same data directory you passed to `orien node`. The command looks in the current folder, the usual data folders and the standard Linux service paths. If several match, it lists them and asks you to choose. Never start a second instance to get a report.

The first lines show the running version, listening address, epoch, advertised address when available, open connections, peak load and refusals over roughly the last minute. On Linux, compare open files, per-user tasks and service task limits with the estimates. Warnings identify the settings to inspect. A refusal from one IP can be a traffic limit working as intended. Check the traffic pattern before raising limits.

The node saves a private snapshot in its data folder every five seconds. A stopped node, missing report or report older than 15 seconds produces an error. The command does not need the signing key or a management port.

For a staked validator on the live network, the command fetches the public directory and matches the current epoch, operator and advertised address locally. Only independent observations from the last two minutes count. Missing data means public access is unknown. Use `--offline` to skip the lookup. A local report cannot prove that an outside wallet can connect.

| Exit code | Meaning |
| --- | --- |
| 0 | No warnings in the available checks. Public access can still be unknown. |
| 1 | No usable local report. Check the service, version, data path and permissions. |
| 2 | At least one warning. Read the cause and suggested checks. |

## Reading the wallet

Miners' reports come with their work shares, which start over at each checkpoint. The Market keeps the last count of the hour before and sends that, until the hour under way has seen more shares. It goes out as `operator_reports`, which wallets show only to the validator's operator. Wallets up to 2.9.3 read `miner_reports` and put a warning on everyone's card, so nothing is sent by that name.

- **Miners who can't reach it** counts miners, not shares. A miner is an account other than the validator's own whose shares carry at least 10 reports this epoch, and it counts as unable to reach the validator when most of its own reports name it (`Tally::miners` in `crates/net/src/reach.rs`). Healthy validators sit at 0 or 1 such miner, since some miners fail to connect now and then wherever they mine from. Only the operator sees it, on the validator's Manage page, with a line on what to check: a bad internet route, which is no fault of the validator's, or a server running out of connections. The count is marked from 1 miner in 20 (5%), with at least 2 miners, or whenever it is reported out of reach. Validator cards never show it. Hovering over the count shows the reports behind it: one per share, so one miner can make many.
- **Miner reports of failed connections** is what the wallet shows instead when the Market does not send miner counts (releases before them), or before any account has made 10 reports this epoch. It counts reports in other accounts' shares, so its percentage is not a percentage of people. It is marked from 1 report in 20 once there are at least 100 reports, or when it is reported out of reach.
- What miners report never costs a validator its pay, its vote or its place in the staking directory (from orien 1.13.4): a bad route between them is no fault of the validator.
- **External checks answered** counts matching-network replies to fresh connections. **Up-to-date replies** counts how many of those replies match the current epoch. No samples means unknown. The directory's own check is separate.
- A single failed outside check is shown as a warning. Two independent checks without current replies, a different epoch reported to Market, or a suspended voting weight fail the staking directory checks. None of these new observations change consensus, validator rewards or existing delegations.

## Independent checks

Build the observer with `cargo build --locked --release -p orien-net --example public_probe`. On each of up to three trusted hosts outside the validators’ networks, run it once a minute as an unprivileged user. Use separate providers or networks and accurate clocks. Each observer needs a verified public genesis file and a private scratch directory. It needs no wallet or validator key.

```sh
umask 077
target/release/examples/public_probe web/public/network/genesis.json "$HOME/observer.head"
```

It follows the chain, tests public numeric committee endpoints with new wallet Info requests, and prints JSON. Use authenticated transport to collect each observer's stdout into a temporary file and atomically rename it to `probe-1.json`, `probe-2.json` or `probe-3.json` in a directory readable by Market. Set `ORIEN_PUBLIC_PROBES` to that directory. Assign exactly one slot to each network. Do not copy one sample into multiple slots. A compromised collector can mislead the staking directory. Keep the directory out of the web root, restrict writes to trusted collectors, and never accept reports from public requests.

The reader ignores future, malformed, oversized, wrong-network, wrong-epoch and older-than-two-minute samples. At least one endpoint must have given a current response for a sample to count. A complete observer outage therefore cannot flag every validator. Market refreshes its directory at most once a minute. An unavailable or incomplete share scan produces no count.

## Operator troubleshooting

Each observer records the reason for a missing reply in `failures`. A refusal means the connection was rejected. A reset or close means the connection ended before a complete answer arrived. A timeout means the request ran out of time. A wrong-network or unexpected reply means the endpoint responded but did not provide usable Orien information. Compare those observations with the node counters for the same minute. These labels alone cannot identify the cause and never affect the weight of a report.

The validator prints a prominent warning to standard error when it refuses connections or encounters socket errors. In an interactive terminal the heading is white on red unless color is disabled. For a service, check its journal. The node checks once per second and groups additional events into at most one warning per minute. Warning counts cover new events only. A quiet interval with no warning does not prove that outside wallets can connect.

On Linux, the validator checks open file and task limits at startup and every five minutes. Separate warnings give the current limit, the estimated capacity for the configured connections, and the setting to inspect. Check `LimitNOFILE` for open files, `LimitNPROC` for per-user tasks, and `TasksMax` for the service or its parent group. The estimates include a reserve. Connections need one open file each and no threads of their own. The node never raises any setting automatically.

The regular connection log still appears each minute. Open and peak are gauges. Other counters are cumulative since the last start, so compare successive lines.

- Rising total_limit means new connections hit the configured total. Rising per_ip_limit with spare capacity suggests many clients behind one public address.
- wallet_probe_refused counts a wallet-style opening request that would have been refused at capacity even though the peer has a validator address.
- Check file limits for accept errors. The startup warning estimates one file per connection. Check the service and parent cgroups before increasing capacity.
- Timeouts include ordinary idle clients. An isolated timeout is not evidence of overload. If the counters are flat during an outage, compare the advertised endpoint, epoch, node version, routing, and firewall rules.

## Connections between validators

From orien 1.13.6 on, a validator times the connections it makes to each of the others anyway, about one a second. No traffic is sent for it. For every minute it keeps, for each other validator: how many it tried, how many failed, the middle time to open one, the middle time until the answer began, and on Linux how many packets had to be sent again. The last hour is kept in memory and is gone after a restart.

Whoever asks a validator gets these numbers (`Request::Links`), so they are public, for every validator on this release, whoever runs it. They are not signed, and a validator could make them up. They are for showing on the network map only: pay, votes, stake and checkpoints never depend on them (`crates/net/src/node/links.rs`).

## Rehearsal

Run `cargo test --locked -p orien-net --test devnet scale::committees -- --ignored --exact --nocapture` separately from other network tests. The harness uses temporary keys and loopback sockets. With 8 clients and committees of 8, 16 and 33 processes, 52 payments per size settled with matching balances and every first checkpoint closed in round zero. Median latencies in one run were 84, 142 and 308 ms. The 95th percentiles were 108, 147 and 438 ms.

The first 33-node trial exhausted the shared local ephemeral port pool. The successful run reused monitoring connections and spaced background sync requests four seconds apart between closes. It is not a production throughput estimate. Separate tests exercise floods, refused wallet connections, loss of rewards and recovery. Internet latency, regional partitions and thousands of simultaneous clients remain unmeasured.

## Optional Linux collector

The supplied systemd timer templates are opt-in. Keep the observer login and key separate from the Market service. Give the local `orien-probe` user a private SSH configuration outside the directory shared with Market. Define `orien-probe-1` through `orien-probe-3` for the actual independent hosts, pin their host keys and restrict each key on the remote end to the observer command. Never deploy a signing key to an observer.

Install the collector at `/usr/local/lib/orien-probe/collect-validator-probe.sh` and the service and timer from `deploy/`. Start only the configured timer instances. The service creates `/var/lib/orien-probe` with read access for the Market group. Set `ORIEN_PUBLIC_PROBES=/var/lib/orien-probe` for Market after checking the local snapshots. Stop the timers and remove the Market environment setting to disable collection. The manual GitHub check is a diagnostic only and cannot write into Market.
