"""Measure the B1 shell: launch time, process-tree memory, frame intervals and network calls.

Linux only (reads /proc). Run under a display, for example:
    xvfb-run -a -s "-screen 0 1280x800x24" python3 tools/measure_b1.py src-tauri/target/release/photo-mapper

Every launch uses a fresh isolated profile under the OS temporary directory. Memory is the sum
over the app process and every descendant (WebKit web and network processes included).
"""

import os
import re
import selectors
import signal
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

DEADLINE_S = 90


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
    try:
        # Own session, so stop() can end the WebKit helper processes too.
        proc = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                text=True, start_new_session=True)
    except BaseException:
        shutil.rmtree(profile, ignore_errors=True)
        raise
    return proc, t0, profile


def stop(proc, profile):
    try:
        os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(10)
    except ProcessLookupError:
        pass
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, signal.SIGKILL)
        proc.wait()
    finally:
        proc.stdout.close()
        shutil.rmtree(profile, ignore_errors=True)


def read_metrics(proc, deadline):
    """Returns the metrics line, or None when the app exits or the deadline passes."""
    sel = selectors.DefaultSelector()
    sel.register(proc.stdout, selectors.EVENT_READ)
    buffered = ""
    try:
        while True:
            left = deadline - time.monotonic()
            if left <= 0 or not sel.select(timeout=left):
                return None
            chunk = os.read(proc.stdout.fileno(), 4096).decode(errors="replace")
            if not chunk:
                return None
            buffered += chunk
            *lines, buffered = buffered.split("\n")
            for line in lines:
                if line.startswith("[pm-metrics]"):
                    return line
    finally:
        sel.close()


def bench_run(binary):
    proc, t0, profile = launch(binary, bench=True)
    try:
        line = read_metrics(proc, t0 + DEADLINE_S)
        if line is None:
            raise SystemExit(f"no metrics line within {DEADLINE_S} s: the map did not become ready")
        metrics = dict(kv.split("=") for kv in line.split()[1:])
        interactive = tree_memory_mib(proc.pid)
        time.sleep(10)
        after_idle = tree_memory_mib(proc.pid)
        return metrics, interactive, after_idle
    finally:
        stop(proc, profile)


def idle_run(binary, settle=10):
    proc, _, profile = launch(binary, bench=False)
    try:
        time.sleep(settle)
        return tree_memory_mib(proc.pid)
    finally:
        stop(proc, profile)


def network_run(binary, settle=12):
    trace = tempfile.mktemp(prefix="pm-strace-")
    proc, _, profile = launch(binary, bench=True, trace=trace)
    try:
        time.sleep(settle)
    finally:
        stop(proc, profile)
    try:
        with open(trace) as f:
            calls = [l for l in f if "connect(" in l]
    finally:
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
