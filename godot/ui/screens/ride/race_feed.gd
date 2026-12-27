extends RefCounted
## Turns what the core says of a race into what the pieces of the ride show:
## `live_ride.race` several times a second, `ride_race` when it changes. It
## words, counts and judges nothing: the sentences and figures, who is named and
## what is still news are the core's. What it settles is only what there is room
## for: which groups and which lines of the result are listed.

const RaceBox := preload("res://ui/screens/ride/b2/race_box.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const Jersey := preload("res://ui/components/jersey.gd")

## How many groups, and how many lines of the result, are listed.
const LISTED := 5
## A group's dot on the road graph: a lone rider's, and how it grows.
const LONE_RADIUS := 5.5
const MOST_RADIUS := 10.0


## The jersey of each rider by his id, from `ride_race`. `world` is the one he
## rides in, "" without: his own colour is that world's.
static func jerseys(race: CoreTypes.RideRace, world := "") -> Dictionary:
	var by_id := {}
	if race != null:
		for rider in race.riders:
			by_id[rider.id] = Jersey.of(rider.colour, world)
	return by_id


## None while his colour is not known: nothing is drawn of him till then.
static func _jersey(by_id: Dictionary, id: Variant) -> Jersey:
	return by_id.get(str(id))


static func set_box(piece: RaceBox, live: CoreTypes.LiveRace, race: CoreTypes.RideRace,
		world := "") -> void:
	var by_id := jerseys(race, world)
	piece.own_colour = Tokens.jersey(0, world)
	piece.rank_text = live.standing_number_text
	piece.count_text = live.standing_word_text
	piece.lap_text = live.lap_text
	piece.left_value = live.left_number_text
	piece.left_unit = live.left_word_text
	var change := live.change
	piece.change_text = "" if change == null else change.text
	piece.change_is_gain = change != null and change.is_gain
	var result := live.result
	piece.is_home = result != null
	var roll_out := live.roll_out
	piece.is_neutral = roll_out != null
	piece.waits_text = ""
	if roll_out != null:
		# The distance to the start stands where the place will.
		piece.rank_text = roll_out.left_number_text
		piece.count_text = roll_out.left_word_text
		piece.lap_text = roll_out.title_text
		piece.waits_text = "" if roll_out.waits_text == null else str(roll_out.waits_text)
		# What the pace says, that the field waits or he is held, stands there too.
		var pace := live.pace
		if pace != null and pace.state_text != null:
			piece.waits_text = str(pace.state_text)
	piece.notice_text = "" if live.notice == null else live.notice.text
	piece.notice_mark = "" if live.notice == null else live.notice.kind
	piece.left_mark = "" if live.left_mark == null else str(live.left_mark)
	var rows: Array[RaceBox.Row] = []
	piece.news_name = ""
	piece.news_deed = ""
	if result != null:
		piece.time_text = result.clock_text
		piece.gap_text = "" if result.gap_text == null else str(result.gap_text)
		piece.finish_text = "" if live.finish_text == null else str(live.finish_text)
		piece.riding_text = "" if race == null or race.riding_count_text == null else str(race.riding_count_text)
		for line in _listed_result(race, result):
			var row := RaceBox.Row.new()
			row.name = line.name
			row.is_me = line.is_me
			row.jersey = Jersey.of(line.colour, world)
			row.rank = line.rank_number_text
			row.value = line.result_text
			rows.append(row)
	else:
		if roll_out != null:
			# Nobody is apart from anybody: the field in one row, with no gap.
			var all := RaceBox.Row.new()
			all.name = live.standing_number_text + " " + live.standing_word_text
			all.is_several = true
			rows.append(all)
		for group in _listed_groups(live):
			var row := RaceBox.Row.new()
			row.name = group.name
			row.is_me = group.has_me
			row.value = "" if group.gap_number_text == null else str(group.gap_number_text)
			row.is_several = group.size > 1 and not group.has_me
			row.jersey = Jersey.of(0, world) if group.has_me else _jersey(by_id, group.rider_id)
			rows.append(row)
		var news := live.news
		if news != null:
			piece.news_name = news.name
			piece.news_deed = news.deed_text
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


## The names over the riders, as the core says who is to be named.
static func tags(live: CoreTypes.LiveRace, race: CoreTypes.RideRace, world := "") \
		-> Array[RaceTags.Tag]:
	var by_id := jerseys(race, world)
	var list: Array[RaceTags.Tag] = []
	for told in live.name_tags:
		if not by_id.has(str(told.rider_id)):
			continue
		var tag := RaceTags.Tag.new()
		tag.id = told.rider_id
		tag.name = told.name
		tag.detail = "" if told.gap_text == null else str(told.gap_text)
		tag.jersey = _jersey(by_id, told.rider_id)
		tag.is_attacking = told.is_attacking
		list.append(tag)
	return list


## The banners across the road, as a world or the view from above places them:
## {kind: "finish" or "flamme_rouge", at_m}, `at_m` a place on the course as the
## core says it. None without a race.
static func gantries(race: CoreTypes.RideRace) -> Array:
	if race == null:
		return []
	var list := [{"kind": "finish", "at_m": race.length_m}]
	if race.flamme_m != null:
		list.append({"kind": "flamme_rouge", "at_m": float(race.flamme_m)})
	return list


## The finish, the last kilometre and kilometre zero on the road graph; none
## without a race.
static func set_marks(piece: RoadGraph, race: CoreTypes.RideRace) -> void:
	piece.finish_place = NAN if race == null else race.length_m
	piece.flamme_place = NAN if race == null or race.flamme_m == null else float(race.flamme_m)
	piece.zero_place = NAN if race == null or race.zero_m == null else float(race.zero_m)


## The dots of the groups on the road, where the first of each is.
static func set_road(piece: RoadGraph, live: CoreTypes.LiveRace, race: CoreTypes.RideRace,
		world := "") -> void:
	set_marks(piece, race)
	var by_id := jerseys(race, world)
	var groups: Array[RoadGraph.Group] = []
	if live.result == null and race != null:
		for group in live.groups:
			if group.has_me:
				continue
			var lone := group.size == 1
			var worn := _jersey(by_id, group.rider_id) if lone else Jersey.new(Tokens.ride("soft"))
			groups.append(RoadGraph.Group.new(group.at_m, worn.main,
				LONE_RADIUS if lone else minf(5.0 + group.size * 0.6, MOST_RADIUS), worn.accent))
	piece.groups = groups
	piece.own_colour = Tokens.jersey(0, world)


## The riders as the world draws them: where `race_field` has them, each with his
## jersey's index, and `is_home` for who has a time in the result. Empty until the
## race has said who they are: nobody is drawn in a colour that is not his.
static func field(said: Dictionary, race: CoreTypes.RideRace) -> Array:
	if race == null:
		return []
	var colours := {}
	for rider in race.riders:
		colours[rider.id] = rider.colour
	var home := {}
	for line in race.result:
		if line.time != null:
			home[line.rider_id] = true
	var list := []
	for rider: Dictionary in said.get("riders", []):
		if not colours.has(str(rider.id)):
			continue
		var one := rider.duplicate()
		one.colour = colours[str(rider.id)]
		one.is_home = home.has(str(rider.id))
		list.append(one)
	return list
