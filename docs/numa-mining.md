# Testing RandomX on multi-socket Linux hosts

This experiment keeps the existing mining behavior by default. Enable it per process on a
Linux machine with two to eight visible CPU sockets. The binary must include the project’s
patched RandomX dependency. No changes to kernel settings or container privileges are needed.

```sh
cargo build --release --locked -p orien-cli
ORIEN_NUMA=socket ./target/release/orien mine "$ACCOUNT" --threads 256 --no-auto-update
```

Set `ACCOUNT` to the public mining address and choose a thread count within the rental’s CPU
allocation. Stop with Ctrl-C. Omit `ORIEN_NUMA` to use the default path. For a lower-memory
comparison, `ORIEN_NUMA=shared` constructs one dataset across the sockets and pins workers
in the same order. Both options also work with `orien benchmark`.

## What changes

* The miner reads the process CPU affinity mask and Linux topology. It spreads workers
  across sockets, using one logical CPU per physical core before adding SMT siblings.
* In socket mode, setup threads on each socket build a local copy of the same dataset.
  They initialize non-overlapping ranges in parallel. Workers keep the original nonce
  sequence and use the copy assigned to their socket. The validator code is unchanged.
* A full dataset uses about 2,080 MiB, plus a 256 MiB cache and worker scratch space.
  The opt-in path checks for 3 GiB per copy plus 1 GiB of headroom across the host and
  visible cgroup v2 memory limit. Two sockets therefore need 7 GiB available at startup.
  This check does not reserve memory.
* If topology, memory checks or initial socket affinity fail, the miner reports a fallback
  and uses its ordinary path. Worker placement is best effort. The kernel may migrate pages.
  No huge page reservations or changes to NUMA policy are required.

## Checking correctness

On a Linux host with enough memory, run the focused tests with

```sh
cargo test --release --locked -p orien-net --lib miner:: -- --include-ignored
```

The full dataset test deliberately uses 13 uneven slices. It compares five nonces including
zero and the maximum 64-bit value against the validator. The placement test uses an asymmetric
CPU mask with gaps in package and core IDs.

## Rental measurements

The test host was a dual AMD EPYC 7742 with 128 physical cores, 256 logical CPUs, 32 Linux
NUMA nodes and 128 GiB RAM. The container allowed CPUs 0 through 255 with no CPU quota.
The installed Orien 1.11.8 binary matched the release build of revision `5879fc05` byte for byte.
The Linux builds used `cargo zigbuild --locked --release --target x86_64-unknown-linux-gnu.2.17 -p orien-cli`.
All runs used one miner at a time, with updates disabled. They mined live shares on the same account.

Speeds are arithmetic means of the last five complete CLI reports per run, in thousands
of tries per second. Share counts cover all complete reports including warm-up.
The initial comparison used a prototype with the same placement strategy as the final build.

| Initial run | Workers | KH/s | Accepted / submitted |
| --- | ---: | ---: | ---: |
| Installed | 128 | 35.85 | 10 / 10 |
| Socket | 128 | 52.83 | 18 / 18 |
| Installed | 256 | 39.48 | 15 / 15 |
| Shared | 256 | 52.32 | 23 / 23 |
| Socket | 256 | 58.16 | 34 / 34 |

The repeat used the same 79-second window after each miner reported ready. Startup is
elapsed time from process launch to the ready message, including network access, sampled
at 0.3-second intervals. The number of reports can vary with validator response times.

| Repeat, 256 workers | Ready after | KH/s | Accepted / submitted |
| --- | ---: | ---: | ---: |
| Installed | 63.4 s | 44.65 | 25 / 25 |
| Socket | 14.2 s | 57.88 | 26 / 26 |

The final run was 29.6% faster on this measure. Including all complete reports, the
two means were 43.19 and 57.81 KH/s. All seven runs were in epoch 852 on 2026-12-20 UTC.
The final process used about 4.8 GiB resident memory against about 2.5 GiB for the installed
miner. The two large mappings sampled about 12 seconds after the ready message were on nodes 0–15
and 16–31 respectively, matching the socket boundaries. Neither run required a host change.

The installed miner varied more between runs than the socket build. These are short,
sequential tests on one rental. They do not establish long-term rates or ORN earnings.
The finished binary’s SHA-256 was
`a2820e556434ae2cd800ad9a9047cbd06f94b308100426b95f367a040a2abc01`.

## Second experiment — batching RandomX on CPU workers

Set `ORIEN_PIPELINE=1` to run RandomX's first, next and last calls in batches of eight.
The option is independent of socket placement. Leave it unset to use the ordinary
per-nonce call. The native batch wrapper
uses the public RandomX API and builds separately from the upstream source tree.

```sh
ORIEN_NUMA=socket ORIEN_PIPELINE=1 ./target/release/orien mine "$ACCOUNT" --threads 256 --no-auto-update
```

Each worker reuses stack buffers. The native call restores the floating-point environment
before returning to Rust. Workers check for shutdown at the original eight-try boundary.
A winning share can wait for up to seven additional tries before submission. The validator
stays on the single-input path. Test this option on a new machine before relying on it.

Run the offline check without a wallet or network connection using

```sh
cargo test --release --locked -p orien-net --lib randomx_pipeline_comparison -- --ignored --nocapture
```

On an ARM64 Mac on 2026-12-20, the 24 strided results matched both the scalar miner and
the validator, including nonce wraparound. All 2,048 results in the timed portion matched.
The following rates are tries per second for one worker using the same VM and dataset.

| Trial | First mode | Scalar | Pipelined |
| --- | --- | ---: | ---: |
| 1 | Scalar | 521.18 | 602.09 |
| 2 | Pipelined | 595.85 | 583.26 |
| 3 | Scalar | 538.48 | 563.61 |
| 4 | Pipelined | 529.58 | 574.94 |

The median rose from 534.03 to 579.10 tries per second for one worker. These short
trials varied and do not establish a sustained multicore speedup.

### Four-socket Linux trial

The second host had four Xeon E5-4667 v4 sockets and a cgroup quota of 3,600,000 µs per
100,000 µs period. The process could see 144 logical CPUs and had 36 CPUs worth of runtime.
We ran 36 workers in socket mode. Each of the four 2,080 MiB datasets occupied 1,040
two-MiB huge pages on its own NUMA node. All tests used the same Linux binary and account,
with automatic updates off. The first two runs only varied `ORIEN_PIPELINE`.

| Mode | Tries per second in report order | Mean KH/s | Accepted / submitted |
| --- | --- | ---: | ---: |
| Scalar | 8236, 8231, 8500, 8297, 8062, 7971, 8369 | 8.238 | 1 / 1 |
| Batched | 9058, 8938, 8838, 8895, 8639, 9066, 9021 | 8.922 | 8 / 8 |
| Batched, sibling CPUs | 5784, 5814, 5787, 5805, 5820, 5789 | 5.800 | 3 / 3 |

The first comparison showed an 8.3% improvement in epoch 852 on 2026-12-20 UTC.
The third run restricted the process to allowed CPUs 72–143 to try less busy SMT
siblings. That reduced throughput on this host. The first two runs used all allowed
CPUs for placement, with one worker on each of 36 distinct cores. All three used
the same 36-worker limit. Shared host load and the short samples limit generalization.
Accepted shares are reported for validation only, as a few rounds cannot estimate earnings.

Linux binary SHA-256 for this comparison
`6b9b8bceffcc1027247dcf4711836025f220d2eb8eaab817cc57b2fa1ed0656b`.
