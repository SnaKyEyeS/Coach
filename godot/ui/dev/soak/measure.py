"""What a soak run measures from outside, and the slopes it makes of it."""

import json
import os
import subprocess
import threading
import time

# A ride's state is published every 250 ms; a longer silence than this is listed.
LONGEST_STEP_S = 1.0


def of_process(pid):
    """Memory in MB, threads and open descriptors; None if it is gone. `memory_mb` is what
    the process has taken for itself, in memory or swapped out: on a machine that is short
    of memory the resident part alone falls while it grows."""
    try:
        with open("/proc/%d/status" % pid) as file:
            status = dict(line.split(":", 1) for line in file)
        return {
            "memory_mb": sum(int(status[part].split()[0]) for part in ("RssAnon", "VmSwap")) / 1024,
            "rss_mb": int(status["VmRSS"].split()[0]) / 1024,
            "threads": int(status["Threads"]),
            "fds": len(os.listdir("/proc/%d/fd" % pid)),
        }
    except (OSError, KeyError):
        return None


def of_data(data):
    files, size = 0, 0
    for directory, _, names in os.walk(data):
        for name in names:
            try:
                size += os.path.getsize(os.path.join(directory, name))
                files += 1
            except OSError:
                pass
    database = 0
    for name in ("coach.db", "coach.db-wal"):
        try:
            database += os.path.getsize(os.path.join(data, name))
        except OSError:
            pass
    return {"files": files, "bytes": size, "database_bytes": database}


def slope_per_hour(samples):
    """The least-squares slope of `(seconds, process, value)` samples, per hour.

    Each process has a level of its own (one that was started anew begins lower), and
    all share one slope. Returns the slope (None if it cannot be told), the number of
    samples that count and the seconds they span within their processes.
    """
    processes = {}
    for at, process, value in samples:
        processes.setdefault(process, []).append((at, value))
    above, below, count, span = 0.0, 0.0, 0, 0.0
    for points in processes.values():
        if len(points) < 3:
            continue
        mean_at = sum(at for at, _ in points) / len(points)
        mean_value = sum(value for _, value in points) / len(points)
        above += sum((at - mean_at) * (value - mean_value) for at, value in points)
        below += sum((at - mean_at) ** 2 for at, _ in points)
        count += len(points)
        span += points[-1][0] - points[0][0]
    return (above / below * 3600 if below else None), count, span


class RideWatch:
    """Watches the ride's state as a client of its own, and times it.

    The host publishes `live_ride` at every step of the ride's loop, four times a second
    while the clock runs, so a longer silence between two states of a running ride is a
    loop that stood (or a machine that did not run this watcher: the list says when).
    """

    def __init__(self, cli, env, host_pid, doing):
        self.cli, self.env, self.host_pid, self.doing = cli, env, host_pid, doing
        self.gaps = []
        self.states = 0
        self.ride = None
        self.ridden_s = 0.0
        self.lock = threading.Lock()
        self.stopping = False
        self.process = None
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def begin_ride(self):
        with self.lock:
            self.ridden_s = 0.0
            self.ride = None

    def latest(self):
        """The ride as last told, and the seconds of wall time it was seen riding."""
        with self.lock:
            return self.ride, self.ridden_s

    def run(self):
        while not self.stopping:
            pid = self.host_pid()
            if pid is None:
                time.sleep(0.2)
                continue
            self.process = subprocess.Popen(
                [self.cli, "host", "state", "--watch", "live_ride"],
                env=self.env,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                text=True,
            )
            before = None
            for line in self.process.stdout:
                before = self.take(line, pid, before)
            self.process.wait()
            time.sleep(0.2)

    def take(self, line, pid, before):
        now = time.monotonic()
        try:
            ride = json.loads(line)["state"]["live_ride"]["ride"]
        except (ValueError, KeyError):
            return before
        riding = bool(ride) and ride.get("progress") == "riding"
        with self.lock:
            self.states += 1
            if ride:
                self.ride = ride
            if before and before[1] and pid == self.host_pid():
                step = now - before[0]
                self.ridden_s += step
                if riding and step > LONGEST_STEP_S:
                    self.gaps.append(
                        {"at": time.time(), "seconds": step, "doing": self.doing()}
                    )
        return (now, riding)

    def stop(self):
        self.stopping = True
        if self.process:
            self.process.kill()


class Follow:
    """Reads a log that is renamed away and begun again when a new host starts."""

    def __init__(self, path, take):
        self.path, self.take = path, take
        self.file = None
        self.rest = ""
        self.lock = threading.Lock()

    def read(self):
        with self.lock:
            while True:
                if self.file:
                    self.rest += self.file.read()
                    *lines, self.rest = self.rest.split("\n")
                    for line in lines:
                        self.take(line)
                try:
                    there = os.stat(self.path).st_ino
                except OSError:
                    return
                if self.file and os.fstat(self.file.fileno()).st_ino == there:
                    return
                if self.file:
                    self.rest += self.file.read()
                    for line in filter(None, self.rest.split("\n")):
                        self.take(line)
                    self.file.close()
                self.rest = ""
                self.file = open(self.path, errors="replace")
