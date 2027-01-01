"""What a soak run checks, each a pass or a named failure, and the report of it."""

import csv
import datetime
import json
import math
import re
import sqlite3
import time
from pathlib import Path

import measure

# The lines that a host of this run is expected to write, each with why.
HOST_EXPECTED = [
    (r'"(interface|command line)" is here', "a client of this run connects"),
    (r'"(interface|command line)" has gone', "a client of this run leaves, killed ones too"),
    (r"is served at .* by process \d+", "a host starts"),
    (r" ended$", "a host that was stopped says so"),
    (r" asked to stop: ending$", "the run stops hosts, to see that they come again"),
]
# Of the interface's output, the lines that speak of trouble are looked at.
TROUBLE = re.compile(r"ERROR|WARNING|panicked|SCRIPT|Parse Error|leaked|Segmentation")
INTERFACE_EXPECTED = [
    (
        r"Condition \"err != OK\" is true|Connection to remote host failed",
        "the client tries the socket of a host that was stopped or killed (the engine says so)",
        "dead_sockets",
    ),
    (
        r"WARNING: (Can't obtain the XDG|xdg-toplevel-icon protocol)",
        "the headless Weston that stands in for a screen lacks these",
        None,
    ),
]
# Growth per hour that is still taken for none.
TOLERANCES = {
    ("host", "memory_mb"): 20,
    ("host", "threads"): 2,
    ("host", "fds"): 4,
    ("interface", "memory_mb"): 60,
    ("interface", "threads"): 2,
    ("interface", "fds"): 4,
    ("interface", "objects"): 1500,
    ("interface", "other_nodes"): 50,
    ("interface", "orphans"): 20,
    ("interface", "resources"): 200,
}
# What each of the later rounds over the same data may add to the counters of the round
# before: half of what one thing left behind a round makes, and of objects a few, which
# come and go.
A_ROUND = {"nodes": 0.5, "orphans": 0.5, "resources": 0.5, "objects": 5}
# The least that a slope is judged by. In the first hour the caches fill, above all the
# worlds': a step of theirs is no slope.
LEAST_SPAN_S, LEAST_SAMPLES = 3600, 8
LENGTH_TOLERANCE_S, CLOCK_TOLERANCE_S = 2.0, 3.0


def database(soak):
    return sqlite3.connect("file:%s/coach.db?mode=ro" % soak.data, uri=True)


def counts(soak):
    with database(soak) as db:
        def one(query):
            return db.execute(query).fetchone()[0]

        proposals = "select count(*) from proposal where source = 'coach' and status = '%s'"
        return {
            "sessions": one("select count(*) from planned_session"),
            "accepted": one(proposals % "accepted"),
            "declined": one(proposals % "declined"),
            "plans": one("select count(*) from plan"),
            "workouts": one("select count(*) from workout"),
        }


def baseline(soak):
    return {"rides": set(soak.rides_listed()), **counts(soak)}


def rides_saved(soak, listed):
    wrong = []
    expected = soak.baseline["rides"] | set(soak.rides)
    for ride in sorted(set(soak.rides) - set(listed)):
        wrong.append("lost: the %s ride ended at %.0f s" % (soak.rides[ride]["kind"], soak.rides[ride]["at"]))
    for ride in sorted(soak.baseline["rides"] - set(listed)):
        wrong.append("lost: a ride of the example data, %s" % ride)
    for ride in sorted(set(listed) - expected):
        wrong.append("a ride that nobody ended: %s of %s" % (ride, listed[ride]["date"]))
    return wrong


def rides_long_enough(soak, listed):
    wrong = []
    for ride, kept in soak.rides.items():
        if ride not in listed:
            continue
        recorded = listed[ride]["numbers"]["duration"]["s"]
        if abs(recorded - kept["elapsed_s"]) > LENGTH_TOLERANCE_S:
            wrong.append("%s: %.1f s saved, %.1f s ridden" % (kept["kind"], recorded, kept["elapsed_s"]))
        # The ride's clock against this machine's, where the ride was watched all along.
        if kept["wall_s"] is not None and "host was killed" not in kept["kind"] and abs(kept["wall_s"] - kept["elapsed_s"]) > CLOCK_TOLERANCE_S:
            wrong.append(
                "%s: the ride's clock says %.1f s, it was seen riding for %.1f s"
                % (kept["kind"], kept["elapsed_s"], kept["wall_s"])
            )
    return wrong


def ride_files(soak, listed):
    """Each ride's FIT file, read by the app itself: brought into a data directory that
    is empty, which also says how long it is."""
    wrong = []
    with database(soak) as db:
        rows = dict(db.execute("select id, data ->> '$.directory' from ride"))
    scratch = soak.work / "scratch"
    soak.env.pop("COACH_INTERVALS_SERVER", None)
    if soak.cli("host", "start", data=scratch).returncode:
        return ["no host to read the files with"]
    for ride, kept in soak.rides.items():
        directory = soak.data / "rides" / rows.get(ride, "not-there")
        # One taken in from a file holds that file; one of ours its journal and FIT file.
        name = "original.fit" if kept.get("imported") else "ride.fit"
        if not kept.get("imported") and not (directory / "journal.jsonl").is_file():
            wrong.append("%s: no journal (%s)" % (kept["kind"], directory.name))
            continue
        if not (directory / name).is_file():
            wrong.append("%s: no FIT file (%s)" % (kept["kind"], directory.name))
            continue
        try:
            before = set(soak.rides_listed(scratch))
            soak.send({"import_file": {"path": str(directory / name)}}, data=scratch)
            after = soak.rides_listed(scratch)
            new = set(after) - before
            if len(new) != 1:
                wrong.append("%s: its file made %d rides (%s)" % (kept["kind"], len(new), directory.name))
                continue
            length = after[new.pop()]["numbers"]["duration"]["s"]
            if abs(length - kept["elapsed_s"]) > LENGTH_TOLERANCE_S:
                wrong.append(
                    "%s: its file holds %.1f s, %.1f s ridden (%s)"
                    % (kept["kind"], length, kept["elapsed_s"], directory.name)
                )
        except RuntimeError as error:
            wrong.append("%s: %s" % (kept["kind"], error))
    soak.cli("host", "stop", data=scratch)
    return wrong


def database_counts(soak, listed):
    wrong = []
    now = counts(soak)
    for name, added in (("sessions", soak.counted["sessions"]), ("accepted", soak.counted["accepted"]),
                        ("declined", soak.counted["declined"]), ("plans", 0), ("workouts", 0)):
        expected = soak.baseline[name] + added
        if now[name] != expected:
            wrong.append("%s: %d in the database, %d expected" % (name, now[name], expected))
    with database(soak) as db:
        rows = {ride: directory for ride, directory in db.execute("select id, data ->> '$.directory' from ride")}
        links = [ride for ride, in db.execute("select ride from planned_session where ride is not null")]
    if len(rows) != len(listed):
        wrong.append("%d rides in the database, %d in the list" % (len(rows), len(listed)))
    directories = {path.name for path in (soak.data / "rides").iterdir()}
    for name in sorted(directories - set(rows.values())):
        wrong.append("a ride's folder that the database does not know: %s" % name)
    for name in sorted(set(rows.values()) - directories):
        wrong.append("a ride without its folder: %s" % name)
    for ride in links:
        if ride not in rows:
            wrong.append("a session is linked to a ride that is not there: %s" % ride)
    for ride, kept in soak.rides.items():
        if "linked" in kept and (ride in links) != kept["linked"]:
            wrong.append("the imported %s ride is %slinked" % (kept["kind"], "" if ride in links else "not "))
    return wrong


def left_behind(soak):
    """What the data directory may hold once every action is done. The journal of a saved
    ride stays: it is the master record (docs/architecture.md)."""
    wrong = []
    allowed = [
        r"coach\.db(-wal|-shm)?",
        r"backups/[^/]+",
        r"rides/[^/]+/(journal\.jsonl|ride\.fit|state\.json|started-as\.json)",
        r"courses/[^/]+",
        r"host\.log(\.1)?",
        r"host\.lock",
        # What the coach's tools were called with.
        r"coach-calls\.jsonl",
        # A ride that was taken in from a file has that file and no journal of ours.
        r"rides/[^/]+/(import\.json|original\.fit)",
        r"intervals-icu\.json",
        r"held-trainers\.json",
        r"graphics-card(-untold)?",
        # Made for the rider when he asks, and his from then on: the app never clears it.
        # With simulated devices it stays with the data. As many as were asked for (below).
        r"for-strava/[^/]+\.fit",
    ]
    made = len(list(soak.data.glob("for-strava/*")))
    if made != soak.prepared:
        wrong.append("%d files made for Strava, %d asked for" % (made, soak.prepared))
    for path in sorted(soak.data.rglob("*")):
        name = str(path.relative_to(soak.data))
        if path.is_file() and not any(re.fullmatch(pattern, name) for pattern in allowed):
            wrong.append(name)
    for state in sorted(soak.data.glob("rides/*/state.json")):
        told = json.loads(state.read_text())
        taken_in = (state.parent / "import.json").is_file()
        if not (told.get("finished") and (told.get("exported") or taken_in)):
            wrong.append("%s: not finished and exported: %s" % (state.parent.name, told))
    return wrong


def differences(one, other, path=""):
    if isinstance(one, dict) and isinstance(other, dict):
        for key in sorted(set(one) | set(other)):
            yield from differences(one.get(key), other.get(key), path + "." + key)
    elif isinstance(one, list) and isinstance(other, list) and len(one) == len(other):
        for at, pair in enumerate(zip(one, other)):
            yield from differences(*pair, path + "[%d]" % at)
    # Godot reads a number with 15 digits: the last ones are not a difference.
    elif one != other and not (
        isinstance(one, float) and isinstance(other, float) and math.isclose(one, other, rel_tol=1e-12)
    ):
        yield "%s: shown %s, a fresh host has %s" % (path[1:], json.dumps(one)[:120], json.dumps(other)[:120])


def shown_as_stored(soak):
    """What the interface shows at the end against a host that was started afresh."""
    from soak import AREAS

    if soak.interface is None:
        soak.start_interface()
    shown = soak.do("states", areas=AREAS)["states"]
    soak.kill_interface()
    soak.dead_sockets += 1
    soak.stop_host()
    if soak.cli("host", "start").returncode:
        return ["no fresh host"]
    time.sleep(10)
    fresh = soak.states(AREAS)
    return list(differences(shown, {area: fresh.get(area) for area in AREAS}))[:40]


def integrity(soak):
    soak.stop_host()
    db = sqlite3.connect(soak.data / "coach.db")
    found = [row for row, in db.execute("pragma integrity_check")]
    found += ["foreign key: %s" % (row,) for row in db.execute("pragma foreign_key_check")]
    db.close()
    return [] if found == ["ok"] else found


def unexpected_lines(soak):
    """(seconds, what was being done, where, line) of every line nobody expected."""
    found = []
    for at, doing, line in soak.log_lines:
        if not any(re.search(pattern, line) for pattern, _ in HOST_EXPECTED):
            found.append((at, doing, "host", line))
    lines = soak.interface_lines
    for number, (at, doing, line) in enumerate(lines):
        if not TROUBLE.search(line):
            continue
        following = " ".join(text for _, _, text in lines[number : number + 3])
        if any(
            re.search(pattern, following if only else line) and (only is None or getattr(soak, only))
            for pattern, _, only in INTERFACE_EXPECTED
        ):
            continue
        found.append((at, doing, "interface", following if "ERROR" in line else line))
    return found


def grown_in_rounds(soak):
    """The same pages over the same data: the least of the last rounds against the least of
    those before. The first three are left out: what is kept on purpose fills in them and
    is level then, while what leaks grows in every round."""
    wrong = []
    for rounds in soak.rounds:
        settled = rounds[3:]
        half = len(settled) // 2
        early, late = settled[:half], settled[-half:]
        for name, tolerance in A_ROUND.items():
            grown = min(one[name] for one in late) - min(one[name] for one in early)
            if grown > tolerance * half:
                wrong.append("%s: %s" % (name, ", ".join("%d" % one[name] for one in rounds)))
    return wrong


def slopes(soak):
    """One row for each figure whose growth is judged."""
    warm = soak.options.warmup_minutes * 60
    started = {}
    for row in soak.rest:
        for side in ("host", "interface"):
            started.setdefault(row[side + "_pid"], row["seconds"])
    rows = []
    for (side, name), tolerance in TOLERANCES.items():
        series = [
            (row["seconds"], row[side + "_pid"], row[side + "_" + name])
            for row in soak.rest
            # A process that has just started is still filling what it keeps.
            if row["seconds"] >= warm and side + "_" + name in row
            and row["seconds"] - started[row[side + "_pid"]] >= min(120.0, warm)
        ]
        slope, count, span = measure.slope_per_hour(series)
        judged = slope is not None and count >= LEAST_SAMPLES and span >= LEAST_SPAN_S
        rows.append(
            {
                "process": side,
                "figure": name,
                "slope": slope,
                "tolerance": tolerance,
                "samples": count,
                "span_s": span,
                "ok": slope <= tolerance if judged else None,
            }
        )
    return rows


def all_of(soak):
    """[(name, True, False or None for not judged, details)]."""
    soak.doing = "checking"
    soak.host_log.read()
    results = []

    def check(name, wrong):
        results.append((name, not wrong, wrong))

    def run(name, how):
        try:
            check(name, how())
        except Exception as error:  # noqa: BLE001: a check that cannot run has not passed
            check(name, ["cannot be checked: %s: %s" % (type(error).__name__, error)])

    check("every action was carried out", ["%.0f s, %s: %s" % entry for entry in soak.failures])
    try:
        if soak.host_pid() is None:
            soak.cli("host", "start")
        listed = soak.rides_listed()
        run("every ride that was ended is saved, and no other", lambda: rides_saved(soak, listed))
        run("every ride is as long as it was ridden", lambda: rides_long_enough(soak, listed))
        run("every ride's FIT file is read by the app, as long as ridden", lambda: ride_files(soak, listed))
        run("the database holds what was done", lambda: database_counts(soak, listed))
    except Exception as error:  # noqa: BLE001
        check("the rides can be listed", ["%s: %s" % (type(error).__name__, error)])
    run("the interface shows what a fresh host has", lambda: shown_as_stored(soak))
    run("the database passes its integrity check", lambda: integrity(soak))
    run("nothing was left behind in the data directory", lambda: left_behind(soak))
    soak.host_log.read()
    soak.unexpected = unexpected_lines(soak)
    check("no panic and no unexpected line", ["%.0f s, %s, %s: %s" % entry for entry in soak.unexpected])
    gaps = soak.watch.gaps if soak.watch else []
    if not soak.watch or soak.watch.states == 0:
        check("the ride's loop never stood longer than 1 s", ["no ride was watched"])
    else:
        check(
            "the ride's loop never stood longer than 1 s",
            ["%.2f s during %s" % (gap["seconds"], gap["doing"]) for gap in gaps],
        )
    if soak.rounds:
        run("the same pages over the same data leave nothing behind", lambda: grown_in_rounds(soak))
    else:
        results.append(("the same pages over the same data leave nothing behind", None, ["not done"]))
    soak.slope_rows = slopes(soak)
    for row in soak.slope_rows:
        name = "no growth: %s %s" % (row["process"], row["figure"])
        if row["ok"] is None:
            results.append((name, None, ["%d samples over %.0f s: too little" % (row["samples"], row["span_s"])]))
        else:
            check(name, [] if row["ok"] else ["%.1f an hour, tolerance %s" % (row["slope"], row["tolerance"])])
    return results


def write_csv(path, rows):
    names = []
    for row in rows:
        names += [name for name in row if name not in names]
    with open(path, "w", newline="") as file:
        writer = csv.DictWriter(file, names)
        writer.writeheader()
        writer.writerows(rows)


def report(soak, results):
    for name, rows in soak.samples.items():
        write_csv(soak.out / (name + ".csv"), rows)
    write_csv(soak.out / "rest.csv", soak.rest)
    write_csv(soak.out / "actions.csv", soak.actions)
    gaps = soak.watch.gaps if soak.watch else []
    write_csv(soak.out / "gaps.csv", gaps)
    write_csv(soak.out / "asked.csv", soak.asked)
    write_csv(soak.out / "rounds.csv", [{"action": at, **one} for at, all in enumerate(soak.rounds, 1) for one in all])
    write_csv(soak.out / "loads.csv", soak.loads)
    (soak.out / "host.log").write_text("".join("%.0f\t%s\t%s\n" % line for line in soak.log_lines))
    passed = all(ok is not False for _, ok, _ in results)
    options = soak.options
    text = [
        "# Soak run: %s" % ("passed" if passed else "FAILED"),
        "",
        "%s, seed %d, asked for %.0f min, ran %.0f min, rides of %.0f to %.0f s, warm-up %.0f min."
        % (
            datetime.datetime.now().strftime("%F %H:%M"),
            options.seed,
            options.minutes,
            soak.elapsed() / 60,
            *options.ride_seconds,
            options.warmup_minutes,
        ),
        "",
        "Drawn by: %s." % next(
            (line.split("Using Device ")[1] for _, _, line in soak.interface_lines if "Using Device " in line),
            "nothing (the engine ran without drawing)",
        ),
        "",
        "## Actions",
        "",
        "| action | times | failed | seconds |",
        "|---|---|---|---|",
    ]
    for name in sorted({action["name"] for action in soak.actions}):
        these = [action for action in soak.actions if action["name"] == name]
        text.append(
            "| %s | %d | %d | %.0f |"
            % (name, len(these), sum(not a["ok"] for a in these), sum(a["seconds"] for a in these))
        )
    never = [name for name in soak.ACTIONS + ["host_kill"] if name not in {a["name"] for a in soak.actions}]
    text += ["", "Not reached: %s." % (", ".join(never) or "none"), ""]
    text += ["%d rides ended and kept." % len(soak.rides)]
    if soak.loads:
        longest = max(soak.loads, key=lambda load: load["load_s"])
        text.append("From \"Start\" to a running clock: at most %(load_s).0f s (%(ride)s %(world)s)." % longest)
    text += ["", "## Checks", ""]
    for name, ok, wrong in results:
        text.append("- %s: %s" % ({True: "pass", False: "FAIL", None: "not judged"}[ok], name))
        if ok is not True:
            text += ["  - %s" % line.replace("\n", " ")[:600] for line in wrong[:30]]
            if len(wrong) > 30:
                text.append("  - and %d more" % (len(wrong) - 30))
    text += ["", "## Slopes (per hour, at rest, after the warm-up)", ""]
    text += ["| process | figure | slope | tolerance | samples |", "|---|---|---|---|---|"]
    for row in getattr(soak, "slope_rows", []):
        slope = "-" if row["slope"] is None else "%.1f" % row["slope"]
        text.append("| %s | %s | %s | %s | %d |" % (row["process"], row["figure"], slope, row["tolerance"], row["samples"]))
    text += ["", "## The ride's loop", ""]
    text.append("%d states watched, %d silences over 1 s while riding." % (soak.watch.states if soak.watch else 0, len(gaps)))
    text += [
        "- %.2f s at %s, during %s"
        % (gap["seconds"], datetime.datetime.fromtimestamp(gap["at"]).strftime("%T"), gap["doing"])
        for gap in sorted(gaps, key=lambda gap: -gap["seconds"])[:10]
    ]
    text += ["", "## Unexpected lines", ""]
    text += [
        "- %.0f s, during %s, %s: `%s`" % (at, doing, where, line[:400])
        for at, doing, where, line in getattr(soak, "unexpected", [])
    ] or ["None."]
    text += [
        "",
        "Series: host.csv, interface.csv, data.csv (every 30 s), rest.csv (what the slopes are made of),",
        "actions.csv, gaps.csv; loads.csv (from Start to a running clock); asked.csv (all that was pressed",
        "and asked, and when); host.log and interface.log whole; soak.log says what was done when.",
        "",
    ]
    (soak.out / "report.md").write_text("\n".join(text))
    soak.say("%s: %s" % ("passed" if passed else "FAILED", Path(soak.out) / "report.md"))
    return passed
