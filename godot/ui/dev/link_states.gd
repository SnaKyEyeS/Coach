extends RefCounted
## What the core says of rides and planned sessions, for tests and captures: its
## own examples (`golden/link.json`), in which rides of the demo were taken in
## from their files and stand beside the sessions they were.


## The content of an area in one of the examples, such as "calendar, one".
static func state(example: String) -> Dictionary:
	var all: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/link.json"))
	var said: Dictionary = all[example].state
	return (said.values()[0] as Dictionary).duplicate(true)


## The calendar with one ride to link ("one"), that ride linked ("one linked"),
## or with three rides to link ("several").
static func calendar(which: String) -> Dictionary:
	return state("calendar, " + which)


## The area `link_question`, of one ride or of three; of three the second is
## unticked, or all are ticked.
static func question(several: bool, all_ticked := false) -> Dictionary:
	if not several:
		return state("link_question, one")
	return state("link_question, several" if all_ticked else "link_question, unticked")


## The ride of the calendar "one" and a session of another day, after the ride's,
## that it can be dragged onto, with the command.
static func drag(calendar_state: Dictionary) -> Dictionary:
	for week: Dictionary in calendar_state.weeks:
		for day: Dictionary in week.days:
			for card: Dictionary in day.cards:
				var targets: Array = card.link_targets
				for target: Dictionary in targets:
					var session := _day_of(calendar_state, str(target.session))
					if session > str(day.date):
						return {"ride": str(card.ride), "session": str(target.session),
							"command": target.offer.command}
	return {}


static func _day_of(calendar_state: Dictionary, session: String) -> String:
	for week: Dictionary in calendar_state.weeks:
		for day: Dictionary in week.days:
			for card: Dictionary in day.cards:
				if str(card.session) == session:
					return str(day.date)
	return ""


## The area `review` with a ride from a file that was a session.
static func linked_review() -> Dictionary:
	return state("review, linked")
