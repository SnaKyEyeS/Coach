#!/usr/bin/env python3
"""Runs one prototype on Hyprland, floats its window at a fixed size, takes a
screenshot and samples CPU, memory and GPU use.

measure.py NAME BINARY WIDTH HEIGHT SECONDS [igpu|dgpu]
"""
import json, os, re, subprocess, sys, time

ROOT = os.path.dirname(os.path.abspath(__file__))
SHOTS = os.path.join(ROOT, "../../.plans/spikes/framework-3d")
RESULTS = os.path.join(ROOT, "results")
GRIM = subprocess.run(["nix", "build", "--no-link", "--print-out-paths", "nixpkgs#grim"], capture_output=True, text=True, check=True).stdout.strip() + "/bin/grim"
WARMUP = 8

name, binary, width, height, seconds = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
gpu = sys.argv[6] if len(sys.argv) > 6 else "igpu"
tag = f"{name}-{width}x{height}-{gpu}"
os.makedirs(RESULTS, exist_ok=True)
os.makedirs(SHOTS, exist_ok=True)
out = os.path.join(RESULTS, tag + ".json")
if os.path.exists(out):
    os.remove(out)


def hypr(*args):
    return subprocess.run(["hyprctl", *args], capture_output=True, text=True).stdout


def client(pid):
    return next((c for c in json.loads(hypr("clients", "-j")) if c["pid"] == pid), None)


env = dict(os.environ, SPIKE_SECONDS=str(seconds), SPIKE_OUT=out, SPIKE_GPU=gpu)
log = open(os.path.join(RESULTS, tag + ".log"), "w")
proc = subprocess.Popen([binary], env=env, stdout=log, stderr=log)
pid = proc.pid
started = time.time()


def cpu_seconds(p):
    fields = open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def memory_mb():
    d = dict(re.findall(r"^(\w+):\s+(\d+) kB", open(f"/proc/{pid}/smaps_rollup").read(), re.M))
    return int(d["Rss"]) / 1024, int(d["Pss"]) / 1024


def engines(p):
    """GPU busy nanoseconds per (driver, engine) from DRM fdinfo, and buffer memory."""
    seen, busy, drivers = set(), {}, set()
    try:
        fds = os.listdir(f"/proc/{p}/fdinfo")
    except OSError:
        return busy, drivers
    for fd in fds:
        try:
            text = open(f"/proc/{p}/fdinfo/{fd}").read()
        except OSError:
            continue
        d = dict(re.findall(r"^([\w-]+):\s+(.*)$", text, re.M))
        if "drm-driver" not in d:
            continue
        drivers.add(d["drm-driver"])
        key = (d.get("drm-pdev"), d.get("drm-client-id"))
        if key in seen:
            continue
        seen.add(key)
        for k, v in d.items():
            if k.startswith("drm-engine-") and v.endswith("ns"):
                k = d["drm-driver"] + ":" + k[11:]
                busy[k] = busy.get(k, 0) + int(v.split()[0])
    return busy, drivers


def nvidia():
    r = subprocess.run(["nvidia-smi", "pmon", "-c", "1", "-s", "um"], capture_output=True, text=True).stdout
    for line in r.splitlines():
        f = line.split()
        if len(f) > 9 and f[1] == str(pid):
            return {"sm_percent": f[3], "fb_mb": f[9], "type": f[2]}
    return None


try:
    window = None
    while window is None and time.time() - started < 20 and proc.poll() is None:
        time.sleep(0.3)
        window = client(pid)
    if window is None:
        sys.exit("no window")
    target = f'window = "pid:{pid}"'
    # The external monitor when it is there, else the laptop panel.
    monitors = {m["name"]: m for m in json.loads(hypr("monitors", "-j"))}
    screen = monitors.get("DP-2") or next(iter(monitors.values()))
    calls = [
        f'hl.dsp.window.move({{ monitor = "{screen["name"]}", {target} }})',
        f'hl.dsp.window.float({{ action = "enable", {target} }})',
        f'hl.dsp.window.resize({{ x = {width}, y = {height}, {target} }})',
    ]
    if width >= screen["width"] or height >= screen["height"] - 31:
        calls.append(f'hl.dsp.window.move({{ x = {screen["x"]}, y = {screen["y"]}, {target} }})')
    calls += [
        f'hl.dsp.window.pin({{ {target} }})',
        f'hl.dsp.window.set_prop({{ prop = "opaque", value = "1", {target} }})',
    ]
    for call in calls:
        r = hypr("dispatch", call).strip()
        if r != "ok":
            print("dispatch:", r)
        time.sleep(0.3)

    while time.time() - started < WARMUP + 1 and proc.poll() is None:
        time.sleep(0.2)
    t0, c0, (e0, _), h0 = time.time(), cpu_seconds(pid), engines(pid), None
    hpid = int(subprocess.run(["pgrep", "-o", "-x", "Hyprland|.Hyprland-wrapp"], capture_output=True, text=True).stdout.split()[0])
    hc0, he0 = cpu_seconds(hpid), engines(hpid)[0]
    memory, nv, last, geometries, shot = [], [], None, set(), False
    screens_on = set()
    while proc.poll() is None and time.time() - started < WARMUP + seconds - 3:
        time.sleep(2)
        if proc.poll() is not None:
            break
        w = client(pid)
        if w:
            dpms = all(m["dpmsStatus"] for m in json.loads(hypr("monitors", "-j")))
            screens_on.add(dpms)
            geometries.add((tuple(w["size"]), w["monitor"], w["pinned"], w.get("visible", True)))
            if not shot and time.time() - started > min(30, seconds / 2):
                x, y = w["at"]
                sw, sh = w["size"]
                time.sleep(0.1)
                subprocess.run([GRIM, "-g", f"{x},{y} {sw}x{sh}", os.path.join(SHOTS, tag + ".png")])
                shot = True
        try:
            memory.append(memory_mb())
        except (OSError, KeyError):
            break
        e1, drivers = engines(pid)
        last = (time.time(), cpu_seconds(pid), e1, sorted(drivers), cpu_seconds(hpid), engines(hpid)[0])
        n = nvidia()
        if n:
            nv.append(n)
    try:
        proc.wait(timeout=25)
    except subprocess.TimeoutExpired:
        print("did not exit by itself")
finally:
    if proc.poll() is None:
        proc.kill()
        proc.wait()

t1, c1, e1, drivers, hc1, he1 = last
span = t1 - t0
share = lambda a, b: {k: round((b[k] - a.get(k, 0)) / 1e9 / span * 100, 1) for k in b if b[k] - a.get(k, 0) > 1e6}
result = json.load(open(out)) if os.path.exists(out) else {"error": "no frame statistics"}
result.update(
    tag=tag,
    exit=proc.returncode,
    cpu_percent_of_one_core=round((c1 - c0) / span * 100, 1),
    rss_mb=round(max(m[0] for m in memory)),
    pss_mb=round(max(m[1] for m in memory)),
    rss_first_last_mb=[round(memory[0][0]), round(memory[-1][0])],
    gpu_busy_percent=share(e0, e1),
    drm_drivers_open=drivers,
    nvidia=nv[-1] if nv else None,
    nvidia_samples=len(nv),
    compositor_cpu_percent=round((hc1 - hc0) / span * 100, 1),
    compositor_gpu_busy_percent=share(he0, he1),
    window=[list(map(str, g)) for g in geometries],
    monitor=screen["name"],
    screens_stayed_on=screens_on == {True},
)
json.dump(result, open(out, "w"), indent=1)
print(json.dumps(result))
