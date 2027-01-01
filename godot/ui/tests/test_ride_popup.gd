extends TestCase
## The pop-up of a saved ride: its figures, and renaming and deleting it.


func _popup() -> Stage:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("calendar")
	await stage.frames(4)
	_card(stage).pressed.emit()
	await stage.frames(4)
	return stage


func _card(stage: Stage) -> SessionCard:
	return stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)[0]


## The open ride said otherwise, as the core does while its pop-up is up.
func _say(stage: Stage, changes: Dictionary) -> void:
	var review: Dictionary = stage.fixture._content.review.duplicate(true)
	review.open.merge(changes, true)
	stage.fixture.set_area("review", review)
	await stage.frames(4)


func _sent(stage: Stage, name: String) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has(name))


func _more(stage: Stage) -> RideMore:
	return stage.shell.popover.find_child("More", true, false) as RideMore


func _menu(stage: Stage) -> Node:
	return stage.shell.popover.find_child("RideMenu", true, false)


func _field(stage: Stage) -> LineEdit:
	var name_field := stage.shell.popover.find_child("Name", true, false) as TextField
	return name_field.edit if name_field else null


func _pick(stage: Stage, action: String) -> void:
	_more(stage).pressed.emit()
	await stage.frames(3)
	(_menu(stage).find_child(action, true, false) as Button).pressed.emit()
	await stage.frames(3)


func test_the_figures_have_the_names_and_the_order_of_the_core() -> void:
	var stage := await _popup()
	await _say(stage, {"figure_list": [
		{"key": "load", "name": "Charge", "value": 54.0, "text": "54"},
		{"key": "duration", "name": "Time", "value": 3600.0, "text": "1:00:00"},
		{"key": "ascent", "name": "Climbed", "value": 10.0, "text": "10 m"}]})
	var texts := stage.texts()
	check(texts.contains("Charge") and texts.contains("Time"), "the core's names")
	check(texts.find("Charge") < texts.find("Time"), "in the core's order")
	check(not texts.contains("Climbed"), "not those this view leaves out")


func test_delete_asks_first_and_closes_the_pop_up() -> void:
	var stage := await _popup()
	await _pick(stage, "delete")
	check(stage.texts().contains("Delete \""), "the core's question")
	equal(_sent(stage, "delete_ride").size(), 0, "nothing before the yes")
	(_menu(stage).find_child("No", true, false) as Button).pressed.emit()
	await stage.frames(3)
	(_menu(stage).find_child("delete", true, false) as Button).pressed.emit()
	await stage.frames(3)
	(_menu(stage).find_child("Yes", true, false) as Button).pressed.emit()
	await stage.frames(4)
	equal(_sent(stage, "delete_ride").size(), 1, "deleted")
	check(stage.shell.popover == null, "the pop-up is gone")


func test_the_question_stays_while_the_ride_is_said_anew() -> void:
	var stage := await _popup()
	await _pick(stage, "delete")
	await _say(stage, {"title": "Said anew"})
	check(_menu(stage) != null, "still asking")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(_menu(stage) == null and stage.shell.popover != null, "Escape takes the question alone")
	check(stage.texts().contains("Said anew"), "and then the ride is shown as it is")


func test_rename_keeps_with_enter() -> void:
	var stage := await _popup()
	await _pick(stage, "rename")
	var field := _field(stage)
	check(field != null and field.has_focus(), "a field in place")
	field.text = "Morning loop"
	await _say(stage, {"facts_text": "said anew"})
	check(is_instance_valid(field) and field.text == "Morning loop", "what is typed stays")
	stage.key(KEY_ENTER)
	await stage.frames(4)
	var sent := _sent(stage, "annotate_ride")
	equal(sent.size(), 1, "sent once")
	equal(sent[0].annotate_ride.annotation, {"title": "Morning loop"}, "the name")
	check(stage.texts().contains("Morning loop"), "and shown")


func test_rename_is_left_with_escape() -> void:
	var stage := await _popup()
	await _pick(stage, "rename")
	_field(stage).text = "Not this"
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(stage.shell.popover != null, "the pop-up stays")
	check(not _field(stage).is_visible_in_tree(), "the name is back")
	equal(_sent(stage, "annotate_ride").size(), 0, "nothing sent")


func test_one_offer_alone_is_a_button() -> void:
	var stage := await _popup()
	var offers: Array = stage.fixture._content.review.open.offers
	await _say(stage, {"offers": offers.filter(func(offer: Dictionary) -> bool: return offer.action == "delete")})
	equal(_more(stage).text, "Delete", "its own button")
	_more(stage).pressed.emit()
	await stage.frames(3)
	check(_menu(stage).find_child("Yes", true, false) != null, "which asks")
