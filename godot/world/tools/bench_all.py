#!/usr/bin/env python3
"""What tools/bench_all.sh runs. For each world and tier: a start from nothing
(no geometry cache), a cached start, then the worst place of the lap and the
whole lap. A row taken while the machine was busy says so."""
import argparse
import csv
import datetime
import fcntl
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = ROOT.parent.parent
OUT_DIR = pathlib.Path(os.environ.get("COACH_BENCH_DIR") or REPO / ".plans" / "spikes" / "world-godot" / "bench")
GODOT = os.environ["GODOT"]
ENGINE = ["--rendering-method", "mobile", "--gpu-index", "0"]
TIERS = ["full", "igpu"]
RIDER = str(round(40 / 3.6, 2))  # 40 km/h, m/s
QUIET_LOAD = 1.5
BUDGET = {"ms_p95": 12, "max_draws": 1200, "max_tris": 3_000_000, "instances": 300_000}
# Seconds from engine start to the first frame.
START_BUDGET = {"cached": 5.0, "nothing": 30.0}
SCENE = []  # arguments for every windowed run
COLUMNS = ["world", "tier", "pass", "at_m", "ms_p50", "ms_p95", "ms_p99", "gpu_ms", "max_draws",
           "max_tris", "instances", "start_cached_s", "start_nothing_s",
           "longest_10s_cached_ms", "longest_10s_nothing_ms", "load", "other_engines",
           "quiet", "budget"]


def engines():
    """Godot processes now running (ours have all ended when this is asked)."""
    count = 0
    for comm in pathlib.Path("/proc").glob("[0-9]*/comm"):
        try:
            name = comm.read_text().strip()
        except OSError:
            continue
        count += name.startswith(("godot", ".godot"))
    return count


def engine(args, headless=False, timeout=900):
    command = [GODOT, "--path", str(ROOT)]
    command += ["--headless"] if headless else ENGINE + ["--disable-vsync"]
    if not headless:
        args = args + SCENE
    try:
        return subprocess.run([*command, "--", *args], capture_output=True, text=True, timeout=timeout).stdout
    except subprocess.TimeoutExpired as late:
        # Keep what it said: the engine can hang after, or between, two passes.
        return (late.stdout or b"").decode(errors="replace")


def figure(out, start, word):
    """The number at `word` of the line beginning `start`, or None."""
    for line in out.splitlines():
        if line.startswith(start):
            return float(line.split()[word])
    return None


def start_and_watch(args):
    """Seconds to the first frame, and the longest frame in the ten after, ms."""
    out = engine(args + ["--first-frame", "--watch", "10", "--speed", RIDER])
    return figure(out, "first frame at ", 3), figure(out, "longest frame ", 2)


def commit():
    def git(*args):
        return subprocess.run(["git", "-C", str(REPO), *args], capture_output=True, text=True).stdout.strip()
    dirty = git("status", "--porcelain", "--", "spikes/world-godot", "godot")
    return git("rev-parse", "--short", "HEAD") + (" + uncommitted changes" if dirty else "")


def bench(world, tier, seconds, starts=True):
    base = ["--world", world, "--quality", tier]
    load, others = os.getloadavg()[0], engines()
    nothing, nothing_held = start_and_watch(base + ["--no-cache"]) if starts else (None, None)
    engine(base + ["--prepare"], headless=True)
    cached, cached_held = start_and_watch(base) if starts else (None, None)
    out = engine(base + ["--speed", RIDER, "--bench", seconds, "--lap",
                         "--worst", str(OUT_DIR / "worst_places.json")])
    others = max(others, engines())
    found = [json.loads(line[6:]) for line in out.splitlines() if line.startswith("BENCH ")]
    rows = []
    for r in found or [{"mode": "failed"}]:
        over = [key for key, limit in BUDGET.items() if r.get(key, 0) > limit]
        over += [f"start_{how}" for how, took in [("cached", cached), ("nothing", nothing)]
                 if took is not None and took > START_BUDGET[how]]
        rows.append({
            "world": world, "tier": tier, "pass": r["mode"],
            "at_m": int(r["at_m"]) if r.get("at_m", -1) >= 0 else "",
            **{key: f"{r[key]:.1f}" for key in ("ms_p50", "ms_p95", "ms_p99", "gpu_ms") if key in r},
            **{key: int(r[key]) for key in ("max_draws", "max_tris", "instances") if key in r},
            "start_cached_s": "" if cached is None else f"{cached:.1f}",
            "start_nothing_s": "" if nothing is None else f"{nothing:.1f}",
            "longest_10s_cached_ms": "" if cached_held is None else f"{cached_held:.0f}",
            "longest_10s_nothing_ms": "" if nothing_held is None else f"{nothing_held:.0f}",
            "load": f"{load:.1f}", "other_engines": others,
            "quiet": "yes" if load <= QUIET_LOAD and others == 0 else "not quiet",
            "budget": ("over: " + " ".join(over) if over else "within") if found else "",
        })
    return rows


def interface():
    """The interface's own measure: a replayed ride over a world, tiles and all."""
    lines = []
    for tier in TIERS:
        load, others = os.getloadavg()[0], engines()
        quiet = "quiet" if load <= QUIET_LOAD and others == 0 else "NOT QUIET"
        lines.append(f"# quality {tier}: load {load:.1f}, other engines {others} ({quiet})")
        try:
            out = subprocess.run(
                [str(REPO / "godot" / "run.sh"), "--core=fixture", "--measure=ride-world", f"--quality={tier}"],
                env={**os.environ, "ENGINE": "--gpu-index 0 --disable-vsync"},
                capture_output=True, text=True, timeout=600).stdout
        except subprocess.TimeoutExpired:
            out = "measure timed out"
        lines += [line for line in out.splitlines() if line.startswith("measure")] or ["measure failed"]
    return lines


def main():
    parser = argparse.ArgumentParser(prog="tools/bench_all.sh")
    parser.add_argument("--seconds", default="16", help="length of each pass (default 16)")
    parser.add_argument("--out", help="Markdown file; the CSV goes beside it")
    parser.add_argument("--no-interface", action="store_true", help="leave out godot/'s own measure")
    parser.add_argument("--engine", help="engine options instead of the Mobile renderer on GPU 0, "
                        'e.g. "--rendering-method forward_plus --gpu-index 0 --display-driver wayland"')
    parser.add_argument("--size", default="1920,1080", help="drawn size, W,H")
    parser.add_argument("--tiers", default=",".join(TIERS), help="quality levels, comma separated")
    parser.add_argument("--no-starts", action="store_true", help="leave out the start timings")
    parser.add_argument("worlds", nargs="*", help="default: every world")
    args = parser.parse_args()
    if args.engine:
        ENGINE[:] = args.engine.split()
        if "--resolution" not in ENGINE:
            ENGINE.extend(["--resolution", args.size.replace(",", "x")])
    SCENE[:] = ["--size", args.size]
    TIERS[:] = args.tiers.split(",")
    worlds = args.worlds or sorted(p.parent.name for p in ROOT.glob("worlds/*/world.gd"))

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    lock = open(pathlib.Path(tempfile.gettempdir()) / "coach-bench-all.lock", "w")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        sys.exit("bench_all is already running")

    now = datetime.datetime.now()
    out = pathlib.Path(args.out).resolve() if args.out else OUT_DIR / f"bench-{now:%Y-%m-%d-%H%M}.md"
    head = [f"# World bench, {now:%Y-%m-%d %H:%M}", "",
            f"Commit {commit()}. Engine `{' '.join(ENGINE)}`, drawn at {args.size.replace(',', 'x')}, vsync off, {args.seconds} s a pass, rider at 40 km/h.",
            "`worst`: held at the dearest place of the lap; `lap`: the whole lap once in the pass's time.",
            "`longest_10s`: the longest frame in the ten seconds after the first one.",
            f"Starts are engine start to first frame. Budget: p95 12 ms, 1200 calls, 3 M triangles, 300 k instances, "
            "start cached 5 s, from nothing 30 s.",
            f"A row is `not quiet` above a 1-minute load of {QUIET_LOAD} or with another engine running.", "",
            "| " + " | ".join(COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
    out.write_text("\n".join(head) + "\n")
    print("\n".join(head), flush=True)
    with open(out.with_suffix(".csv"), "w", newline="") as f:
        table = csv.DictWriter(f, COLUMNS + ["commit", "time"])
        table.writeheader()
        for world in worlds:
            for tier in TIERS:
                for row in bench(world, tier, args.seconds, not args.no_starts):
                    line = "| " + " | ".join(str(row.get(c, "")) for c in COLUMNS) + " |"
                    print(line, flush=True)
                    with open(out, "a") as md:
                        md.write(line + "\n")
                    table.writerow({**row, "commit": commit(), "time": f"{datetime.datetime.now():%H:%M}"})
                    f.flush()
    if not args.no_interface:
        block = ["", "## Over the interface (godot/run.sh --core=fixture --measure=ride-world, 20 s)",
                 "", "```", *interface(), "```"]
        print("\n".join(block), flush=True)
        with open(out, "a") as md:
            md.write("\n".join(block) + "\n")
    print(f"\nwritten {out} and {out.with_suffix('.csv')}")


main()
