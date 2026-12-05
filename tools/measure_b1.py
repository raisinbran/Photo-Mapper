"""Measure the B1 shell: launch time, process-tree memory, frame intervals and network calls.

Linux only (reads /proc). Run under a display, for example:
    xvfb-run -a -s "-screen 0 1280x800x24" python3 tools/measure_b1.py src-tauri/target/release/photo-mapper

Every launch uses a fresh isolated profile under the OS temporary directory. Memory is the sum
over the app process and every descendant (WebKit web and network processes included).
"""

import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time


def descendants(pid):
    children = {}
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            try:
                with open(f"/proc/{entry}/stat") as f:
                    ppid = int(f.read().rsplit(")", 1)[1].split()[1])
                children.setdefault(ppid, []).append(int(entry))
            except (OSError, ValueError, IndexError):
                pass
    out, stack = [], [pid]
    while stack:
        p = stack.pop()
        out.append(p)
        stack.extend(children.get(p, []))
    return out


def tree_memory_mib(pid):
    rss = pss = 0
    names = []
    for p in descendants(pid):
        try:
            with open(f"/proc/{p}/smaps_rollup") as f:
                text = f.read()
            with open(f"/proc/{p}/comm") as f:
                names.append(f.read().strip())
        except OSError:
            continue
        rss += int(re.search(r"^Rss:\s+(\d+)", text, re.M).group(1))
        pss += int(re.search(r"^Pss:\s+(\d+)", text, re.M).group(1))
    return rss / 1024, pss / 1024, names


def launch(binary, bench, trace=None):
    profile = tempfile.mkdtemp(prefix="pm-measure-")
    env = dict(os.environ, PHOTO_MAPPER_PROFILE=profile)
    if bench:
        env["PHOTO_MAPPER_BENCH"] = "1"
    cmd = [binary]
    if trace:
        cmd = ["strace", "-f", "-qq", "-e", "trace=connect", "-o", trace, binary]
    t0 = time.monotonic()
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    return proc, t0, profile


def stop(proc, profile):
    proc.terminate()
    try:
        proc.wait(10)
    except subprocess.TimeoutExpired:
        proc.kill()
    shutil.rmtree(profile, ignore_errors=True)


def bench_run(binary):
    proc, t0, profile = launch(binary, bench=True)
    line = ""
    deadline = t0 + 90
    while time.monotonic() < deadline:
        line = proc.stdout.readline()
        if line.startswith("[pm-metrics]") or not line:
            break
    if not line.startswith("[pm-metrics]"):
        stop(proc, profile)
        raise SystemExit("no metrics line: the map did not become ready")
    metrics = dict(kv.split("=") for kv in line.split()[1:])
    interactive = tree_memory_mib(proc.pid)
    time.sleep(10)
    after_idle = tree_memory_mib(proc.pid)
    stop(proc, profile)
    return metrics, interactive, after_idle


def idle_run(binary, settle=10):
    proc, _, profile = launch(binary, bench=False)
    time.sleep(settle)
    mem = tree_memory_mib(proc.pid)
    stop(proc, profile)
    return mem


def network_run(binary, settle=12):
    trace = tempfile.mktemp(prefix="pm-strace-")
    proc, _, profile = launch(binary, bench=True, trace=trace)
    time.sleep(settle)
    stop(proc, profile)
    with open(trace) as f:
        calls = [l for l in f if "connect(" in l]
    os.unlink(trace)
    inet = [l.strip() for l in calls if "AF_INET" in l]
    return len(calls), inet


def main():
    binary = os.path.abspath(sys.argv[1])
    runs = int(sys.argv[2]) if len(sys.argv) > 2 else 3
    print(f"binary: {binary} ({os.path.getsize(binary) / 1048576:.1f} MiB)")
    launches = []
    for i in range(runs):
        metrics, interactive, after = bench_run(binary)
        launches.append(float(metrics["launch_to_map_ms"]))
        print(f"run {i + 1}: {' '.join(f'{k}={v}' for k, v in metrics.items())}")
        print(f"  memory after pan/zoom: rss={interactive[0]:.0f} MiB pss={interactive[1]:.0f} MiB ({', '.join(sorted(set(interactive[2])))})")
        print(f"  memory 10 s later:     rss={after[0]:.0f} MiB pss={after[1]:.0f} MiB")
    print(f"launch_to_map_ms: first={launches[0]:.0f} median={statistics.median(launches):.0f}")
    rss, pss, names = idle_run(binary)
    print(f"idle (10 s, no interaction): rss={rss:.0f} MiB pss={pss:.0f} MiB ({', '.join(sorted(set(names)))})")
    if shutil.which("strace"):
        total, inet = network_run(binary)
        print(f"connect() calls: {total} total, {len(inet)} to IPv4/IPv6 addresses")
        for line in inet:
            print(f"  {line}")


if __name__ == "__main__":
    main()
