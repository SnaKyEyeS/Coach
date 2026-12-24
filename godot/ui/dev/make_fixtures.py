"""Writes fixtures/mockup.json: the sample data of the approved mock-ups in the
shapes of the core's golden examples (crates/coach-app-core/tests/golden).

A map from area to content, the reviews by ride, and a short recorded ride (a
list of live_ride snapshots with their times). `ui/tests/test_fixtures.gd` holds
every object here to the keys of the golden examples.
"""
import datetime as dt
import json
import math
import pathlib

HERE = pathlib.Path(__file__).resolve().parent


def span(seconds, text):
    return {"s": float(seconds), "text": text}


def clock(seconds):
    s = int(seconds)
    h, m, s = s // 3600, s // 60 % 60, s % 60
    return f"{h}:{m:02}:{s:02}" if h else f"{m}:{s:02}"


def length(minutes):
    return f"{minutes // 60} h {minutes % 60:02}" if minutes >= 60 else f"{minutes} min"


def blocks(steps):
    total = sum(s[0] for s in steps)
    at, out = 0, []
    for duration, height, zone in steps:
        out.append({"left": at / total, "right": (at + duration) / total,
                    "left_height": height / 100, "right_height": height / 100, "zone": zone + 1})
        at += duration
    return out


SS = [(12, 55, 1), (10, 90, 2), (5, 50, 0), (10, 90, 2), (5, 50, 0), (10, 90, 2), (12, 50, 0)]
SS12 = [(12, 55, 1), (12, 90, 2), (5, 50, 0), (12, 90, 2), (5, 50, 0), (12, 90, 2), (12, 50, 0)]
ENDURANCE = [(60, 64, 1)]
TEST = [(15, 55, 1), (5, 92, 3), (5, 50, 0), (20, 100, 3), (15, 50, 0)]

counter = 0


def ident():
    global counter
    counter += 1
    return f"01a29e96-9b40-7000-8000-{counter:012x}"


def numbers(minutes, distance=None, hr=None, np=None, load=None):
    return {"duration": span(minutes * 60, length(minutes)),
            "distance_m": None if distance is None else distance * 1000.0,
            "average_heart_rate": hr, "normalized_power_w": np, "load": load, "no_ftp_text": None}


def card(status, title, profile, nums, ride=None):
    return {"session": ident(), "ride": ride, "status": status, "title": title, "numbers": nums,
            "planned": None, "blocks": blocks(profile), "notes": "", "moved_from": None,
            "is_imported": False}


def done(title, minutes, distance, hr, np, load, profile):
    return card("done", title, profile, numbers(minutes, distance, hr, np, load), ident())


def plan(title, minutes, load, profile):
    return card("planned", title, profile, numbers(minutes, load=load))


RIDE_21 = None


def calendar():
    global RIDE_21
    ss21 = done("Sweet spot 3 × 10", 65, 33, 150, 148, 66, SS)
    RIDE_21 = ss21
    cards = {
        "2026-12-15": [done("Sweet spot 3 × 10", 64, 31, 156, 151, 68, SS)],
        "2026-12-16": [done("Endurance, Zone 2", 60, 11, 138, 124, 42, ENDURANCE)],
        "2026-12-17": [done("Long ride, Zone 2", 149, 47, 136, 124, 106, ENDURANCE)],
        "2026-12-21": [ss21],
        "2026-12-23": [done("Endurance, Zone 2", 75, 26, 134, 129, 57, ENDURANCE)],
        "2026-12-25": [plan("Sweet spot 3 × 12", 70, 72, SS12)],
        "2026-12-27": [plan("Long ride, Zone 2", 150, 105, ENDURANCE)],
        "2026-12-29": [plan("Endurance, Zone 2", 75, 55, ENDURANCE)],
        "2026-12-31": [plan("FTP test", 60, None, TEST)],
        "2027-01-02": [plan("Long ride, Zone 2", 165, 115, ENDURANCE)],
        "2027-01-05": [plan("Sweet spot 3 × 12", 70, 72, SS12)],
        "2027-01-07": [plan("Endurance, Zone 2", 75, 55, ENDURANCE)],
        "2027-01-09": [plan("Long ride, Zone 2", 165, 115, ENDURANCE)],
    }
    totals = [(273, 216, 89, 0), (140, 123, 0, 360), (0, 0, 0, 300), (0, 0, 0, 310)]
    weeks = []
    monday = dt.date(2026, 12, 14)
    for index, (minutes, load, km, planned) in enumerate(totals):
        days = []
        for i in range(7):
            day = monday + dt.timedelta(days=7 * index + i)
            label = f"{day.day} Jan" if day.day == 1 else str(day.day)
            days.append({"date": day.isoformat(), "label": label, "cards": cards.get(day.isoformat(), [])})
        weeks.append({"monday": (monday + dt.timedelta(days=7 * index)).isoformat(), "days": days,
                      "totals": {"done_time": span(minutes * 60, length(minutes) if minutes else "0 s"),
                                 "done_load": float(load), "done_distance_m": km * 1000.0,
                                 "planned_time": span(planned * 60, length(planned) if planned else "0 s"),
                                 "planned_load": 0.0}})
    next_session = {"id": cards["2026-12-25"][0]["session"], "date": "2026-12-25", "day": "Fri 25 Dec",
                    "title": "Sweet spot 3 × 12 min",
                    "notes": "3 × 12 min at 167–175 W with 5 min easy between",
                    "duration": span(4200, "1 h 10"), "workout": workout()}
    return {"today": "2026-12-23", "weeks": weeks, "next": next_session, "is_today_done": True}


def workout():
    lines = [("12 min", "Warm-up, rising gently", "95 → 135 W"), ("3 × 12 min", "Sweet spot, steady", "167–175 W"),
             ("5 min", "Easy between the efforts", "95 W"), ("12 min", "Cool-down", "95 W")]
    zones = [(1, 1320, 0.31), (2, 720, 0.17), (3, 2160, 0.52)]
    return {"duration": span(4200, "1 h 10"), "load": 72.0, "blocks": blocks(SS12), "problem": None,
            "lines": [{"length": a, "cue": b, "target": c, "cadence": None} for a, b, c in lines],
            "power_zones": [{"zone": z, "time": span(s, clock(s)), "share": x} for z, s, x in zones]}


def series():
    total = 65.35
    segments = [(0, 12, 117, 128), (12, 22.13, 171, 166), (22.13, 27.4, 101, 138), (27.4, 37.45, 171, 168),
                (37.45, 42.55, 107, 142), (42.55, 52.5, 172, 172), (52.5, total, 102, 134)]
    n, hr, p, power, heart = 260, 96.0, 60.0, [], []
    for i in range(n + 1):
        t = total * i / n
        s = next((g for g in segments if g[0] <= t <= g[1]), segments[-1])
        p += (s[2] - p) * 0.45
        hr += (s[3] - hr) * 0.07
        power.append(round(p + 5 * math.sin(i * 1.7) + 3 * math.sin(i * 0.37 + 1) + 2 * math.sin(i * 4.1), 1))
        heart.append(round(hr + 1.5 * math.sin(i * 0.9), 1))
    return {"step_s": total * 60 / (n + 1), "power_w": power, "heart_rate": heart, "cadence_rpm": [87.0] * 3,
            "altitude_m": [25.0] * 3, "target_w": [171.0] * 3, "power_scale_w": 200.0,
            "heart_rate_scale": [80.0, 180.0]}


def review(ride_card, title, when):
    def effort(n, seconds, power, hr, start):
        return {"name": f"Effort {n}", "planned": span(600, "10:00"), "ridden": span(seconds, clock(seconds)),
                "start_s": float(start), "target_w": [171.0, 171.0], "average_power_w": float(power),
                "average_heart_rate": float(hr), "average_cadence": 87.0, "max_heart_rate": float(hr + 6),
                "on_target": 0.95, "is_completed": True}

    figures = {"duration": span(3921, "1:05:21"), "elapsed": span(3921, "1:05:21"), "distance_m": 33200.0,
               "average_power_w": 137.0, "normalized_power_w": 148.0, "load": 66.0,
               "average_heart_rate": 150.0, "max_heart_rate": 178.0, "cadence_rpm": 87.0, "intensity": 0.77,
               "work_kj": 539.0, "ascent_m": 12.0, "best_20_minutes_w": None, "best_minute_w": 180.0,
               "max_power_w": 192.0, "ftp_w": 190, "on_target": 0.97, "speed_kmh": 30.5, "temperature_c": 21.0}
    return {"id": ride_card["ride"], "title": title, "when": when, "is_imported": False,
            "started_at": "2026-12-21T17:30:00", "ended_at": "2026-12-21T18:35:21",
            "annotations": {}, "planned": {"session": ride_card["session"], "title": title,
                                            "planned": numbers(65, load=66)},
            "figures": figures, "series": series(),
            "efforts": [effort(1, 608, 171, 162, 720), effort(2, 604, 171, 164, 1644), effort(3, 595, 172, 169, 2553)],
            "power_zones": [], "heart_rate_zones": [], "proposals": [], "test": None,
            "publication": {"open": {"suggested": False}}, "upload": "sent"}


def devices():
    status = [("trainer", "KICKR CORE", "connected"), ("power_reference", "Assioma pedals", "connected"),
              ("heart_rate", "Polar H10", "searching")]
    return {"remembered": [], "nearby": [], "search": "searching",
            "status": [{"role": r, "device": d, "connection": c} for r, d, c in status]}


def preparation(session):
    rows = [("trainer", "KICKR CORE", "connected", "Sets the resistance", None, True),
            ("power_reference", "Assioma pedals", "connected", "Reference for the targets · battery 34 %", 34, False),
            ("heart_rate", "Polar H10", "searching", "Not seen yet. Wet the strap and put it on.", None, False)]
    return {"ride": {"kind": "workout", "title": "Sweet spot 3 × 12 min", "session": session,
                     "planned_for": "2026-12-25", "planned_day": "Fri 25 Dec", "workout": workout()},
            "place": "numbers", "course": None, "power_source": "power_meter", "intensity_percent": 100,
            "devices": [{"role": r, "device": d, "connection": c, "text": t, "battery_percent": b,
                         "is_required": q} for r, d, c, t, b, q in rows],
            "can_start": True, "missing": [], "remarks": [], "failure": None}


def rider():
    def figure(field, name, unit, value, day="2026-12-07"):
        current = None if value is None else {"from": day, "value": {field: value}}
        return {"field": field, "name": name, "unit": unit, "current": current}

    bounds = [0, 105, 144, 172, 201, 229, 286, 2000]
    names = ["Recovery", "Endurance", "Tempo", "Threshold", "VO2 max", "Anaerobic", "Sprint"]
    return {"figures": [figure("weight_kg", "Weight", "kg", 60.0), figure("height_cm", "Height", "cm", None),
                        figure("birth_year", "Birth year", "", None), figure("ftp_w", "FTP", "W", 190),
                        figure("max_heart_rate", "Maximum heart rate", "bpm", 198),
                        figure("threshold_heart_rate", "Threshold heart rate", "bpm", None),
                        figure("resting_heart_rate", "Resting heart rate", "bpm", None)],
            "bike": {"name": "Road bike", "mass_kg": 10.0, "drag_area_m2": 0.32, "drivetrain_efficiency": 0.976,
                     "rolling_resistance": 0.004, "wheel_circumference_mm": 2136, "is_default": True},
            "watts_per_kg": 3.1666,
            "next_test": {"date": "2026-12-31", "day": "Thu 31 Dec", "session": ident()},
            "power_zones": [{"zone": i + 1, "name": n, "low": bounds[i], "high": bounds[i + 1] - 1}
                            for i, n in enumerate(names)],
            "heart_rate_zones": [],
            "history": [{"id": ident(), "text": "FTP set to 190 W",
                         "entry": {"from": "2026-12-07", "value": {"ftp_w": 190}}},
                        {"id": ident(), "text": "Weight set to 60 kg",
                         "entry": {"from": "2026-12-07", "value": {"weight_kg": 60.0}}}]}


def proposal(pid, changes, evidence, reason, source):
    return {"id": pid, "about": None, "answer": "", "changes": changes, "evidence": evidence, "examples": [],
            "expires_at_unix_ms": None, "made_at_unix_ms": 1798000000000, "reason": reason,
            "source": source, "status": "pending"}


def proposals():
    return {"pending": [
        proposal("01a29e96-9b40-7000-8000-00000000f001", ["Maximum heart rate 198 → 201 bpm"],
                 ["Example of a proposal: 201 bpm held for 12 s in a ride, with a clean signal before and after."],
                 "Your heart rate was higher than your maximum.", "app"),
        proposal("01a29e96-9b40-7000-8000-00000000f002",
                 ["Fri 25 Dec: Sweet spot 3 × 12 moves to Sat 26 Dec", "Sun 27 Dec: Long ride 2 h 30 becomes 2 h 00"],
                 [], "You cannot ride on Friday.", "coach"),
    ], "recent": []}


def plan_state():
    weeks = []
    for i in range(17):
        monday = dt.date(2026, 12, 7) + dt.timedelta(weeks=i)
        weeks.append({"label": f"{monday.day} {monday:%b}", "monday": monday.isoformat(),
                      "totals": {"done_time": span(0, "0 s"), "done_load": 0.0, "done_distance_m": 0.0,
                                 "planned_time": span(0, "0 s"), "planned_load": 0.0}})
    goal = {"name": "Ronde van Vlaanderen 160 km", "date": "2027-04-03", "notes": ""}
    active = {"id": ident(), "name": "Ronde van Vlaanderen 160 km", "goal": goal, "days_to_goal": 101,
              "notes": "", "phases": [], "weeks": weeks, "current_week": 2, "highest_load": 300.0}
    return {"active": active, "plans": [{"id": active["id"], "name": active["name"], "goal": goal,
                                         "is_archived": False}]}


def settings():
    def options(*pairs):
        return {"choice": [{"value": v, "label": label} for v, label in pairs]}

    number = lambda low, high, unit: {"integer": {"min": low, "max": high, "unit": unit}}
    items = [
        ("coach.freedom", "What the coach may change without asking",
         "Whatever is not covered here comes as a proposal that you accept or decline.", "nothing",
         options(("nothing", "Nothing: always ask"), ("sessions", "Sessions of the calendar"),
                 ("plan", "Sessions, workouts and plans"))),
        ("coach.sees_live_ride", "Let the coach follow the ride",
         "The coach can read power, heart rate and the step of the workout while you ride.", False, "toggle"),
        ("ride.power_source", "Power measured by", "Whose power is shown, recorded and held to the target.",
         "power_meter", options(("power_meter", "Pedals"), ("trainer", "Trainer"))),
        ("route.smoothing", "Smoothing of routes", "Over how many metres the altitudes are evened out.", 75,
         number(0, 300, "m")),
        ("sync.rides", "Send rides to intervals.icu", "What happens when a ride has been saved.", "ask",
         options(("ask", "Ask after each ride"), ("always", "Always"), ("never", "Never"))),
        ("interface.theme", "Theme", "The colours of the app.", "system",
         options(("system", "As the desktop"), ("dark", "Dark"), ("light", "Light"))),
        ("interface.zoom", "Zoom", "The size of everything on the screen.", 100, number(50, 300, "%")),
    ]
    return {"items": [{"key": k, "group": k.split(".")[0], "label": l, "help": h, "form": f, "default": v,
                       "value": v, "is_set": False} for k, l, h, v, f in items]}


def offer(action, label, command, **more):
    return {"action": action, "label": label, "command": command, "refused_text": None, "confirm_text": None,
            "about_text": None, "is_advised": False, "is_chosen": False, **more}


def ridden_workout(names):
    """The workout of the ride as the core lays it out: SS12, step by step."""
    total = sum(s[0] for s in SS12) * 60
    steps, at = [], 0
    for i, (block_of, name) in enumerate(zip(blocks(SS12), names)):
        minutes, percent, zone = SS12[i]
        watts = round(190 * percent / 100)
        within = 1 <= i <= 5
        steps.append({"name": name, "length": span(minutes * 60, length(minutes)), "from_w": watts, "to_w": watts,
                      "zone": zone + 1, "target_text": f"{watts} W", "share_text": f"{percent} % FTP",
                      "left": block_of["left"], "right": block_of["right"],
                      "left_height": block_of["left_height"], "right_height": block_of["right_height"],
                      "set": 0 if within else None, "round": (i + 1) // 2 if within else None, "is_done": i < 1})
        at += minutes * 60
    return {"length": span(total, clock(total)), "planned_length": span(total, clock(total)), "steps": steps,
            "sets": [{"first_step": 1, "last_step": 5, "rounds": 3, "from_s": 720.0, "to_s": 3780.0,
                      "text": "3 × 12 / 5 min"}]}


def ride_setup(world):
    # Upper bounds in percent of FTP; the scale ends at 180 %.
    percent, watts = [0, 55, 75, 90, 105, 120, 150, 180], [105, 143, 171, 200, 228, 285, None]
    names = ["Warm-up", "Interval 1 of 3", "Easy", "Interval 2 of 3", "Easy", "Interval 3 of 3", "Cool-down"]
    return {"title": "Sweet spot 3 × 12", "kind": "workout", "ftp_w": 190, "planned": span(4200, "1 h 10"),
            "strip": blocks(SS12), "steps": names,
            "zone_bar": [{"zone": i + 1, "start": percent[i] / 180, "end": percent[i + 1] / 180,
                          "upper_w": watts[i]} for i in range(7)],
            "course": None, "world": world, "workout": ridden_workout(names),
            "offers": [offer("pause", "Pause", {"act": {"action": "pause"}}),
                       offer("skip", "Skip to Easy · 95 W", {"act": {"action": "skip_step"}})]}


def live(t):
    """The ride t seconds after the moment of the mock-ups (16:01 in)."""
    wobble = [0, 1, -1, 2, 0, -2, 1, 3, -1, 0]
    second = int(t)
    power = 172 + (wobble[second % 10] if second else 0)
    elapsed = 961 + second
    left = 1440 - elapsed
    step_elapsed = elapsed - 720
    zone_seconds = [180, 540, 220, 21 + second]
    total = sum(zone_seconds)
    position = (961 + t) / 4200
    return {"progress": "riding", "elapsed": span(elapsed, clock(elapsed)),
            "remaining": span(4200 - elapsed, clock(4200 - elapsed)), "strip_position": position,
            "step": 1, "step_name": "Interval 1 of 3", "step_target": "171 W · 90 % FTP",
            "step_left": span(left, clock(left)), "step_elapsed": span(step_elapsed, clock(step_elapsed)),
            "step_length": span(720, "12 min"), "step_progress": step_elapsed / 720, "next_name": "Easy", "next_target": "5:00 · 95 W",
            "power_3s_w": power, "power_w": power - 2, "power_source": "Power meter",
            "second_power_w": power + 3, "second_power_source": "Trainer",
            "step_average_w": 171, "target_w": 171, "adherence": "on_target", "power_zone": 4,
            "target_zone": 3, "needle": power / 342, "target_mark": 171 / 342,
            "zone_times": [{"zone": i + 1, "time": span(s, clock(s)), "share": s / total}
                           for i, s in enumerate(zone_seconds)],
            "heart_rate": 153 + (second // 7) % 2, "heart_rate_zone": 3,
            "cadence_rpm": 92.0 + (wobble[(second + 3) % 10] if second else 0), "speed_kmh": 32.6,
            "distance_m": 7800.0 + 9.0 * t, "temperature_c": 20.4, "intensity_percent": 100,
            "resistance": "171 W", "matching": "matched to the power meter", "course_position": None,
            "to_go_m": None, "climbed_m": 42.0, "altitude_m": 80.0, "gradient_percent": 2.0,
            "ahead": [], "alerts": []}


def worlds():
    """The worlds of the spike, as the core would list them."""
    found = []
    for path in sorted((HERE / ".." / ".." / ".." / "spikes" / "world-godot" / "worlds").glob("*/world.json")):
        one = json.loads(path.read_text())
        found.append({"id": one["id"], "name": one["name"], "description": one["description"],
                      "length_m": one["length_m"], "climb_m": one["climb_m"], "is_loop": True,
                      "route": "route.json", "picture": None})
    return {"directory": None, "directory_from": "launch", "directory_text": "Given when the app was started.",
            "quality": "full", "problems": [], "worlds": found}


def core_words(data):
    """The sentences the core writes itself."""
    states = data["states"]
    calendar_state = states["calendar"]
    status_words = {"done": "Done", "planned": "Planned", "unplanned": "Not planned",
                    "missed": "Missed", "skipped": "Skipped"}
    for week in calendar_state["weeks"]:
        for day in week["days"]:
            for one in day["cards"]:
                one["description"] = one["notes"]
                one["status_text"] = status_words[one["status"]]
                one["actions"] = (["open_ride"] if one["ride"] else ["restore"] if one["status"] == "skipped"
                                  else ["ride", "move", "skip"])
    today = dt.date.fromisoformat(calendar_state["today"])
    calendar_state.update({"month": f"{today:%B %Y}", "month_before": "2026-11-01", "month_after": "2027-01-01",
                           "days_to_come": [{"date": str(today + dt.timedelta(days=i)),
                                             "label": f"{today + dt.timedelta(days=i):%a %d %b}"}
                                            for i in range(14)]})
    calendar_state["next"]["description"] = calendar_state["next"]["notes"]
    calendar_state["next"]["workout"]["sentence"] = calendar_state["next"]["notes"]
    calendar_state["coach_line"] = {
        "at_unix_ms": 1797957000000, "day": "Mon 21 Dec",
        "text": "Monday's 3 × 10 went as planned and your heart rate stayed steady across the "
                "efforts, so Friday goes to 3 × 12."}
    for one in data["reviews"].values():
        one["upload_page"] = None
        one["figures"]["no_ftp_text"] = None
        share = one["figures"].get("intensity")
        one["figures"]["intensity_text"] = None if share is None else f"{share * 100:.0f} % of FTP"
        if one["planned"]:
            one["planned"].update({"verdict": "as_planned", "verdict_text": "done as planned"})
    states["sync"].update({"compare_problem": None, "compared_unix_ms": None, "differences": [], "would_mirror": None})
    data["ride_setup"]["no_ftp_text"] = None
    states["rider"]["tests"] = []
    states["rider"]["bike_is_assumed"] = False
    for one in states["proposals"]["pending"]:
        one.update({"cannot_undo": None, "warnings": []})
    states["system"] = {"coach": {"ready": {"subscription": "Team"}},
                        "data_directory": "/home/rider/.local/share/coach", "data_size": "48 MB",
                        "data_size_bytes": 48000000, "theme": "system", "unavailable": [], "zoom_percent": 100}
    states["worlds"] = worlds()
    states["settings"]["items"].append({
        "key": "coach.model", "group": "coach", "label": "The coach's model", "help": "", "default": "sonnet",
        "value": "sonnet", "is_set": False,
        "form": {"choice": [{"value": v, "label": v.capitalize()} for v in ("haiku", "sonnet", "opus", "fable")]}})
    for one in states["proposals"]["pending"]:
        lines = []
        for change in one["changes"]:
            day, sep, text = change.partition(": ")
            is_day = sep and day[:3] in ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
            lines.append({"date": None, "day": day if is_day else None, "text": text if is_day else change})
        one["lines"] = lines
        one["closed_because"] = None
        one["applied_without_asking"] = False
    for one in states["settings"]["items"]:
        one["unavailable"] = None
        one["in_use"] = None
        one["section"] = {"interface": "Display", "sync": "intervals.icu", "coach": "Coach"}.get(
            one["group"], "Riding")

    devices_state = states["devices"]
    for entry in devices_state["status"]:
        role = {"trainer": "Trainer", "power_reference": "Power", "heart_rate": "Heart rate"}[entry["role"]]
        trouble = {"searching": ", not seen yet", "lost": ", lost", "silent": ", no signal"}
        entry["text"] = f"{role} · {entry['device']}{trouble.get(entry['connection'], '')}"
        entry["role_text"] = role
        entry["connection_text"] = entry["connection"]
    devices_state.update({"search_text": "Searching…", "search_state": "searching",
                          "bar": [dict(entry) for entry in devices_state["status"]],
                          "offers": [{"action": "stop_search", "label": "Stop searching", "command": {"stop_search": None},
                                      "refused_text": None, "confirm_text": None, "about_text": None,
                                      "is_advised": False, "is_chosen": False}]})
    states["system"].update({"backed_up_at_unix_ms": None, "coach_text": None})

    preparation_state = states["preparation"]
    preparation_state["chosen_place"] = {"world_id": None, "world_name": "No world",
                                         "route_id": None, "route_name": "Flat road"}
    preparation_state["ride"]["kind_text"] = "ERG: the trainer holds the target"
    preparation_state["power_sources"] = [{"value": "power_meter", "label": "Pedals"},
                                          {"value": "trainer", "label": "Trainer"}]
    for entry in preparation_state["devices"]:
        entry["role_text"] = {"trainer": "Trainer", "power_reference": "Power",
                              "heart_rate": "Heart rate"}[entry["role"]]
        entry["connection_text"] = {"connected": "Ready", "searching": "Searching…"}[entry["connection"]]

    for one in data["reviews"].values():
        verdict = one["planned"]["verdict_text"] if one["planned"] else None
        one["facts_text"] = " · ".join(filter(None, [one["when"], "indoor", verdict]))
        one["publication_text"] = "Not published to Strava"
        one["can_publish"] = True

    states["sync"].update({"account_text": "Connected", "differences_text": None})
    states["system"]["coach_status"] = "Claude Code is signed in, with a Team subscription."

    for zone in states["rider"]["power_zones"]:
        low, high = zone["low"], zone["high"]
        zone["text"] = (f"under {high + 1} W" if low == 0 else f"over {low - 1} W" if zone["zone"] == 7
                        else f"{low}–{high} W")
    states["rider"]["past_tests"] = [{
        "answer": "", "date": "2026-11-12", "day": "Thu 12 Nov 2026", "name": "20-minute test",
        "protocol": "twenty_minutes", "outcome": "Accepted.", "proposed": "FTP 182 → 190 W",
        "proposal": ident(), "ride": ident(), "status": "accepted",
        "result": {"at": span(900, "15:00"), "best_w": 200.0, "ftp_w": 190, "protocol": "twenty_minutes",
                   "reasoning": "Your best 20 minutes were 200 W; 95 % of it is 190 W."}}]

    for one in states["proposals"]["pending"]:
        one["status_text"] = "Waits for your answer."
        one["topics"] = ["rider"] if one["source"] == "app" else ["calendar"]

    active = states["plan"]["active"]
    active["goal_text"] = "Sat 3 Apr 2027 · in 101 days"
    active["week_text"] = f"Week {active['current_week'] + 1} of {len(active['weeks'])}"

    for snapshot in data["replay"]:
        snapshot["live"].update({"place_line": None, "road": None, "graph": None})
    for device in states["devices"].get("remembered", []):
        device["release"] = None
    states["sync"]["question"] = None
    for one in states["proposals"]["pending"]:
        for line in one.get("lines", []):
            line.update({"fields": [], "workout": None})
    for item in states["settings"]["items"]:
        item["confirm"] = None
    states["system"]["backup_text"] = "Backed up today."

    for snapshot in data["replay"]:
        snapshot["live"].update({"adherence_text": "on target", "is_paused": False, "standstill": None,
                                 "lap_text": None, "power_source_kind": "power_meter",
                                 "power_source_text": "Pedals", "next_length": "5:00", "next_aim": "95 W"})

    unfinished = data["unfinished"]
    unfinished["efforts_text"] = "2 of 3"
    unfinished["discard_question"] = "Discard 41 minutes of riding? This cannot be undone."
    unfinished["carrying_on"] = {
        "devices": preparation_state["devices"], "missing": [],
        "places": [{"from": "same_second", "label": "At 41:12, where it stopped",
                    "text": "The ride goes on where the recording stops, 41:12 in, once you say so, and the "
                            "power comes back gently. The time in between is kept as a pause in the same ride."},
                   {"from": "step_start", "label": "At the beginning of the step",
                    "text": "\"Sweet spot\" is ridden again from its beginning, 12 min in full. What was "
                            "already ridden of it stays in the ride."}]}


def main():
    cal = calendar()
    reviews = {}
    for week in cal["weeks"]:
        for day in week["days"]:
            for c in day["cards"]:
                if c["ride"]:
                    date = dt.date.fromisoformat(day["date"])
                    title = c["title"] + (" min" if c["title"].startswith("Sweet") else "")
                    reviews[c["ride"]] = review(c, title, f"{date:%a} {date.day} {date:%b %Y}, 17:30 to 18:35")
    data = {
        "states": {
            "calendar": cal, "devices": devices(), "plan": plan_state(), "review": {"open": None},
            "sync": {"account": "connected", "is_busy": False, "last_sync": None, "last_sync_unix_ms": None,
                     "problem": None, "refused": 0, "status": "in sync", "waiting": 0},
            "rider": rider(), "proposals": proposals(), "settings": settings(),
            "preparation": preparation(cal["next"]["id"]), "ride": "idle",
            "ride_setup": {"ride": None}, "live_ride": {"ride": None},
        },
        "reviews": reviews,
        "ride_setup": ride_setup(None),
        "replay": [{"at_s": i / 5, "live": live(i / 5)} for i in range(150)],
    }
    # What the core gives besides, and the mock-ups do not show.
    for one in reviews.values():
        one.update({"unplanned_efforts": [], "upload_text": None, "asks_to_upload": False,
                    "saved_at_unix_ms": 0, "saved_text": "Saved on this computer"})
    for one in data["states"]["proposals"]["pending"]:
        one.update({"can_undo": False, "decided_at_unix_ms": None, "undone_at_unix_ms": None})
    for snapshot in data["replay"]:
        kmh = snapshot["live"].get("speed_kmh")
        snapshot["live"].update({"lap": None, "lap_distance_m": None,
                                 "speed_mps": None if kmh is None else kmh / 3.6})
    data["states"]["launch"] = {"is_ready": True, "unfinished": []}
    # The interrupted ride of the mock-up `Recover.dc.html`.
    block = lambda left, right, high, zone: {"left": left / 70.0, "right": right / 70.0,
                                             "left_height": high, "right_height": high, "zone": zone}
    data["unfinished"] = {
        "directory": "2026-12-25T16-31-00Z", "title": "Sweet spot 3 × 12 min",
        "started_at": "2026-12-25T17:31:00", "interrupted_at": "2026-12-25T18:12:00",
        "when": "Fri 25 Dec 2026, 17:31 to 18:12", "ridden": {"s": 2472.0, "text": "41:12"},
        "planned": {"s": 4200.0, "text": "1 h 10"}, "distance_m": 20900.0, "average_power_w": 143.0,
        "efforts_done": 2, "efforts_planned": 3, "reached": 2472.0 / 4200.0, "cannot_carry_on": None,
        "strip": [block(0, 12, 0.55, 2), block(12, 24, 0.9, 3), block(24, 29, 0.5, 1),
                  block(29, 41, 0.9, 3), block(41, 46, 0.5, 1), block(46, 58, 0.9, 3),
                  block(58, 70, 0.5, 1)],
    }
    core_words(data)
    unfinished = data["unfinished"]
    on = unfinished["carrying_on"]
    directory = unfinished["directory"]
    unfinished["offers"] = [
        offer("go_on", label, {"carry_on": {"directory": directory, "from": place["from"]}},
              about_text=place["text"], is_advised=place["from"] == "same_second")
        for place, label in zip(on["places"], ["Carry on where it stopped",
                                               "Carry on from the beginning of the step"])
    ] + [
        offer("save", "Save ride", {"save_unfinished": {"directory": directory}}),
        offer("discard", "Discard ride", {"discard_unfinished": {"directory": directory}},
              confirm_text=unfinished["discard_question"]),
    ]
    out = HERE / "fixtures" / "mockup.json"
    out.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(f"wrote {out} ({out.stat().st_size} bytes)")


main()
