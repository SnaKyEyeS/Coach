#!/usr/bin/env python3
"""Plays the app's part against a running engine: sends readings over UDP,
collects the events, and checks them. Needs a window.
    python3 -I tools/contract_test.py GODOT_BINARY [world]"""
import json, os, socket, subprocess, sys, time

here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
godot, world = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "larch_climb"
inbox = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
inbox.bind(("127.0.0.1", 0))
inbox.settimeout(0.05)
out = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
# A port that is free now, so that two tests at once do not cross.
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
engine = subprocess.Popen([godot, "--path", os.path.join(here, "harness"), "--rendering-method", "mobile", "--gpu-index", "0", "--",
    "--world", world, "--udp", str(port), "--report-to", str(inbox.getsockname()[1])],
    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
events = []

def pump(seconds, message=None):
    end = time.time() + seconds
    sent = 0.0
    while time.time() < end:
        if message and time.time() - sent > 0.2:
            out.sendto(message.encode(), ("127.0.0.1", port))
            sent = time.time()
        try:
            events.append(json.loads(inbox.recv(4096)))
        except socket.timeout:
            pass

def last(kind):
    return [e for e in events if e["event"] == kind][-1]

failed = []
def check(name, ok, got):
    print("ok  " if ok else "FAIL", name, got)
    if not ok:
        failed.append(name)

try:
    end = time.time() + 90
    while not any(e["event"] == "ready" for e in events) and time.time() < end:
        pump(0.5)
    ready = last("ready")
    check("progress then ready", any(e["event"] == "progress" for e in events), ready)
    length = ready["length"]
    pump(2.0, '{"speed": 0, "distance": 500, "cadence": 0}')
    check("distance is followed", abs(last("position")["distance"] - 500) < 3, last("position"))
    pump(3.0, '{"speed": 8, "cadence": 90, "grade": 0.1}')
    moved = last("position")["distance"] - 500
    check("speed moves the rider", 15 < moved < 32, moved)
    pump(2.0, "0")
    a = last("position")["distance"]
    pump(1.5, "0")
    check("plain text still read", abs(last("position")["distance"] - a) < 0.5, a)
    pump(1.0, '{"speed": 0, "distance": %f}' % (length - 12))
    pump(5.0, "10")
    check("lap at the end of the route", any(e["event"] == "lap" for e in events) and last("position")["distance"] < 100,
        (last("position")["distance"], last("position")["lap"]))
finally:
    engine.terminate()
    engine.wait(10)
sys.exit(1 if failed else 0)
