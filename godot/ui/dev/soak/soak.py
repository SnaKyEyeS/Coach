"""An unattended long run of the whole app: see `godot/soak.sh` and `docs/soak-run.md`.

This is what `soak.sh` starts, with the network cut. It makes a data directory of its
own with the example data, starts the real interface over the real host with simulated
devices, has `driver.gd` do in it what a rider does, in an order made from a seed, and
does from outside what no rider does: it kills and stops programs, changes what the
stand-in services hold, and measures. `checks.py` says at the end whether all is well.
"""

import argparse
import datetime
import json
import os
import random
import re
import select
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import checks
import measure
from intervals import Intervals

ROOT = Path(__file__).resolve().parents[4]
SAMPLE_EVERY_S = 30.0
# A verb of the driver that has not ended by then hangs.
PATIENCE_S = 600.0
WORLDS = sorted(p.name for p in (ROOT / "godot/world/worlds").iterdir() if p.is_dir())
AREAS = [
    "calendar",
    "coach_notes",
    "fitness",
    "gearing",
    "home",
    "library",
    "plan",
    "proposals",
    "rider",
    "settings",
    "worlds",
]


class Stopped(Exception):
    """The run is to end: asked from outside, or nothing can be done any more."""


class Soak:
    def __init__(self, options):
        self.options = options
        self.random = random.Random(options.seed)
        self.out = Path(options.out).resolve()
        self.out.mkdir(parents=True, exist_ok=True)
        # Short: a socket's path may only be so long.
        self.work = Path(tempfile.mkdtemp(prefix="coach-soak.", dir="/tmp"))
        self.data = self.work / "data"
        self.began = time.monotonic()
        self.doing = "setting up"
        self.stopping = False
        self.actions_done = False
        self.env = self.environment()
        self.intervals = Intervals(options.seed)
        self.interface = None
        self.line = None
        self.incoming = None
        self.counters = {}
        self.watch = None
        self.host_log = measure.Follow(str(self.data / "host.log"), self.take_host_line)
        self.log_lines = []
        self.interface_lines = []
        self.samples = {"host": [], "interface": [], "data": []}
        self.rest = []
        self.actions = []
        self.failures = []
        self.rides = {}
        self.counted = {"sessions": 0, "accepted": 0, "declined": 0}
        self.baseline = {}
        self.loads = []
        # Everything that was asked of the driver, with when: who pressed what.
        self.asked = []
        self.rounds = []
        self.prepared = 0
        self.dead_sockets = 0
        self.lock = threading.Lock()

    # The surroundings.

    def environment(self):
        for name in ("run", "home", "bin", "files"):
            (self.work / name).mkdir()
        claude = self.work / "bin/claude"
        shutil.copy(ROOT / "godot/ui/dev/fake_claude/claude", claude)
        os.chmod(claude, 0o755)
        # No other `claude` on the PATH: the real one and its subscription are never used.
        path = [str(self.work / "bin")] + [
            directory
            for directory in os.environ["PATH"].split(":")
            if not os.access(os.path.join(directory, "claude"), os.X_OK)
        ]
        env = {
            name: value
            for name, value in os.environ.items()
            if not name.startswith("COACH_") and name != "XDG_DATA_HOME"
        }
        env.update(
            HOME=str(self.work / "home"),
            XDG_RUNTIME_DIR=str(self.work / "run"),
            XDG_DATA_HOME=str(self.work / "home/share"),
            PATH=":".join(path),
            COACH_DATA_DIR=str(self.data),
            COACH_TEST_ROOT=str(self.work),
            COACH_SIMULATED="1",
            COACH_HOST=self.options.host,
            COACH_WORLDS_DIR=str(ROOT / "godot/world/worlds"),
            COACH_STARTERS_DIR=str(ROOT / "examples/workouts"),
        )
        if "WAYLAND_DISPLAY" in os.environ:
            # Named by its whole path: the runtime directory here is another one.
            env["WAYLAND_DISPLAY"] = os.environ["WAYLAND_DISPLAY"]
        return env

    def elapsed(self):
        return time.monotonic() - self.began

    def say(self, line):
        line = "%7.0f s  %s" % (self.elapsed(), line)
        print("soak: " + line, flush=True)
        with open(self.out / "soak.log", "a") as file:
            file.write(line + "\n")

    def cli(self, *arguments, data=None, timeout=120):
        env = dict(self.env, COACH_DATA_DIR=str(data)) if data else self.env
        return subprocess.run(
            [self.options.cli, *arguments],
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
        )

    def send(self, command, data=None):
        """A command to the host from outside, as `coach host send` does it."""
        text = command if isinstance(command, str) else json.dumps(command)
        done = self.cli("host", "send", text, data=data)
        if done.returncode:
            raise RuntimeError("%s: %s" % (text, done.stderr.strip()))
        return json.loads(done.stdout)

    def rides_listed(self, data=None):
        today = datetime.date.today()
        answer = self.send(
            {
                "rides_between": {
                    "first": str(today - datetime.timedelta(days=400)),
                    "last": str(today + datetime.timedelta(days=2)),
                }
            },
            data,
        )
        return {ride["id"]: ride for ride in answer["rides"]}

    def states(self, areas, data=None):
        done = self.cli("host", "state", *areas, data=data)
        if done.returncode:
            raise RuntimeError("state: " + done.stderr.strip())
        found = {}
        for line in done.stdout.splitlines():
            state = json.loads(line)["state"]
            found.update(state)
        return found

    # The host and the interface.

    def host_pid(self):
        """The host of this run's data directory, if it lives."""
        try:
            pid = json.loads((self.data / "host.lock").read_text())["pid"]
            line = Path("/proc/%d/cmdline" % pid).read_bytes()
        except (OSError, ValueError, KeyError):
            return None
        return pid if str(self.work).encode() in line else None

    def take_host_line(self, line):
        self.log_lines.append((self.elapsed(), self.doing, line))

    def start_interface(self):
        listener = socket.create_server(("127.0.0.1", 0))
        listener.settimeout(1.0)
        command = [
            self.options.godot,
            "--path",
            str(ROOT / "godot"),
            "--rendering-method",
            "mobile",
            "--resolution",
            "320x200",
            "--max-fps",
            "60",
            *self.options.engine,
            "res://ui/dev/soak/driver.tscn",
            "--",
            "--core=fixture",
            "--soak-port=%d" % listener.getsockname()[1],
        ]
        self.interface = subprocess.Popen(
            command,
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            start_new_session=True,
        )
        threading.Thread(target=self.read_interface, args=(self.interface,), daemon=True).start()
        deadline = time.monotonic() + 120
        with listener:
            while True:
                try:
                    self.line, _ = listener.accept()
                    break
                except TimeoutError:
                    # A script of the driver that does not parse never connects.
                    said = " ".join(line for _, _, line in self.interface_lines[-20:])
                    if self.interface.poll() is not None or time.monotonic() > deadline or "Parse Error" in said:
                        raise RuntimeError("the interface did not come up (interface.log)") from None
        self.incoming = b""
        self.answer("open")

    def read_interface(self, process):
        for line in process.stdout:
            self.interface_lines.append((self.elapsed(), self.doing, line.rstrip("\n")))
            with open(self.out / "interface.log", "a") as file:
                file.write("%7.0f s  %s" % (self.elapsed(), line))

    def kill_interface(self):
        if self.interface and self.interface.poll() is None:
            os.killpg(self.interface.pid, signal.SIGKILL)
            self.interface.wait()
        if self.line:
            self.line.close()
        self.interface = self.line = None

    def told(self):
        """The messages of the driver that are in; its counters are kept aside."""
        while b"\n" in self.incoming:
            text, self.incoming = self.incoming.split(b"\n", 1)
            message = json.loads(text)
            if "counters" in message:
                self.counters = message["counters"]
            else:
                yield message

    def answer(self, verb):
        """Waits for the driver to say how `verb` went."""
        deadline = time.monotonic() + PATIENCE_S
        while True:
            for message in self.told():
                if message["done"] == verb:
                    return message
            if self.stopping:
                raise Stopped
            if self.interface.poll() is not None:
                raise RuntimeError("the interface ended by itself (%s)" % self.interface.returncode)
            if time.monotonic() > deadline:
                raise RuntimeError("the driver did not answer %s" % verb)
            self.line.settimeout(1.0)
            try:
                read = self.line.recv(65536)
            except TimeoutError:
                continue
            if not read:
                time.sleep(0.2)
                if self.interface.poll() is None:
                    raise RuntimeError("the driver closed its line")
            self.incoming += read

    def listen(self):
        """Takes the counters that the driver tells while nothing is asked of it."""
        while self.line and select.select([self.line], [], [], 0)[0]:
            read = self.line.recv(65536)
            if not read:
                return
            self.incoming += read
        for message in self.told():
            self.failed("the driver answered what was not asked: %s" % message)

    def do(self, verb, must=True, **args):
        asked = {"seconds": self.elapsed(), "doing": self.doing, "verb": verb, "args": json.dumps(args)}
        self.asked.append(asked)
        self.line.sendall((json.dumps({"do": verb, "args": args}) + "\n").encode())
        message = self.answer(verb)
        # Short ones: that N was held back, how long loading took.
        answered = json.dumps(message["facts"])
        asked["answered"] = answered if len(answered) < 200 else "..."
        if message["failures"]:
            for failure in message["failures"]:
                self.failed("%s: %s" % (verb, failure))
            if must:
                raise Failed(verb)
        return message["facts"]

    def failed(self, what):
        self.say("FAILED " + what)
        self.failures.append((self.elapsed(), self.doing, what))

    def sleep(self, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if self.stopping:
                raise Stopped
            if self.interface and self.interface.poll() is not None:
                raise RuntimeError("the interface ended by itself (%s)" % self.interface.returncode)
            self.listen()
            time.sleep(min(0.5, max(0.0, end - time.monotonic())))

    # Measuring.

    def sample(self):
        at = self.elapsed()
        pid = self.host_pid()
        figures = pid and measure.of_process(pid)
        if figures:
            self.samples["host"].append({"seconds": at, "pid": pid, "doing": self.doing, **figures})
        interface = self.interface
        figures = interface and measure.of_process(interface.pid)
        if figures:
            self.samples["interface"].append(
                {"seconds": at, "pid": interface.pid, "doing": self.doing, **figures, **self.counters}
            )
        self.samples["data"].append({"seconds": at, **measure.of_data(self.data)})

    def sampler(self):
        next_at = time.monotonic()
        while not (self.stopping or self.actions_done):
            self.sample()
            self.host_log.read()
            next_at += SAMPLE_EVERY_S
            while time.monotonic() < next_at and not (self.stopping or self.actions_done):
                time.sleep(0.5)
                self.host_log.read()

    def take_rest(self):
        """The two processes at rest on the same page: what the slopes are made of."""
        counters = self.do("rest", must=False)
        pid = self.host_pid()
        host = pid and measure.of_process(pid)
        interface = measure.of_process(self.interface.pid)
        if host and interface:
            row = {"seconds": self.elapsed(), "host_pid": pid, "interface_pid": self.interface.pid}
            row.update({"host_" + name: value for name, value in host.items()})
            row.update({"interface_" + name: value for name, value in interface.items()})
            row.update({"interface_" + name: value for name, value in counters.items()})
            self.rest.append(row)

    # What is done, as a rider does it.

    def ride_seconds(self):
        low, high = self.options.ride_seconds
        return self.random.uniform(low, high)

    def start(self, kind, **args):
        self.watch.begin_ride()
        self.before = set(self.rides_listed())
        facts = self.do("start_ride", kind=kind, **args)
        self.loads.append(
            {"seconds": self.elapsed(), "ride": kind, "world": args.get("world", ""), "load_s": facts["load_s"]}
        )
        return facts

    def spend(self, seconds, keys=(), then=0.0):
        """Rides for `seconds`, pressing now and then one of `keys`; `then` is what is
        ridden after it."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.sleep(min(end - time.monotonic(), self.random.uniform(8, 20)))
            if keys and time.monotonic() < end:
                # With what loading and pressing may take besides.
                left = end - time.monotonic() + then + 60
                self.do("key", key=self.random.choice(keys), left_s=left)

    def saved(self, kind, ridden=None):
        """The ride just ended must be one more in the list, and as long as ridden."""
        new = set(self.rides_listed()) - self.before
        if len(new) != 1:
            self.failed("saving a %s ride made %d new rides" % (kind, len(new)))
            return None
        ride = new.pop()
        told, wall = self.watch.latest()
        elapsed = ridden if ridden is not None else told["elapsed"]["s"]
        self.rides[ride] = {"kind": kind, "elapsed_s": elapsed, "wall_s": wall, "at": self.elapsed()}
        return ride

    def finish(self, kind):
        ridden = self.do("end_ride", how="save")["elapsed_s"]
        self.after(kind, ridden)

    def after(self, kind, ridden=None):
        """The ride that was just saved, and the page after it."""
        self.saved(kind, ridden)
        prepare = self.random.random() < 0.1
        self.prepared += prepare
        self.do(
            "summary",
            must=False,
            feel=self.random.randrange(5),
            effort=self.random.randint(1, 10),
            note="soak %d" % len(self.rides),
            prepare=prepare,
        )

    def ride(self, kind, keys=(), pause=False, **args):
        self.start(kind, **args)
        total = self.ride_seconds()
        self.spend(total / 2, keys, then=total / 2 + 15)
        if pause:
            self.do("pause")
            self.sleep(self.random.uniform(3, 15))
            self.do("resume")
        self.spend(total / 2, keys)
        self.finish(kind)

    def act_workout(self):
        self.ride("workout", keys=["N", "E", "Up", "Down", "B", "P"], pause=True, row=self.random.randrange(6))

    def act_workout_to_the_end(self):
        """The workout is done when its last step is skipped: the ride is saved by itself."""
        self.start("workout", row=self.random.randrange(6))
        self.do("skip_to_the_end")
        self.after("workout skipped to its end")

    def act_free(self):
        self.ride("free", keys=["Up", "Down", "Up", "Right", "Left", "G"], pause=self.random.random() < 0.5)

    def act_world(self):
        self.ride("world", keys=["Up", "Down"], world=self.random.choice(WORLDS), pause=self.random.random() < 0.3)

    def act_race(self):
        self.ride(
            "race",
            keys=["Up", "Down"],
            world=self.random.choice(WORLDS),
            roll_out=self.random.choice([0, 500, 1000]),
        )

    def act_ftp_short(self):
        self.start("ftp")
        self.sleep(self.random.uniform(20, 70))
        self.finish("ftp cut short")

    def act_ftp_long(self):
        # Five minutes of warm-up, then steps: two of them give a result.
        self.start("ftp")
        self.sleep(420.0)
        self.finish("ftp long")

    def act_discard(self):
        self.start("free")
        self.sleep(self.random.uniform(15, 40))
        self.do("end_ride", how="discard")
        new = set(self.rides_listed()) - self.before
        if new:
            self.failed("a discarded ride is in the list")

    def act_kill_interface(self):
        kind = self.random.choice(["free", "world", "workout"])
        args = {"world": self.random.choice(WORLDS)} if kind == "world" else {}
        self.start(kind, **args)
        total = self.ride_seconds()
        self.spend(total / 3)
        before, _ = self.watch.latest()
        self.say("killing the interface in the ride")
        self.kill_interface()
        self.sleep(self.random.uniform(5, 30))
        away, _ = self.watch.latest()
        if not (away and before and away["elapsed"]["s"] > before["elapsed"]["s"]):
            self.failed("the ride did not go on without the interface")
        self.start_interface()
        self.do("find_ride")
        self.spend(total / 3)
        self.finish(kind + " with the interface killed")

    def act_host_kill(self):
        how = self.random.choice(["carry_on", "save"])
        self.start("free")
        self.sleep(self.random.uniform(40, 90))
        pid = self.host_pid()
        before, _ = self.watch.latest()
        self.say("killing the host in the ride (then: %s)" % how)
        self.dead_sockets += 1
        os.kill(pid, signal.SIGKILL)
        self.do("recover", how=how)
        if how == "carry_on":
            self.sleep(self.random.uniform(20, 60))
            self.finish("free, carried on after the host was killed")
        else:
            self.saved("free, saved after the host was killed", before["elapsed"]["s"])

    def act_host_restart(self):
        pid = self.host_pid()
        self.say("stopping the host")
        self.dead_sockets += 1
        os.kill(pid, signal.SIGTERM)
        end = time.monotonic() + 60
        while self.host_pid() == pid and time.monotonic() < end:
            time.sleep(0.2)
        if self.host_pid() == pid:
            self.failed("the host did not end when told to")
        self.do("reconnected")

    def act_import_ride(self):
        today = str(datetime.date.today())
        candidates = [ride for ride, kept in self.rides.items() if not kept.get("imported")]
        if not candidates:
            return
        ride = self.random.choice(candidates)
        path = self.work / "files" / ("ride-%d.fit" % len(self.actions))
        shutil.copy(self.send({"fit_file": {"id": ride}})["path"], path)
        kept = self.rides.pop(ride)
        self.send({"delete_ride": {"id": ride}})
        # The app asks where today has one session still to do, so one is put there if
        # there is none; with more it asks nothing.
        if self.open_today() == 0:
            workouts = self.states(["library"])["library"]["workouts"]
            self.send({"schedule": {"workout": self.random.choice(workouts)["id"], "date": today}})
            self.counted["sessions"] += 1
        asked = self.open_today() == 1
        before = set(self.rides_listed())
        link = asked and self.random.random() < 0.7
        self.do("import_ride", path=str(path), asked=asked, link=link)
        new = set(self.rides_listed()) - before
        if len(new) != 1:
            self.failed("importing a ride file made %d new rides" % len(new))
            return
        self.rides[new.pop()] = dict(kept, imported=True, linked=link)

    def open_today(self):
        today = str(datetime.date.today())
        calendar = self.states(["calendar"])["calendar"]
        return sum(
            card.get("session") is not None and card.get("status") == "planned"
            for week in calendar["weeks"]
            for day in week["days"]
            if day["date"] == today
            for card in day["cards"]
        )

    def act_plan(self):
        number = len(self.actions)
        goal = datetime.date.today() + datetime.timedelta(days=200 + number)
        name = "Soak plan %d" % number
        sessions = [
            {"week": week, "day": day, "title": "Soak %d.%s" % (week, day), "duration_s": 3600}
            for week in (1, 2, 3)
            for day in ("tuesday", "sunday")
        ]
        path = self.work / "files" / ("plan-%d.json" % number)
        path.write_text(
            json.dumps(
                {
                    "format": "coach-plan",
                    "version": 2,
                    "name": name,
                    "weeks": 3,
                    "goal": {"name": "Soak day", "date": str(goal)},
                    "sessions": sessions,
                }
            )
        )
        plan = self.do("follow_plan", path=str(path), name=name)["id"]
        self.sleep(5)
        self.do("go", page="home")
        self.do("stop_plan", id=plan)

    def act_drag(self):
        if not self.do("drag", pick=self.random.randrange(20))["moved"]:
            self.say("no session could be dragged")

    def act_editor(self):
        self.do("editor", name="Soak workout %d" % len(self.actions))

    def act_settings(self):
        values = [
            "interface.theme=" + self.random.choice(["light", "dark"]),
            "worlds.quality=" + self.random.choice(["low", "medium"]),
        ]
        self.do("settings", values=values)

    def act_coach(self):
        # The stand-in always proposes the same session, and the app refuses a second one
        # of it on the same day: an earlier one is taken off the calendar first.
        day = str(datetime.date.today() + datetime.timedelta(days=3))
        for week in self.states(["calendar"])["calendar"]["weeks"]:
            for one in week["days"]:
                for card in one["cards"]:
                    if one["date"] == day and card.get("title") == "Easy spin" and card.get("session"):
                        self.send({"delete_session": {"id": card["session"]}})
                        self.counted["sessions"] -= 1
        answer = self.random.choice(["Apply", "Decline"])
        facts = self.do("coach", text="Add an easy day %d, please. fake:propose" % len(self.actions), answer=answer)
        if facts["answered"] == "Apply":
            self.counted["accepted"] += 1
            self.counted["sessions"] += 1
        elif facts["answered"] == "Decline":
            self.counted["declined"] += 1

    def act_coach_hello(self):
        self.do("coach", text="How was my week? (%d)" % len(self.actions), answer="")

    def act_sync(self):
        # Compared once, so that the calendar is there; then edited there.
        self.do("sync", expect=False, side="here")
        changed = self.intervals.soak("change", b"")[1]["changed"]
        if changed is None:
            self.failed("nothing of the calendar is at the stand-in to be changed there")
            return
        self.do("sync", expect=True, side=self.random.choice(["here", "there"]))
        self.say(json.dumps(self.states(["sync"])["sync"].get("differences")))

    def act_devices(self):
        self.do("devices", address=self.random.choice(["SIM:00:00:00:00:02", "SIM:00:00:00:00:03"]))

    def act_devices_in_ride(self):
        self.start("free")
        self.sleep(20)
        self.do("devices_in_ride", address=self.random.choice(["SIM:00:00:00:00:02", "SIM:00:00:00:00:03"]))
        self.sleep(20)
        self.finish("free with a sensor taken away")

    def act_pages(self):
        for page in self.random.sample(["home", "calendar", "workouts", "plans", "rider", "devices", "settings"], 7):
            self.do("go", page=page, seconds=1.0)

    def act_rounds(self):
        """The same pages again and again on the same data: nothing may grow."""
        self.rounds.append(self.do("rounds", rounds=7)["rounds"])

    ACTIONS = [
        "workout",
        "workout_to_the_end",
        "free",
        "world",
        "race",
        "ftp_short",
        "ftp_long",
        "discard",
        "kill_interface",
        "host_restart",
        "import_ride",
        "plan",
        "drag",
        "editor",
        "settings",
        "coach",
        "coach_hello",
        "sync",
        "devices",
        "devices_in_ride",
        "pages",
        "rounds",
    ]

    def order(self):
        """Every action once in an order of the seed's, again and again; the host is
        killed once, somewhere in the first round."""
        while self.options.only:
            yield from self.options.only.split(",")
        first = True
        while True:
            # The long ramp test is seven minutes: not for a short run.
            names = [n for n in self.ACTIONS if n != "ftp_long" or self.options.minutes > 15]
            self.random.shuffle(names)
            if first:
                # A ride of its own before the one that is imported.
                names.remove("import_ride")
                names.insert(self.random.randrange(len(names) // 2, len(names)), "import_ride")
                names.insert(self.random.randrange(2, len(names) // 2), "host_kill")
                first = False
            yield from names

    def one(self, name):
        self.doing = "%d %s" % (len(self.actions) + 1, name)
        self.say(self.doing)
        began = self.elapsed()
        failures = len(self.failures)
        try:
            getattr(self, "act_" + name)()
            self.take_rest()
        except Failed:
            self.put_right()
        except Stopped:
            raise
        except Exception as error:  # noqa: BLE001: whatever it is, it is reported
            self.failed("%s: %s" % (type(error).__name__, error))
            self.put_right()
        self.actions.append(
            {"name": name, "at": began, "seconds": self.elapsed() - began, "ok": failures == len(self.failures)}
        )

    def put_right(self):
        """After a failure: the next action begins with no ride and a fresh interface."""
        self.kill_interface()
        for _ in range(2):
            try:
                if self.host_pid() and self.states(["ride"])["ride"] != "idle":
                    self.send({"act": {"action": "save"}})
                    time.sleep(5)
                    self.send("leave_ride")
                break
            except Exception as error:  # noqa: BLE001
                self.say("could not put the ride right: %s" % error)
        try:
            # Saved here and not by an action: a ride of the run all the same.
            for ride, listed in self.rides_listed().items():
                if ride not in self.rides and ride not in self.baseline["rides"]:
                    length = listed["numbers"]["duration"]["s"]
                    self.rides[ride] = {
                        "kind": "put right after a failure",
                        "elapsed_s": length,
                        "wall_s": None,
                        "at": self.elapsed(),
                    }
        except Exception as error:  # noqa: BLE001
            self.say("could not list the rides: %s" % error)
        try:
            self.start_interface()
        except Exception as error:  # noqa: BLE001
            self.failed("the interface cannot be started again: %s" % error)
            raise Stopped from error

    # The whole.

    def run(self):
        self.say("seed %d, %.1f minutes, work in %s" % (self.options.seed, self.options.minutes, self.work))
        made = self.cli("demo", "--sim", str(self.data), timeout=300)
        if made.returncode:
            raise RuntimeError("no example data: " + made.stderr)
        self.env["COACH_INTERVALS_SERVER"] = self.intervals.address
        self.start_interface()
        self.watch = measure.RideWatch(self.options.cli, self.env, self.host_pid, lambda: self.doing)
        self.do("connect")
        self.baseline = checks.baseline(self)
        sampler = threading.Thread(target=self.sampler, daemon=True)
        sampler.start()
        try:
            for name in self.order():
                if self.elapsed() >= self.options.minutes * 60:
                    break
                self.one(name)
        finally:
            self.actions_done = True
        self.doing = "checking"

    def end(self):
        self.stopping = True
        if self.watch:
            self.watch.stop()
        self.kill_interface()
        self.stop_host()
        self.intervals.close()

    def stop_host(self, patience=60):
        pid = self.host_pid()
        if pid is None:
            return
        os.kill(pid, signal.SIGTERM)
        end = time.monotonic() + patience
        while self.host_pid() == pid and time.monotonic() < end:
            time.sleep(0.2)
        if self.host_pid() == pid:
            self.say("the host did not end; killing it")
            os.kill(pid, signal.SIGKILL)


class Failed(Exception):
    """A verb of the driver did not do its part."""


def arguments():
    parser = argparse.ArgumentParser(prog="godot/soak.sh", description="An unattended long run of the whole app.")
    length = parser.add_mutually_exclusive_group(required=True)
    length.add_argument("--hours", type=float)
    length.add_argument("--minutes", type=float)
    parser.add_argument("--out", required=True, help="the folder of the report")
    parser.add_argument("--seed", type=int, default=None, help="the same seed, the same sequence")
    parser.add_argument("--ride-seconds", default=None, help="shortest:longest ride")
    parser.add_argument("--warmup-minutes", type=float, default=None, help="left out of the slopes")
    parser.add_argument("--only", help="these actions only, in this order, again and again")
    parser.add_argument("--keep", action="store_true", help="keep the data directory afterwards")
    parser.add_argument("--host", required=True, help=argparse.SUPPRESS)
    parser.add_argument("--cli", required=True, help=argparse.SUPPRESS)
    parser.add_argument("--godot", required=True, help=argparse.SUPPRESS)
    parser.add_argument("--engine", default="", help=argparse.SUPPRESS)
    options = parser.parse_args()
    if options.hours is not None:
        options.minutes = options.hours * 60
    if options.seed is None:
        options.seed = random.SystemRandom().randrange(1, 1_000_000)
    short = options.minutes <= 15
    low, high = (options.ride_seconds or ("20:45" if short else "120:360")).split(":")
    options.ride_seconds = (float(low), float(high))
    if options.warmup_minutes is None:
        options.warmup_minutes = min(15.0, options.minutes / 4)
    options.engine = options.engine.split()
    return options


def main():
    options = arguments()
    soak = Soak(options)

    def stop(*_):
        soak.stopping = True

    for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, stop)
    passed = False
    try:
        try:
            soak.run()
        except Stopped:
            soak.say("stopped before the end")
            soak.failed("the run was cut short")
        except Exception as error:  # noqa: BLE001
            soak.failed("the run broke off: %s: %s" % (type(error).__name__, error))
        soak.stopping = False
        results = checks.all_of(soak)
        passed = checks.report(soak, results)
    finally:
        soak.end()
        if options.keep or not passed:
            soak.say("the data directory is kept in %s" % soak.work)
        else:
            shutil.rmtree(soak.work, ignore_errors=True)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
