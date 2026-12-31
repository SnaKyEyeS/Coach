"""A stand-in for intervals.icu on 127.0.0.1, as far as the app asks of it.

It keeps a calendar and the rides it is sent, in memory. Two addresses that the real
service does not have are for the driver of the soak run: `POST /soak/change` edits
an entry of the calendar, as a rider would on the service's own page, and
`GET /soak/state` says what is there.
"""

import datetime
import json
import random
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Intervals:
    def __init__(self, seed):
        self.lock = threading.Lock()
        self.random = random.Random(seed)
        self.events = {}
        self.activities = {}
        self.number = 0
        self.requests = 0
        stand_in = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def handle_one(self):
                length = int(self.headers.get("Content-Length") or 0)
                body = self.rfile.read(length) if length else b""
                url = urllib.parse.urlsplit(self.path)
                query = dict(urllib.parse.parse_qsl(url.query))
                with stand_in.lock:
                    stand_in.requests += 1
                    status, answer = stand_in.reply(self.command, url.path, query, body)
                data = answer if isinstance(answer, bytes) else json.dumps(answer).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(data)
                self.close_connection = True

            do_GET = do_POST = do_PUT = do_DELETE = handle_one

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.daemon_threads = True
        self.address = "http://127.0.0.1:%d" % self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def close(self):
        self.server.shutdown()

    def take_number(self):
        self.number += 1
        return self.number

    def reply(self, method, path, query, body):
        parts = [part for part in path.split("/") if part]
        if parts[:1] == ["soak"]:
            return self.soak(parts[1], body)
        if parts[:2] != ["api", "v1"]:
            return 404, {}
        parts = parts[2:]
        if parts[:1] == ["activity"]:
            return self.activity(method, parts[1:], body)
        if parts[:1] != ["athlete"] or len(parts) < 2:
            return 404, {}
        athlete, rest = parts[1], parts[2:]
        if not rest:
            return 200, {
                "id": athlete,
                "icu_weight": 72.0,
                "sportSettings": [{"types": ["Ride"], "ftp": 220, "max_hr": 188}],
            }
        if rest == ["wellness"]:
            return 200, []
        if rest[0] == "activities":
            if method == "GET":
                return 200, [one["listed"] for one in self.activities.values()]
            return self.upload(query, body)
        if rest[0] == "events":
            return self.event(method, rest[1:], query, body)
        return 404, {}

    def event(self, method, rest, query, body):
        if not rest:
            if method == "GET":
                oldest = query.get("oldest", "0000")
                newest = query.get("newest", "9999")
                return 200, [
                    event
                    for event in self.events.values()
                    if oldest <= event["start_date_local"][:10] <= newest
                ]
            event = json.loads(body)
            event["id"] = self.take_number()
            self.events[str(event["id"])] = event
            return 200, event
        event = self.events.get(rest[0])
        if event is None:
            return 404, {}
        if method == "PUT":
            event.update(json.loads(body))
        if method == "DELETE":
            del self.events[rest[0]]
        return 200, event

    def upload(self, query, body):
        # The form has one file; what is between its head and the closing boundary is it.
        start = body.find(b"\r\n\r\n") + 4
        content = body[start : body.rfind(b"\r\n--")]
        for name, one in self.activities.items():
            if one["listed"].get("external_id") == query.get("external_id"):
                return 200, {"id": name, "activities": [{"id": name}]}
        name = "i%d" % self.take_number()
        self.activities[name] = {
            "file": content,
            "listed": {
                "id": name,
                "type": "Ride",
                "name": query.get("name"),
                "external_id": query.get("external_id"),
                "start_date_local": datetime.datetime.now().replace(microsecond=0).isoformat(),
                "elapsed_time": 200,
                "distance": 1000,
            },
        }
        return 201, {"id": name, "activities": [{"id": name}]}

    def activity(self, method, rest, body):
        one = self.activities.get(rest[0]) if rest else None
        if one is None:
            return 404, {}
        if rest[1:] == ["file"]:
            return 200, one["file"]
        if method == "PUT":
            one["listed"].update(json.loads(body))
        return 200, one["listed"]

    def soak(self, what, body):
        if what == "state":
            return 200, {
                "events": list(self.events.values()),
                "activities": len(self.activities),
                "requests": self.requests,
            }
        if what == "change":
            today = datetime.date.today().isoformat()
            ahead = sorted(
                (e for e in self.events.values() if e["start_date_local"][:10] >= today),
                key=lambda e: e["id"],
            )
            if not ahead:
                return 200, {"changed": None}
            event = self.random.choice(ahead)
            event["name"] = "Changed there %d" % self.take_number()
            return 200, {"changed": event["name"]}
        return 404, {}
