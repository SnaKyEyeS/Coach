extends RefCounted
## What the core says of rides and planned sessions, made up for tests and
## captures: the question, a calendar with a ride to drag, a linked ride's review.

const RIDE := "01a29e96-9b40-7000-8000-0000000000a1"
const RIDES := [RIDE, "01a29e96-9b40-7000-8000-0000000000a2", "01a29e96-9b40-7000-8000-0000000000a3"]
const SESSIONS := ["01a29e96-9b40-7000-8000-0000000000b1", "01a29e96-9b40-7000-8000-0000000000b2",
	"01a29e96-9b40-7000-8000-0000000000b3"]


static func offer(action: String, label: String, command: Dictionary) -> Dictionary:
	return {"action": action, "label": label, "command": command, "why_not_text": null,
		"confirm_text": null, "is_advised": false}


## The area `link_question`, of one ride or of three with the second unticked.
static func question(several: bool) -> Dictionary:
	var rows := []
	var caption: Variant = "Imported ride · Sat 2 Jan · 2 h 31"
	var title := "Was this Long ride, Zone 2?"
	var links := [{"ride": RIDES[0], "session": SESSIONS[0]}]
	var label := "Link"
	var refuse: Variant = offer("no", "No", {"link_rides": {"links": [], "refused": [RIDE]}})
	var all := [RIDE]
	if several:
		caption = null
		title = "Were these your planned sessions?"
		label = "Link 2"
		refuse = null
		all = RIDES
		links = [{"ride": RIDES[0], "session": SESSIONS[0]}, {"ride": RIDES[2], "session": SESSIONS[2]}]
		var said := [["Tue 29 Dec · 1 h 12", "Endurance, Zone 2"], ["Thu 31 Dec · 1 h 02", "Sweet spot 3 × 10"],
			["Sat 2 Jan · 2 h 31", "Long ride, Zone 2"]]
		for i in 3:
			rows.append({"ride": RIDES[i], "ride_text": said[i][0], "session_text": said[i][1],
				"is_ticked": i != 1,
				"tick": offer("choose", "", {"tick_link": {"ride": RIDES[i], "is_ticked": i == 1}})})
	return {"question": {"caption_text": caption, "title_text": title, "rows": rows,
		"link": offer("link", label, {"link_rides": {"links": links, "refused": []}}),
		"refuse": refuse, "put_off": offer("put_away", "Not now", {"put_off_link": {"rides": all}})}}


## Puts a ride from a file into the calendar of the fixtures and offers it the
## first session that is planned, which it returns with the command.
static func draggable(calendar: Dictionary) -> Dictionary:
	var days := []
	for week: Dictionary in calendar.weeks:
		days.append_array(week.days)
	var at := 0
	var session := {}
	for i in days.size():
		for card: Dictionary in days[i].cards:
			if card.status == "planned" and session.is_empty():
				session = card
				at = i
	var done := {}
	for day: Dictionary in days:
		for card: Dictionary in day.cards:
			if card.status == "done" and done.is_empty():
				done = card
	var command := {"link_rides": {"links": [{"ride": RIDE, "session": session.session}], "refused": []}}
	var ride: Dictionary = done.duplicate(true)
	ride.merge({"session": null, "ride": RIDE, "status": "unplanned", "status_text": "Not planned",
		"title": "Morning ride", "planned": null, "is_imported": true, "drag": null,
		"link_targets": [{"session": session.session, "offer": offer("link",
			"Link to %s · moves it to %s" % [session.title, _day_before(days[at - 1])], command)}]}, true)
	(days[at - 1].cards as Array).append(ride)
	days[at - 1].empty_text = null
	return {"ride": RIDE, "session": str(session.session), "command": command}


## "Thu 24", as the core says a day.
static func _day_before(day: Dictionary) -> String:
	return "%s %s" % [["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][Time.get_datetime_dict_from_datetime_string(
		str(day.date), true).weekday], str(day.label)]


## The area `review` with a ride from a file that was a session.
static func linked_review(fixture: Node) -> Dictionary:
	var reviews: Dictionary = fixture.get("_data").reviews
	var open: Dictionary = (reviews.values()[0] as Dictionary).duplicate(true)
	open.title = "Long ride, Zone 2"
	open.file_title_text = "Morning ride"
	open.unlink = offer("unlink", "Unlink", {"unlink_ride": {"ride": str(open.id)}})
	return {"open": open}
