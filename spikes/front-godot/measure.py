#!/usr/bin/env python3
"""Runs the app once on Hyprland with its window floating at a given size, and
for a benchmark samples CPU, memory and GPU of the process.

measure.py TAG WIDTH HEIGHT [--gpu 0|1] -- APP ARGS...
"""
import json, os, re, subprocess, sys, time

ROOT = os.path.dirname(os.path.abspath(__file__))
tag, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
split = sys.argv.index("--")
gpu = sys.argv[sys.argv.index("--gpu") + 1] if "--gpu" in sys.argv[:split] else "0"
app_args = sys.argv[split + 1:]


def hypr(*args):
    return subprocess.run(["hyprctl", *args], capture_output=True, text=True).stdout


def clients():
    return json.loads(hypr("clients", "-j"))


def cpu_seconds(p):
    f = open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK")


def memory_mb(p):
    d = dict(re.findall(r"^(\w+):\s+(\d+) kB", open(f"/proc/{p}/smaps_rollup").read(), re.M))
    return int(d["Rss"]) / 1024, int(d["Pss"]) / 1024


def engines(p):
    seen, busy = set(), {}
    for fd in os.listdir(f"/proc/{p}/fdinfo"):
        try:
            text = open(f"/proc/{p}/fdinfo/{fd}").read()
        except OSError:
            continue
        d = dict(re.findall(r"^([\w-]+):\s+(.*)$", text, re.M))
        if "drm-driver" not in d:
            continue
        key = (d.get("drm-pdev"), d.get("drm-client-id"))
        if key in seen:
            continue
        seen.add(key)
        for k, v in d.items():
            if k.startswith("drm-engine-") and v.endswith("ns"):
                k = d["drm-driver"] + ":" + k[11:]
                busy[k] = busy.get(k, 0) + int(v.split()[0])
    return busy


def threads(p):
    out = {}
    for t in os.listdir(f"/proc/{p}/task"):
        try:
            name = open(f"/proc/{p}/task/{t}/comm").read().strip()
            out[name] = out.get(name, 0) + cpu_seconds(f"{p}/task/{t}")
        except OSError:
            pass
    return out


def nvidia(pid):
    r = subprocess.run(["nvidia-smi", "pmon", "-c", "1", "-s", "um"], capture_output=True, text=True).stdout
    for line in r.splitlines():
        f = line.split()
        if len(f) > 9 and f[1] == str(pid):
            return {"sm_percent": f[3], "fb_mb": f[9]}
    return None


def others(pid):
    """Other processes that load the machine while we measure."""
    r = subprocess.run(["pgrep", "-af", "godot|rustc"], capture_output=True, text=True).stdout.splitlines()
    return sum(1 for line in r if not line.startswith(f"{pid} "))


godot = os.environ.get("GODOT") or subprocess.run(
    ["nix", "build", "--no-link", "--print-out-paths", "nixpkgs#godot_4^out"], capture_output=True, text=True, check=True).stdout.strip() + "/bin/godot"
driver = os.environ.get("DRIVER", "wayland")
cmd = [godot, "--path", f"{ROOT}/godot", "--display-driver", driver, "--gpu-index", gpu, "--", *app_args]
log_path = f"{ROOT}/results/{tag}.log"
log = open(log_path, "w")
started = time.time()
proc = subprocess.Popen(cmd, stdout=log, stderr=log)
pid = proc.pid
result = {"tag": tag, "size": [width, height], "args": app_args, "driver": driver}


def text():
    return open(log_path).read()


try:
    window = None
    while window is None and time.time() - started < 30 and proc.poll() is None:
        time.sleep(0.05)
        window = next((c for c in clients() if c["pid"] == pid), None)
        if "FIRST_FRAME" in text() and "first_frame_s" not in result:
            result["first_frame_s"] = round(time.time() - started, 2)
    if window is None:
        sys.exit("no window: " + text()[-2000:])
    target = f'window = "pid:{pid}"'
    screen = json.loads(hypr("monitors", "-j"))[0]
    calls = [f'hl.dsp.window.float({{ action = "enable", {target} }})',
             f'hl.dsp.window.resize({{ x = {width}, y = {height}, {target} }})']
    y = screen["y"] + (31 if height + 31 <= screen["height"] else 0)
    calls += [f'hl.dsp.window.move({{ x = {screen["x"]}, y = {y}, {target} }})',
              f'hl.dsp.window.pin({{ {target} }})',
              f'hl.dsp.window.set_prop({{ prop = "opaque", value = "1", {target} }})']
    for call in calls:
        r = hypr("dispatch", call).strip()
        if r != "ok":
            print("dispatch:", r)
    result["xwayland"] = window.get("xwayland")
    while proc.poll() is None and time.time() - started < 45:
        if "FIRST_FRAME" in text() and "first_frame_s" not in result:
            result["first_frame_s"] = round(time.time() - started, 2)
        if "BENCH_START" in text() or "first_frame_s" in result and "--ui-bench" not in app_args:
            break
        time.sleep(0.05)
    if "--ui-bench" in app_args:
        seconds = float(app_args[app_args.index("--ui-bench") + 1])
        t0, c0, e0, th0 = time.time(), cpu_seconds(pid), engines(pid), threads(pid)
        memory, last, nv, load, geometry, dpms = [], None, [], 0, set(), set()
        while proc.poll() is None and time.time() - t0 < seconds - 2:
            time.sleep(2)
            if proc.poll() is not None:
                break
            memory.append(memory_mb(pid))
            last = (time.time(), cpu_seconds(pid), engines(pid), threads(pid))
            n = nvidia(pid)
            if n:
                nv.append(n)
            load = max(load, others(pid))
            w = next((c for c in clients() if c["pid"] == pid), None)
            if w:
                geometry.add((tuple(w["size"]), w["focusHistoryID"] == 0))
                dpms.add(json.loads(hypr("monitors", "-j"))[0]["dpmsStatus"])
        t1, c1, e1, th1 = last
        span = t1 - t0
        result.update(
            cpu_percent_of_one_core=round((c1 - c0) / span * 100, 1),
            rss_mb=round(max(m[0] for m in memory)), pss_mb=round(max(m[1] for m in memory)),
            gpu_busy_percent={k: round((e1[k] - e0.get(k, 0)) / 1e9 / span * 100, 1) for k in e1 if e1[k] - e0.get(k, 0) > 1e6},
            threads_cpu={k: round((v - th0.get(k, 0)) / span * 100, 1) for k, v in th1.items() if (v - th0.get(k, 0)) / span > 0.003},
            nvidia=nv[-1] if nv else None, other_godot_or_rustc_max=load,
            window=[list(map(str, g)) for g in geometry], screen_on=list(dpms))
    proc.wait(timeout=60)
finally:
    if proc.poll() is None:
        proc.kill()
        proc.wait()
result["exit"] = proc.returncode
for line in text().splitlines():
    if line.startswith("BENCH "):
        result["app"] = json.loads(line[6:])
    elif line.startswith(("SCALE", "FIRST_FRAME", "saved", "probe")):
        print(line)
    elif "ERROR" in line or "WARNING" in line:
        print(line)
json.dump(result, open(f"{ROOT}/results/{tag}.json", "w"), indent=1)
print(json.dumps(result))
