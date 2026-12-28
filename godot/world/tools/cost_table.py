#!/usr/bin/env python3
"""Each world's bill, as the README's table: draw calls, triangles, instances
and frame time of `--bench`, at both tiers. Run it alone on the machine; the
load average of each run is in the table.

Usage: python3 -I tools/cost_table.py GODOT_BINARY [SECONDS] [WORLD...]
"""
import json
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def main():
    godot = sys.argv[1]
    seconds = sys.argv[2] if len(sys.argv) > 2 else "16"
    worlds = sys.argv[3:] or sorted(p.parent.name for p in ROOT.glob("worlds/*/world.gd"))
    base = [godot, "--path", str(ROOT / "harness"), "--rendering-method", "mobile", "--gpu-index", "0"]
    print("| world | tier | draw calls (max) | triangles (max, M) | instances (k) | p50 ms | p95 ms | GPU ms | load | budget |")
    print("|---|---|---|---|---|---|---|---|---|---|", flush=True)
    for world in worlds:
        for tier in ["medium", "low"]:
            args = ["--", "--world", world, "--quality", tier]
            # The cache first, so that building does not count as load.
            subprocess.run([godot, "--headless", "--path", str(ROOT / "harness"), *args, "--prepare"], capture_output=True, timeout=600)
            out = subprocess.run([*base, "--disable-vsync", *args, "--bench", seconds],
                                 capture_output=True, text=True, timeout=600).stdout
            found = [line for line in out.splitlines() if line.startswith("BENCH ")]
            if not found:
                print(f"| {world} | {tier} | failed |" + " |" * 7, flush=True)
                continue
            r = json.loads(found[0][6:])
            over = [name for name, key, limit in [("p95", "ms_p95", 12), ("calls", "max_draws", 1200),
                    ("triangles", "max_tris", 3e6), ("instances", "instances", 3e5)] if r[key] > limit]
            print(f"| {world} | {tier} | {r['max_draws']} | {r['max_tris'] / 1e6:.1f} | {r['instances'] / 1e3:.0f} "
                  f"| {r['ms_p50']:.1f} | {r['ms_p95']:.1f} | {r['gpu_ms']:.1f} | {os.getloadavg()[0]:.0f} "
                  f"| {'over: ' + ', '.join(over) if over else 'within'} |", flush=True)


main()
