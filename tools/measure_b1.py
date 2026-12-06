"""Measure the B1 shell: launch time, process-group memory, frame intervals and network use.

Linux, under a display:
    xvfb-run -a -s "-screen 0 1280x800x24" python3 tools/measure_b1.py src-tauri/target/release/photo-mapper
macOS (quit Safari and other WebKit apps first so their helpers are not counted):
    python3 tools/measure_b1.py src-tauri/target/release/photo-mapper

Set PM_FIXTURES=10000 to measure a larger synthetic catalogue (1 to 20000; anything else
means 1,000).

Every launch uses a fresh isolated profile under the OS temporary directory. Memory is the sum
over the app and its WebView helpers. Linux: the app and every descendant, RSS and PSS from
/proc. macOS: WebKit runs as XPC services owned by launchd, not the app, so the app's helpers
are the com.apple.WebKit processes that appeared after launch; RSS from ps, and phys_footprint
(what Activity Monitor calls Memory) from the footprint tool when it is installed.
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

# The app reports after the map is ready, 5 s of panning, and the filter samples. Each of the 10 filter
# samples can spend up to 5 s waiting to settle and 5 s waiting for the map to settle again, so the
# worst case is about 115 s of app time before the line prints; leave room for launch.
DEADLINE_S = 150
IS_MAC = sys.platform == "darwin"
_webkit_before = set()


def ps_table():
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,comm="], capture_output=True, text=True).stdout
    rows = []
    for line in out.splitlines():
        parts = line.split(None, 3)
        if len(parts) == 4 and parts[0].isdigit():
            rows.append((int(parts[0]), int(parts[1]), int(parts[2]), parts[3]))
    return rows


def webkit_pids():
    return {pid for pid, _, _, comm in ps_table() if "com.apple.WebKit" in comm}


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


def mac_group(pid):
    rows = ps_table()
    children = {}
    for p, ppid, _, _ in rows:
        children.setdefault(ppid, []).append(p)
    group, stack = set(), [pid]
    while stack:
        p = stack.pop()
        group.add(p)
        stack.extend(children.get(p, []))
    group |= {p for p, _, _, comm in rows if "com.apple.WebKit" in comm and p not in _webkit_before}
    return [(p, rss, comm) for p, _, rss, comm in rows if p in group]


def mac_memory_mib(pid):
    procs = mac_group(pid)
    rss = sum(r for _, r, _ in procs) / 1024
    names = [os.path.basename(c) for _, _, c in procs]
    footprint = None
    if shutil.which("footprint"):
        text = subprocess.run(["footprint", *[str(p) for p, _, _ in procs]],
                              capture_output=True, text=True).stdout
        units = {"B": 1 / 1048576, "KB": 1 / 1024, "MB": 1, "GB": 1024}
        found = re.findall(r"phys_footprint:\s*([\d.]+)\s*(B|KB|MB|GB)", text)
        if found:
            footprint = sum(float(v) * units[u] for v, u in found)
    return rss, footprint, names


def tree_memory_mib(pid):
    if IS_MAC:
        return mac_memory_mib(pid)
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
    # Synthetic point count for this isolated profile; the app default is 1,000.
    if os.environ.get("PM_FIXTURES"):
        env["PHOTO_MAPPER_FIXTURES"] = os.environ["PM_FIXTURES"]
    if bench:
        env["PHOTO_MAPPER_BENCH"] = "1"
    cmd = [binary]
    if trace:
        cmd = ["strace", "-f", "-qq", "-e", "trace=connect", "-o", trace, binary]
    global _webkit_before
    if IS_MAC:
        _webkit_before = webkit_pids()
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


def expected_points(want):
    """Points the app should load: PM_FIXTURES when valid (1 to 20000), else its default of 1,000.

    The app ignores a bad value, so a run must not be reported as the size that was asked for.
    """
    m = re.fullmatch(r"\+?([0-9]+)", want.strip()) if want else None
    n = int(m.group(1)) if m else 0
    return n if 1 <= n <= 20000 else 1000


def bench_run(binary):
    proc, t0, profile = launch(binary, bench=True)
    try:
        line = read_metrics(proc, t0 + DEADLINE_S)
        if line is None:
            raise SystemExit(f"no metrics line within {DEADLINE_S} s: the map did not become ready")
        metrics = dict(kv.split("=") for kv in line.split()[1:])
        expected = expected_points(os.environ.get("PM_FIXTURES"))
        if int(metrics.get("points", -1)) != expected:
            raise SystemExit(f"app loaded {metrics.get('points')} points, expected {expected}: check PM_FIXTURES")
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


def fmt(mem):
    rss, second, _ = mem
    label = "footprint" if IS_MAC else "pss"
    value = "unavailable" if second is None else f"{second:.0f} MiB"
    return f"rss={rss:.0f} MiB {label}={value}"


def mac_sockets(binary, settle=12):
    """Open internet sockets of the app group after load: a snapshot, weaker than tracing."""
    proc, _, profile = launch(binary, bench=True)
    try:
        time.sleep(settle)
        pids = ",".join(str(p) for p, _, _ in mac_group(proc.pid))
        out = subprocess.run(["lsof", "-nP", "-a", "-i", "-p", pids], capture_output=True, text=True).stdout
        return [l for l in out.splitlines()[1:] if l.strip()]
    finally:
        stop(proc, profile)


def main():
    binary = os.path.abspath(sys.argv[1])
    runs = int(sys.argv[2]) if len(sys.argv) > 2 else 3
    print(f"binary: {binary} ({os.path.getsize(binary) / 1048576:.1f} MiB)")
    launches = []
    for i in range(runs):
        metrics, interactive, after = bench_run(binary)
        launches.append(float(metrics["launch_to_map_ms"]))
        print(f"run {i + 1}: {' '.join(f'{k}={v}' for k, v in metrics.items())}")
        print(f"  memory after pan/zoom: {fmt(interactive)} ({', '.join(sorted(set(interactive[2])))})")
        print(f"  memory 10 s later:     {fmt(after)}")
    print(f"launch_to_map_ms: first={launches[0]:.0f} median={statistics.median(launches):.0f}")
    idle = idle_run(binary)
    print(f"idle (10 s, no interaction): {fmt(idle)} ({', '.join(sorted(set(idle[2])))})")
    if IS_MAC:
        sockets = mac_sockets(binary)
        print(f"open internet sockets after load (lsof snapshot): {len(sockets)}")
        for line in sockets:
            print(f"  {line}")
    elif shutil.which("strace"):
        total, inet = network_run(binary)
        print(f"connect() calls: {total} total, {len(inet)} to IPv4/IPv6 addresses")
        for line in inet:
            print(f"  {line}")


if __name__ == "__main__":
    main()
