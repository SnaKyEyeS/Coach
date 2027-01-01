extends Node
## A stand-in for the core client with the same face, fed from files: the sample
## data of the mock-ups (`mockup`) or the core's golden examples
## (`golden:empty`, `golden:before the ride`, `golden:in the ride`,
## `golden:after the ride`). It answers the commands the interface sends well
## enough to walk through every screen, and replays a short recorded ride.
## It decides nothing: it is a puppet for development, tests and captures.
##
## Command line: `--scenario=NAME`, `--status=connecting|lost|version_mismatch`,
## `--ride` (start in a ride), `--world` (that ride has a world).

signal changed(area: String)
signal connection_changed(status: String)
signal event(service: String, event: Variant)
signal events_missed()

const DIR := "res://ui/dev/fixtures/"
const AREAS := ["calendar", "chosen_route", "coach_notes", "devices", "fitness", "gearing", "home", "launch", "library", "link_question", "live_ride", "notices", "open_plan", "plan", "plan_grid",
	"preparation", "proposals", "readings", "review", "ride", "ride_review", "ride_setup", "rider", "route_map", "route_picker", "settings",
	"strava", "strava_post", "sync", "system", "workout_editor", "worlds"]

## The core's words for what a ride not yet begun refuses.
const NOT_STARTED := "Pedal to start the ride first."

## Every command sent, for tests.
var sent: Array[Dictionary] = []
## What the core answers an interface that tells its graphics card.
var starts_again := false
## The next commands fail with this message.
var fail_with := ""
## What the next ride's end says went wrong.
var problems: Array = []
## The differences that are refused when they are settled, by id: why.
var refused_answers := {}
var status := "ready"

var _content := {}
var _revisions := {}
var _data := {}
var _replay_at := -1.0
var _replay_index := -1
var _replies: Array = []
var _chat: FixtureChat


func _init(scenario := "", with_status := "") -> void:
	var arguments := OS.get_cmdline_user_args()
	var riding := false
	var world := false
	for argument in arguments:
		if argument.begins_with("--scenario=") and scenario.is_empty():
			scenario = argument.trim_prefix("--scenario=")
		elif argument.begins_with("--status=") and with_status.is_empty():
			with_status = argument.trim_prefix("--status=")
		riding = riding or argument == "--ride"
		world = world or argument == "--world"
	status = with_status if with_status else "ready"
	_chat = FixtureChat.new(self)
	add_child(_chat)
	load_scenario(scenario if scenario else "mockup")
	set_process(false)
	if riding:
		start_ride(world)


static func read(file: String) -> Dictionary:
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(DIR + file))
	assert(parsed is Dictionary, "fixture unreadable: " + file)
	return parsed


func load_scenario(scenario: String) -> void:
	_data = read("mockup.json")
	_content = {}
	if scenario.begins_with("golden:"):
		var phase := scenario.trim_prefix("golden:")
		var golden := read("golden/states.json")
		for area in AREAS:
			var key := "%s, %s" % [area, phase]
			# A phase with no example of an area takes the ride's eve.
			if not golden.has(key):
				key = "%s, before the ride" % area
			if golden.has(key):
				_content[area] = golden[key].state[area]
	else:
		_content = _data.states.duplicate(true)
	if not _content.has("gearing"):
		# The presets whole, as a real core said them; the golden examples cut lists.
		var recorded := ReplayCore.new("empty")
		_content.gearing = recorded.state("gearing").gearing
		recorded.free()
	if not scenario.begins_with("golden:"):
		_content.chosen_route = {"route": _shown_route()}
		_content.route_map = {"map": null}
	for area in AREAS:
		_revisions[area] = 1 if _content.has(area) else 0


func _ready() -> void:
	_announce.call_deferred()


func _announce() -> void:
	connection_changed.emit(status)


func set_status(to: String) -> void:
	status = to
	connection_changed.emit(to)


## The stand-in for the coach, for tests to steer.
func chat() -> FixtureChat:
	return _chat


## What an area holds, for tests to change.
func object_of(area: String) -> Dictionary:
	return _content.get(area, {})


## The fitness as made of an invented history: "plan", "no_plan", "recent",
## "no_rides", "no_ftp".
func show_fitness(made: String) -> void:
	set_area("fitness", read("golden/fitness.json")[made])


## The home page in one of its layouts: "plan", "done", "two", "rest", "none",
## "first".
func show_home(name_of: String) -> void:
	set_area("home", _data.homes[name_of].duplicate(true))


## intervals.icu differs: all the kinds that are told one in a row, or those
## `only` names, and as the core then words the sync.
func differ(only: Array = [], held_back := false) -> void:
	var rows: Array = _data.differences.rows.filter(
		func(row: Dictionary) -> bool: return only.is_empty() or str(row.id) in only or str(row.kind) in only)
	_set_differences(rows.duplicate(true))
	var sync := object_of("sync").duplicate(true)
	sync.held_back_text = _data.differences.held_back_text if held_back else null
	set_area("sync", sync)


## As the core: the rows, what is chosen in them marked, and the foot's line and
## button for that.
func _set_differences(rows: Array, settled := 0) -> void:
	var sync := object_of("sync").duplicate(true)
	sync.differences = rows
	var said := "%d to settle" % rows.size() if rows.size() else "in sync"
	sync.state_text = said
	sync.status = said
	sync.account_text = "Connected" if rows.size() else "Connected · in sync"
	sync.differences_text = null
	if rows.size():
		sync.differences_text = "%d difference%s with intervals.icu" % [rows.size(), "" if rows.size() == 1 else "s"]
	sync.foot = _foot(rows, settled)
	set_area("sync", sync)


func _foot(rows: Array, settled: int) -> Dictionary:
	var answers: Array = []
	var counts := {}
	for row: Dictionary in rows:
		for side: Dictionary in [row.here, row.there]:
			if not side.chosen:
				continue
			var how_many := 4 if str(row.id) == "deleted_here" else 1
			counts[side.effect] = int(counts.get(side.effect, 0)) + how_many
			var action := "keep_mine" if side.offer.action == "keep_mine" else \
				"leave" if side.offer.action == "ignore" else "take_theirs"
			answers.append({"id": row.id, "mark": row.mark, "action": action})
	var line := "Nothing is written until you press Settle."
	if rows.is_empty():
		return {"line": "Nothing left to settle.", "settle": null}
	if not answers.is_empty():
		var parts: Array = [
			_phrase(counts, [["replaces_there", "replaces %d"], ["sends_again", "sends %d again"],
				["deletes_there", "deletes %d"]], " on intervals.icu."),
			_phrase(counts, [["takes_over", "takes %d over"], ["deletes_here", "deletes %d"]], " here.")]
		var left := int(counts.get("leaves", 0))
		if left > 0:
			parts.append("Leaves %d as %s." % [left, "it is" if left == 1 else "they are"])
		line = " ".join(parts.filter(func(part: String) -> bool: return not part.is_empty()))
	elif settled > 0:
		line = "%d settled. The rest waits for later." % settled
	var settle := _plain_offer("settle", "Settle", null)
	if answers.is_empty():
		settle.refused_text = "Choose a value first."
	else:
		settle = _plain_offer("settle", "Settle %d" % answers.size(),
			{"settle_differences": {"answers": answers}})
	return {"line": line, "settle": settle}


func _phrase(counts: Dictionary, verbs: Array, end: String) -> String:
	var said: Array = []
	for one: Array in verbs:
		if int(counts.get(one[0], 0)) > 0:
			said.append(str(one[1]) % int(counts[one[0]]))
	if said.is_empty():
		return ""
	var last: String = said.pop_back()
	var joined := last if said.is_empty() else ", ".join(said) + " and " + last
	return joined.left(1).to_upper() + joined.substr(1) + end


func _forget_difference_choices() -> void:
	for row: Dictionary in object_of("sync").get("differences", []):
		for side: Dictionary in [row.here, row.there]:
			if side.chosen:
				_choose_difference(str(row.id), null)
		row.note_text = null


## Chooses a side, or with no action takes the choice back.
func _choose_difference(id: String, action: Variant) -> void:
	var rows: Array = object_of("sync").get("differences", []).duplicate(true)
	for row: Dictionary in rows:
		if str(row.id) != id:
			continue
		row.note_text = null
		for name_of: String in ["here", "there"]:
			var side: Dictionary = row[name_of]
			var offered := "leave" if side.offer.action == "ignore" else str(side.offer.action)
			side.chosen = action != null and offered == str(action)
			var command := {"id": id, "mark": row.mark}
			if not side.chosen:
				command.action = offered
			side.offer.command = {"choose_difference": command}
	_set_differences(rows)


## As the core: what is answered is done and its row goes; what is named in
## `refused_answers` is refused with that sentence.
func _settle(answers: Array) -> Array:
	var rows: Array = object_of("sync").get("differences", []).duplicate(true)
	var results: Array = []
	var settled := 0
	for answer: Dictionary in answers:
		var id := str(answer.id)
		var why: Variant = refused_answers.get(id)
		results.append({"id": id, "refused_text": why})
		for row: Dictionary in rows.duplicate():
			if str(row.id) != id:
				continue
			if why == null:
				rows.erase(row)
				settled += 1
			else:
				row.note_text = why
				for name_of: String in ["here", "there"]:
					var side: Dictionary = row[name_of]
					if side.chosen:
						side.chosen = false
						side.offer.command.choose_difference.action = \
							"leave" if side.offer.action == "ignore" else side.offer.action
	_set_differences(rows, settled)
	return results


## As after a crash: a ride waits to be decided on.
func interrupt() -> void:
	set_area("launch", {"is_ready": true, "unfinished": [_data.unfinished]})


## The pedals' battery is getting low, as the rows before a ride say it.
func low_battery() -> void:
	var preparation: Dictionary = _content.get("preparation", {}).duplicate(true)
	preparation.devices = _data.battery_low.duplicate(true)
	set_area("preparation", preparation)


func services() -> PackedStringArray:
	return PackedStringArray(["chat"])


func tell(service: String, message: Variant) -> void:
	if service == "chat" and status == "ready":
		_chat.told(message)


func areas() -> PackedStringArray:
	return PackedStringArray(AREAS)


func state(area: String) -> Dictionary:
	if status == "connecting" or not _content.has(area):
		return {}
	var value: Variant = _content[area]
	return {area: value.duplicate(true) if value is Dictionary else value}


func revision(area: String) -> int:
	return _revisions.get(area, 0)


func set_area(area: String, content: Variant) -> void:
	_content[area] = content
	_revisions[area] = revision(area) + 1
	changed.emit(area)


class Reply extends RefCounted:
	signal done(result: Dictionary)


func send(given: Variant) -> Signal:
	var command: Dictionary = {given: null} if given is String else given
	sent.append(command)
	var reply := Reply.new()
	_replies.append(reply)
	_answer.call_deferred(reply, command)
	return reply.done


func _answer(reply: Reply, command: Dictionary) -> void:
	_replies.erase(reply)
	var result := {"ok": true, "answer": "done"}
	if status != "ready":
		result = {"ok": false, "failure": {"kind": "closed", "message": "The core is not connected.", "details": []}}
	elif fail_with:
		result = {"ok": false, "failure": {"kind": "not_now", "message": fail_with, "details": []}}
		fail_with = ""
	else:
		var name_of: String = command.keys()[0]
		_apply(name_of, command[name_of] if command[name_of] != null else {})
		# The answers that say something.
		if name_of in ["move_session", "move_plan_session"]:
			result.answer = {"moved": {"id": str(command[name_of].id), "text": _moved_text,
				"undo": {"label": "Undo", "command": {"undo_move": {"id": 1}}}}}
		if name_of == "link_rides" and not (command.link_rides.links as Array).is_empty():
			result.answer = {"moved": {"id": str(command.link_rides.links[0].session),
				"text": "Linked to Long ride", "undo": {"label": "Undo", "command": {"undo_move": {"id": 1}}}}}
		if name_of == "settle_differences":
			result.answer = {"settled": _settle(command.settle_differences.answers)}
		if name_of == "preview_follow":
			result.answer = {"follow": _follow_dialog(command.preview_follow)}
		if name_of == "create_plan":
			result.answer = {"made_plan": str(_data.open_plans.empty_grid.id)}
		if name_of == "export_plan":
			result.answer = {"text": "{}"}
		if name_of == "report_graphics":
			result.answer = {"start_again": starts_again}
		if name_of == "release_trainer":
			result.answer = {"trainer_released": "The trainer is free."}
		# A workout file only: a route's answer is read by nobody.
		if name_of == "import_file" and str(command.import_file.path).get_extension().to_lower() != "gpx":
			result.answer = {"imported": _import_workout(str(command.import_file.path))}
	reply.done.emit(result)


func _apply(name_of: String, arguments: Dictionary) -> void:
	match name_of:
		"choose_difference":
			_choose_difference(str(arguments.id), arguments.get("action"))
		"settle_differences":
			pass
		"forget_difference_choices":
			_forget_difference_choices()
		"open_ride":
			var ride: Variant = _data.reviews.get(str(arguments.id))
			if ride == null:
				ride = _just_saved(str(arguments.id))
			_set_review({"open": ride})
		"open_plan":
			_open_plan(str(arguments.id))
		"close_plan":
			set_area("open_plan", {"plan": null})
		"open_plan_grid":
			_open_grid(str(arguments.id))
		"close_plan_grid":
			set_area("plan_grid", {"grid": null})
		"open_plan_week":
			_open_plan_week(int(arguments.week))
		"stop_plan":
			_stop_plan(str(arguments.id))
		"rename_plan":
			_rename_plan(str(arguments.id), str(arguments.name))
		"delete_plan":
			_delete_plan(str(arguments.id))
		"delete_ride":
			_data.reviews.erase(str(arguments.id))
			var open: Variant = _content.review.get("open")
			if open and str(open.id) == str(arguments.id):
				_set_review({"open": null})
		"annotate_ride":
			_annotate(str(arguments.id), arguments.annotation)
		"close_ride":
			_set_review({"open": null})
		"prepare_strava_post":
			set_area("strava_post", {"post": _strava_post(str(arguments.ride_id))})
		"close_strava_post":
			set_area("strava_post", {"post": null})
		"note_publication":
			_note_publication(str(arguments.ride_id), arguments.is_published)
		"choose":
			_choose(arguments.ride)
			if arguments.has("place"):
				_set_field("preparation", "place", arguments.place)
		"choose_place":
			_set_field("preparation", "place", arguments.place)
		"open_routes":
			_open_routes()
		"close_routes":
			set_area("route_picker", {"worlds": null})
			# As the core does: a map that is not of the chosen route goes with them.
			var map: Variant = object_of("route_map").get("map")
			var chosen: Variant = object_of("preparation").get("chosen_place", {}).get("route_id")
			if map != null and map.route_id != chosen:
				set_area("route_map", {"map": null})
		"choose_route":
			_choose_route(arguments.world_id, str(arguments.route_id))
		"open_route_map":
			var view: Variant = arguments.get("view")
			set_area("route_map", {"map": _mapped_route(str(arguments.route_id), int(arguments.width_px),
				int(arguments.height_px), view if view != null else {})})
		"close_route_map":
			set_area("route_map", {"map": null})
		"delete_course":
			_remove_route(str(arguments.id))
		"import_file":
			if str(arguments.path).get_extension().to_lower() == "gpx":
				_import_route(str(arguments.path))
		"choose_power_source":
			_choose_power_source(str(arguments.source))
		"choose_intensity":
			_set_field("preparation", "intensity_percent", clampi(int(arguments.percent), 50, 150))
		"zoom":
			_zoom(arguments.zoom)
		"accept", "decline":
			_answer_proposal(str(arguments.id), "accepted" if name_of == "accept" else "declined",
				str(arguments.get("note", "")))
		"edit_log_entry", "delete_log_entry":
			_change_note(str(arguments.id), arguments.get("text"))
		"undo":
			_undo_proposal(str(arguments.id))
		"carry_on", "save_unfinished", "discard_unfinished":
			var launch: Dictionary = _content.launch.duplicate(true)
			launch.unfinished = launch.unfinished.filter(
				func(r: Dictionary) -> bool: return str(r.directory) != str(arguments.directory))
			set_area("launch", launch)
		"answer_upload":
			var upload: Dictionary = _content.review.duplicate(true)
			if upload.get("open"):
				upload.open.asks_to_upload = false
				upload.open.offers = upload.open.offers.filter(
					func(o: Dictionary) -> bool: return str(o.action) not in ["upload", "keep_here"])
				upload.open.upload_text = "Waiting to be sent to intervals.icu" if arguments.send else null
				_set_review(upload)
		"connect_intervals", "disconnect_intervals":
			_set_field("sync", "account", "connected" if name_of == "connect_intervals" else "not_connected")
		"set_setting":
			# Only one that is listed: the answer to the calendar's question has no row.
			if _content.get("settings", {"items": []}).items.any(
					func(item: Dictionary) -> bool: return item.key == arguments.key):
				set_setting(str(arguments.key), arguments.value)
		"reset_setting":
			for item: Dictionary in _content.get("settings", {"items": []}).items:
				if item.key == arguments.key:
					set_setting(str(item.key), item.default)
		"link_rides", "put_off_link":
			set_area("link_question", {"question": null})
		"unlink_ride", "tick_link":
			pass
		"measure_data", "sync_now":
			pass
		"move_session":
			_move_session(str(arguments.id), str(arguments.to))
		"move_plan_session":
			_move_plan_session(str(arguments.id), int(arguments.week), str(arguments.weekday))
		"undo_move":
			_undo_move()
		"skip_session", "restore_session":
			pass
		"show_month":
			_show_month(str(arguments.of))
		"release_trainer", "make_fit_file":
			pass
		"show_this_week":
			_show_month(str(object_of("calendar").today))
		"set_chainrings":
			_set_teeth("chainrings", arguments.teeth)
		"set_cassette":
			_set_teeth("cassette", arguments.teeth)
		"set_figure":
			_set_figure(arguments)
		"set_bike":
			_set_field("rider", "bike", arguments.bike)
		"start_ride":
			start_ride(false)
		"act":
			_act(arguments.action)
		"dismiss_notice":
			var notices: Dictionary = _content.notices.duplicate(true)
			notices.notices = notices.notices.filter(
				func(n: Dictionary) -> bool: return int(n.id) != int(arguments.id))
			set_area("notices", notices)
		"leave_ride":
			set_process(false)
			set_area("ride", "idle")


## The last move's sentence, and the areas as they were before it.
var _moved_text := ""
var _before_move := {}


func _move_session(id: String, to: String) -> void:
	var calendar: Dictionary = _content.calendar.duplicate(true)
	_before_move = {"calendar": _content.calendar}
	var card := {}
	var days: Array = []
	for week: Dictionary in calendar.weeks:
		days.append_array(week.days)
	for day: Dictionary in days:
		for one: Dictionary in day.cards.duplicate():
			if str(one.get("session")) == id:
				card = one
				day.cards.erase(one)
	for day: Dictionary in days:
		if day.date == to and not card.is_empty():
			day.cards.append(card)
			_moved_text = "Moved to %s" % str(day.drop_text).trim_prefix("To ")
	set_area("calendar", calendar)


## Within the weeks the fixtures have of the open plan.
func _move_plan_session(id: String, week: int, weekday: String) -> void:
	var plan: Dictionary = _content.open_plan.plan
	var weeks: Dictionary = _data.open_plans.weeks[str(plan.id)]
	_before_move = {"weeks": weeks.duplicate(true), "open_plan": _content.open_plan}
	_moved_text = "Moved to %s, week %d" % [weekday.capitalize(), week]
	var shown := str(int(plan.week.week))
	weeks[shown] = plan.week.duplicate(true)
	var session := {}
	for day: Dictionary in weeks[shown].days:
		for one: Dictionary in day.sessions.duplicate():
			if str(one.id) == id:
				session = one
				day.sessions.erase(one)
	if weeks.has(str(week)) and not session.is_empty():
		session.week = week
		session.weekday = weekday
		for day: Dictionary in weeks[str(week)].days:
			if day.weekday == weekday:
				day.sessions.append(session)
	_open_plan_week(int(shown))


func _undo_move() -> void:
	if _before_move.has("weeks"):
		_data.open_plans.weeks[str(_before_move.open_plan.plan.id)] = _before_move.weeks
	for area: String in ["calendar", "open_plan"]:
		if _before_move.has(area):
			set_area(area, _before_move[area])


## The open ride, as both areas that show it have it.
func _set_review(review: Dictionary) -> void:
	set_area("review", review)
	var ride: Variant = review.get("open")
	set_area("ride_review", {"stage": "open" if ride else "closed", "ride": ride, "problem_text": null})


func _open_plan(id: String) -> void:
	var plan: Variant = _data.open_plans.plans.get(id)
	if plan != null:
		set_area("open_plan", {"plan": plan.duplicate(true)})


## The grid as it was recorded: of a plan, or of the one made empty. What is
## changed in it is the core's, and is not played.
func _open_grid(id: String) -> void:
	var grid: Variant = _data.open_plans.grids.get(id)
	if id == str(_data.open_plans.empty_grid.id):
		grid = _data.open_plans.empty_grid
	if grid != null:
		# The mock-ups' data holds no library: the one recorded with the grids.
		if not object_of("library").has("workouts"):
			set_area("library", _data.open_plans.library.duplicate(true))
		set_area("plan_grid", {"grid": grid.duplicate(true)})


## Another week of the open plan, where one was recorded.
func _open_plan_week(week: int) -> void:
	var plan: Variant = object_of("open_plan").get("plan")
	if not plan is Dictionary:
		return
	var shown: Variant = _data.open_plans.weeks.get(str(plan.id), {}).get(str(week))
	if shown != null:
		var open: Dictionary = plan.duplicate(true)
		open.week = shown.duplicate(true)
		set_area("open_plan", {"plan": open})


## The season only: the other plans were not recorded stopped.
func _stop_plan(id: String) -> void:
	if id != str(_data.season):
		return
	set_area("plan", _data.open_plans.stopped.plan.duplicate(true))
	if object_of("open_plan").get("plan") is Dictionary and str(object_of("open_plan").plan.id) == id:
		set_area("open_plan", {"plan": _data.open_plans.stopped.open.duplicate(true)})


func _rename_plan(id: String, to: String) -> void:
	var state: Dictionary = object_of("plan").duplicate(true)
	for plan: Dictionary in state.plans:
		if str(plan.id) == id:
			plan.name = to
	set_area("plan", state)


func _delete_plan(id: String) -> void:
	var state: Dictionary = object_of("plan").duplicate(true)
	state.plans = state.plans.filter(func(plan: Dictionary) -> bool: return str(plan.id) != id)
	state.goals = state.goals.filter(func(goal: Dictionary) -> bool: return str(goal.plan) != id)
	set_area("plan", state)
	var open: Variant = object_of("open_plan").get("plan")
	if open is Dictionary and str(open.id) == id:
		set_area("open_plan", {"plan": null})


## What the core answered for a dialog of following: of the recorded ones, that
## of the plan asked about, else of the plan without a goal. With the choices
## asked for marked as chosen.
func _follow_dialog(wish: Dictionary) -> Dictionary:
	var recorded: Dictionary = _data.open_plans.follow
	var name_of := "no goal"
	for one: String in recorded:
		if str(recorded[one].plan) == str(wish.id) and recorded[one].ends_on_goal == wish.ends_on_goal:
			name_of = one
			break
	var dialog: Dictionary = recorded[name_of].duplicate(true)
	for monday: Dictionary in dialog.mondays:
		if wish.starts != null:
			monday.is_chosen = monday.starts_date == wish.starts
			if monday.is_chosen:
				dialog.starts_date = wish.starts
	for week: Dictionary in dialog.weeks:
		if wish.from_week != null:
			week.is_chosen = int(week.week) == int(wish.from_week)
			if week.is_chosen:
				dialog.from_week = week.week
	dialog.offer.command = {"follow_plan": {"id": str(wish.id), "starts": dialog.starts_date,
		"from_week": dialog.from_week}}
	return dialog


func _annotate(id: String, annotation: Dictionary) -> void:
	var review: Dictionary = _content.review.duplicate(true)
	if not review.get("open") or str(review.open.id) != id:
		return
	var said: String = annotation.keys()[0]
	var value: Variant = annotation[said]
	if said == "title":
		review.open.title = str(value) if value != null else str(_data.reviews[id].title)
	elif said == "note":
		review.open.note_text = str(value)
	elif said in ["feel", "effort"]:
		review.open[said + "_text"] = null
		for offer: Dictionary in review.open[said + "_offers"]:
			offer.is_chosen = value != null and offer.command.annotate_ride.annotation[said] == value
			if offer.is_chosen:
				review.open[said + "_text"] = offer.label if said == "feel" else "%s of 10" % offer.label
	_set_review(review)


## The sample post, for this ride.
func _strava_post(id: String) -> Dictionary:
	var post: Dictionary = _data.strava_post.duplicate(true)
	post.ride_id = id
	post.offers = _publication_answers(id, false)
	return post


func _publication_answers(id: String, is_published: bool) -> Array:
	var answer := func(action: String, label: String, published: bool) -> Dictionary:
		var made := _plain_offer(action, label,
			{"note_publication": {"ride_id": id, "is_published": published}})
		made.is_chosen = published == is_published
		return made
	return [answer.call("yes", "It is on Strava", true), answer.call("keep_here", "Not published", false)]


## As the core: the ride keeps what he says, and a post that is up shows it.
func _note_publication(id: String, is_published: bool) -> void:
	var post: Variant = object_of("strava_post").get("post")
	if post is Dictionary and str(post.ride_id) == id:
		var noted: Dictionary = post.duplicate(true)
		noted.offers = _publication_answers(id, is_published)
		set_area("strava_post", {"post": noted})
	var review: Dictionary = _content.get("review", {}).duplicate(true)
	if review.get("open") and str(review.open.id) == id:
		review.open.publication_state = "published" if is_published else "declined"
		review.open.publication_text = "Published to Strava" if is_published else "Not published to Strava"
		_set_review(review)


## The ride the recording ends with: the core would ask whether to send it.
func _just_saved(id: String) -> Dictionary:
	var ride: Dictionary = _data.reviews.values()[0].duplicate(true)
	# What he can say of it is for itself too.
	for offer: Dictionary in ride.feel_offers + ride.effort_offers:
		offer.command.annotate_ride.id = id
	ride.merge({"id": id, "upload": "not_sent", "upload_text": null, "asks_to_upload": true,
		"saved_text": "Saved on this computer · 18:41"}, true)
	# Its offers and rows are for itself, and what a ride just saved is asked.
	var rows := [_data.row_cases.intervals_icu.asks, _data.row_cases.strava["no link"]]
	ride.services = JSON.parse_string(JSON.stringify(rows).replace(str(_data.row_cases.ride), id))
	var prepare: Dictionary = ride.offers.filter(
		func(offer: Dictionary) -> bool: return offer.action == "publish")[0]
	prepare.command = {"prepare_strava_post": {"ride_id": id}}
	ride.offers.append(_plain_offer("upload", "Send to intervals.icu", {"answer_upload": {"id": id, "send": true}}))
	ride.offers.append(_plain_offer("keep_here", "Keep it here", {"answer_upload": {"id": id, "send": false}}))
	return ride


func _show_month(of: String) -> void:
	var calendar := object_of("calendar").duplicate(true)
	var first := Dates.month_start(of)
	calendar.month = Dates.month(first)
	calendar.month_before = Dates.month_start(first, -1)
	calendar.month_after = Dates.month_start(first, 1)
	calendar.month_date = first
	calendar.month_text = calendar.month
	calendar.previous = _plain_offer("show_previous", "Previous month", {"show_month": {"of": calendar.month_before}})
	calendar.following = _plain_offer("show_following", "Next month", {"show_month": {"of": calendar.month_after}})
	set_area("calendar", calendar)


func _set_field(area: String, field: String, value: Variant) -> void:
	var content: Dictionary = _content.get(area, {}).duplicate(true)
	content[field] = value
	set_area(area, content)


## The teeth and which offer they are. The gears that come of them are the
## core's to work out, and stay.
func _set_teeth(part: String, teeth: Array) -> void:
	var gearing: Dictionary = _content.gearing.duplicate(true)
	var sorted := teeth.map(func(t: Variant) -> float: return float(t))
	sorted.sort()
	gearing[part].teeth = sorted
	var found := false
	for group: Dictionary in gearing[part].presets:
		for offer: Dictionary in group.offers:
			var command: Dictionary = offer.command.values()[0]
			offer.is_chosen = command.teeth.map(func(t: Variant) -> float: return float(t)) == sorted
			found = found or offer.is_chosen
	gearing[part].own.is_chosen = not found
	set_area("gearing", gearing)


## The offers beside a virtual gear, as the core makes them: `refused` names the
## actions it refuses now, and with one chainring there are the two shifts only.
static func gear_offers(mode := "synchro", refused: Array = [], chainrings := 2) -> Array:
	var made := []
	var offer := func(action: String, label: String, does: Dictionary, chosen := false) -> void:
		made.append({"action": action, "label": label, "command": {"act": {"action": does}},
			"refused_text": "Not beyond this one." if action in refused else null, "confirm_text": null,
			"about_text": null, "is_advised": false, "is_chosen": chosen})
	offer.call("shift_up", "Harder gear", {"shift": {"by": 1}})
	offer.call("shift_down", "Easier gear", {"shift": {"by": -1}})
	if chainrings < 2:
		return made
	if mode == "manual":
		offer.call("larger_chainring", "Larger chainring", {"shift_front": {"by": 1}})
		offer.call("smaller_chainring", "Smaller chainring", {"shift_front": {"by": -1}})
	offer.call("choose_shifting", "Synchro", {"set_shifting": {"mode": "synchro"}}, mode == "synchro")
	offer.call("choose_shifting", "Manual", {"set_shifting": {"mode": "manual"}}, mode == "manual")
	return made


func _zoom(step: String) -> void:
	var settings: Dictionary = _content.get("settings", {"items": []}).duplicate(true)
	for item in settings.items:
		if item.key == "interface.zoom":
			item.value = 100 if step == "reset" else int(item.value) + (10 if step == "in" else -10)
	set_area("settings", settings)


func set_setting(key: String, value: Variant) -> void:
	var settings: Dictionary = _content.get("settings", {"items": []}).duplicate(true)
	var found := false
	for item in settings.items:
		if item.key == key:
			item.value = value
			for option: Dictionary in item.get("options", []):
				option.is_chosen = option.command.set_setting.value == value
				if option.is_chosen:
					item.value_text = option.label
			found = true
	if not found:
		settings.items.append({"key": key, "value": value})
	set_area("settings", settings)
	if _chat:
		_chat.settings_changed()


func _choose(ride: Variant) -> void:
	var preparation: Dictionary = _content.get("preparation", {}).duplicate(true)
	if ride is String and ride == "free":
		preparation.ride = {"kind": "free", "page": "free", "ride_kind": "slope", "title": "Free ride", "session": null,
			"planned_for": null, "planned_day": null, "planned_date": null, "planned_date_text": null,
			"protocol": null, "slope_percent": null, "level_percent": null, "workout": null}
	else:
		preparation.ride = _data.states.preparation.ride.duplicate(true)
	# A test has a page of its own.
	var test: bool = ride is Dictionary and ride.has("ftp_test")
	var planned: bool = ride is Dictionary and str(ride.get("session")) == _data.planned_test.session
	if planned:
		preparation.ride.merge({"page": "ftp_test", "protocol": "ramp", "title": "FTP test", "session": ride.session}, true)
	elif test:
		preparation.ride.merge({"page": "ftp_test", "protocol": ride.ftp_test, "session": null}, true)
	preparation.test_page = null
	if planned:
		preparation.test_page = _data.planned_test.test_page.duplicate(true)
	elif test:
		preparation.test_page = _data.test_page.duplicate(true)
		for card: Dictionary in preparation.test_page.tests:
			card.offer.is_chosen = card.protocol == ride.ftp_test
	for one: Dictionary in preparation.get("ride_offers", []):
		if one.command != null:
			one.is_chosen = var_to_str(one.command.choose.ride) == var_to_str(ride)
	set_area("preparation", preparation)


func _choose_power_source(source: String) -> void:
	var preparation: Dictionary = _content.get("preparation", {}).duplicate(true)
	preparation.power_source = source
	preparation.power_from = source
	for one: Dictionary in preparation.get("power_offers", []):
		one.is_chosen = one.command.choose_power_source.source == source
		if one.is_chosen:
			preparation.power_from_text = one.label
	set_area("preparation", preparation)


## The pickers' worlds, as they are kept while no picker is open.
func _routes() -> Array:
	return _data.get("route_worlds", [])


## The worlds' own files, where the interface has them: given as paths, as the
## core gives them.
static func _world_file(world_id: String, name_of: String) -> Variant:
	var path := ProjectSettings.globalize_path("res://world/worlds/%s/%s" % [world_id, name_of])
	return path if FileAccess.file_exists(path) else null


func _with_files(preview: Variant, world_id: Variant) -> Variant:
	if preview == null or preview.get("backdrop") == null:
		return preview
	var seen: Dictionary = preview.duplicate(true)
	for side in ["dark_path", "light_path"]:
		seen.backdrop[side] = _world_file(str(world_id), str(seen.backdrop[side]).get_file())
	if seen.backdrop.dark_path == null or seen.backdrop.light_path == null:
		seen.backdrop = null
	return seen


## The content of `chosen_route` for what `preparation` has chosen.
func _shown_route() -> Variant:
	var place: Dictionary = _content.get("preparation", {}).get("chosen_place", {})
	for world: Dictionary in _routes():
		if world.id != place.get("world_id"):
			continue
		for route: Dictionary in world.routes:
			if route.id != place.get("route_id"):
				continue
			var own: bool = world.id == null
			var about: String = world.about_text
			if own:
				about = "Your route, without a world" if route.remove != null else \
					"Flat road, no scenery. Pick a world or a route."
			return {"world_id": world.id, "route_id": route.id, "title": route.name if own else world.name,
				"about_text": about, "picture_path": null if own else _world_file(world.id, "picture.webp"),
				"preview": _with_files(route.preview, world.id), "problem_text": null}
	return null


## One of the imported routes in a picture of this size, without tiles: all of it,
## or the `look` that is asked for, as the core answers it. Its units are those of
## the preview's line, to the east and to the south.
func _mapped_route(id: String, width: int, height: int, look := {}) -> Variant:
	for route: Dictionary in _routes()[0].routes:
		if route.id != id or route.preview == null or route.preview.track == null:
			continue
		var seen: Dictionary = route.preview
		var bounds := Rect2(Vector2(seen.map[0][0], -seen.map[0][1]), Vector2.ZERO)
		for point: Array in seen.map:
			bounds = bounds.expand(Vector2(point[0], -point[1]))
		var whole_scale := maxf(bounds.size.x / width, bounds.size.y / height) / 0.86
		var closest := whole_scale / 8.0
		var around := bounds.grow(0.2 * maxf(bounds.size.x, bounds.size.y))
		var size := Vector2(width, height)
		var middle_x: float = bounds.get_center().x
		var middle_y: float = bounds.get_center().y
		var scale := whole_scale
		if not look.is_empty():
			var of: Dictionary = look.of
			middle_x = clampf(of.east + (look.x - 0.5) * of.width_px * of.scale, around.position.x, around.end.x)
			middle_y = clampf(of.south + (look.y - 0.5) * of.height_px * of.scale, around.position.y, around.end.y)
			scale = clampf(of.scale / look.zoom, closest, whole_scale)
		var spot := func(x: float, y: float) -> Vector2:
			return (Vector2(x, y) - Vector2(middle_x, middle_y)) / (size * scale) + Vector2(0.5, 0.5)
		var from: Vector2 = spot.call(around.position.x, around.position.y)
		var to: Vector2 = spot.call(around.end.x, around.end.y)
		var home: Vector2 = spot.call(bounds.get_center().x, bounds.get_center().y)
		var is_whole := is_equal_approx(scale, whole_scale) and home.is_equal_approx(Vector2(0.5, 0.5))
		return {"route_id": id, "name": route.name, "width_px": width, "height_px": height,
			"view": {"east": middle_x, "south": middle_y, "scale": scale, "width_px": width, "height_px": height},
			"asked": null if look.is_empty() else look.duplicate(true),
			"reach": {"closer": scale / closest, "wider": scale / whole_scale, "left": from.x, "top": from.y,
				"right": to.x, "bottom": to.y, "home_left": home.x, "home_top": home.y},
			"is_whole": is_whole,
			"line": seen.map.map(func(p: Array) -> Array:
				var at: Vector2 = spot.call(p[0], -p[1])
				return [at.x, at.y]),
			"landmarks": seen.landmarks.map(func(one: Dictionary) -> Dictionary:
				var at: Vector2 = spot.call(one.x, -one.y)
				return {"name": one.name, "left": at.x, "top": at.y}),
			"tiles": [], "under": [], "scale_share": 2000.0 / (scale * width), "scale_text": "2 km",
			"is_loading": false, "attribution_text": "© OpenStreetMap contributors", "report_url": null,
			"problem_text": null}
	return null


func _open_routes() -> void:
	if _routes().is_empty():
		return
	var place: Dictionary = object_of("preparation").get("chosen_place", {})
	var found := _routes().duplicate(true)
	for world: Dictionary in found:
		world.is_chosen = world.id == place.get("world_id")
		if world.id != null:
			world.picture_path = _world_file(world.id, "picture.webp")
		for route: Dictionary in world.routes:
			route.preview = _with_files(route.preview, world.id)
			route.is_chosen = world.is_chosen and route.id == place.get("route_id")
			route.choose.is_chosen = route.is_chosen
	set_area("route_picker", {"worlds": found})


func _choose_route(world_id: Variant, route_id: String) -> void:
	for world: Dictionary in _routes():
		if world.id != world_id:
			continue
		for route: Dictionary in world.routes:
			if route.id == route_id:
				_set_field("preparation", "chosen_place", {"world_id": world_id, "world_name": world.name,
					"route_id": route_id, "route_name": route.name})
				set_area("chosen_route", {"route": _shown_route()})
	# The pickers hear of it only while one is open.
	if object_of("route_picker").get("worlds") != null:
		_open_routes()


func _remove_route(id: String) -> void:
	for world: Dictionary in _routes():
		world.routes = world.routes.filter(func(r: Dictionary) -> bool: return str(r.id) != id)
	if str(object_of("preparation").get("chosen_place", {}).get("route_id")) == id:
		_choose_route(null, "flat")
	else:
		_open_routes()


## An imported file becomes a route like the other imported ones, named after it.
func _import_route(path: String) -> void:
	var routes: Array = _routes()[0].routes
	var given: Array = routes.filter(func(r: Dictionary) -> bool: return r.remove != null)
	if given.is_empty():
		return
	var route: Dictionary = given[0].duplicate(true)
	route.id = "gpx-" + path.get_file().get_basename()
	route.name = path.get_file().get_basename()
	route.choose.command = {"choose_route": {"world_id": null, "route_id": route.id}}
	route.remove.command = {"delete_course": {"id": route.id}}
	route.remove.confirm_text = "Remove \"%s\"? Rides along it keep their recording." % route.name
	routes.append(route)
	_open_routes()


## Adds a copy of the first workout under the file's name, as the rider's own.
func _import_workout(path: String) -> Dictionary:
	var name_of := path.get_file().get_basename()
	# A scenario without a library has nothing to show it in.
	var library: Dictionary = object_of("library").duplicate(true)
	if library.has("workouts"):
		var workout: Dictionary = library.workouts[0].duplicate(true)
		workout.id = "file-" + name_of
		workout.name = name_of
		workout.plan = null
		workout.group = "own"
		workout.group_text = "Your own"
		library.workouts.push_front(workout)
		set_area("library", library)
	return {"workout": {"workout": "file-" + name_of, "left_out": [],
		"text": "Imported the workout “%s”." % name_of}}


## A note of the coach's gets another text, or goes if `text` is null.
func _change_note(id: String, text: Variant) -> void:
	var state: Dictionary = _content.coach_notes.duplicate(true)
	for note in state.notes.duplicate():
		if str(note.id) == id:
			if text == null:
				state.notes.erase(note)
			else:
				note.text = text
	set_area("coach_notes", state)


func _answer_proposal(id: String, how: String, words := "") -> void:
	var proposals: Dictionary = _content.proposals.duplicate(true)
	for proposal in proposals.pending.duplicate():
		if str(proposal.id) == id:
			proposals.pending.erase(proposal)
			proposal.status = how
			proposal.status_text = "Applied." if how == "accepted" else "Declined."
			proposal.answer = words
			proposal.closed_text = "Declined · " + words if words else null
			proposal.can_undo = how == "accepted"
			proposal.offers = [_plain_offer("undo", "Undo", {"undo": {"id": id}})] if proposal.can_undo else []
			proposals.recent.push_front(proposal)
	set_area("proposals", proposals)


func _undo_proposal(id: String) -> void:
	var proposals: Dictionary = _content.proposals.duplicate(true)
	for proposal in proposals.recent:
		if str(proposal.id) == id:
			proposal.can_undo = false
			proposal.undone_at_unix_ms = 1797957000000
			proposal.status_text = "Undone."
			proposal.offers = []
	set_area("proposals", proposals)


func _set_figure(arguments: Dictionary) -> void:
	var rider: Dictionary = _content.rider.duplicate(true)
	var field: String = arguments.value.keys()[0]
	for figure in rider.figures:
		if figure.field == field:
			figure.current = {"from": arguments.from, "value": arguments.value}
	set_area("rider", rider)


## The services it was asked to start again.
var restarted: Array[String] = []


func restart(service: String) -> void:
	restarted.append(service)
	var system := object_of("system").duplicate(true)
	system.services_down = []
	set_area("system", system)


## The host says that the coach has stopped, as it does when its chat ends.
func coach_stops() -> void:
	var why := "The coach is unavailable: its chat stopped unexpectedly. Start it again, or restart Coach."
	var system := object_of("system").duplicate(true)
	system.services_down = [{"service": "chat", "called": "The coach", "name": "The coach",
		"why": "its chat stopped unexpectedly. Start it again, or restart Coach", "text": why}]
	set_area("system", system)
	event.emit("chat", {"trouble": {"kind": "not_running", "text": why, "retry_unix_ms": null, "retry_text": null,
		"offers": [FixtureChat.offer_of("restart", "Start the coach again")]}})


## The words the core puts beside a snapshot's progress and adherence, for the
## snapshots that are changed here.
static func _say(live: Dictionary) -> void:
	var progress := str(live.progress)
	var still: Variant = {"ready": ["Start pedalling", "The clock starts when you pedal."],
		"paused": ["Paused", "The clock waits until you go on."],
		"paused_not_pedalling": ["Paused", "You stopped pedalling. Pedal to go on."],
		"paused_trainer_lost": ["Paused", "Trainer lost. Waiting for it."],
		"finished": ["Workout finished", "Save the ride, or discard it."]}.get(progress)
	live.standstill = {"title": still[0], "explanation": still[1], "text": "%s. %s" % still} if still else null
	live.is_paused = progress.begins_with("paused")
	var adherence: Variant = live.get("adherence")
	live.adherence_text = null
	if adherence is String:
		live.adherence_text = "on target"
	elif adherence is Dictionary:
		var side: String = adherence.keys()[0]
		live.adherence_text = "%d W %s" % [int(adherence[side]), side.trim_suffix("_w")]


func start_ride(with_world: bool, world_id := "larch_climb") -> void:
	var setup: Dictionary = _data.ride_setup.duplicate(true)
	if with_world:
		setup.world = world_id
	setup.offers = _ride_offers("riding")
	_content.ride_setup = {"ride": setup}
	_content.live_ride = {"ride": null}
	_revisions.ride_setup = revision("ride_setup") + 1
	changed.emit("ride_setup")
	_replay_index = -1
	_replay_at = 0.0
	show_snapshot(0)
	set_area("ride", "riding")
	set_process(true)


## What the core offers in a ride at `progress`, as `ride/offers.rs` words it.
func _ride_offers(progress: String) -> Array:
	var is_ready := progress == "ready"
	var finished := progress == "finished"
	var offers: Array = []
	if is_ready:
		offers.append(_offer("start", "Start now", "start",
			{"about_text": "Or just start pedalling."}))
	elif progress.begins_with("paused"):
		offers.append(_offer("go_on", "Carry on", "resume", {"is_advised": true}))
	elif not finished:
		offers.append(_offer("pause", "Pause", "pause"))
	if not finished:
		var waiting := {"refused_text": NOT_STARTED} if is_ready else {}
		offers.append_array([_offer("skip", "Skip to Easy · 95 W", "skip_step", waiting),
			_offer("back", "Back", "back", waiting), _offer("extend", "1 min more", {"extend_step": 60}, waiting),
			_offer("easier", "Easier", {"harder": -1}), _offer("harder", "Harder", {"harder": 1}),
			_offer("switch_power", "Use the trainer's power", "switch_power_source")])
	offers.append(_offer("save", "Save ride", "save",
		{"is_advised": finished, "refused_text": NOT_STARTED if is_ready else null}))
	offers.append(_offer("discard", "Discard ride", "discard", {} if is_ready else
		{"confirm_text": "Discard this ride? Nothing is kept. This cannot be undone."}))
	return offers


## An offer whose command is given whole.
func _plain_offer(action: String, label: String, command: Variant) -> Dictionary:
	return {"action": action, "label": label, "command": command, "refused_text": null, "confirm_text": null,
		"about_text": null, "is_advised": false, "is_chosen": false}


func _offer(action: String, label: String, act: Variant, more := {}) -> Dictionary:
	var offer := {"action": action, "label": label, "command": {"act": {"action": act}},
		"refused_text": null, "confirm_text": null, "about_text": null, "is_advised": false, "is_chosen": false}
	offer.merge(more, true)
	return offer


## Shows one snapshot of the recording and stays there.
func show_snapshot(index: int, overrides := {}) -> void:
	_replay_index = index % _data.replay.size()
	var live: Dictionary = _data.replay[_replay_index].live.duplicate(true)
	live.merge(overrides, true)
	_say(live)
	_offer_for(str(live.progress))
	set_area("live_ride", {"ride": live})


## The set-up's offers follow the ride.
func _offer_for(progress: String) -> void:
	var set_up: Variant = _content.get("ride_setup", {}).get("ride")
	if not set_up:
		return
	var offers := _ride_offers(progress)
	if set_up.offers != offers:
		var setup: Dictionary = set_up.duplicate(true)
		setup.offers = offers
		set_area("ride_setup", {"ride": setup})


func hold() -> void:
	set_process(false)


func _process(delta: float) -> void:
	_replay_at += delta
	var replay: Array = _data.replay
	var total: float = replay[-1].at_s + 0.2
	var at := fmod(_replay_at, total)
	var index := mini(int(at / 0.2), replay.size() - 1)
	if index != _replay_index:
		show_snapshot(index, {})


func _act(action: Variant) -> void:
	var live: Variant = _content.get("live_ride", {}).get("ride")
	if not live:
		return
	live = live.duplicate(true)
	var name_of: String = action if action is String else action.keys()[0]
	match name_of:
		# The gears are the core's: nothing here shifts them.
		"shift", "shift_front", "set_shifting":
			return
		"toggle_pause":
			live.progress = "riding" if live.progress != "riding" else "paused"
		"pause":
			live.progress = "paused"
		"resume", "start":
			live.progress = "riding"
		"harder":
			live.intensity_percent = int(live.intensity_percent) + int(action.harder)
		"save", "discard":
			set_process(false)
			var saved := name_of == "save"
			set_area("ride", {"over": {"title": "Ride saved" if saved else "Ride discarded",
				"nothing_kept": null, "trainer_warning": null,
				"ride": "01a29e96-a022-7c36-8dda-ffb0f1e0168c" if saved else null,
				"directory": "2026-12-23T16-00-00Z" if saved else null, "problems": problems,
				"trainer": {"released_by": "level-road"}}})
			return
	_offer_for(str(live.progress))
	_say(live)
	set_process(live.progress == "riding")
	set_area("live_ride", {"ride": live})


## The chat service of the host, played: it takes the same commands and tells the
## same events. `script` says how the next message goes.
class FixtureChat extends Node:
	const ID := "01a29e96-9b40-7000-8000-00000000c001"
	const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
	## One that nobody was asked about.
	const FREE := "01a29e96-9b40-7000-8000-00000000f003"
	const ANSWER := "Yes. Your last hard session was **Monday**, so the sweet-spot work can wait a day without loss.\n\nI'd do it like this:\n- the sweet spot on Saturday\n- the long ride on Sunday, a little shorter since it follows a hard day"
	const NOTE := "Monday's 3 × 10 went as planned and your heart rate stayed steady across the efforts, so Friday goes to 3 × 12."
	const FAILURES := {
		"not_installed": "Claude Code is not installed. Install it, sign in and try again.",
		"not_logged_in": "Not signed in to Claude.",
		"usage_limit": "You have reached the limit of your Claude subscription.",
		"no_model": "The chosen model cannot be used with your account.",
		"no_plan": "Your Claude account's plan does not allow this.",
		"service": "The coach cannot be reached. Look at your connection and try again.",
	}

	## What the core offers for each, as [action, label]; a limit only passes.
	const OFFERS := {"not_installed": ["install", "Look again"], "not_logged_in": ["sign_in", "Sign in to Claude"],
		"service": ["try_again", "Try again"], "no_model": ["choose_model", "Choose another model"],
		"no_plan": ["check_account", "See your Claude account"]}

	## Seconds between pieces; 0 answers at once.
	var delay := 0.05
	## "answer", "quiet" (nothing comes), "waiting" (a proposal waits), "free"
	## (the coach changes by itself), or a failure of FAILURES.
	var script_name := "answer"
	## What `check_status` finds: "ready" or a failure of FAILURES.
	var readiness := "ready"
	## Every command told, for tests.
	var commands: Array = []
	## The conversations `list` tells; tests put more in.
	var conversations: Array = [{"id": ID, "riders_own": true, "title": "This week", "started_at_unix_ms": 1797957000000,
		"started_unix_ms": 1797957000000, "started_text": "Tue 22 Dec, 18:41", "group_text": "This week",
		"day_text": "Tue 22 Dec", "delete_confirm_text": "Delete this conversation?", "backend_session": null}]
	## The conversation an answer's words are sent in; "" while the coach waits
	## for them.
	var answers_in := ""
	## The messages of those, by id; one without has the coach's note.
	var messages := {}
	## Whether `open` says the conversation "ID" is being answered; tests set it,
	## and the end of a turn unsets it.
	var is_answering := false
	var _shown := ID
	## The providers' cards: those of the core's examples, by their names there.
	## `card_of` is shown in place of the one `readiness` gives; `others` stand
	## beside it in the list.
	var card_of := ""
	var others: Array = []
	var chosen := "claude"
	var _is_listed := false
	var _examples := {}

	var _core: Node
	var _run := 0

	func _init(core: Node) -> void:
		_core = core

	func told(command: Variant) -> void:
		commands.append(command)
		var name_of: String = command if command is String else command.keys()[0]
		match name_of:
			"list_providers":
				_is_listed = true
				_say_cards.call_deferred()
			"select_provider":
				chosen = str(command.select_provider.id)
				_say_cards.call_deferred()
			"install":
				card_of = "downloading"
				_say_cards.call_deferred()
			"cancel_install":
				card_of = "not_installed"
				_say_cards.call_deferred()
			"sign_in":
				card_of = "signing_in"
				_say_cards.call_deferred()
				_say.call_deferred({"sign_in_page": {"url": "https://claude.example/oauth?state=abc"}})
			"sign_in_code":
				card_of = ""
				if str(command.sign_in_code.code) == "right-code":
					readiness = "ready"
				_say.call_deferred({"sign_in_ended": {"cancelled": false}})
				told.call_deferred("check_status")
			"sign_out":
				card_of = ""
				readiness = "not_logged_in"
				_say.call_deferred({"connection": {"state": "not_signed_in",
					"text": str(FAILURES[readiness]), "version": null}})
				_say_cards.call_deferred()
			"cancel_sign_in":
				card_of = ""
				_say.call_deferred({"sign_in_ended": {"cancelled": true}})
				_say_cards.call_deferred()
			"check_status":
				var state: String = {"ready": "ready", "not_installed": "not_installed",
					"not_logged_in": "not_signed_in"}.get(readiness, "failed")
				_say.call_deferred({"connection": {"state": state,
					"text": "The coach is ready." if state == "ready" else str(FAILURES[readiness]),
					"version": "2.1.357 (Claude Code)" if state == "ready" else null}})
				if _is_listed:
					_say_cards.call_deferred()
			"list":
				_say.call_deferred({"conversations": conversations.duplicate(true)})
			"open":
				_shown = str(command.open.conversation)
				_say.call_deferred({"opened": {"conversation": _shown,
					"messages": messages.get(_shown, [_message("coach", NOTE)]),
					"answering": is_answering and _shown == ID}})
			"delete":
				var gone := str(command.delete.conversation)
				conversations = conversations.filter(func(c: Dictionary) -> bool: return str(c.id) != gone)
				if gone == _shown:
					_say.call_deferred({"opened": {"conversation": null, "messages": [], "answering": false}})
				_say.call_deferred({"conversations": conversations.duplicate(true)})
			"new":
				_say.call_deferred({"opened": {"conversation": null, "messages": [], "answering": false}})
			"send":
				_answer(str(command.send.text))
			"answer":
				_take_answer.call_deferred(command.answer)
			"preview":
				_say.call_deferred({"preview": _preview(str(command.preview.proposal))})
			"cancel":
				_run += 1
				_say({"turn_ended": {"conversation": ID, "outcome": "cancelled", "usage": null}})

	## The card of the example of that name, made to say what is set.
	func card(example: String) -> Dictionary:
		if _examples.is_empty():
			_examples = JSON.parse_string(FileAccess.get_file_as_string(DIR + "golden/providers.json"))
		var one: Dictionary = _examples[example].providers.cards[0].duplicate(true)
		var items: Array = _core.call("object_of", "settings").get("items", [])
		for offer: Dictionary in one.models + one.efforts:
			for item: Dictionary in items:
				if str(item.key) == str(offer.command.set_setting.key):
					offer.is_chosen = str(item.value) == str(offer.command.set_setting.value)
		return one

	func _say_cards() -> void:
		var example := card_of
		var said := ""
		if example.is_empty():
			example = {"ready": "ready", "not_installed": "not_installed_by_hand",
				"not_logged_in": "sign_in"}.get(readiness, "failed")
			if readiness != "ready":
				said = str(FAILURES[readiness])
		var one := card(example)
		if said:
			one.status_text = said
		var words: Dictionary = _examples[example].providers.words
		_say({"providers": {"chosen": chosen, "cards": [one] + others, "words": words}})

	## A setting was changed: the card says which is chosen now.
	func settings_changed() -> void:
		if _is_listed:
			_say_cards()

	## As the chat takes an answer in words: refused with `fail_with` of the core.
	func _take_answer(answer: Dictionary) -> void:
		var id := str(answer.proposal)
		var refused := str(_core.get("fail_with"))
		if refused:
			_core.set("fail_with", "")
			_say({"trouble": {"kind": "busy", "text": refused, "retry_unix_ms": null, "retry_text": null,
				"offers": []}})
			_say({"answered": {"proposal": id, "taken": false, "conversation": null}})
			return
		_core.call("_apply", "decline", {"id": id, "note": str(answer.words)})
		_say({"answered": {"proposal": id, "taken": true,
			"conversation": null if answers_in.is_empty() else answers_in}})
		if answers_in.is_empty():
			return
		if answers_in != _shown:
			told({"open": {"conversation": answers_in}})
		_say.call_deferred({"message": {"conversation": answers_in,
			"message": _message("rider", str(answer.words))}})

	func _preview(id: String) -> Dictionary:
		var load_of := func(count: int, seconds: int, text: String, load_: int) -> Dictionary:
			return {"sessions": count, "duration": {"s": seconds, "text": text}, "load": load_,
				"text": "%d sessions · %s · load %d" % [count, text, load_]}
		var session := func(day: String, title: String, text: String, load_: int, change: String, from: Variant) -> Dictionary:
			var facts := [day, change] + ([] if from == null else ["was %s" % from]) + [text, "load %d" % load_]
			return {"facts_text": " · ".join(PackedStringArray(facts)), "date": "2026-12-26", "day": day, "title": title, "duration": {"s": 3600, "text": text},
				"load": load_, "change": change, "change_text": "new" if change == "added" else change,
				"from_day": from}
		return {"proposal": id, "plan": null,
			"summary": ["Sessions already done stay as they are."],
			"weeks": [{"monday": "2026-12-21", "label": "Mon 21 Dec", "phase": "Base",
				"head_text": "Week of Mon 21 Dec · Base",
				"change_text": "4 sessions · 7 h 00 · load 325, was 4 sessions · 7 h 15 · load 340",
				"before": load_of.call(4, 26100, "7 h 15", 340), "after": load_of.call(4, 25200, "7 h 00", 325)}],
			"sessions": [session.call("Sat 26 Dec", "Sweet spot 3 × 12", "1 h 05", 72, "changed", "Fri 25 Dec"),
				session.call("Sun 27 Dec", "Long endurance", "2 h 30", 130, "changed", null)],
			"sessions_not_listed": 0, "not_listed_text": null}

	func _say(event: Dictionary) -> void:
		if event.has("turn_ended"):
			is_answering = false
		_core.emit_signal("event", "chat", event)

	static func _working(text: String, waits := false) -> Dictionary:
		return {"working": {"conversation": ID, "working": {"text": text, "waits": waits}}}

	static func offer_of(action: String, label: String) -> Dictionary:
		return {"action": action, "label": label, "command": null, "about_text": null, "confirm_text": null,
			"refused_text": null, "is_advised": false, "is_chosen": false}

	func _failure(kind: String) -> Dictionary:
		var limit := kind == "usage_limit"
		return {"kind": kind, "text": FAILURES[kind], "retry_unix_ms": 1798010000000 if limit else null,
			"retry_text": "Wed 23 Dec, 07:53" if limit else null,
			"offers": [offer_of(OFFERS[kind][0], OFFERS[kind][1])] if kind in OFFERS else []}

	func _message(speaker: String, text: String, proposals := []) -> Dictionary:
		return {"id": "m%d" % commands.size(), "speaker": speaker, "text": text,
			"proposals": proposals, "at_unix_ms": 1797957000000}

	func _answer(text: String) -> void:
		var run := _run
		var events: Array = [{"message": {"conversation": ID, "message": _message("rider", text)}},
			_working("Starting")]
		var tool := func(name_of: String, call: String, state: String, label: String, waiting: Variant = null) -> Dictionary:
			return {"tool": {"conversation": ID, "call": call, "tool": name_of, "state": state, "text": label,
				"waiting_text": waiting}}
		if script_name in FAILURES:
			events.append({"message": {"conversation": ID, "message": _message("app", FAILURES[script_name])}})
			events.append({"trouble": _failure(script_name)})
			events.append({"turn_ended": {"conversation": ID, "outcome": "failed", "usage": null}})
		elif script_name != "quiet":
			events.append(tool.call("get_calendar", "c1", "running", "Reading your calendar"))
			events.append(_working("Reading your calendar"))
			events.append(tool.call("get_calendar", "c1", "done", "Reading your calendar"))
			events.append(_working(""))
			var words := ANSWER.split(" ")
			for i in words.size():
				events.append({"text": {"conversation": ID, "text": words[i] + (" " if i < words.size() - 1 else "")}})
			events.append(tool.call("propose", "p1", "waiting", "Proposing a change", "Waiting for your answer"))
			events.append(_working("Waiting for your answer", true))
			if script_name == "free":
				events.append(func() -> void: _apply_freely())
			if script_name != "waiting":
				events.append(tool.call("propose", "p1", "done", "Proposed a change"))
				events.append({"message": {"conversation": ID, "message": _message("coach", ANSWER, [FREE if script_name == "free" else PROPOSAL])}})
				events.append({"turn_ended": {"conversation": ID, "outcome": "answered", "usage": null}})
		for piece in events:
			if delay > 0.0:
				await get_tree().create_timer(delay).timeout
			if run != _run:
				return
			if piece is Callable:
				piece.call()
			else:
				_say(piece)

	## A change carried out the moment it was made: it was never waiting.
	func _apply_freely() -> void:
		var proposals: Dictionary = (_core.get("_content") as Dictionary).proposals.duplicate(true)
		for proposal in proposals.pending:
			if str(proposal.id) == PROPOSAL:
				var done: Dictionary = proposal.duplicate(true)
				done.merge({"id": FREE, "status": "accepted", "status_text": "Done by your coach.", "topics": ["calendar"],
					"can_undo": true, "applied_without_asking": true, "fallen": [],
					"offers": [{"action": "undo", "label": "Undo", "command": {"undo": {"id": FREE}},
						"refused_text": null, "confirm_text": null, "about_text": null, "is_advised": false,
						"is_chosen": false}],
					"changes": ["Fri 25 Dec: Sweet spot 3 × 10 moves to Saturday"],
					"lines": [{"date": "2026-12-25", "day": "Fri 25 Dec", "date_text": "Fri 25 Dec",
						"text": "Sweet spot 3 × 10 moves to Saturday"}]}, true)
				proposals.recent.push_front(done)
				_say({"applied": {"proposal": FREE, "changes": done.changes,
					"message": "Your coach made this change without asking. You can undo it."}})
		# The one of the mock-up is not this story's.
		proposals.pending = proposals.pending.filter(func(p: Dictionary) -> bool: return str(p.id) != PROPOSAL)
		_core.set_area("proposals", proposals)
