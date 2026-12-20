# RandomX memory placement on Linux

Extra dataset copies are opt-in. Enable memory placement per process on a
Linux machine with one to eight visible CPU sockets. The binary must include the project’s
patched RandomX dependency. No changes to kernel settings or container privileges are needed.

```sh
cargo build --release --locked -p orien-cli
ORIEN_NUMA=socket ./target/release/orien mine "$ACCOUNT" --threads 256 --no-auto-update
```

Set `ACCOUNT` to the public mining address and choose a thread count within the rental’s CPU
allocation. Stop with Ctrl-C. Omit `ORIEN_NUMA` to use the default path. For a lower-memory
comparison, `ORIEN_NUMA=shared` constructs one dataset across the sockets and pins workers
in the same order. On a single-socket machine with multiple NUMA nodes, socket mode
builds one dataset in parallel across the socket. To test one full copy per visible
NUMA node, try `ORIEN_NUMA=node`. This mode supports up to eight nodes and can use
much more memory. The same environment settings also work with `orien benchmark`.

## What changes

* The miner reads the process CPU affinity mask and Linux topology. It spreads workers
  across sockets, using one logical CPU per physical core before adding SMT siblings.
* In socket mode, setup threads on each socket build a local copy of the same dataset.
  They initialize non-overlapping ranges in parallel. Workers keep the original nonce
  sequence and use the copy assigned to their socket. The validator code is unchanged.
* A full dataset uses about 2,080 MiB, plus a 256 MiB cache and worker scratch space.
  The opt-in path checks for 3 GiB per copy plus 1 GiB of headroom across the host and
  visible cgroup v2 memory limit. Two copies require 7 GiB available at startup,
  while eight copies require 25 GiB. This check does not reserve memory.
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

## Batching RandomX on CPU workers

Orien 1.11.9 and Wallet 2.3.0 run RandomX in batches of eight by default on x86-64 Linux.
Set `ORIEN_PIPELINE=0` to use the ordinary per-nonce call or `ORIEN_PIPELINE=1` to
enable batching on other platforms. This is independent of socket placement. The native batch wrapper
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

### Single-socket Linux trial with eight NUMA nodes

The EPYC 7C13 host exposed 64 physical cores, 128 logical CPUs and eight NUMA nodes
with 8 physical cores each. Its cgroup allowed all 128 CPUs with no CPU quota. The
following short runs used the same account in epoch 852 on 2026-12-20 UTC. Means
include all complete reports after initialization. The first run also synchronized
a fresh checkpoint history, so startup times are not directly comparable.

| Placement | Workers | Tries per second in report order | Mean KH/s | Accepted / submitted |
| --- | ---: | --- | ---: | ---: |
| Socket, scalar | 128 | 32009, 32286, 32405, 32437, 32447, 32405 | 32.332 | 2 / 2 |
| Socket, batched | 128 | 33303, 33698, 33431, 33346, 33396, 33463 | 33.440 | 13 / 13 |
| Socket, batched | 64 | 21482, 22650, 22409, 21583, 21391 | 21.903 | 9 / 9 |
| Node, batched | 128 | 34987, 34785, 34690, 34704, 34798, 34752 | 34.786 | 12 / 12 |

With 128 workers, batching improved the one-copy mean by 3.4%. The eight-copy
experiment added 4.0% over the one-copy batched run, for a combined gain of 7.6%.
Process resident memory increased from about 2.3 GiB to 18.3 GiB. The memory maps
showed a dataset's worth of pages on each node. No CPU throttling was reported.
These measurements cover one host and a single epoch. The extra memory cost may
outweigh the benefit on smaller hosts.

The first three trials used the single-socket build with SHA-256
`febe2ec0a20259163592b01ab6d603926cc2ba59c9281eefd9a476e099d862d6`.
The fourth added discovery of per-CPU node IDs with SHA-256
`6ec7bfe47ff9f6c458b62aef4d04e568a007c283be76fe61302eed96e60cbbb6`.

### Dual EPYC 7B12 with eight NUMA nodes and preallocated huge pages

On 2026-12-20 UTC the Linux host exposed two 64-core CPUs, 256 logical CPUs, eight
NUMA nodes, no cgroup CPU quota and 9,601 free 2 MiB huge pages. The trial used
the same per-node-capable Linux binary as the preceding trial, with batching enabled.
No host settings changed. All runs mined for the same account, sequentially.

Each full copy occupied 1,040 huge pages for the dataset and 128 for the cache.
With eight copies and 256 worker scratchpads the process used 9,600 huge pages
(18.75 GiB). The memory maps placed each dataset on its own node in node mode,
while the two datasets in socket mode landed on nodes 0 and 4. The benchmark
therefore compares different working sets and different memory placement.

| Placement | Workers | Tries per second in report order | Mean KH/s | Accepted / submitted |
| --- | ---: | --- | ---: | ---: |
| Node | 256 | 80579, 80951, 80789, 80973, 80503, 81026, 80825 | 80.807 | 24 / 27 |
| Socket | 256 | 19353, 19397, 19288, 19338, 19343, 19341 | 19.343 | 6 / 6 |
| Node | 128 | 61082, 61185, 60975, 60724, 60767 | 60.947 | 10 / 10 |
| Node, repeat | 256 | 80920, 80353, 81179, 80686, 81196, 80869, 81063, 80909, 81298 | 80.941 | 27 / 27 |

The first run crossed from epoch 852 to 853. Three shares were not accepted near
the transition and the CLI reported a share limit. The miner rebuilt the datasets and
resumed without intervention. All 53 shares reported during epoch 853 across the four
runs were accepted. No cgroup CPU throttling occurred. These are short-run measurements,
not a guarantee of long-term earnings.
