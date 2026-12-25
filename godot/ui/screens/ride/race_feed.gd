extends RefCounted
## Turns what the core says of a race into what the pieces of the ride show:
## `live_ride.race` several times a second, `ride_race` when it changes. It words
## and measures nothing: the sentences and figures are the core's. What it
## settles is only what is shown: which groups, and for how long news is news.

const RaceBox := preload("res://ui/screens/ride/b2/race_box.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const Jersey := preload("res://ui/components/jersey.gd")

## How many groups, and how many lines of the result, are listed.
const LISTED := 5
## For how long, in seconds of riding, a change of place is shown, what has
## just happened is told and an attacker is named.
const CHANGE_S := 6.0
const NEWS_S := 10.0
const ATTACKER_S := 15.0
## A group's dot on the road graph: a lone rider's, and how it grows.
const LONE_RADIUS := 5.5
const MOST_RADIUS := 10.0


## The jersey of each rider by his id, from `ride_race`.
static func jerseys(race: CoreTypes.RideRace) -> Dictionary:
	var by_id := {}
	if race != null:
		for rider in race.riders:
			by_id[rider.id] = Jersey.of(rider.colour)
	return by_id


static func _jersey(by_id: Dictionary, id: Variant) -> Jersey:
	var found: Variant = by_id.get(str(id))
	return Jersey.new(Tokens.ride("muted")) if found == null else found


## Before the start (`lined_up`) nobody has a place: the field is counted in its
## stead, and nothing has happened yet.
static func set_box(piece: RaceBox, live: CoreTypes.LiveRace, race: CoreTypes.RideRace,
		lined_up := false) -> void:
	var by_id := jerseys(race)
	piece.rank_text = str(live.rider_count) if lined_up else live.rank_text
	piece.count_text = "riders" if lined_up else live.rider_count_text
	piece.lap_text = live.lap_text
	var space := live.left_text.find(" ")
	piece.left_value = live.left_text.left(space)
	piece.left_unit = live.left_text.substr(space + 1)
	var change := live.change
	var shown := not lined_up and change != null and change.age_s < CHANGE_S
	piece.change_text = "%s %d" % ["▲" if change.is_gain else "▼", absi(change.from_rank - live.rank)] if shown else ""
	piece.change_is_gain = shown and change.is_gain
	var result := live.result
	piece.is_home = result != null
	var rows: Array[RaceBox.Row] = []
	piece.news_text = ""
	if result != null:
		piece.time_text = Format.text(result.raw.get("time", {}) if result.time != null else {}, "text",
			str(result.unfinished_text if result.unfinished_text != null else ""))
		piece.gap_text = "" if result.gap_text == null else str(result.gap_text)
		piece.finish_text = "" if live.finish_text == null else str(live.finish_text)
		piece.riding_text = "" if race == null or race.riding_count_text == null else str(race.riding_count_text)
		for line in _listed_result(race, result):
			var row := RaceBox.Row.new()
			row.name = line.name
			row.is_me = line.is_me
			row.jersey = Jersey.of(line.colour)
			row.rank = str(line.rank)
			if line.time == null:
				row.value = str(line.unfinished_text)
			else:
				row.value = line.time.text if line.gap_text == null else str(line.gap_text)
			rows.append(row)
	else:
		for group in _listed_groups(live):
			var row := RaceBox.Row.new()
			row.name = group.name
			row.is_me = group.has_me
			row.value = "" if group.gap_number_text == null else str(group.gap_number_text)
			row.is_several = group.size > 1 and not group.has_me
			row.jersey = Jersey.of(0) if group.has_me else _jersey(by_id, group.rider_id)
			rows.append(row)
		var news := live.news
		if not lined_up and news != null and news.age_s < NEWS_S:
			piece.news_text = news.text
			piece.news_jersey = _jersey(by_id, news.rider_id)
			piece.news_is_attack = news.kind == CoreTypes.RaceNewsKind.ATTACK
	piece.rows = rows
	piece.changed()


## Five groups at most, from front to back, the rider's among them.
static func _listed_groups(live: CoreTypes.LiveRace) -> Array[CoreTypes.LiveGroup]:
	var groups := live.groups
	var mine := 0
	for i in groups.size():
		if groups[i].has_me:
			mine = i
	var first := clampi(mine - 2, 0, maxi(groups.size() - LISTED, 0))
	return groups.slice(first, first + LISTED)


## The first of those who are home, the rider always among them.
static func _listed_result(race: CoreTypes.RideRace, own: CoreTypes.RaceResultLine) \
		-> Array[CoreTypes.RaceResultLine]:
	var all: Array[CoreTypes.RaceResultLine] = []
	if race != null:
		all = race.result
	var listed := all.slice(0, LISTED)
	if not listed.any(func(line: CoreTypes.RaceResultLine) -> bool: return line.is_me):
		listed = all.slice(0, LISTED - 1)
		listed.append(own)
	return listed


## Who is named in the world: the rider whose wheel is followed, with the gap,
## and whoever attacked a short while ago.
static func tags(live: CoreTypes.LiveRace, race: CoreTypes.RideRace, elapsed_s: float,
		lined_up := false) -> Array[RaceTags.Tag]:
	var list: Array[RaceTags.Tag] = []
	if live.result != null:
		return list
	var by_id := jerseys(race)
	var wheel := live.wheel
	if wheel != null:
		var tag := RaceTags.Tag.new()
		tag.id = wheel.rider_id
		tag.name = wheel.name
		tag.detail = wheel.gap_text
		tag.jersey = _jersey(by_id, wheel.rider_id)
		list.append(tag)
	if race == null or lined_up:
		return list
	var names := {}
	for rider in race.riders:
		if not rider.is_me:
			names[rider.id] = rider.name
	var attacking := {}
	for event in race.events:
		if not names.has(event.rider_id):
			continue
		# He is named until the bunch has him back, or for a while.
		if event.kind == CoreTypes.RaceNewsKind.ATTACK and elapsed_s - event.at.s < ATTACKER_S:
			attacking[event.rider_id] = true
		elif event.kind == CoreTypes.RaceNewsKind.CAUGHT or event.kind == CoreTypes.RaceNewsKind.FINISHED:
			attacking.erase(event.rider_id)
	for id: String in attacking:
		var found := list.filter(func(tag: RaceTags.Tag) -> bool: return tag.id == id)
		var tag: RaceTags.Tag = found[0] if found else RaceTags.Tag.new()
		tag.is_attacking = true
		if found.is_empty():
			tag.id = id
			tag.name = names[id]
			tag.jersey = _jersey(by_id, id)
			list.append(tag)
	return list


## The dots of the groups on the road, where the first of each is.
static func set_road(piece: RoadGraph, live: CoreTypes.LiveRace, race: CoreTypes.RideRace) -> void:
	var by_id := jerseys(race)
	var groups: Array[RoadGraph.Group] = []
	if live.result == null:
		for group in live.groups:
			if group.has_me:
				continue
			var lone := group.size == 1
			var worn := _jersey(by_id, group.rider_id) if lone else Jersey.new(Tokens.ride("soft"))
			groups.append(RoadGraph.Group.new(group.at_m, worn.main,
				LONE_RADIUS if lone else minf(5.0 + group.size * 0.6, MOST_RADIUS), worn.accent))
	piece.groups = groups
	piece.own_colour = Tokens.jersey(0)


## The riders as the world draws them: where `race_field` has them, each with his
## jersey's index. Empty without a race.
static func field(said: Dictionary, race: CoreTypes.RideRace) -> Array:
	var colours := {}
	if race != null:
		for rider in race.riders:
			colours[rider.id] = rider.colour
	var list := []
	for rider: Dictionary in said.get("riders", []):
		var one := rider.duplicate()
		one.colour = colours.get(str(rider.id), 0)
		list.append(one)
	return list
