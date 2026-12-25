#!/usr/bin/env python3
"""Measure one validator under a crowd of connections, on this computer only.

    cargo build --release -p orien-cli
    cargo build --release -p orien-net --example crowd
    crates/net/examples/crowd.py --orien target/release/orien --connections 9000

Makes a test network of one running validator in a temporary folder, starts
it, sends it the crowd (`crowd.rs`, next to this file) and prints what the
validator used and how fast it answered: before the crowd, with every
connection open and quiet, and with all of them asking. Then it stops the
validator and removes the folder.

`--costly 300` adds a second crowd of 300, from other addresses, that sends
certificates with 33 false votes without a pause while the first one asks.
The network then has 33 validators, 32 of them never started: one with fewer
refuses such a certificate without checking a signature. `--costly-with`
makes that second crowd ask something else.

In the table, `+system` is what the system keeps for the validator's threads
and memory on top of its own, `others` the processor time of everything else
on this computer (well under 0.2, or the times mean little), and `dropped` the
new connections the system let go because the validator was slow to take them.
Processor time is in seconds a second: 1 is one core.
"""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time

TICKS = os.sysconf("SC_CLK_TCK")
STAGES = ["before", "opening", "quiet", "asking"]


def arguments():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--orien", required=True, help="the orien program to measure")
    parser.add_argument("--crowd", default="target/release/examples/crowd", help="the crowd program")
    parser.add_argument("--connections", type=int, default=1000)
    parser.add_argument("--processes", type=int, default=1, help="crowd processes to share them out over")
    parser.add_argument("--rate", type=float, default=1000, help="connections opened a second, 0 for all at once")
    parser.add_argument("--quiet", type=float, default=10, help="seconds of silence once all are open")
    parser.add_argument("--hold", type=float, default=60, help="seconds of asking")
    parser.add_argument("--every", type=float, default=5, help="seconds between a connection's requests")
    parser.add_argument("--costly", type=int, default=0, help="connections of the second crowd")
    parser.add_argument("--costly-with", default="--every 0 --false-votes 100", help="its options")
    parser.add_argument("--max-connections", type=int, default=20000)
    parser.add_argument("--max-per-address", type=int, default=256)
    parser.add_argument("--validators", type=int, help="in the genesis file: 1, or 33 with --costly")
    parser.add_argument("--port", type=int, default=27101)
    return parser.parse_args()


def make_network(options, folder):
    """The files of a network whose first validator is the one to run."""
    count = options.validators or (33 if options.costly else 1)
    command = [options.orien, "devnet", "init", "--dir", folder, "--height", "10", "--epoch-seconds", "3600"]
    for place in range(count):
        # The others' addresses are this computer too, where nobody listens.
        command += ["--address", f"127.0.0.{place + 1}:{options.port}"]
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
    # Work shares are judged as on the live network.
    genesis = json.loads((folder / "genesis.json").read_text())
    genesis["randomx"] = {"epoch": 0, "target": (2**64 - 1) // 400_000}
    (folder / "genesis.json").write_text(json.dumps(genesis))


def cpu_of(pid):
    """Seconds of processor time a process has used."""
    fields = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()
    return (int(fields[11]) + int(fields[12])) / TICKS


def cpu_of_all():
    """Seconds this computer's processors have been busy."""
    user, nice, system, _idle, _wait, irq, softirq = map(int, Path("/proc/stat").read_text().split()[1:8])
    return (user + nice + system + irq + softirq) / TICKS


def dropped():
    """New connections this computer dropped as a listener's queue was full."""
    names, values = (line.split() for line in open("/proc/net/netstat") if line.startswith("TcpExt:"))
    return int(values[names.index("ListenOverflows")])


def look(pid, crowds):
    status = dict(line.split(":", 1) for line in Path(f"/proc/{pid}/status").read_text().splitlines())
    kilobytes = lambda name: int(status[name].split()[0])
    threads = int(status["Threads"])
    return {
        "time": time.monotonic(),
        "memory": kilobytes("VmRSS") / 1024,
        # What the system keeps for the process: 16 kB of stack for each
        # thread, and its page tables.
        "system": (threads * 16 + kilobytes("VmPTE")) / 1024,
        "threads": threads,
        "files": len(os.listdir(f"/proc/{pid}/fd")),
        "cpu": cpu_of(pid),
        "crowds": sum(cpu_of(crowd.pid) for crowd in crowds if crowd.poll() is None),
        "all": cpu_of_all(),
        "dropped": dropped(),
        "load": os.getloadavg()[0],
    }


def follow(crowd, at, stage, results):
    """Prints what a crowd prints, and notes the stage it is in."""
    for line in crowd.stdout:
        if line.startswith("{"):
            results[at] = json.loads(line)
            continue
        if line.strip() in STAGES:
            stage[at] = line.strip()
        print(f"[{at}] {line}", end="", flush=True)


def table(samples, held):
    print(f"\n{'':8} {'memory':>9} {'a conn.':>9} {'+system':>9} {'threads':>8} {'files':>7}"
          f" {'CPU s/s':>8} {'crowd':>6} {'others':>7} {'load':>6} {'dropped':>8}")
    rows = {}
    first = samples[0]
    for stage in STAGES:
        seen = [sample for sample in samples if sample["stage"] == stage]
        if not seen:
            continue
        last = seen[-1]
        passed = max(last["time"] - first["time"], 0.001)
        cpu, crowds, everyone = ((last[name] - first[name]) / passed for name in ("cpu", "crowds", "all"))
        most = lambda name: max(sample[name] for sample in seen)
        row = {
            "memory_mb": most("memory"),
            "kb_a_connection": 0 if stage == "before" else (most("memory") - samples[0]["memory"]) * 1024 / held,
            "system_mb": most("system"),
            "threads": most("threads"),
            "files": most("files"),
            "cpu": cpu,
            "crowd_cpu": crowds,
            # Whoever else is at work here disturbs the measurement.
            "others_cpu": everyone - cpu - crowds,
            "load": last["load"],
            "dropped": last["dropped"] - first["dropped"],
        }
        first = last
        rows[stage] = {name: round(value, 3) for name, value in row.items()}
        print(f"{stage:8} {row['memory_mb']:6.0f} MB {row['kb_a_connection']:6.1f} kB {row['system_mb']:6.0f} MB"
              f" {row['threads']:8} {row['files']:7} {cpu:8.2f} {crowds:6.2f} {row['others_cpu']:7.2f}"
              f" {row['load']:6.1f} {row['dropped']:8}")
    return rows


def answers(name, result):
    for stage in STAGES[1:]:
        seen = result[stage]
        times = lambda what: "{median_ms:.1f} / {p99_ms:.1f} / {max_ms:.1f} ms".format(**seen[what])
        print(f"{name} {stage}, {seen['seconds']} s: {seen['open_at_end']} open at its end; refused {seen['refused']},"
              f" failed {seen['failed']}, lost {seen['lost']}, late {seen['late']}")
        for what, count in (("opened", "opened"), ("answers", "answered"), ("made_up", "made up answered"),
                            ("info", "fresh Info")):
            if seen[what]["count"]:
                print(f"    {seen[what]['count']:8} {count:17} {times(what)}")
        if seen["wrong"] or seen["believed"] or seen["no_info"]:
            print(f"    wrong {seen['wrong']}, made up and believed {seen['believed']}, no Info {seen['no_info']}")


def measure(options, folder, running):
    make_network(options, folder)
    address = f"127.0.0.1:{options.port}"
    with open(folder / "log", "w") as log:
        node = subprocess.Popen(
            [options.orien, "node", "--key", folder / "validators/v1.key", "--data", folder / "data",
             "--genesis", folder / "genesis.json", "--no-auto-update",
             "--max-connections", str(options.max_connections), "--max-per-address", str(options.max_per_address)],
            stdout=log, stderr=log)
    running.append(node)
    ping = [options.orien, "ping", address]
    while subprocess.run(ping, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        if node.poll() is not None:
            sys.exit("the validator did not start:\n" + (folder / "log").read_text())
        time.sleep(0.2)

    crowds, stage, results = [], {}, {}

    def send(at, connections, source, *more):
        crowd = subprocess.Popen(
            [options.crowd, "--to", address, "--connections", str(connections), "--first-source", source, *more],
            stdout=subprocess.PIPE, text=True)
        running.append(crowd)
        crowds.append(crowd)
        reader = threading.Thread(target=follow, args=(crowd, at, stage, results))
        reader.start()
        return reader

    samples = []

    def sample(name):
        samples.append({"stage": name, **look(node.pid, crowds)})
        time.sleep(1)

    for _ in range(4):
        sample("before")
    readers = []
    for place in range(options.processes):
        stage[place] = "opening"
        share = (options.connections + place) // options.processes
        readers.append(send(place, share, f"127.{place + 1}.0.1", "--rate", str(options.rate / options.processes),
                            "--quiet", str(options.quiet), "--hold", str(options.hold), "--every", str(options.every)))
    while any(crowd.poll() is None for crowd in crowds[:options.processes]):
        if node.poll() is not None:
            sys.exit("the validator stopped:\n" + (folder / "log").read_text()[-3000:])
        # The stage the last of them is in.
        now = min((stage[place] for place in range(options.processes)), key=STAGES.index)
        if now == "asking" and options.costly and "costly" not in stage:
            stage["costly"] = "opening"
            readers.append(send("costly", options.costly, "127.200.0.1", "--rate", "0", "--quiet", "0",
                                "--hold", str(options.hold), *options.costly_with.split()))
        sample(now)
    for reader in readers:
        reader.join(timeout=options.hold + 30)

    if len(results) < len(crowds):
        sys.exit("a crowd ended early")
    held = max(1, sum(results[place]["asking"]["open_at_end"] for place in range(options.processes)))
    rows = table(samples, held)
    for name, result in results.items():
        answers(f"[{name}]", result)
    print(json.dumps({"validator": rows, "crowds": results}))


def main():
    options = arguments()
    # Stopped from outside, it still cleans up.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    running = []
    with tempfile.TemporaryDirectory(prefix="orien-crowd-") as folder:
        try:
            measure(options, Path(folder), running)
        finally:
            # Only what was started here, by its own process.
            for process in reversed(running):
                process.terminate()
            for process in running:
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    main()
