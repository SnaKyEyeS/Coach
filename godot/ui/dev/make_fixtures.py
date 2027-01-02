"""Writes fixtures/mockup.json, or the file named as its argument: the sample data of the approved mock-ups in the
shapes of the core's golden examples (crates/coach-app-core/tests/golden).

A map from area to content, the reviews by ride, and a short recorded ride (a
list of live_ride snapshots with their times). `ui/tests/test_fixtures.gd` holds
every object here to the keys of the golden examples.
"""
import copy
import datetime as dt
import json
import math
import pathlib
import sys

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
                    "left_height": height / 100, "right_height": height / 100, "zone": zone + 1,
                    "is_free": False, "has_height": True})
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
            "is_imported": False, "link_targets": []}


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
    return {"today": "2026-12-23", "weeks": weeks, "next": next_session, "empty_text": None}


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
            "heart_rate_scale": [80.0, 180.0], "power_legend_text": "Power, 0–200 W",
            "heart_rate_legend_text": "Heart rate, 80–180 bpm"}


def review(ride_card, title, when):
    def effort(n, seconds, power, hr, start):
        return {"name": f"Effort {n}", "planned": span(600, "10:00"), "ridden": span(seconds, clock(seconds)),
                "start_s": float(start), "target_w": [171.0, 171.0], "average_power_w": float(power),
                "average_heart_rate": float(hr), "average_cadence": 87.0, "max_heart_rate": float(hr + 6),
                "on_target": 0.95, "is_completed": True,
                "head_text": f"Effort {n} · {clock(seconds)}", "average_power_text": f"{power} W",
                "target_text": "target 171 W", "average_heart_rate_text": f"{hr} bpm average"}

    figures = {"duration": span(3921, "1:05:21"), "elapsed": span(3921, "1:05:21"), "distance_m": 33200.0,
               "average_power_w": 137.0, "normalized_power_w": 148.0, "load": 66.0,
               "average_heart_rate": 150.0, "max_heart_rate": 178.0, "cadence_rpm": 87.0, "intensity": 0.77,
               "work_kj": 539.0, "ascent_m": 12.0, "best_20_minutes_w": None, "best_minute_w": 180.0,
               "max_power_w": 192.0, "ftp_w": 190, "on_target": 0.97, "speed_kmh": 30.5, "temperature_c": 21.0}
    return {"id": ride_card["ride"], "title": title, "when": when, "is_imported": False, "race": None,
            "started_at": "2026-12-21T17:30:00", "ended_at": "2026-12-21T18:35:21",
            "annotations": {}, "planned": {"session": ride_card["session"], "title": title,
                                            "planned": numbers(65, load=66)},
            "figures": figures, "series": series(),
            "efforts": [effort(1, 608, 171, 162, 720), effort(2, 604, 171, 164, 1644), effort(3, 595, 172, 169, 2553)],
            "power_zones": [], "heart_rate_zones": [], "proposals": [], "test": None,
            "publication": {"open": {"suggested": False}}, "upload": "sent",
            "file_title_text": None, "unlink": None, "again": ride_again()}


def devices():
    status = [("trainer", "KICKR CORE", "connected"), ("power_reference", "Assioma pedals", "connected"),
              ("heart_rate", "Polar H10", "searching")]
    return {"remembered": [], "nearby": [], "search": "searching", "stand_in_text": None,
            "status": [{"role": r, "device": d, "connection": c} for r, d, c in status]}


def preparation(session):
    rows = [("trainer", "KICKR CORE", "connected", "Sets the resistance", None, True),
            ("power_reference", "Assioma pedals", "connected", "Reference for the targets", 34, False),
            ("heart_rate", "Polar H10", "searching", "Not seen yet. Wet the strap and put it on.", None, False)]
    return {"ride": {"kind": "workout", "title": "Sweet spot 3 × 12 min", "session": session,
                     "planned_for": "2026-12-25", "planned_day": "Fri 25 Dec", "workout": workout()},
            "place": "numbers", "course": None, "power_source": "power_meter", "intensity_percent": 100,
            "devices": [{"role": r, "device": d, "connection": c, "text": t, "battery_percent": b, "battery_low_text": None,
                         "is_required": q} for r, d, c, t, b, q in rows],
            "can_start": True, "missing": [], "remarks": [], "failure": None,
            "stand_in_text": None, "is_ftp_asked": False,
            "loading_text": "Loading the world",
            "set_off_text": "Once the world is ready, pedal to set off.",
            "starting_text": "Starting…"}


def rider():
    def figure(field, name, unit, value, day="2026-12-07"):
        current = None if value is None else {"from": day, "value": {field: value}}
        return {"field": field, "name": name, "unit": unit, "current": current}

    bounds = [0, 105, 144, 172, 201, 229, 286, 2000]
    names = ["Recovery", "Endurance", "Tempo", "Threshold", "VO2 max", "Anaerobic", "Sprint"]
    return {"figures": [figure("weight_kg", "Weight", "kg", 60.0), figure("height_cm", "Height", "cm", None),
                        figure("birth_year", "Birth year", "", None), figure("ftp_w", "FTP", "W", 190),
                        figure("max_heart_rate", "Maximum heart rate", "bpm", 198),
                        figure("threshold_heart_rate", "Threshold heart rate", "bpm", 172),
                        figure("resting_heart_rate", "Resting heart rate", "bpm", None)],
            "bike": {"name": "Road bike", "mass_kg": 10.0, "drag_area_m2": 0.32, "drivetrain_efficiency": 0.976,
                     "rolling_resistance": 0.004, "wheel_circumference_mm": 2136, "is_default": True},
            "watts_per_kg": 3.1666,
            "next_test": {"date": "2026-12-31", "day": "Thu 31 Dec", "session": ident()},
            "power_zones": [{"zone": i + 1, "name": n, "low": bounds[i], "high": bounds[i + 1] - 1}
                            for i, n in enumerate(names)],
            # Five zones of a threshold of 172, as the core words them.
            "heart_rate_zones": [{"zone": i + 1, "name": n, "low": low, "high": high, "text": text}
                                 for i, (n, low, high, text) in enumerate([
                                     ("Recovery", 0, 117, "under 118 bpm"),
                                     ("Endurance", 118, 143, "118–143 bpm"),
                                     ("Tempo", 144, 162, "144–162 bpm"),
                                     ("Threshold", 163, 181, "163–181 bpm"),
                                     ("VO2 max", 182, None, "over 181 bpm")])],
            "heart_rate_zones_missing": None, "heart_rate_zones_missing_text": None,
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


def core_pages():
    """Whole states as a real core said them, of the same day (`tests/pages.rs` of coach-app-core)."""
    pages = json.loads((HERE / "fixtures" / "golden" / "pages.json").read_text())
    return same_ids({name: one["state"][name.split(",")[0]] for name, one in pages.items()})


def same_ids(pages):
    """The season was recorded on one core and the list of several plans on another: a plan that
    is in both has the list's identifier everywhere."""
    listed = {plan_["name"]: plan_["id"] for plan_ in pages["plan, several"]["plans"]}
    for name, state in pages.items():
        if name.startswith("plan_grid, ") and state["grid"]["name"] in listed and name != "plan_grid, empty":
            pages[name] = json.loads(json.dumps(state).replace(state["grid"]["id"], listed[state["grid"]["name"]]))
        if name.startswith("open_plan, ") and state["plan"]["name"] in listed:
            said = json.dumps(state).replace(state["plan"]["id"], listed[state["plan"]["name"]])
            pages[name] = json.loads(said)
    return pages


def open_plans(pages):
    """What the core showed of its plans: each as it opens, any week of it that was recorded, the
    season as it is once stopped, and the answers of the dialog of following."""
    plans, weeks = {}, {}
    for name, state in pages.items():
        if not name.startswith("open_plan, ") or name == "open_plan, stopped":
            continue
        plan_ = state["plan"]
        if name == "open_plan, a season" or " week " not in name:
            plans[plan_["id"]] = plan_
        weeks.setdefault(plan_["id"], {})[str(plan_["week"]["week"])] = plan_["week"]
    return {"plans": plans, "weeks": weeks,
            "stopped": {"plan": pages["plan, stopped"], "open": pages["open_plan, stopped"]["plan"]},
            "grids": {state["grid"]["id"]: state["grid"] for name, state in pages.items()
                      if name.startswith("plan_grid, ") and name != "plan_grid, empty"},
            "empty_grid": pages["plan_grid, empty"]["grid"],
            "library": pages["library, with the grids"],
            "follow": json.loads((HERE / "fixtures" / "golden" / "follow.json").read_text())}


# The one setting of the Strava card while there is no link.
WITHOUT_LINK = ("strava.publish", "Send rides to Strava", "Without a link, you upload the file yourself.",
                (("ask", "Ask after each ride"), ("never", "Never")))


def settings():
    def options(*pairs):
        return {"choice": [{"value": v, "label": label} for v, label in pairs]}

    number = lambda low, high, unit: {"integer": {"min": low, "max": high, "unit": unit}}
    items = [
        ("coach.freedom", "What the coach may change without asking",
         "Deleting, your profile and your settings always ask.", "nothing",
         options(("nothing", "Nothing: always ask"), ("sessions", "Sessions of the calendar"),
                 ("plan", "Sessions, workouts and plans"))),
        ("coach.sees_live_ride", "Let the coach follow the ride",
         "It sees your power, heart rate and step.", False, "toggle"),
        ("coach.looks_at_rides", "After a ride, your coach looks at it",
         "Uses your Claude subscription.", True, "toggle"),
        ("ride.power_source", "Power measured by", "Can also be changed before each ride.",
         "power_meter", options(("power_meter", "Pedals"), ("trainer", "Trainer"))),
        ("route.smoothing", "Smoothing of routes", "Higher values soften short climbs.", 75,
         number(0, 300, "m")),
        ("worlds.quality", "Quality of the worlds", "", "medium", options(("low", "Low"), ("medium", "Medium"), ("high", "High"))),
        ("routes.folder", "Folder watched for routes",
         "New GPX files in it are offered to you.", "", "folder"),
        ("sync.rides", "Send rides to intervals.icu", "", "ask",
         options(("ask", "Ask after each ride"), ("always", "Always"), ("never", "Never"))),
        (WITHOUT_LINK[0], WITHOUT_LINK[1], WITHOUT_LINK[2], "ask", options(*WITHOUT_LINK[3])),
        ("interface.theme", "Theme", "", "system",
         options(("system", "As the desktop"), ("dark", "Dark"), ("light", "Light"))),
        ("interface.zoom", "Zoom", "", 100, number(50, 300, "%")),
        ("interface.coach_width", "Width of the coach's drawer", "0 until you drag it.", 0, number(0, 8000, "")),
    ]
    return {"items": [{"key": k, "group": k.split(".")[0], "label": l, "help": h, "form": f, "default": v,
                       "value": v, "is_set": False} for k, l, h, v, f in items]}


def coach_notes():
    """The notes the coach keeps, the latest first, as the mock-ups tell them."""
    told = [("2026-12-21", "Mon 21 Dec", "Sweet spot 3 \u00d7 10 went as planned, heart rate steady. "
             "Friday goes to 3 \u00d7 12."),
            ("2026-12-18", "Fri 18 Dec", "FTP test planned for 31 December, a Thursday: you agreed to this "
             "one. Two easy days before."),
            ("2026-12-12", "Sat 12 Dec", "Your left knee was sore after the long ride. Watch it: no "
             "low-cadence work until it is quiet."),
            ("2026-12-06", "Sun 6 Dec", "You prefer not to ride on Thursdays. Plans leave them free."),
            ("2026-12-01", "Tue 1 Dec", "Your goal: We Ride Flanders, 160 km, on 3\u00a0April. Short, steep "
             "climbs matter, so more work above threshold from February.")]
    notes = []
    for index, (date, day, text) in enumerate(told):
        note_id = f"01a29e96-9b40-7000-8000-0000000c000{index + 1}"
        notes.append({"id": note_id, "date": date, "day": f"{day} 2026", "about_text": f"{day} 2026",
                      "heading_text": day, "source": "coach", "source_text": "Your coach",
                      "at_unix_ms": 1797957000000, "written_text": f"{day}, 18:41", "text": text, "links": [],
                      "offers": [offer("edit", "Edit", None),
                                 offer("delete", "Delete", {"delete_log_entry": {"id": note_id}},
                                       confirm_text="Delete this note? Your coach will forget it.")]})
    return {"notes": notes, "older": 0, "older_text": None}


def offer(action, label, command, **more):
    return {"action": action, "label": label, "command": command, "refused_text": None, "confirm_text": None,
            "about_text": None, "is_advised": False, "is_chosen": False, **more}


def differences(cal):
    """What differs with intervals.icu, one of each kind, in the words of the core's tests
    (`crates/coach-app-core/tests/sync.rs`). Those of a session are of cards of the calendar."""
    today = cal["today"]
    coming = [(day["date"], c) for week in cal["weeks"] for day in week["days"] for c in day["cards"]
              if c["session"] and c["status"] == "planned" and day["date"] >= today]

    kinds = {"keep_mine": "keep_mine", "take_theirs": "take_theirs", "leave": "ignore"}

    def side(identity, mark, text, action, label, effect, caption=""):
        command = {"choose_difference": {"id": identity, "mark": mark, "action": action}}
        return {"text": text, "caption": caption, "chosen": False, "effect": effect,
                "offer": offer(kinds[action], label, command)}

    def row(identity, kind, name, day_text, what, here, there, session=None):
        mark = f"mark of {identity}"
        return {"id": identity, "mark": mark, "kind": kind, "name": name, "day_text": day_text,
                "what_text": what, "here": side(identity, mark, *here),
                "there": side(identity, mark, *there), "session": session,
                "session_text": f"Differs from intervals.icu: {what}." if session else None,
                "note_text": None}

    def session(at, kind, what, here, there):
        date, card_ = coming[at]
        day_text = f"{dt.date.fromisoformat(date):%a} {int(date[8:])} {dt.date.fromisoformat(date):%b}"
        here, there = [[day_text if one == "DAY" else one for one in part] for part in (here, there)]
        return row(f"session:{card_['session']}", kind, card_["title"], day_text, what,
                   here, there, card_["session"])

    keep = ["keep_mine", "Keep mine and send it again", "replaces_there", "replaces theirs"]
    rows = [
        row("deleted_here", "session_still_there", "4 sessions", "Mon 4 Jan to Sun 10 Jan",
            "deleted here",
            ["Deleted", "keep_mine", "Delete them there too", "deletes_there", "deletes them there"],
            ["Still there", "take_theirs", "Leave them there", "leaves", "stay only there"]),
        session(0, "session_changed", "moved there", ["DAY", *keep],
                ["Sat 26 Dec", "take_theirs", "Take it over", "takes_over"]),
        session(1, "session_changed", "steps or text changed there",
                ["Your steps", "keep_mine", "Keep mine and replace the steps there",
                 "replaces_there", "replaces theirs"],
                ["Other steps or text", "take_theirs", "Leave the steps there as they are",
                 "leaves", "they stay different"]),
        session(2, "session_changed_both", "changed on both sides",
                ["Endurance, Zone 2", *keep],
                ["Endurance 1 h 30", "take_theirs", "Take theirs", "takes_over"]),
        row("ride:i56", "ride", "Lunch ride", "Tue 22 Dec, 12:10", "only there",
            ["Not here", "leave", "Leave it", "leaves", "stays only there"],
            ["48 min", "take_theirs", "Take it in", "takes_over"]),
        row("ride:i57", "ride", "Evening spin", "Wed 23 Dec, 18:30", "only there",
            ["Not here", "leave", "Leave it", "leaves", "stays only there"],
            ["1 h 05", "take_theirs", "Take it in", "takes_over"]),
        row("ride:i55", "ride", "Sunday ride", "Sun 20 Dec, 09:00", "only there",
            ["Not here", "leave", "Leave it", "leaves", "stays only there"],
            ["2 h 01", "take_theirs", "Take it in", "takes_over"]),
    ]
    return {"rows": rows, "held_back_text":
            "1 recent ride cannot be read from there (e.g. from Strava). Import its file."}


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
                      "is_free": False, "has_height": True,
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
            "planned_of_text": "of 1 h 10",
            "strip": blocks(SS12), "steps": names,
            "zone_bar": [{"zone": i + 1, "start": percent[i] / 180, "end": percent[i + 1] / 180,
                          "upper_w": watts[i]} for i in range(7)],
            "course": None, "world": world, "workout": ridden_workout(names), "zone_bar_by_time": False,
            "end_question": {"title": "End the ride?", "explanation": "Saving keeps what you have ridden."},
            "skip_ends_ride": False,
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
            "ahead": [], "alerts": [], "race": None,
            # A gradient is a road's, and the core tells its words with the road.
            "road": {"gradient_percent": 2.0, "gradient_text": "2.0 %", "steepness": "easy",
                     "lap": None, "lap_text": None, "lap_distance_m": 7800.0 + 9.0 * t,
                     "lap_distance_text": "7.8 km", "lap_distance_word_text": "ridden",
                     "to_go_m": 9000.0, "to_go_text": "9.0 km", "to_go_word_text": "to go",
                     "position": (7800.0 + 9.0 * t) / 16800.0, "altitude_m": 80.0, "climbed_m": 42.0,
                     "climbed_text": "42 m", "ahead": [], "line_text": "", "climb": None}}


def worlds():
    """The drawn worlds, as the core would list them."""
    found = []
    for path in sorted((HERE / ".." / ".." / "world" / "worlds").glob("*/world.json")):
        one = json.loads(path.read_text())
        found.append({"id": one["id"], "name": one["name"], "description": one["description"],
                      "length_m": one["length_m"], "climb_m": one["climb_m"], "is_loop": True,
                      "route": "route.json", "picture": None, "place_text": None})
    return {"directory": None, "directory_from": "launch", "directory_text": "Given when the app was started.",
            "quality": "medium", "problems": [], "worlds": found}


def drop(date, takes):
    """Whether a day of the calendar takes a session that is dragged, and what it says."""
    return {"takes_drop": takes, "drop_text": f"To {date:%a} {date.day}" if takes else None}


def dress_setting(item):
    """What the core says of a setting beside its value: its kind, offers and words."""
    form = item["form"]
    kind = form if isinstance(form, str) else next(iter(form))
    bounds = form[kind] if kind in ("integer", "number") else {}
    options = form["choice"] if kind == "choice" else []
    item.update({
        "form_kind": kind, "min": bounds.get("min"), "max": bounds.get("max"), "unit": bounds.get("unit", ""),
        "options": [offer("choose", o["label"], {"set_setting": {"key": item["key"], "value": o["value"]}},
                          is_chosen=o["value"] == item["value"]) for o in options],
        "value_text": next((o["label"] for o in options if o["value"] == item["value"]), None)
        or ((item["value"] or "None") if kind == "folder"
            else ("On" if item["value"] else "Off") if kind == "toggle"
            else f"{item['value']} {bounds.get('unit', '')}".strip()),
        "unavailable_text": None, "confirm_text": None})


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
                                  else ["ride", "skip"])
                one["drag"] = ({"note_text": "moves the day only, not the plan"}
                               if "skip" in one["actions"] else None)
            day.update(drop(dt.date.fromisoformat(day["date"]), day["date"] >= calendar_state["today"]))
    today = dt.date.fromisoformat(calendar_state["today"])
    calendar_state.update({"month": f"{today:%B %Y}", "month_before": "2026-11-01", "month_after": "2027-01-01"})
    calendar_state["next"]["description"] = calendar_state["next"]["notes"]
    calendar_state["next"]["workout"]["sentence"] = calendar_state["next"]["notes"]
    for one in data["reviews"].values():
        one["upload_page"] = None
        one["figures"]["no_ftp_text"] = None
        share = one["figures"].get("intensity")
        one["figures"]["intensity_text"] = None if share is None else f"{share * 100:.0f} % of FTP"
        if one["planned"]:
            one["planned"].update({"verdict": "as_planned", "verdict_text": "done as planned",
                                   "text": "Planned 1 h 05, load 66 · 97 % of the efforts' time on target"})
    states["sync"].update({"compare_problem": None, "compared_unix_ms": None, "differences": [], "would_mirror": None})
    data["ride_setup"]["no_ftp_text"] = None
    states["rider"]["tests"] = []
    states["rider"]["bike_is_assumed"] = False
    for one in states["proposals"]["pending"]:
        one.update({"cannot_undo": None, "warnings": []})
    states["system"] = {"coach": "ready",
                        "data_directory": "/home/rider/.local/share/coach", "data_size": "48 MB",
                        "data_size_bytes": 48000000, "theme": "system", "unavailable": [], "zoom_percent": 100}
    states["worlds"] = worlds()
    states["coach_notes"] = coach_notes()
    states["settings"]["items"].append({
        "key": "coach.model", "group": "coach", "label": "The coach's model", "help": "", "default": "",
        "value": "", "is_set": False,
        "form": {"choice": [{"value": v, "label": v.capitalize() or "Default"}
                            for v in ("", "haiku", "sonnet", "opus", "fable")]}})
    for one in states["proposals"]["pending"]:
        lines = []
        for change in one["changes"]:
            day, sep, text = change.partition(": ")
            is_day = sep and day[:3] in ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
            lines.append({"date": None, "day": day if is_day else None, "text": text if is_day else change})
        one["lines"] = lines
        one["closed_because"] = None
        one["closed_text"] = None
        one["applied_without_asking"] = False
    for one in states["settings"]["items"]:
        one["unavailable"] = None
        one["section"] = {"interface": "Display", "sync": "intervals.icu", "coach": "Coach",
                          "strava": "Strava"}.get(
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
        # He makes it ready with an offer, and uploads it himself.
        one["can_publish"] = False
        one["publication_question"] = None

    states["sync"].update({"account_text": "Connected · in sync", "differences_text": None,
                           "held_back_text": None, "refused_text": None,
                           "foot": {"line": "Nothing left to settle.", "settle": None},
                           "gone_text": "Not asked any more.",
                           "take_profile": offer("take_profile", "Take from intervals.icu", {"pull_profile": None})})
    states["system"]["coach_status"] = "The coach is signed in, with a Team subscription."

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
        one.update({"power_zones_after": [], "power_zones_after_text": None})
        one["topics"] = ["rider"] if one["source"] == "app" else ["calendar"]
        one["plans"] = [] if one["source"] == "app" else [data["season"]]

    for snapshot in data["replay"]:
        snapshot["live"].update({"place_line": None, "graph": None})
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
    unfinished.update({"planned_text": "of 1 h 10", "distance_text": "20.9 km", "average_power_text": "143 W"})
    unfinished["discard_question"] = "Discard 41 minutes of riding? This cannot be undone."
    unfinished["carrying_on"] = {
        "devices": preparation_state["devices"], "missing": [],
        "places": [{"from": "same_second", "label": "At 41:12, where it stopped",
                    "text": "The ride goes on where the recording stops, 41:12 in, once you say so, and the "
                            "power comes back gently. The time in between is kept as a pause in the same ride."},
                   {"from": "step_start", "label": "At the beginning of the step",
                    "text": "\"Sweet spot\" is ridden again from its beginning, 12 min in full. What was "
                            "already ridden of it stays in the ride."}]}


def service_row(service, name, status, state_text, offer_=None, link_text=None, link_url=None):
    return {"service": service, "name": name, "status": status, "state_text": state_text, "offer": offer_,
            "link_text": link_text, "link_url": link_url}


def row_cases(ride):
    """Every row the core can say of a ride, by service and case."""
    def icu(*args, **kwargs):
        return service_row("intervals_icu", "intervals.icu", *args, **kwargs)

    def strava(*args, **kwargs):
        return service_row("strava", "Strava", *args, **kwargs)

    def send(label):
        return offer("upload", label, {"answer_upload": {"id": ride, "send": True}})

    def post(label):
        return offer("publish", label, {"send_to_strava": {"ride_id": ride}})

    prepare = offer("publish", "Prepare…", {"prepare_strava_post": {"ride_id": ride}},
                    about_text="Makes the file and text. You upload it yourself.")
    make = offer("make_file", "Make the FIT file", {"make_fit_file": {"id": ride}})
    page = {"link_text": "Open in intervals.icu", "link_url": "https://intervals.icu/activities/i99"}
    view = {"link_text": "View on Strava", "link_url": "https://www.strava.com/activities/990000007001"}
    return {
        "intervals_icu": {
            "no account": icu("none", "Not connected"),
            "came from there": icu("good", "From intervals.icu", **page),
            "asks": icu("none", "Not sent", send("Send")),
            "kept here": icu("none", "Not sent"),
            "on its way": icu("working", "Sending…"),
            "offline": icu("none", "Offline: sent later"),
            "key refused": icu("trouble", "Key no longer accepted"),
            "waiting": icu("none", "Sent later"),
            "refused": icu("trouble", "Refused: the file is empty", send("Try again")),
            "there": icu("good", "Sent", **page),
        },
        "strava": {
            "not sent": strava("none", "Not sent", post("Send")),
            "on its way": strava("working", "Sending…"),
            "offline": strava("none", "Offline: sent later"),
            "limit": strava("none", "Limit reached: sent later"),
            "waiting": strava("none", "Sent later"),
            "link refused": strava("trouble", "Link again in Settings"),
            "subscription": strava("trouble", "Subscription ended: not sent"),
            "refused": strava("trouble", "Refused: The file is malformed", post("Try again")),
            "sent": strava("good", "Sent", **view),
            "by hand": strava("good", "Sent"),
            "by hand, no link": strava("good", "Sent", prepare),
            "no link": strava("none", "Not linked", prepare),
            "from elsewhere": strava("none", "Recorded elsewhere"),
        },
        "local": {
            "saved": service_row("local", "Local", "good", "Saved"),
            "no file": service_row("local", "Local", "trouble", "No FIT file", make),
        },
    }


def service_rows(ride, index):
    """The rows of a ride's pop-up, in turn through what they can say. A row that a service on "Never"
    would have is left out."""
    cases = row_cases(ride)
    icu, strava = cases["intervals_icu"], cases["strava"]
    turns = [
        [icu["asks"], strava["not sent"]],
        [icu["on its way"], strava["on its way"]],
        [icu["there"], strava["sent"]],
        [icu["refused"], strava["refused"]],
        [icu["no account"], strava["no link"]],
        [icu["there"]],
    ]
    return {"services": turns[index % len(turns)], "publication_url": None,
            "local_row": cases["local"]["saved"]}


def strava_states(states_golden):
    """The area `strava` in each of its states, and the card's settings with and without a link."""
    said = {name: states_golden["strava, " + example]["state"]["strava"]
            for name, example in (("not linked", "empty"), ("signing in", "signing in"),
                                  ("linked", "linked"), ("refused", "refused"))}
    said["denied"] = {**said["not linked"], "problem_text": "You did not allow it in the browser."}
    said["ended"] = {**said["linked"],
                     "problem_text": "Your Strava subscription has ended: rides are not sent."}

    def dressed(items):
        made = [{"key": k, "group": "strava", "section": "Strava", "label": label, "help": hint,
                 "form": {"choice": [{"value": v, "label": words} for v, words in choices]},
                 "default": choices[0][0], "value": choices[0][0], "is_set": False, "unavailable": None}
                for k, label, hint, choices in items]
        for item in made:
            dress_setting(item)
        return made

    return {"accounts": said, "settings": {
        "not linked": dressed([WITHOUT_LINK]),
        "linked": dressed([
            ("strava.publish", "Send rides to Strava", "",
             (("ask", "Ask after each ride"), ("always", "Always"), ("never", "Never")))]),

    }}


def percent_class(gradient):
    """How steep a stretch is, as the core words it."""
    g = gradient
    return "downhill" if g < 0 else "easy" if g < 3 else "moderate" if g < 6 else "hard" if g < 9 else "steep"


def distance_text(metres):
    return f"{metres:.0f} m" if metres < 1000 else f"{metres / 1000:.1f} km"


def ascent_of(points):
    return sum(max(0.0, b[2] - a[2]) for a, b in zip(points, points[1:]))


def preview(points, loop, track=None, landmarks=(), world_map=None):
    """What a route looks like, from [x east, z south, elevation] points."""
    every = max(1, len(points) // 250)
    thin = lambda all_: all_[:-1:every] + all_[-1:]
    points = thin(points)
    if track:
        track = {**track, "points": thin(track["points"])}
    at, along = [0.0], 0.0
    for a, b in zip(points, points[1:]):
        along += math.hypot(b[0] - a[0], b[1] - a[1])
        at.append(along)

    def height(d):
        for i in range(1, len(at)):
            if at[i] >= d:
                f = (d - at[i - 1]) / max(at[i] - at[i - 1], 1e-6)
                return points[i - 1][2] + f * (points[i][2] - points[i - 1][2])
        return points[-1][2]

    def where(d):
        for i in range(1, len(at)):
            if at[i] >= d:
                f = (d - at[i - 1]) / max(at[i] - at[i - 1], 1e-6)
                return [points[i - 1][k] + f * (points[i][k] - points[i - 1][k]) for k in (0, 1)]
        return points[-1][:2]

    lowest, highest = min(p[2] for p in points), max(p[2] for p in points)
    slices = []
    for i in range(200):
        a, b = along * i / 200, along * (i + 1) / 200
        gradient = (height(b) - height(a)) / (b - a) * 100
        share = lambda h: (h - lowest) / max(highest - lowest, 1.0)
        slices.append({"from": share(height(a)), "to": share(height(b)), "steepness": percent_class(gradient)})
    # A climb: a run of 100 m stretches of 2 % and more, 10 m high at least.
    climbs, start, step = [], None, 100.0
    count = int(along // step)
    for i in range(count + 1):
        rising = i < count and (height((i + 1) * step) - height(i * step)) / step >= 0.02
        if rising and start is None:
            start = i * step
        elif not rising and start is not None:
            end, start_m, start = i * step, start, None
            gain = height(end) - height(start_m)
            if gain < 10:
                continue
            stretches = []
            for j in range(int((end - start_m) // step)):
                a = start_m + j * step
                g = (height(a + step) - height(a)) / step * 100
                stretches.append({"from_m": a, "to_m": a + step, "gradient_percent": g,
                                  "text": f"{g:.1f} %", "steepness": percent_class(g)})
            average = gain / (end - start_m) * 100
            steepest = max(one["gradient_percent"] for one in stretches)
            said = f"{distance_text(end - start_m)} at {average:.1f} %, {gain:.0f} m up"
            climbs.append({"facts_text": f"{said} · {steepest:.1f} %", "start_m": start_m, "end_m": end, "gain_m": gain, "average_percent": average,
                           "steepest_percent": steepest, "steepest_text": f"{steepest:.1f} %",
                           "text": said,
                           "stretches": stretches})
    ascent = ascent_of(points)
    steepest = max((height((i + 1) * step) - height(i * step)) / step * 100 for i in range(max(count, 1)))
    marks = []
    for name, share in landmarks:
        x, z = where(along * share)
        marks.append({"name": name, "at_m": along * share, "at_text": distance_text(along * share),
                      "position": share, "x": x, "y": -z})
    n = len(climbs)
    bands = []
    for climb in climbs:
        for one in climb["stretches"]:
            band = {"from": one["from_m"] / along, "to": one["to_m"] / along, "steepness": one["steepness"],
                    "text": one["text"]}
            last = bands[-1] if bands else None
            if last and last["steepness"] == band["steepness"] and abs(last["to"] - band["from"]) < 1e-9:
                last["to"] = band["to"]
            else:
                bands.append(band)
    a_lap = " a lap" if loop else ""
    figures = [{"key": key, "name": name, "value": value, "text": text} for key, name, value, text in (
        ("distance", "distance" + a_lap, along, distance_text(along)),
        ("climbing", "climbing" + a_lap, ascent_of(points), f"{ascent_of(points):.0f} m"),
        ("highest", "highest point", highest, f"{highest:.0f} m"),
        ("steepest", "steepest 100 m", steepest, f"{steepest:.0f} %"),
        ("climbs", "climb" if n == 1 else "climbs", n, str(n)))]
    backdrop = None
    if world_map:
        backdrop = {"dark_path": world_map["dark"], "light_path": world_map["light"],
                    "dark_paper": world_map["paper"]["dark"], "light_paper": world_map["paper"]["light"],
                    **{side: world_map[side] for side in ("west", "east", "south", "north")}}
    return {"length_m": along, "length_text": distance_text(along), "ascent_m": ascent,
            "facts_text": f"{distance_text(along)} · {ascent:.0f} m ↑",
            "ascent_text": f"{ascent:.0f} m", "highest_m": highest, "highest_text": f"{highest:.0f} m",
            "lowest_m": lowest, "lowest_text": f"{lowest:.0f} m", "steepest_percent": steepest,
            "steepest_text": f"{steepest:.1f} %", "climb_count": n,
            "climbs_text": "No climb" if n == 0 else "1 climb" if n == 1 else f"{n} climbs",
            "climbs": climbs, "slices": slices, "map": [[x, -z] for x, z, _ in points],
            "track": track, "is_loop": loop, "landmarks": marks, "figures": figures, "bands": bands,
            "start_text": "0 km", "end_text": distance_text(along), "map_unit_m": 1.0, "backdrop": backdrop}


def reach(seen, minutes=70, speed=8.6):
    """How far the chosen workout gets, as if ridden at one speed."""
    if seen is None:
        return None
    metres = minutes * 60 * speed
    laps = metres / seen["length_m"] if seen["is_loop"] else None
    whole = metres >= seen["length_m"]
    if laps is not None and whole:
        text = f"This workout gets about {laps:.1f} laps far, {metres / 1000:.0f} km"
    elif whole:
        text = "This workout gets to the end of it"
    else:
        text = f"This workout gets about {metres / 1000:.0f} km of it"
    return {"distance_m": metres, "laps": laps, "is_whole": whole, "text": text}


def route_choice(world, rid, name, source, seen, chosen=False, about="", removable=False):
    return {"id": rid, "name": name, "source_text": source, "about_text": about, "preview": seen,
            "reach": reach(seen), "is_chosen": chosen,
            "choose": offer("choose", "Choose", {"choose_route": {"world_id": world, "route_id": rid}},
                            is_chosen=chosen),
            "remove": offer("remove", "Remove", {"delete_course": {"id": rid}},
                            confirm_text=f'Remove "{name}"? Rides along it keep their recording.')
            if removable else None}


def route_worlds():
    """The pickers' worlds: no world (the flat road and two imported routes, made of the
    worlds' roads) and the drawn worlds with their one route each."""
    drawn = HERE / ".." / ".." / "world" / "worlds"
    road = lambda path: json.loads((path / "route.json").read_text())
    found = sorted(path.parent for path in drawn.glob("*/world.json"))
    by_id = {json.loads((path / "world.json").read_text())["id"]: path for path in found}
    plain = [route_choice(None, "flat", "Flat road", "Plain road", None, True,
                          "A road with no end and no hills.")]
    imported = [("gpx-kwaremont", "Oude Kwaremont loop", "larch_climb",
                 [("Kluisbergen", 0.05), ("Oude Kwaremont", 0.42)]),
                ("gpx-paterberg", "Paterberg and Koppenberg", "hairpins",
                 [("Paterberg", 0.3), ("Koppenberg", 0.71)])]
    for rid, name, of, marks in imported:
        if of in by_id:
            one = road(by_id[of])
            points = one["points"]
            xs, zs = [p[0] for p in points], [p[1] for p in points]
            # Somewhere in the Flemish Ardennes.
            north = lambda z: 50.77 - z / 111320.0
            east = lambda x: 3.60 + x / (111320.0 * math.cos(math.radians(50.77)))
            track = {"points": [[north(z), east(x)] for x, z, _ in points], "south": north(max(zs)),
                     "west": east(min(xs)), "north": north(min(zs)), "east": east(max(xs))}
            plain.append(route_choice(None, rid, name, "Imported GPX",
                                      preview(points, one.get("loop", False), track, marks),
                                      about="Imported on 20 Dec.", removable=True))
    worlds_ = [{"id": None, "name": "No world", "about_text": "The road and its profile, no scenery.",
                "picture_path": None, "is_chosen": True, "routes": plain}]
    for path in found:
        one, line = json.loads((path / "world.json").read_text()), road(path)
        marks = [(m["name"], m["at_m"] / max(one["length_m"], 1)) for m in one.get("landmarks", [])]
        seen = preview(line["points"], line.get("loop", True), landmarks=marks, world_map=one.get("map"))
        worlds_.append({"id": one["id"], "name": one["name"], "about_text": one["description"],
                        "picture_path": None, "is_chosen": False,
                        "routes": [route_choice(one["id"], "main", "The loop", "Virtual road", seen)]})
    return worlds_


def month_offers(calendar_state):
    first = dt.date.fromisoformat(calendar_state["month_date"])
    before = (first - dt.timedelta(days=1)).replace(day=1)
    after = (first + dt.timedelta(days=32)).replace(day=1)
    return (offer("show_previous", "Previous month", {"show_month": {"of": str(before)}}),
            offer("show_following", "Next month", {"show_month": {"of": str(after)}}))


def amount(value, unit=""):
    return None if value is None else f"{value:.0f}{unit}"


def say_numbers(nums):
    nums.update({"distance_text": None if nums["distance_m"] is None else f"{nums['distance_m'] / 1000:.0f} km",
                 "average_heart_rate_text": amount(nums["average_heart_rate"], " bpm"),
                 "normalized_power_text": amount(nums["normalized_power_w"], " W"),
                 "load_text": amount(nums["load"])})


def say_totals(totals):
    totals.update({"done_distance_text": f"{totals['done_distance_m'] / 1000:.0f} km",
                   "done_load_text": amount(totals["done_load"]),
                   "planned_load_text": amount(totals["planned_load"])})


def week_lines(totals, is_now):
    """What stands beside a week, as `Sums::done` of the core words it."""
    planned = totals["planned_time"]["text"] if totals["planned_time"]["s"] else None
    if not totals["done_time"]["s"]:
        return planned, ["planned"] if planned else []
    below = [f"of {planned} planned"] if is_now and planned else \
        [f"{totals['done_distance_m'] / 1000:.0f} km"] if totals["done_distance_m"] else []
    return totals["done_time"]["text"], below


def week_load(done, to_come):
    """A week's load in words, as `WeekLoad::words` of the core says it."""
    total = done + to_come
    if round(total) <= 0:
        return None
    if round(done) > 0 and round(to_come) > 0:
        return f"Load {done:.0f} of {total:.0f}"
    return f"Load {total:.0f}"


def load_weeks(calendar_state, today):
    """Each week's load and its bar, all to the scale of the highest shown."""
    for week in calendar_state["weeks"]:
        to_come = sum(one["numbers"]["load"] or 0.0 for day in week["days"] for one in day["cards"]
                      if one["status"] == "planned" and dt.date.fromisoformat(day["date"]) >= today)
        totals = week["totals"]
        totals.update({"to_come_load": to_come, "load_text": week_load(totals["done_load"], to_come)})
    highest = max(w["totals"]["done_load"] + w["totals"]["to_come_load"] for w in calendar_state["weeks"])
    for week in calendar_state["weeks"]:
        totals = week["totals"]
        totals["load_bar"] = None if totals["load_text"] is None else {
            "done": totals["done_load"] / highest, "to_come": totals["to_come_load"] / highest}


def card_lines(one, date):
    """The load with its name, and the line about a card."""
    nums, is_ridden = one["numbers"], one["status"] in ("done", "unplanned")
    load = amount(nums["load"])
    facts = [f"{date:%a} {date.day} {date:%b %Y}", nums["duration"]["text"],
             load and ("load " if is_ridden else "estimated load ") + load,
             None if one["status"] == "planned" else one["status_text"]]
    one["load_label"] = load and ("Load " if is_ridden else "Est. load ") + load
    one["facts_text"] = " · ".join(filter(None, facts))


def preview_line(workout_):
    load = amount(workout_["load"])
    workout_["facts_text"] = " · ".join(filter(None, [workout_["duration"]["text"], load and "estimated load " + load]))


def step6(data):
    """The fields of the second wire consolidation, beside the ones they succeed."""
    states = data["states"]
    calendar_state = states["calendar"]
    today = dt.date.fromisoformat(calendar_state["today"])
    calendar_state.update({"month_date": str(today.replace(day=1)), "month_text": calendar_state["month"]})
    calendar_state["previous"], calendar_state["following"] = month_offers(calendar_state)
    calendar_state["next"]["workout"]["problem_text"] = None
    workout_next = calendar_state["next"]["workout"]
    workout_next["steps"] = [{"length": {"s": 0.0, "text": line["length"]}, "line": i, "name": line["cue"],
                              "target_text": line["target"]} for i, line in enumerate(workout_next["lines"])]
    for week in calendar_state["weeks"]:
        week["monday_date"] = week["monday"]
        say_totals(week["totals"])
        is_now = any(day["date"] == calendar_state["today"] for day in week["days"])
        head, below = week_lines(week["totals"], is_now)
        week["totals"].update({"headline_text": head, "detail_texts": below})
        for day in week["days"]:
            date = dt.date.fromisoformat(day["date"])
            day.update({"empty_text": None if day["cards"] else "Rest", "date_text": day["label"], "is_in_month": date.month == today.month,
                        "is_past": date < today, "is_today": date == today})
            for one in day["cards"]:
                say_numbers(one["numbers"])
                card_lines(one, date)
                sid = {"id": one["session"]}
                made = {"open_ride": offer("open", "Open", {"open_ride": {"id": one["ride"]}}),
                        "ride": offer("ride", "Ride it", {"choose": {"ride": {"session": one["session"]}}}),
                        "skip": offer("leave_out", "Skip", {"skip_session": sid}),
                        "restore": offer("restore", "Restore", {"restore_session": sid})}
                one.update({"offers": [made[a] for a in one["actions"]], "moved_from_date": None,
                            "moved_from_text": None})

    load_weeks(calendar_state, today)
    preparation_state = states["preparation"]
    ride_next = calendar_state["next"]
    heading = "Today's session" if ride_next["date"] == calendar_state["today"] \
        else "Next session · " + ride_next["day"]
    ride_next["heading_text"] = heading
    ride_next["facts_text"] = " · ".join([ride_next["duration"]["text"], ride_next["notes"], "estimated load 72"])
    for workout_ in (ride_next["workout"], preparation_state["ride"]["workout"]):
        preview_line(workout_)
    preparation_state["test_page"] = None
    preparation_state["ride_offers"] = [
        offer("ride", f"{ride_next['title']} · {ride_next['duration']['text']}",
              {"choose": {"ride": {"session": ride_next["id"]}}}, about_text=heading, is_advised=True),
        offer("ride_free", "Free ride", {"choose": {"ride": "free"}}),
        offer("ride_race", "Race", {"choose": {"ride": "race"}}),
        offer("ride_test", "FTP test", {"choose": {"ride": {"ftp_test": "ramp"}}}),
        offer("choose_workout", "Workout", None)]
    preparation_state.update({
        "start_offer": offer("start", "Start the ride", {"start_ride": None}), "failure_text": None,
        "power_from": "power_meter", "power_from_text": "Pedals",
        "power_offers": [offer("choose", label, {"choose_power_source": {"source": source}},
                               is_chosen=source == "power_meter")
                         for source, label in (("power_meter", "Pedals"), ("trainer", "Trainer"))]})
    preparation_state["chosen_place"]["route_id"] = "flat"
    for entry in preparation_state["devices"]:
        entry["readiness_text"] = entry["connection_text"]
        entry["connection_text"] = entry["connection"].replace("_", " ")
    ride = preparation_state["ride"]
    ride.update({"page": "workout", "ride_kind": ride["kind"], "protocol": None, "slope_percent": None, "level_percent": None,
                 "planned_date": ride["planned_for"], "planned_date_text": ride["planned_day"]})
    states["route_picker"] = {"worlds": None}
    data["route_worlds"] = route_worlds()
    data["ride_setup"].update({"ride_kind": "workout", "protocol": None})

    for one in states["proposals"]["pending"]:
        one.update({"about_kind": None, "about_id": None, "made_unix_ms": one["made_at_unix_ms"],
                    "made_text": "Wed 23 Dec, 17:50", "expires_unix_ms": None, "expires_text": None,
                    "decided_unix_ms": None, "decided_text": None, "undone_unix_ms": None, "undone_text": None,
                    "fallen": [],
                    "offers": [offer("accept", "Apply", {"accept": {"id": one["id"]}}),
                               offer("decline", "Decline", {"decline": {"id": one["id"], "note": ""}})]})
        for line in one["lines"]:
            line["date_text"] = line["day"]
    # A newer proposal took one of the older one's changes.
    second = states["proposals"]["pending"][1]
    second["fallen"] = [{"place": 1, "because_text": "Replaced by a newer proposal",
                         "line": {"date": "2026-12-24", "date_text": "Thu 24 Dec", "day": "Thu 24 Dec",
                                  "text": "Endurance moves to Tue 29 Dec", "fields": [], "workout": None}}]

    strips = {one["ride"]: one["blocks"] for week in calendar_state["weeks"] for day in week["days"]
              for one in day["cards"] if one["ride"]}
    for index, one in enumerate(data["reviews"].values()):
        one.update(service_rows(one["id"], index))
        figures = one["figures"]
        rows = [("duration", "Duration", figures["duration"]["s"], figures["duration"]["text"]),
                ("distance", "Distance", figures["distance_m"], distance_text(figures["distance_m"])),
                ("average_power", "Average power", figures["average_power_w"], f"{figures['average_power_w']:.0f} W"),
                ("normalized_power", "Normalized power", figures["normalized_power_w"],
                 f"{figures['normalized_power_w']:.0f} W"),
                ("load", "Load", figures["load"], amount(figures["load"])),
                ("work", "Work", figures["work_kj"], f"{figures['work_kj']:.0f} kJ"),
                ("cadence", "Cadence", figures["cadence_rpm"], f"{figures['cadence_rpm']:.0f} rpm"),
                ("average_heart_rate", "Average heart rate", figures["average_heart_rate"],
                 f"{figures['average_heart_rate']:.0f} bpm"),
                ("max_heart_rate", "Highest heart rate", figures["max_heart_rate"],
                 f"{figures['max_heart_rate']:.0f} bpm")]
        if figures.get("intensity_text"):
            rows.insert(4, ("intensity", "Intensity", figures["intensity"], figures["intensity_text"]))
        one.update({"figure_list": [{"key": k, "name": n, "value": v, "text": t} for k, n, v, t in rows],
                    "fit_file": "made", "upload_state": one["upload"], "upload_page_url": None,
                    "publication_state": "open", "saved_unix_ms": one["saved_at_unix_ms"],
                    "when_text": one["when"], "offers": review_offers(one)})
        if one["planned"]:
            say_numbers(one["planned"]["planned"])
        rate = lambda action, label, said: offer(action, label, {"annotate_ride": {"id": one["id"], "annotation": said}})
        one.update({
            "feel_text": None, "effort_text": None, "note_text": "", "test_text": None, "test_stretch": None,
            "coach_look": None,
            "page": "workout",
            "effort_scale_text": "Effort, 1 (very easy) to 10 (maximal)",
            "feel_offers": [rate("rate_feel", word, {"feel": i + 1})
                            for i, word in enumerate(("Strong", "Good", "Normal", "Poor", "Weak"))],
            "effort_offers": [rate("rate_effort", str(n), {"effort": n}) for n in range(1, 11)],
            "note_offer": offer("write_note", "Note for yourself and the coach", None),
            "blocks": strips[one["id"]]})
        one["series"]["time_legend_text"] = "0:00 – " + figures["elapsed"]["text"]

    rider_ = states["rider"]
    for figure in rider_["figures"]:
        current = figure["current"]
        value = None if current is None else current["value"][figure["field"]]
        day = None if current is None else dt.date.fromisoformat(current["from"])
        figure.update({"value": value, "value_text": None if value is None else f"{value:g} {figure['unit']}".strip(),
                       "from_date": None if day is None else str(day),
                       "from_text": None if day is None else f"{day:%a} {day.day} {day:%b %Y}"})
    for one in rider_["history"]:
        day = dt.date.fromisoformat(one["entry"]["from"])
        one.update({"field": next(iter(one["entry"]["value"])), "from_date": str(day),
                    "from_text": f"{day:%a} {day.day} {day:%b %Y}",
                    "offers": [offer("delete", "Take out", {"remove_figure": {"id": one["id"]}},
                                     confirm_text=f'Take "{one["text"]}" out of the history?')]})
    for one in rider_["past_tests"]:
        one.update({"date_text": one["day"],
                    "offers": [offer("open", "Open", {"open_ride": {"id": one["ride"]}})]})
    for one in rider_["past_tests"]:
        one["text"] = f"{one['name']} · {one['proposed']} · {one['outcome']}"
        one["ftp_text"] = f"{one['result']['ftp_w']} W"
    rider_["test_offer"] = offer("ride_test", "FTP test", {"choose": {"ride": {"ftp_test": "ramp"}}})
    rider_["ftp_text"] = f"Set on Mon 7 Dec 2026. Next test planned {rider_['next_test']['day']}."
    rider_["watts_per_kg_text"] = f"{rider_['watts_per_kg']:.1f} W/kg"

    items = states["settings"]["items"]
    model = next(item for item in items if item["key"] == "coach.model")
    model["help"] = ""
    model["form"] = {"choice": [{"value": v, "label": label} for v, label in (
        ("", "Default"), ("haiku", "Haiku: quickest, uses the least"), ("sonnet", "Sonnet"),
        ("opus", "Opus: uses more"),
        ("fable", "Fable: the largest, uses the most"))]}
    items.append({
        **model, "key": "coach.effort", "label": "The coach's effort", "default": "medium", "value": "medium",
        "help": "",
        "form": {"choice": [{"value": v, "label": label} for v, label in (
            ("low", "Low: quickest, uses the least"), ("medium", "Medium"), ("high", "High"),
            ("xhigh", "Very high"), ("max", "Highest: slowest, uses the most"))]}})
    for item in items:
        dress_setting(item)

    sync = states["sync"]
    sync.update({"state_text": sync["status"], "problem_text": None, "compare_problem_text": None,
                 "compared_text": None, "last_sent_unix_ms": None, "last_sent_text": None})
    system = states["system"]
    system.update({"coach_state": "ready", "coach_state_text": system["coach_status"], "coach_is_trouble": False,
                   "data_directory_path": system["data_directory"], "data_size_text": system["data_size"],
                   "backed_up_unix_ms": None, "services_down": []})
    worlds_state = states["worlds"]
    worlds_state["directory_path"] = worlds_state["directory"]
    for one in worlds_state["worlds"]:
        one.update({"length_text": distance_text(one["length_m"]), "ascent_m": one["climb_m"],
                    "ascent_text": f"{one['climb_m']:.0f} m", "climbs_text": "1 climb",
                    "route_path": one["route"]})

    for snapshot in data["replay"]:
        live_ = snapshot["live"]
        live_.update({
            "gears": None, "step_text": f"Step {live_['step'] + 1} of {len(data['ride_setup']['steps'])}",
            "distance_number_text": f"{live_['distance_m'] / 1000:.1f}",
            "step_done_text": f"{live_['step_elapsed']['text']} of {live_['step_length']['text']}",
            "adherence_state": "on_target", "adherence_w": None,
            "distance_text": distance_text(live_["distance_m"]), "held": 171.0, "held_kind": "power",
            "held_text": live_["resistance"], "matching_state": "on", "matching_text": live_["matching"],
            "pause": None, "power_from": "power_meter", "power_from_text": "Pedals",
            "second_power_from": "trainer", "second_power_from_text": "Trainer",
            "speed_text": f"{live_['speed_kmh']:.1f} km/h", "speed_number_text": f"{live_['speed_kmh']:.1f}"})


def publish_offer(ride_id):
    return offer("publish", "Prepare for Strava", {"prepare_strava_post": {"ride_id": ride_id}},
                 about_text="Makes the file and text. You upload it yourself.")


def ridden_road(world_id, metres):
    """The road of a ride of `metres` round a world, as the core gives it: every lap one
    after the other with its places, and no world drawn under it."""
    drawn = HERE / ".." / ".." / "world" / "worlds"
    path = next(p.parent for p in sorted(drawn.glob("*/world.json"))
                if json.loads(p.read_text())["id"] == world_id)
    one, lap = json.loads((path / "world.json").read_text()), json.loads((path / "route.json").read_text())["points"]
    points, along, laps = [lap[0]], 0.0, 0
    while along < metres:
        for a, b in zip(lap, lap[1:] + lap[:1]):
            step = math.hypot(b[0] - a[0], b[1] - a[1])
            if step <= 0:
                continue
            share = min((metres - along) / step, 1.0)
            points.append([a[k] + share * (b[k] - a[k]) for k in range(3)])
            along += step * share
            if along >= metres:
                break
        laps += 1
    lap_m = one["length_m"]
    marks = [(m["name"], (so_far * lap_m + m["at_m"]) / metres) for so_far in range(laps)
             for m in one.get("landmarks", []) if so_far * lap_m + m["at_m"] <= metres]
    return preview(points, False, landmarks=marks)


def strava_post():
    """A ride made ready for Strava, a lap of The Hairpins and a bit; the fixture core
    gives it the ride's id and the answers."""
    # As far as an hour at these watts can get with that much climbing.
    road = ridden_road("hairpins", 17500.0)
    folder = "/home/rider/Downloads"
    name = "2026-12-21 The Hairpins.fit"
    return {"ride_id": "", "title": "The Hairpins · Sweet spot 3 × 10 min",
            "description": f"Indoor ride\n1:04 · {road['length_text']} · {road['ascent_text']} climbed\n"
                           "Workout: 3 × 10 min at 183–193 W\nAverage 148 W, normalized 151 W",
            "file_path": f"{folder}/{name}", "file_name": name, "folder_path": folder,
            "upload_url": "https://www.strava.com/upload/select",
            "notes": [],
            "preview": road, "offers": []}


def ride_again():
    """The core's way to ride a ride again."""
    return offer("ride_free", "Ride it again", {"choose": {"ride": "free", "place": "numbers"}})


def review_offers(ride):
    rid = {"id": ride["id"]}
    # As the core words it: a copy is told of where the ride's row says there is one.
    there = [name for name, row in zip(("intervals.icu", "Strava"), ride.get("services", []))
             if row["state_text"] in ("Sent", "From intervals.icu")]
    stays = {(): "", ("intervals.icu",): "\nThe copy on intervals.icu stays there.",
             ("Strava",): "\nThe activity on Strava stays there.",
             ("intervals.icu", "Strava"): "\nThe copies on intervals.icu and Strava stay there."}[tuple(there)]
    if ride.get("planned"):
        # Today in these fixtures is 23 December.
        past = ride.get("started_at", "")[:10] < "2026-12-23"
        stays = ("\nIts session will show as missed." if past else "\nIts session is to do again.") + stays
    offers = [offer("rename", "Rename", None),
              offer("delete", "Delete", {"delete_ride": rid},
                    confirm_text=f'Delete "{ride["title"]}" for good?{stays}')]
    offers.insert(0, publish_offer(ride["id"]))
    if ride["asks_to_upload"]:
        offers += [offer("upload", "Send to intervals.icu", {"answer_upload": {**rid, "send": True}}),
                   offer("keep_here", "Keep it here", {"answer_upload": {**rid, "send": False}})]
    return offers


def quick_start(data, kind, label, title, facts, note, ride, choose, world=None, shape=None):
    """A way into a ride, as the core's `home` has them."""
    seen = None
    if world:
        found = next(w for w in data["route_worlds"] if w["id"] == world)
        seen = found["routes"][0]["preview"]
    return {"kind": kind, "label": label, "title": title, "facts_text": facts, "note_text": note,
            "picture_path": None, "preview": seen, "blocks": blocks(shape) if shape else [],
            "ride": ride, "choose": choose}


def quick_starts(data, advised=None, first=False):
    """A free ride, a race and a workout; `first` is what a first start offers."""
    free_world = "flemish_sky" if first else "hairpins"
    # With no history the race is on the same flat world as the free ride.
    race_world = "flemish_sky" if first else "holloway"

    def ride(kind, label, what, place, action):
        command = {"choose": {"ride": what, "place": place}}
        return offer(action, label, command, is_advised=advised == kind)

    def other(action, label, what, world):
        return offer(action, label, {"choose": {"ride": what, "place": {"world": world}}})

    sweet = {"workout": "01a29e96-9b40-7000-8000-00000000ffff"}
    return [
        quick_start(data, "free", "Free ride", "Flemish Sky" if first else "The Hairpins",
                    "15.2 km · 17 m ↑" if first else "14.4 km · 429 m ↑",
                    "A flat one to start" if first else "Last ridden Wed 23 Dec",
                    ride("free", "Ride", "free", {"world": free_world}, "ride_free"),
                    other("change_place", "Change…", "free", free_world), world=free_world),
        quick_start(data, "race", "Race", "Flemish Sky" if first else "The Holloway",
                    "15.2 km · 1 lap · 11 riders" if first else "10.9 km · 1 lap · 11 riders",
                    None if first else "Saved race",
                    ride("race", "Race", "race", {"world": race_world}, "ride_race"),
                    other("new_race", "New race…", "race", race_world), world=race_world),
        quick_start(data, "workout", "Workout", "Sweet spot 3 × 10", "1 h 05" if first else "1 h 05 · load 66",
                    "Targets need your FTP" if first else "Last ridden Mon 21 Dec",
                    ride("workout", "Ride", sweet, "numbers", "ride"),
                    offer("choose_workout", "Library…", None), shape=SS),
    ]


def home_session(card, title, facts, about, plan_name, advised):
    done = card["status"] == "done"
    if done:
        command = offer("open", "Open the ride", {"open_ride": {"id": card["ride"]}})
    else:
        command = offer("ride", "Ride", {"choose": {"ride": {"session": card["session"]}}},
                        is_advised=advised)
    return {"id": card["session"], "title": title, "facts_text": facts, "about_text": about,
            "plan_name": plan_name, "blocks": card["blocks"], "status": card["status"],
            "status_text": "Done" if done else "Planned", "offer": command}


def end_to_end(blocks):
    """The blocks side by side over the whole width, each as wide as it was to the others."""
    whole = sum(block["right"] - block["left"] for block in blocks)
    made, at = [], 0.0
    for block in blocks:
        wide = (block["right"] - block["left"]) / whole
        made.append(dict(block, left=at, right=at + wide))
        at += wide
    return made


# The plan of each session of a day of several plans.
PLAN_NAMES = {}


def totals_plans(cards_by_date):
    """The plans that the sessions of the week are of."""
    return {PLAN_NAMES[card["session"]] for cards in cards_by_date.values() for card in cards
            if card.get("session") in PLAN_NAMES}


def week_strip(data, today, layout, cards_by_date, totals):
    days = []
    monday = dt.date(2026, 12, 21)
    for i in range(7):
        day = monday + dt.timedelta(days=i)
        cards = cards_by_date.get(day.isoformat(), [])
        is_today = day.isoformat() == today
        label = f"{day:%a} {day.day}"
        empty = None
        if not cards:
            empty = "Rest" if layout == "today" else "Today" if is_today else None
        if is_today and layout == "today":
            label += " · Today"
        title, facts = None, None
        if len(cards) == 1:
            one = cards[0]
            title = one["title"]
            load = one["numbers"]["load_text"]
            done = one["ride"] is not None
            facts = " · ".join(filter(None, [one["numbers"]["duration"]["text"],
                                             load and (f"load {load}" if done else f"est. {load}")]))
        elif cards:
            title, facts = f"{len(cards)} sessions", "2 h 10 · est. 132"
        status = None
        if len(cards) == 1 and cards[0]["status"] in ("skipped", "missed"):
            status = cards[0]["status_text"]
        several = len(totals_plans(cards_by_date)) > 1
        entries = [{"facts_text": " · ".join(filter(None, [
            one["numbers"]["duration"]["text"],
            one["numbers"]["load_text"] and f"{'load' if one['ride'] else 'estimated load'} "
            f"{one['numbers']['load_text']}",
            None if one["status"] == "planned" else one["status_text"]])),
            "plan_name": PLAN_NAMES.get(one.get("session")) if several else None,
            "again": ride_again() if one["ride"] else None} for one in cards]
        days.append({"entries": entries, "label": label, "heading_text": f"{day:%A} {day.day} {day:%B}", "is_today": is_today,
                     "title_text": title, "facts_text": facts, "status_text": status,
                     "calendar_day": {"date": day.isoformat(), "label": str(day.day), "cards": cards,
                                      "empty_text": empty, "date_text": str(day.day), "is_in_month": True,
                                      "is_past": day.isoformat() < today, "is_today": is_today,
                                      **drop(day, day.isoformat() >= today)}})
    return {"totals_text": totals, "days": days}


def coach_slot(text=None, day=None, proposals=0, about=None):
    line = None
    if text:
        line = {"at_unix_ms": 1797957000000, "day": day, "written_text": day, "text": text, "undo": None,
                "offers": []}
    said = None if not proposals else "1 proposed change" if proposals == 1 else f"{proposals} proposed changes"
    return {"line": line, "about_text": about, "fallback_text": None, "proposals": proposals,
            "proposals_text": said}


def first_steps(name=None):
    def step(kind, title, state, about, label, advised, offered=None, done=False):
        return {"kind": kind, "title": title, "state_text": state, "about_text": about, "is_done": done,
                "label": label, "offer": offered, "is_advised": advised}

    test = offer("ride_test", "FTP test", {"choose": {"ride": {"ftp_test": "ramp"}}})
    return [
        step("trainer", "Connect a trainer", name or "Searching, none found yet",
             "Turn it on and pedal a little.", "Devices", name is None, done=name is not None),
        step("rider", "Say who you are", "Weight and FTP not set", "For speed, zones and load.", "Rider",
             name is not None),
        step("ftp_test", "No FTP yet?", "Optional, needs a trainer", "A test finds it, any day.",
             "FTP test", False, test),
    ]


def goals_line(goals, later=None):
    """Every goal in the heading line, with more than one; `later` as seen a day earlier."""
    if len(goals) < 2:
        return None
    said = [f"{goal['name']} in {goal['days_to_goal'] + 1} days" if later else
            f"{goal['name']} {goal['days_to_goal_text']}" for goal in goals]
    return " · ".join(["Week 3 of 17"] + said)


def home(data):
    """The home page: `states["home"]` with a plan, and `homes` with every other layout."""
    states = data["states"]
    week = {day["date"]: day["cards"] for day in states["calendar"]["weeks"][1]["days"]}
    done21, done23 = week["2026-12-21"][0], week["2026-12-23"][0]
    today, long_ride = dict(week["2026-12-25"][0]), week["2026-12-27"][0]
    goals = states["plan"]["goals"]
    said = ("Monday's 3 × 10 went as planned and your heart rate stayed steady across the efforts, "
            "so Friday goes to 3 × 12.")
    ride_it = home_session(today, "Sweet spot 3 × 12 min", "1 h 10 · estimated load 72",
                           "3 × 12 min at 167–175 W with 5 min easy between", "Ronde van Vlaanderen", True)
    plan_week = {date: week.get(date, []) for date in ("2026-12-21", "2026-12-23", "2026-12-25",
                                                       "2026-12-27")}
    base = {"layout": "today", "heading_text": "Friday 25 December",
            "line_text": "Week 3 of 17 · 99 days to We Ride Flanders 160 km",
            "today": {"sessions": [ride_it], "sessions_text": None, "head_text": None, "empty_text": None,
                      "missing_text": None},
            "tomorrow": None, "goals_line_text": goals_line(goals), "no_plan_text": None, "quick_starts": quick_starts(data), "ftp": None,
            "goals": goals, "goals_title_text": states["plan"]["goals_title_text"],
            "week": week_strip(data, "2026-12-25", "today", plan_week,
                               "2 h 20 of 6 h 00 planned · load 123 of 300"),
            "coach": coach_slot(said, "Mon 21 Dec", 1), "steps": []}

    done = copy.deepcopy(base)
    ridden = dict(today, status="done", ride=done21["ride"])
    done["today"]["sessions"] = [home_session(ridden, "Sweet spot 3 × 12 min", "1 h 10 · load 72", None,
                                              "Ronde van Vlaanderen", False)]

    two = copy.deepcopy(base)
    # Another session in every figure: shorter, lighter, two efforts instead of three.
    second = copy.deepcopy(today)
    second.update({"session": ident(), "title": "Tempo 2 × 16",
                   "blocks": end_to_end(today["blocks"][:4] + today["blocks"][-1:]),
                   "facts_text": "Fri 25 Dec 2026 · 1 h 00 · estimated load 60",
                   "load_label": "Est. load 60"})
    second["numbers"].update({"load": 60.0, "load_text": "60",
                              "duration": span(3600, "1 h 00")})
    PLAN_NAMES[today["session"]] = "Ronde van Vlaanderen"
    PLAN_NAMES[second["session"]] = "Spring Hills Gran Fondo"
    two["today"] = {"sessions": [ride_it, home_session(second, "Tempo 2 × 16", "1 h 00 · estimated load 60",
                                                       None, "Spring Hills Gran Fondo", False)],
                    "sessions_text": "2 sessions · 2 h 10", "head_text": None, "empty_text": None,
                    "missing_text": None}
    two["week"] = week_strip(data, "2026-12-25", "today",
                             dict(plan_week, **{"2026-12-25": [today, second]}),
                             "2 h 20 of 7 h 00 planned · load 123 of 360")

    rest = copy.deepcopy(base)
    rest.update({"layout": "rest", "heading_text": "Thursday 24 December", "goals_line_text": goals_line(goals, True),
                 "line_text": "Week 3 of 17 · 100 days to We Ride Flanders 160 km",
                 "today": {"sessions": [], "sessions_text": None, "head_text": "Nothing planned today",
                           "empty_text": "Rest day", "missing_text": None},
                 "tomorrow": {"line_text": "Tomorrow: Sweet spot 3 × 12 · 1 h 10", "blocks": today["blocks"]},
                 "week": week_strip(data, "2026-12-24", "today", plan_week,
                                    "2 h 20 of 6 h 00 planned · load 123 of 300")})

    ftp = offer("ride_test", "FTP test", {"choose": {"ride": {"ftp_test": "ramp"}}})
    none = copy.deepcopy(base)
    none.update({"layout": "ride", "goals_line_text": None, "heading_text": "Ride", "line_text": "Friday 25 December", "today": None,
                 "no_plan_text": "No plan followed.", "quick_starts": quick_starts(data, advised="free"),
                 "ftp": {"text": "FTP 190 W, set 7 Dec", "offer": ftp}, "goals": [], "goals_title_text": "Goal",
                 "week": week_strip(data, "2026-12-25", "ride",
                                    {"2026-12-21": [done21], "2026-12-23": [done23]},
                                    "2 rides · 2 h 20 · 59 km · load 123"),
                 "coach": coach_slot("Two rides this week, 2 h 20. Your heart rate stayed steady on the "
                                     "long one.", "Wed 23 Dec")})

    first = copy.deepcopy(none)
    first.update({"layout": "first_start", "heading_text": "Welcome to Coach",
                  "line_text": "Connect a trainer to ride. The rest can wait.",
                  "no_plan_text": None, "quick_starts": quick_starts(data, first=True), "ftp": None,
                  "week": None, "steps": first_steps(),
                  "coach": coach_slot(about="Tell me your goal and I'll plan it. "
                                            "Or just ride.")})

    states["home"] = base
    data["homes"] = {"plan": base, "done": done, "two": two, "rest": rest, "none": none, "first": first}


def main():
    pages = core_pages()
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
            "calendar": cal, "devices": devices(), "plan": pages["plan, several"], "review": {"open": None},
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
                    "annotation_state": None, "annotation_text": None,
                    "saved_at_unix_ms": 0, "saved_text": "Saved on this computer"})
    for one in data["states"]["proposals"]["pending"]:
        one.update({"can_undo": False, "decided_at_unix_ms": None, "undone_at_unix_ms": None})
    for snapshot in data["replay"]:
        kmh = snapshot["live"].get("speed_kmh")
        snapshot["live"].update({"lap": None, "lap_distance_m": None,
                                 "speed_mps": None if kmh is None else kmh / 3.6})
    data["states"]["launch"] = {"is_ready": True, "unfinished": []}
    # The fitness as the core made it of an invented history (`fitness.json`).
    made = json.loads((HERE / "fixtures" / "golden" / "fitness.json").read_text())
    data["states"]["fitness"] = made["plan"]
    # The interrupted ride of the mock-up `Recover.dc.html`.
    block = lambda left, right, high, zone: {"left": left / 70.0, "right": right / 70.0,
                                             "left_height": high, "right_height": high, "zone": zone,
                                             "is_free": False, "has_height": True}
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
    data["season"] = pages["open_plan, a season"]["plan"]["id"]
    core_words(data)
    data["differences"] = differences(data["states"]["calendar"])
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
    step6(data)
    states_golden = json.loads((HERE / "fixtures" / "golden" / "states.json").read_text())
    data["strava_states"] = strava_states(states_golden)
    data["states"]["strava"] = data["strava_states"]["accounts"]["not linked"]
    ride = "01a29e96-9b40-7000-8000-000000000003"
    data["row_cases"] = {"ride": ride, **row_cases(ride)}
    data["states"].update({"strava_post": {"post": None}, "open_plan": {"plan": None},
                           "link_question": {"question": None},
                           "ride_review": {"stage": "closed", "ride": None, "problem_text": None}})
    data["open_plans"] = open_plans(pages)
    # The page of the FTP tests, and what follows one: the end, the ride, the proposals.
    data["test_page"] = pages["preparation, a test"]["test_page"]
    planned = next(card for week in cal["weeks"] for day in week["days"] for card in day["cards"]
                   if card["title"] == "FTP test")
    data["planned_test"] = {"session": planned["session"],
                            "test_page": pages["preparation, a planned test"]["test_page"]}
    data["after_test"] = {"ride": pages["ride, after a test"], "ride_review": pages["ride_review, after a test"],
                          "proposals": pages["proposals, after a test"]}
    data["after_ride"] = {"ride_review": pages["ride_review, after a ride"]}
    # Those two can be opened like any other.
    for after in ("after_test", "after_ride"):
        ride = data[after]["ride_review"]["ride"]
        data["reviews"][ride["id"]] = ride
    data["strava_post"] = strava_post()
    home(data)
    # The devices before a ride with the pedals' battery getting low.
    low = [dict(one) for one in data["states"]["preparation"]["devices"]]
    low[1].update({"battery_percent": 15, "battery_low_text": "Battery low, 15 %"})
    data["battery_low"] = low
    out = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "fixtures" / "mockup.json"
    out.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(f"wrote {out} ({out.stat().st_size} bytes)")


main()
