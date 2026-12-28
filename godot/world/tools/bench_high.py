#!/usr/bin/env python3
"""What tools/bench_high.sh runs. Each world is held at its dearest place (found
once, at "medium") for every level and size, so that the levels compare. Beside
each figure: the load, the CPU and GPU clocks while it was taken, and whether
they make it valid. Exit code 1 if any figure is missing or invalid."""
import argparse
import csv
import datetime
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = ROOT.parent.parent
OUT_DIR = pathlib.Path(os.environ.get("COACH_BENCH_DIR") or REPO / ".plans" / "world" / "bench")

# name: (renderer, quality, extra harness flags)
LEVELS = {
    "medium": ("mobile", "medium", []),
    "high": ("mobile", "high", []),
    "contact": ("mobile", "high", ["--contact"]),
    "glow": ("mobile", "high", ["--glow-more"]),
    "long": ("mobile", "high", ["--long-shadows"]),
    "shafts": ("forward_plus", "high", []),
}
RIDER = str(round(40 / 3.6, 2))  # 40 km/h, m/s
# Below these a clock is a throttled one and the figure says nothing: the card
# boosts to 2100 MHz and was seen at 600 when hot; 2300 MHz is the CPU's base.
MIN_GPU_MHZ = 1200
MIN_CPU_MHZ = 2300
MAX_LOAD = 4.0  # 1-minute load before a run; the engine itself adds about 1
COOL_C = 75  # the card's temperature to wait for before a run
COOL_WAIT_S = 180
P95_BUDGET_MS = 12.0
COLUMNS = ["world", "level", "size", "at_m", "ms_p50", "ms_p95", "gpu_ms", "max_tris",
           "load", "cpu_mhz", "gpu_mhz", "valid", "budget"]


def nvidia(field):
    out = subprocess.run(["nvidia-smi", f"--query-gpu={field}", "--format=csv,noheader,nounits"],
                         capture_output=True, text=True).stdout
    return float(out.split()[0]) if out.split() else 0.0


def cpu_mhz():
    """The mean of the six fastest cores: idle ones say nothing."""
    found = []
    for path in pathlib.Path("/sys/devices/system/cpu").glob("cpu[0-9]*/cpufreq/scaling_cur_freq"):
        found.append(int(path.read_text()) / 1000)
    top = sorted(found)[-6:]
    return sum(top) / len(top) if top else 0.0


def cool():
    until = time.monotonic() + COOL_WAIT_S
    while time.monotonic() < until and (nvidia("temperature.gpu") > COOL_C or os.getloadavg()[0] > MAX_LOAD):
        time.sleep(5)


def engines():
    count = 0
    for comm in pathlib.Path("/proc").glob("[0-9]*/comm"):
        try:
            count += comm.read_text().startswith(("godot", ".godot"))
        except OSError:
            pass
    return count


class Clocks(threading.Thread):
    """Samples both clocks while the engine runs; `of_drawing` keeps the samples
    taken while the card was at work, which leaves out the world's build."""

    def __init__(self):
        super().__init__(daemon=True)
        self.samples = []
        self.done = threading.Event()

    def run(self):
        while not self.done.wait(0.5):
            out = subprocess.run(["nvidia-smi", "--query-gpu=clocks.sm,utilization.gpu",
                                  "--format=csv,noheader,nounits"], capture_output=True, text=True).stdout
            gpu, busy = (float(v) for v in out.split(","))
            self.samples.append((gpu, busy, cpu_mhz()))

    def of_drawing(self, seconds):
        busy = [s for s in self.samples if s[1] > 20][-int(seconds * 2):]
        if not busy:
            return 0.0, 0.0
        return sum(s[0] for s in busy) / len(busy), sum(s[2] for s in busy) / len(busy)


def run(socket, world, level, size, seconds, extra):
    """One engine: the BENCH line (or None), the clocks and why it is invalid."""
    renderer, quality, flags = LEVELS[level]
    cool()
    load, others = os.getloadavg()[0], engines()
    command = [os.environ["GODOT"], "--path", str(ROOT / "harness"), "--rendering-method", renderer,
               "--display-driver", "wayland", "--gpu-index", "0", "--disable-vsync",
               "--resolution", size, "--", "--world", world, "--quality", quality, *flags,
               "--size", size.replace("x", ","), "--speed", RIDER, "--bench", str(seconds), *extra]
    env = {k: v for k, v in os.environ.items() if k != "DISPLAY"} | {"WAYLAND_DISPLAY": socket}
    clocks = Clocks()
    clocks.start()
    try:
        out = subprocess.run(command, env=env, capture_output=True, text=True, timeout=600).stdout
    except subprocess.TimeoutExpired as late:
        out = (late.stdout or b"").decode(errors="replace")
    clocks.done.set()
    clocks.join()
    gpu, cpu = clocks.of_drawing(seconds)
    lines = [line for line in out.splitlines() if line.startswith("BENCH ")]
    found = json.loads(lines[0][6:]) if lines else None
    why = []
    if not found:
        why.append("no figure")
    if not re.search(r"Using Device #\d+: NVIDIA", out):
        why.append("not on the NVIDIA card")
    if gpu < MIN_GPU_MHZ:
        why.append(f"GPU under {MIN_GPU_MHZ} MHz")
    if cpu < MIN_CPU_MHZ:
        why.append(f"CPU under {MIN_CPU_MHZ} MHz")
    if load > MAX_LOAD or others:
        why.append(f"busy machine (load {load:.1f}, {others} other engines)")
    return found, {"load": f"{load:.1f}", "cpu_mhz": round(cpu), "gpu_mhz": round(gpu),
                   "valid": "INVALID: " + ", ".join(why) if why else "yes"}


def compositor(scratch):
    """A headless weston of our own; returns (process, socket name)."""
    socket = f"bench-high-{os.getpid()}"
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY")}
    process = subprocess.Popen(
        [f"{os.environ['WESTON']}/bin/weston", "--backend=headless", "--renderer=gl", f"--socket={socket}",
         "--width=2560", "--height=1440", "--idle-time=0"],
        env=env, stdout=open(scratch / "weston.log", "w"), stderr=subprocess.STDOUT)
    ready = pathlib.Path(os.environ["XDG_RUNTIME_DIR"]) / socket
    for _ in range(100):
        if ready.exists():
            return process, socket
        time.sleep(0.1)
    process.terminate()
    sys.exit(f"weston did not start: {scratch / 'weston.log'}")


def main():
    parser = argparse.ArgumentParser(prog="tools/bench_high.sh")
    parser.add_argument("--worlds", help="comma separated; default: every world")
    parser.add_argument("--levels", default=",".join(LEVELS), help=f"of {', '.join(LEVELS)}")
    parser.add_argument("--sizes", default="2560x1440,1920x1080")
    parser.add_argument("--places", type=int, choices=[1, 2], default=1,
                        help="2: the route's first capture point too")
    parser.add_argument("--seconds", type=int, default=6, help="length of each pass (default 6)")
    parser.add_argument("--out", help="Markdown file; the CSV goes beside it")
    args = parser.parse_args()
    worlds = args.worlds.split(",") if args.worlds else sorted(p.parent.name for p in ROOT.glob("worlds/*/world.gd"))
    levels = args.levels.split(",")
    if unknown := set(levels) - set(LEVELS):
        sys.exit(f"unknown level: {', '.join(unknown)}")

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    now = datetime.datetime.now()
    out = pathlib.Path(args.out).resolve() if args.out else OUT_DIR / f"high-{now:%Y-%m-%d-%H%M}.md"
    head = [f"# Levels on the NVIDIA card, {now:%Y-%m-%d %H:%M}", "",
            f"Held at each world's dearest place at \"medium\" (and a capture point with --places 2), {args.seconds} s, "
            f"40 km/h, vsync off, off-screen. Budget: p95 {P95_BUDGET_MS:g} ms. A row counts only if `valid` is yes: "
            f"GPU at least {MIN_GPU_MHZ} MHz, CPU at least {MIN_CPU_MHZ} MHz, load at most {MAX_LOAD:g}, no other engine.",
            "", "| " + " | ".join(COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
    out.write_text("\n".join(head) + "\n")
    print("\n".join(head), flush=True)
    bad = 0
    with tempfile.TemporaryDirectory() as tmp, open(out.with_suffix(".csv"), "w", newline="") as f:
        scratch = pathlib.Path(tmp)
        table = csv.DictWriter(f, COLUMNS)
        table.writeheader()

        def row(world, level, size, found, taken):
            nonlocal bad
            bad += taken["valid"] != "yes"
            r = {"world": world, "level": level, "size": size, **taken}
            if found:
                r |= {k: f"{found[k]:.1f}" for k in ("ms_p50", "ms_p95", "gpu_ms")}
                r |= {"at_m": int(found["at_m"]), "max_tris": int(found["max_tris"])}
                if taken["valid"] == "yes":
                    r["budget"] = "within" if found["ms_p95"] <= P95_BUDGET_MS else "OVER"
            line = "| " + " | ".join(str(r.get(c, "")) for c in COLUMNS) + " |"
            print(line, flush=True)
            with open(out, "a") as md:
                md.write(line + "\n")
            table.writerow(r)
            f.flush()

        process, socket = compositor(scratch)
        try:
            for world in worlds:
                # Finds the dearest place; its own figure is not kept.
                found, _ = run(socket, world, "medium", "2560x1440", args.seconds,
                               ["--worst", str(scratch / "worst.json")])
                if not found:
                    row(world, "medium", "2560x1440", None, {"valid": "INVALID: no worst place"})
                    continue
                places = [found["at_m"]]
                if args.places == 2:
                    card = json.loads((ROOT / "worlds" / world / "route.json").read_text())
                    places.append(card["capture"][0]["at"])
                for at in places:
                    for size in args.sizes.split(","):
                        for level in levels:
                            row(world, level, size, *run(socket, world, level, size, args.seconds,
                                                         ["--from", str(at)]))
        finally:
            process.terminate()
            process.wait()
    print(f"\nwritten {out} and {out.with_suffix('.csv')}; {bad} invalid")
    sys.exit(1 if bad else 0)


main()
