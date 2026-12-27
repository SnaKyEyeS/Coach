#!/usr/bin/env python3
"""Frame rate, CPU and memory for a matrix of runs, into results/bench.jsonl.

Waits while the neighbouring framework-3d spike has programs running, so that
the two never share the GPU during a measurement.

    tools/bench.py GODOT_BINARY [SECONDS]
"""
import json
import os
import pathlib
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "results" / "bench.jsonl"
WORLDS = ["holloway", "larch_climb"]
INTEL, NVIDIA = "0", "1"  # Vulkan device indices on this laptop

# (name, device, renderer, world, extra scene options)
RUNS = []
for w in WORLDS:
    RUNS.append(("full", INTEL, "mobile", w, []))
    RUNS.append(("igpu", INTEL, "mobile", w, ["--quality", "igpu"]))
    RUNS.append(("full", NVIDIA, "mobile", w, []))
    for name, flags in [
        ("msaa0", ["--msaa", "0"]), ("scale0.75", ["--scale", "0.75"]), ("density0.6", ["--density", "0.6"]),
        ("range0.6", ["--range", "0.6"]), ("no-extras", ["--no-extras"]),
    ]:
        RUNS.append((name, INTEL, "mobile", w, flags))
    RUNS.append(("forward+", INTEL, "forward_plus", w, []))


def neighbour_busy():
    found = subprocess.run(["pgrep", "-af", "framework-3d"], capture_output=True, text=True).stdout
    return any("bench.py" not in line and "pgrep" not in line for line in found.splitlines())


def cpu_seconds(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def rss_mb(pid):
    for line in pathlib.Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            return int(line.split()[1]) / 1024
    return 0.0


def run(godot, seconds, name, gpu, method, world, flags):
    while neighbour_busy():
        time.sleep(10)
    args = [godot, "--path", str(ROOT / "harness"), "--rendering-method", method, "--disable-vsync"]
    if method != "gl_compatibility":
        args += ["--gpu-index", gpu]
    args += ["--", "--world", world, "--bench", str(seconds), *flags]
    proc = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    samples, peak, log, result = [], 0.0, [], None
    os.set_blocking(proc.stdout.fileno(), False)
    deadline = time.time() + seconds + 120
    built = False
    while time.time() < deadline:
        line = proc.stdout.readline()
        if line:
            log.append(line)
            built = built or line.startswith("built ")
            if line.startswith("BENCH "):
                result = json.loads(line[6:])
            continue
        if proc.poll() is not None:
            break
        try:
            if built:  # CPU is counted while riding, not while building
                samples.append((time.time(), cpu_seconds(proc.pid)))
            peak = max(peak, rss_mb(proc.pid))
        except (FileNotFoundError, ProcessLookupError):
            pass
        time.sleep(0.5)
    if proc.poll() is None:
        proc.kill()
    disturbed = neighbour_busy()
    if result is None:
        print(name, gpu, method, world, "FAILED\n" + "".join(log[-15:]))
        return
    cores = 0.0
    if len(samples) > 8:
        a, b = samples[4], samples[-2]
        cores = (b[1] - a[1]) / (b[0] - a[0])
    result.update(run=name, rss_peak_mb=round(peak), cpu_cores=round(cores, 2), disturbed=disturbed,
                  load=round(os.getloadavg()[0], 1))
    with OUT.open("a") as f:
        f.write(json.dumps(result) + "\n")
    print(f"{name:13} {result['gpu'][:22]:22} {method:16} {world:8} {result['fps']:6.1f} fps "
          f"p95 {result['ms_p95']:5.1f} ms gpu {result['gpu_ms']:5.1f} cpu {cores:.2f} cores "
          f"rss {peak:.0f} MB load {result['load']}{' DISTURBED' if disturbed else ''}", flush=True)


def main():
    godot = sys.argv[1]
    seconds = float(sys.argv[2]) if len(sys.argv) > 2 else 16
    only = sys.argv[3] if len(sys.argv) > 3 else ""
    OUT.parent.mkdir(exist_ok=True)
    for r in RUNS:
        if only in f"{r[0]} {r[1]} {r[2]} {r[3]}":
            run(godot, seconds, *r)


main()
