extends VBoxContainer
## The pop-up "Riders and attacks" of the Race page: a row for each rider, in
## quiet words until the pointer or the keyboard is on it and shows what can be
## changed, in the same places; the profile with the attacks as flags that can be dragged, one more rider, the
## same race with other events. An attack's chip gives way to what can be
## changed about it, in the same pop-up: Escape goes back from there. All of it
## in the core's words and offers (`race_setup`), and every name and id taken
## from the latest state.

signal done

## How wide it is, and the profile under the list: high enough for five flags at
## one place, in a low window too.
const WIDTH := 1100.0
const PROFILE := 120.0
## In a window narrower than this there is no column for the attacks: they stand
## on a line of their own, under the rider, and one more is added with a sign
## beside the remove button. In a wider one they stay in their column, side by
## side as far as it is wide and then on further lines.
const NARROW := 1120.0
## The columns of a row, and in a narrow window.
const NAME := 96
const STYLE := 140
const LEVEL := 120
const MASS := 64
const NAME_NARROW := 72
const STYLE_NARROW := 124
const LEVEL_NARROW := 112
const MASS_NARROW := 52
const GAP_NARROW := 8
## The room beside the weight for the choice of the rider's own: no less than
## that button is wide, or the columns after it stand off their heads.
const MASS_CHOICE := 72
## What a stepper takes beside the words in its middle.
const STEPS := 2 * Stepper.BUTTON + 4
## Where the dropdown writes, and so the words that stand for it.
const INSET := 14
const ATTACKS := 150
## A row's controls.
const HIGH := 36
## An attack's chip.
const CHIP := HIGH - 6
const GAP := 10
## The least the list is left in a low window.
const LIST := 100.0

var _core: CoreProxy
var _window: Vector2
var _race: CoreTypes.RaceSetup
## The attack that is open: [rider's id, attack's id], or nothing.
var _open: Array = []
## The rider whose name is typed.
var _renaming := ""
## The profile's flag the keys move, and the steps still to be taken for each
## that is on its way.
var _chosen := ""
var _nudges := {}
var _profile: RouteProfile
var _list: ScrollContainer
var _building := false
var _waiting := false
## After one rider more, the list shows its end.
var _to_end := false
## The rows of the list, and where the pointer is.
var _lines: Array[Control] = []
var _pointer := -Vector2.ONE
## Whether the pointer was used last, rather than the keys.
var _by_mouse := false
## What the core said of a command that it refused.
var _refusal := ""
## Where the keyboard is to go at the next rebuild, after what was done.
var _wanted := ""
## A rider who is being taken out, and whose remove button comes next.
var _leaving: Array = []

const OfferSegments := preload("res://ui/screens/start/offer_segments.gd")


## `window` is the size the pop-up is laid out in.
func _init(core: CoreProxy, window: Vector2) -> void:
	_core = core
	_window = window
	add_theme_constant_override("separation", 10)


func _ready() -> void:
	# Opened by the keys, the keyboard is shown where it is.
	var opener := get_viewport().gui_get_focus_owner()
	_by_mouse = opener == null or not opener.has_focus(true)
	_core.changed.connect(_on_changed)
	get_viewport().gui_focus_changed.connect(func(_to: Control) -> void:
		if is_inside_tree():
			_light.call_deferred())
	rebuild()
	_focus_on.call_deferred("done")


func _on_changed(area: String) -> void:
	if area in ["race_setup", "chosen_route"]:
		_rebuild_later()


func _rebuild_later() -> void:
	if not _waiting:
		_waiting = true
		rebuild.call_deferred()


## Makes it anew; what has the keyboard, what is typed and how far the list is
## scrolled stay. A list that is open or a flag under the pointer is waited for.
func rebuild() -> void:
	_waiting = false
	if not is_inside_tree():
		return
	var state := CoreTypes.race_setup(_core)
	if state == null or state.race == null:
		done.emit()
		return
	for list: OptionButton in find_children("*", "OptionButton", true, false):
		if list.get_popup().visible:
			if not list.get_popup().popup_hide.is_connected(_rebuild_later):
				list.get_popup().popup_hide.connect(_rebuild_later, CONNECT_DEFERRED)
			return
	if is_instance_valid(_profile) and _profile.is_dragging():
		_profile.gui_input.connect(func(_event: InputEvent) -> void:
			if not _profile.is_dragging():
				_rebuild_later(), CONNECT_DEFERRED)
		return
	_race = state.race
	# A name that was being typed goes with its rider.
	if not _race.bots.any(func(one: CoreTypes.RaceBot) -> bool: return one.id == _renaming):
		_renaming = ""
	var held := KeptFocus.hold(self)
	if not _wanted.is_empty():
		held = KeptFocus.on(_wanted, not _by_mouse)
		_wanted = ""
	if not _leaving.is_empty() and not _race.bots.any(
			func(one: CoreTypes.RaceBot) -> bool: return one.id == _leaving[0]):
		if held == null:
			held = KeptFocus.on("", false)
		held.node = null
		held.key = _leaving[1]
		_leaving = []
	var scrolled := _list.scroll_vertical if is_instance_valid(_list) else 0
	_building = true
	UI.clear(self)
	_compose()
	_building = false
	# What had the keyboard is gone, as a rider who was taken out.
	if held and not KeptFocus.give_back(self, held):
		_focus_on("done")
	_fit.call_deferred(scrolled)


func _focus_on(key: String) -> void:
	for node: Control in find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key:
			node.grab_focus(_by_mouse)
			return


## The list takes what the window leaves it, and scrolls in that.
func _fit(scrolled := 0) -> void:
	if not is_instance_valid(_list) or not _list.is_inside_tree():
		return
	_list.custom_minimum_size.y = 0
	var rest := get_combined_minimum_size().y
	var room := _window.y - 2.0 * Popover.EDGE - 2.0 * Tokens.PADDING.dialog - 2.0 - rest
	var rows := (_list.get_child(0) as Control).get_combined_minimum_size().y
	_list.custom_minimum_size.y = clampf(rows, 0.0, maxf(room, LIST))
	if _to_end:
		_to_end = false
		_list.set_deferred("scroll_vertical", int(rows))
	else:
		_list.set_deferred("scroll_vertical", scrolled)


func _compose() -> void:
	var attack := _open_attack()
	if attack == null:
		_open = []
	_lines.clear()
	var title := UI.label("Riders and attacks" if attack == null else "Attack by " + _open_name(), "H2")
	title.name = "Title"
	_cut(title)
	if attack == null:
		var count := UI.label("%s and you" % _race.bot_count.value_text, "SmallMuted")
		count.size_flags_vertical = Control.SIZE_SHRINK_END
		add_child(UI.hbox(16, [title, UI.spacer(), count]))
		add_child(_heads())
	else:
		var back := UI.button("‹ Riders", "Back", _close_one)
		back.set_meta("focus_key", "back")
		back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		# Room for the ring of the focused link, which the pop-up would cut.
		add_child(UI.margin(UI.vbox(2, [back, title]), 3, 3, 3, 0))
	_list = UI.scroll(_rows() if attack == null else _editor(attack))
	_list.name = "List"
	_list.get_v_scroll_bar().value_changed.connect(func(_to: float) -> void: _light.call_deferred())
	add_child(_list)
	if _race.length_m == null:
		var problem := UI.paragraph(Format.text(_race.raw, "problem_text"), "", 1.3)
		problem.name = "Problem"
		problem.add_theme_color_override("font_color", Tokens.c("warning"))
		add_child(problem)
	else:
		add_child(_road())
		var words := "Drag a flag to move an attack, or choose it with Tab and the arrows."
		if attack == null:
			words += " Riders without one attack when their style tells them to."
		add_child(UI.paragraph(words, "SmallMuted", 1.3))
	if _refusal:
		var refused := UI.paragraph(_refusal, "", 1.3)
		refused.name = "Refusal"
		refused.add_theme_color_override("font_color", Tokens.c("bad_text"))
		add_child(refused)
	add_child(_foot(attack == null))


func _cell(width: int, control: Control) -> Control:
	control.custom_minimum_size.x = width
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return control


func _heads() -> Control:
	var level := UI.label("Level, of your FTP", "SmallMuted")
	level.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var mass := UI.label("Weight", "SmallMuted")
	mass.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var style := UI.label("Style", "SmallMuted")
	var wide := _widths()
	var line := UI.hbox(wide.gap, [
		_cell(wide.name, UI.label("Rider", "SmallMuted")),
		_cell(wide.style, UI.margin(style, INSET, 0)),
		_cell(wide.level + STEPS, level),
		_cell(wide.mass + STEPS, mass),
		_cell(MASS_CHOICE, Control.new()),
		UI.expand(Control.new()) if _is_narrow() else UI.expand(_cell(ATTACKS, UI.label("Attacks", "SmallMuted"))),
		_cell(Stepper.BUTTON, Control.new()) if _is_narrow() else null,
		_cell(Stepper.BUTTON, Control.new()),
	])
	return UI.margin(line, 3, 0, 14, 0)


func _is_narrow() -> bool:
	return _window.x < NARROW


## The widths of the columns: name, style, the middle of level and of weight,
## and what parts them.
func _widths() -> Dictionary:
	if _is_narrow():
		return {"name": NAME_NARROW, "style": STYLE_NARROW, "level": LEVEL_NARROW, "mass": MASS_NARROW,
			"gap": GAP_NARROW}
	return {"name": NAME, "style": STYLE, "level": LEVEL, "mass": MASS, "gap": GAP}


func _rows() -> Control:
	var rows := UI.vbox(0)
	rows.name = "Rows"
	for bot in _race.bots:
		rows.add_child(UI.rule())
		rows.add_child(_row(bot))
	rows.sort_children.connect(func() -> void: _light.call_deferred())
	# Room for the scroll bar and the ring of what has the keyboard.
	return UI.margin(rows, 3, 3, 14, 3)


## A rider's row. What is only shown on the row that is pointed at or has the
## keyboard is there all along, unseen, so that nothing moves and Tab finds it;
## `quiet` holds the words that stand in its place meanwhile.
func _row(bot: CoreTypes.RaceBot) -> Control:
	var shown: Array[Control] = []
	var quiet: Array[Control] = []
	var attacks := UI.flow(6)
	attacks.name = "Attacks"
	UI.expand(attacks)
	attacks.custom_minimum_size.x = ATTACKS
	for attack in bot.attacks:
		attacks.add_child(_chip(bot, attack))
	var remove: Control = null
	var more: Control = null
	for offer in bot.offers:
		if offer.action == CoreTypes.Action.ADD:
			var add := UI.button("+" if _is_narrow() else offer.label, "Quiet" if _is_narrow() else "Link",
				func() -> void: _send(offer.command), HIGH - 2 if _is_narrow() else CHIP)
			add.set_meta("focus_key", "attack " + bot.id)
			_refuse(add, offer)
			if _is_narrow():
				add.add_theme_font_size_override("font_size", 18)
				if offer.refused_text == null:
					add.tooltip_text = offer.label
				more = add
			else:
				attacks.add_child(add)
			shown.append(add)
		elif offer.action == CoreTypes.Action.REMOVE:
			var cross := UI.button("×", "Quiet", func() -> void:
				_leaving = [bot.id, _after_removal(bot.id)]
				_send(offer.command), HIGH - 2)
			cross.add_theme_font_size_override("font_size", 18)
			cross.tooltip_text = "%s %s" % [offer.label, bot.name]
			cross.set_meta("focus_key", "remove " + bot.id)
			_refuse(cross, offer)
			remove = cross
			shown.append(cross)
	var style := UI.label(bot.style_text, "Muted")
	var level := UI.label(bot.level.value_text, "Muted")
	level.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var mass := UI.label(bot.mass.value_text, "Muted")
	mass.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var wide := _widths()
	# In its column, the first line of chips is level with the other cells.
	var column: Control = null
	if not _is_narrow():
		column = UI.expand(UI.margin(attacks, 0, (HIGH - CHIP) / 2))
	var line := UI.hbox(wide.gap, [
		_first_line(_cell(wide.name, _name(bot))),
		_first_line(_cell(wide.style, _either(UI.margin(style, INSET, 0), _style(bot), quiet, shown))),
		_first_line(_cell(wide.level + STEPS, _either(level, _level(bot), quiet, shown))),
		_first_line(_cell(wide.mass + STEPS, _either(mass, _mass(bot), quiet, shown))),
		_first_line(_cell(MASS_CHOICE, _as_you(bot, shown))),
		column if column else UI.expand(Control.new()),
		_first_line(_cell(Stepper.BUTTON, more if more else Control.new())) if _is_narrow() else null,
		_first_line(_cell(Stepper.BUTTON, remove if remove else Control.new()))])
	var row: Control = line
	if _is_narrow():
		if bot.attacks.is_empty():
			attacks.free()
		else:
			row = UI.vbox(0, [line, UI.margin(attacks, wide.name + wide.gap, 0, 0, 3)])
	row.set_meta("bot", bot.id)
	row.set_meta("shown", shown)
	row.set_meta("quiet", quiet)
	_show_controls(row, false)
	_lines.append(row)
	return row


## A cell of a row, kept level with the row's first line when the attacks make
## the row higher.
func _first_line(cell: Control) -> Control:
	var box := UI.margin(cell, 0, 0)
	box.custom_minimum_size.y = HIGH
	box.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return box


## Where the keyboard goes when this rider has gone: the next one's remove
## button, the one before's for the last.
func _after_removal(id: String) -> String:
	var bots := _race.bots
	for i in bots.size():
		if bots[i].id == id and bots.size() > 1:
			return "remove " + bots[i + 1 if i + 1 < bots.size() else i - 1].id
	return "add"


## His weight as the rider's own, or not: the one that holds is filled.
func _as_you(bot: CoreTypes.RaceBot, shown: Array[Control]) -> Button:
	var offer := bot.mass_as_you
	var button := UI.button(offer.label, "NavCurrent" if offer.is_chosen else "Quiet", func() -> void:
		if not offer.is_chosen:
			_send(offer.command), HIGH - 2)
	button.set_meta("focus_key", "as you " + bot.id)
	button.accessibility_name = "%s: %s" % [bot.name, offer.label]
	_refuse(button, offer)
	shown.append(button)
	return button


## Words and the control that takes their place, one over the other.
func _either(words: Control, control: Control, quiet: Array[Control], shown: Array[Control]) -> Control:
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var both := MarginContainer.new()
	both.add_child(control)
	both.add_child(words)
	quiet.append(words)
	shown.append(control)
	return both


func _show_controls(line: Control, on: bool) -> void:
	for control: Control in line.get_meta("shown"):
		control.modulate.a = 1.0 if on else 0.0
	for words: Control in line.get_meta("quiet"):
		words.modulate.a = 0.0 if on else 1.0


## The row under the pointer and the one with the keyboard show their controls,
## as does one whose list is open.
func _light() -> void:
	if not is_inside_tree() or not is_instance_valid(_list) or not _list.is_inside_tree():
		return
	var focus := get_viewport().gui_get_focus_owner()
	var within := _list.get_global_rect().has_point(_pointer)
	for line in _lines:
		if not is_instance_valid(line) or not line.is_inside_tree():
			continue
		var on := within and line.get_global_rect().has_point(_pointer)
		if focus != null and line.is_ancestor_of(focus) and focus.has_focus(true):
			on = true
		for list: OptionButton in line.find_children("*", "OptionButton", true, false):
			on = on or list.get_popup().visible
		_show_controls(line, on)


func _refuse(button: Button, offer: CoreTypes.Offer) -> void:
	if offer.refused_text != null:
		button.disabled = true
		button.tooltip_text = str(offer.refused_text)


## His name, which is pressed to type another.
func _name(bot: CoreTypes.RaceBot) -> Control:
	var rename: CoreTypes.Offer = null
	for offer in bot.offers:
		if offer.action == CoreTypes.Action.RENAME:
			rename = offer
	if rename == null:
		return UI.label(bot.name)
	if _renaming != bot.id:
		var button := UI.button(bot.name, "Back", func() -> void:
			_renaming = bot.id
			rebuild()
			_focus_on("name " + bot.id), HIGH - 2)
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.add_theme_color_override("font_color", Tokens.c("text"))
		button.add_theme_font_override("font", Fonts.face("medium"))
		button.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		button.tooltip_text = "%s %s" % [rename.label, bot.name]
		button.set_meta("focus_key", "rename " + bot.id)
		_refuse(button, rename)
		return button
	var field := TextField.new("", bot.name, "name " + bot.id)
	(field.get_child(0) as CanvasItem).visible = false
	field.edit.custom_minimum_size = Vector2(_widths().name, HIGH - 2)
	field.edit.add_theme_font_size_override("font_size", Tokens.size("body"))
	var id := bot.id
	field.committed.connect(func(text: String) -> void:
		_renaming = ""
		if not text.is_empty():
			_send({"edit_race_bot": {"bot_id": id, "change": {"name": text}}}))
	# Left with or without another name, it is a name again.
	var close := func() -> void:
		if not _building and _renaming == id:
			_renaming = ""
			_rebuild_later()
	field.edit.focus_exited.connect(close)
	# Enter leaves the keyboard on his name, and so does a name given up.
	var finish := func() -> void:
		_wanted = "rename " + id
		close.call()
		_rebuild_later()
	field.edit.text_submitted.connect(func(_text: String) -> void: finish.call())
	KeptFocus.when_given_up(field.edit, finish)
	return field


func _style(bot: CoreTypes.RaceBot) -> Control:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(_widths().style, HIGH - 2)
	list.set_meta("focus_key", "style " + bot.id)
	var styles := bot.styles
	for i in styles.size():
		list.add_item(styles[i].label)
		list.set_item_disabled(i, styles[i].refused_text != null)
		if styles[i].is_chosen:
			list.select(i)
	list.item_selected.connect(func(index: int) -> void: _send(styles[index].command))
	# With every style refused there is nothing to open it for.
	if not styles.is_empty() and styles.all(func(one: CoreTypes.Offer) -> bool: return one.refused_text != null):
		list.disabled = true
		list.tooltip_text = str(styles[0].refused_text)
	return list


func _level(bot: CoreTypes.RaceBot) -> Control:
	var level := bot.level
	return _stepper(bot, "level of " + bot.name, "level " + bot.id, level, _widths().level, "level_percent")


func _mass(bot: CoreTypes.RaceBot) -> Control:
	return _stepper(bot, "weight of " + bot.name, "mass " + bot.id, bot.mass, _widths().mass, "mass_kg")


func _stepper(bot: CoreTypes.RaceBot, name_of: String, key: String, amount: CoreTypes.Amount, width: int,
		field: String) -> Stepper:
	var stepper := Stepper.new(name_of, amount.value_text, key, "", false)
	var words := stepper.find_child("Value", true, false) as Label
	words.custom_minimum_size.x = width
	# The steppers have no offer of their own: `mass_as_you`'s refusal is that
	# of every change by hand.
	var reason: Variant = bot.mass_as_you.refused_text
	if reason != null:
		stepper.less.tooltip_text = str(reason)
		stepper.more.tooltip_text = str(reason)
	var core := _core
	var popup: WeakRef = weakref(self)
	var id := bot.id
	stepper.count(core, key, amount.value, amount.min, amount.max, 1.0, func(to: float) -> Signal:
		return core.send({"edit_race_bot": {"bot_id": id, "change": {field: int(to)}}}), reason == null,
		func(result: Dictionary) -> void: _hear(core, result, popup))
	return stepper


func _chip(bot: CoreTypes.RaceBot, attack: CoreTypes.RaceAttack) -> Button:
	var bot_id := bot.id
	var id := attack.id
	var chip := UI.button(attack.text, "", func() -> void: _open_one(bot_id, id), HIGH - 2)
	# Lower than a row, so that two of them do not touch.
	chip.custom_minimum_size.y = CHIP
	chip.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	chip.add_theme_font_size_override("font_size", Tokens.size("small"))
	chip.set_meta("focus_key", "chip " + id)
	if attack.problem_text != null:
		chip.add_theme_color_override("font_color", Tokens.c("warning"))
		chip.tooltip_text = str(attack.problem_text)
	return chip


func _open_one(bot_id: String, attack_id: String) -> void:
	_open = [bot_id, attack_id]
	rebuild()
	_focus_on("back")


func _open_attack() -> CoreTypes.RaceAttack:
	if _open.is_empty():
		return null
	for bot in _race.bots:
		if bot.id == _open[0]:
			for attack in bot.attacks:
				if attack.id == _open[1]:
					return attack
	return null


## The name of the rider whose attack is open.
func _open_name() -> String:
	for bot in _race.bots:
		if bot.id == _open[0]:
			return bot.name
	return ""


## Back to the list, the keyboard on the chip it came from.
func _close_one() -> void:
	var id: String = _open[1]
	_open = []
	rebuild()
	_focus_on("chip " + id)


func _editor(attack: CoreTypes.RaceAttack) -> Control:
	var where := _fact("Where", attack.at_text)
	where.custom_minimum_size.y = 0
	var box := UI.vbox(6, [where])
	if attack.problem_text != null:
		var problem := UI.paragraph(str(attack.problem_text), "", 1.4)
		problem.add_theme_color_override("font_color", Tokens.c("warning"))
		box.add_child(problem)
	box.add_child(_fact("How long", "", _choices("duration", attack.durations)))
	box.add_child(_fact("How hard", attack.strength_text, _choices("strength", attack.strengths)))
	for offer in attack.offers:
		if offer.action == CoreTypes.Action.REMOVE:
			var remove := UI.button(offer.label + " this attack", "", func() -> void:
				_open = []
				_send(offer.command)
				rebuild()
				_focus_on("done"), HIGH - 2)
			remove.set_meta("focus_key", "remove attack")
			remove.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			_refuse(remove, offer)
			box.add_child(remove)
	var frame := UI.margin(box, 3, 3, 14, 3)
	frame.name = "Editor"
	return frame


## A line with a rider's name in it takes the room there is and no more.
static func _cut(line: Label) -> void:
	line.clip_text = true
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	line.custom_minimum_size.x = 160
	line.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	line.mouse_filter = Control.MOUSE_FILTER_PASS
	line.tooltip_text = line.text


func _fact(name_of: String, words: String, control: Control = null) -> Control:
	var label := UI.label(name_of, "Muted")
	label.custom_minimum_size.x = NAME
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(GAP, [label, control])
	if words:
		var said := UI.label(words)
		said.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		_cut(said)
		row.add_child(said)
	row.custom_minimum_size.y = HIGH
	return row


func _choices(about: String, offers: Array[CoreTypes.Offer]) -> Control:
	var segments := OfferSegments.make(offers, HIGH - 2, func(offer: CoreTypes.Offer) -> void: _send(offer.command))
	segments.name = about
	var buttons := segments.find_children("*", "Button", true, false)
	for i in buttons.size():
		(buttons[i] as Button).set_meta("focus_key", "%s %s" % [about, offers[i].label])
	return segments


## The road with the attacks, which are dragged here.
func _road() -> Control:
	var route: Variant = _core.object("chosen_route").get("route")
	var preview: CoreTypes.RoutePreview = null
	if route != null:
		preview = CoreTypes.ShownRoute.new(route).preview
	_profile = RouteProfile.new(preview)
	_profile.over_a_race(_race.laps.value, _race.length_m, _race.marks, str(_race.start_text),
		str(_race.end_text), true, _race.roll_out.start_m if _race.roll_out.start_m != null else 0.0)
	_profile.name = "Profile"
	_profile.custom_minimum_size.y = PROFILE
	_profile.set_meta("focus_key", "race profile")
	_profile.chosen = _chosen
	_profile.moved.connect(func(id: String, at_m: float) -> void:
		_chosen = _profile.chosen
		_send({"move_race_attack": {"attack_id": id, "at_m": at_m}})
		_rebuild_later())
	_profile.nudged.connect(func(id: String, step_m: float) -> void:
		_chosen = _profile.chosen
		_nudge(id, step_m))
	_profile.picked.connect(func(id: String) -> void:
		for bot in _race.bots:
			for attack in bot.attacks:
				if attack.id == id:
					_open_one(bot.id, id)
					return)
	_profile.draw.connect(func() -> void: _chosen = _profile.chosen)
	return _profile


## One press of an arrow. The core may put a flag back where it was (at the foot
## of a climb, short of the sprint): then it is asked a step further, until it
## gets elsewhere or the road ends, so that a press moves it or nothing does.
## Presses made meanwhile are taken in turn.
func _nudge(id: String, step_m: float) -> void:
	if _nudges.has(id):
		_nudges[id].append(step_m)
		return
	_nudges[id] = [step_m]
	_take_steps(_core, id, _nudges, weakref(self))


## Static, as `_carry`: the answers are heard when the pop-up has gone.
static func _take_steps(core: CoreProxy, id: String, nudges: Dictionary, popup: WeakRef) -> void:
	while not nudges[id].is_empty():
		var step: float = nudges[id].pop_front()
		var race: CoreTypes.RaceSetup = CoreTypes.race_setup(core).race
		if race == null or race.length_m == null:
			break
		var at: Variant = null
		for mark in race.marks:
			if mark.id == id:
				at = mark.at_m
		if at == null:
			break
		var to := float(at)
		while true:
			var next := clampf(to + step, 0.0, float(race.length_m))
			if next == to:
				break
			to = next
			var result: Dictionary = await core.send({"move_race_attack": {"attack_id": id, "at_m": roundf(to)}})
			var up: Variant = popup.get_ref()
			if not result.get("ok", false):
				var failure: Dictionary = result.get("failure", {})
				if up != null and (up as Node).is_inside_tree():
					up.call(&"_told", str(failure.get("message", "")))
				nudges[id].clear()
				break
			var placed: Variant = result.get("answer", {}).get("placed_attack") if result.get("answer") is Dictionary else null
			if placed == null or roundf(float(placed.at_m)) != roundf(float(at)):
				break
	nudges.erase(id)


## Done, and in the list one more rider and other events.
func _foot(in_list: bool) -> Control:
	var row := UI.hbox(10)
	var offers: Array[CoreTypes.Offer] = []
	if in_list:
		offers = _race.offers
	for offer in offers:
		var is_add := offer.action == CoreTypes.Action.ADD
		if not is_add and offer.action != CoreTypes.Action.SHUFFLE:
			continue
		var button := UI.button(offer.label, "", func() -> void:
			_to_end = is_add
			_send(offer.command), HIGH)
		if offer.about_text != null:
			button.tooltip_text = str(offer.about_text)
		button.set_meta("focus_key", offer.action)
		_refuse(button, offer)
		row.add_child(button)
	row.add_child(UI.spacer())
	var finished := UI.button("Done", "Primary", func() -> void: done.emit(), HIGH)
	finished.set_meta("focus_key", "done")
	row.add_child(finished)
	return row


func _send(command: Variant) -> void:
	_carry(_core, command, weakref(self))


## A refusal is said in the pop-up, or as elsewhere if that has gone meanwhile.
## Static, so that the answer is heard in either case.
static func _carry(core: CoreProxy, command: Variant, popup: WeakRef) -> void:
	_hear(core, await core.send(command), popup)


static func _hear(core: CoreProxy, result: Dictionary, popup: WeakRef) -> void:
	var words := ""
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		words = str(failure.get("message", "The core refused the command."))
	var up: Variant = popup.get_ref()
	if up != null and (up as Node).is_inside_tree():
		up.call(&"_told", words)
	elif words:
		core.failed.emit(words)


func _told(words: String) -> void:
	if words != _refusal:
		_refusal = words
		_rebuild_later()


## Escape goes back one step: from an attack, and only then out of the pop-up,
## which is the shell's to do, as is Escape in a name being typed.
func _input(event: InputEvent) -> void:
	var mouse := event as InputEventMouse
	if mouse:
		_pointer = mouse.position
		_by_mouse = _by_mouse or event is InputEventMouseButton
		_light.call_deferred()
		return
	var key := event as InputEventKey
	if key and key.pressed:
		_by_mouse = false
	if not key or not key.pressed or key.keycode != KEY_ESCAPE or key.echo:
		return
	for list: OptionButton in find_children("*", "OptionButton", true, false):
		if list.get_popup().visible:
			return
	if not _open.is_empty():
		_close_one()
		get_viewport().set_input_as_handled()
