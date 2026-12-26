class_name GearingEditor
extends VBoxContainer
## The pop-up where the rider says what gears his bicycle has: its chainrings, its
## cassette and what comes of them; with `shows_trainer_gear`, also which one the
## chain is in on the trainer. Reads `gearing`. A change that can be is saved at
## once; one that cannot is told why, and what was typed stays.

signal done

const CHAINRINGS := "chainrings"
const CASSETTE := "cassette"
const ON_TRAINER := "on_trainer"
const WIDTH := 640.0
const HIGH := 36
const OTHER := "Other teeth…"

## Whether the rider can say which gear the chain is in on the trainer. Off, and
## shelved by the owner: the gear is learned while riding, and nothing leans on what
## a rider states (docs/decisions.md, 26.12; docs/load-safety.md). The tests of the
## field switch it on for themselves.
static var shows_trainer_gear := false

var core: CoreProxy
## The number of chainrings looked at, where it is not the bicycle's; 0 if it is.
var _rings := 0
## By part: present while the rider types the teeth though the core's offers name
## a preset. For the gear on the trainer it says which list asked.
var _other := {}
## By part: what the fields hold and the bicycle does not have yet.
var _typed := {}
## By part: why the core refused what was typed or chosen.
var _refused := {}
var _making := false


func _init(with_core: CoreProxy) -> void:
	core = with_core
	add_theme_constant_override("separation", 12)


func _ready() -> void:
	core.changed.connect(_on_changed)
	rebuild()


func _on_changed(area: String) -> void:
	if area == "gearing":
		rebuild()


## Shows the chainring sets of this many, to choose among or to type.
func show_rings(count: int) -> void:
	_rings = count
	_typed.erase(CHAINRINGS)
	_refused.erase(CHAINRINGS)
	rebuild()


## Has the teeth of a part typed.
func choose_other(part: String) -> void:
	_other[part] = true
	rebuild()


func rebuild() -> void:
	# A closed pop-up may still hear the core before it is freed.
	if not is_inside_tree():
		return
	var held := KeptFocus.hold(self)
	_making = true
	UI.clear(self)
	var said := core.object("gearing")
	if said.is_empty():
		add_child(UI.label("Waiting for the gears…", "Muted"))
	else:
		_compose(CoreTypes.GearingState.new(said))
	_making = false
	KeptFocus.give_back(self, held)


func _compose(gearing: CoreTypes.GearingState) -> void:
	add_child(UI.label("Your bicycle's gears", "Title"))
	_chainrings(gearing.chainrings)
	_cassette(gearing.cassette)
	if shows_trainer_gear:
		_on_trainer(gearing.on_trainer)
	add_child(UI.rule())
	_result(gearing)
	var note := UI.paragraph(gearing.applies_text, "SmallMuted", 1.35)
	note.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var close := UI.button("Done", "Primary", func() -> void: done.emit(), HIGH)
	add_child(UI.hbox(12, [note, close]))


func _is_typed(key: String, part: CoreTypes.GearingPart) -> bool:
	return _other.has(key) or (part.own != null and part.own.is_chosen)


func _chainrings(part: CoreTypes.GearingPart) -> void:
	var count := _rings if _rings > 0 else part.teeth.size()
	var sets: Array = []
	var here: Array[CoreTypes.GearingPresets] = []
	for group in part.presets:
		sets.append([group.name, group.name])
		if group.name == "%d×" % count:
			here.append(group)
	var numbers := Segmented.new(sets, "%d×" % count)
	for button: Button in numbers.find_children("*", "Button", true, false):
		button.custom_minimum_size.y = HIGH - 2
		button.set_meta("focus_key", "rings " + str(button.get_meta("value")))
	numbers.chosen.connect(func(name_of: String) -> void: show_rings(name_of.to_int()))
	# Another number of chainrings than the bicycle's is not typed until asked.
	var typed := _is_typed(CHAINRINGS, part) and (count == part.teeth.size() or _other.has(CHAINRINGS))
	var list := _list(CHAINRINGS, part, here, typed, func(_group: String, offer: CoreTypes.Offer) -> String:
		return offer.label if offer.about_text == null else "%s · %s" % [offer.label, offer.about_text])
	add_child(_line("Chainrings", [numbers, list]))
	if typed:
		add_child(_line("", [_fields(CHAINRINGS, part, count)]))
	_say_refusal(CHAINRINGS)


func _cassette(part: CoreTypes.GearingPart) -> void:
	var typed := _is_typed(CASSETTE, part)
	var list := _list(CASSETTE, part, part.presets, typed, func(group: String, offer: CoreTypes.Offer) -> String:
		return "%s · %s" % [offer.label, group])
	var controls: Array = [list]
	if not typed:
		controls.append(UI.paragraph(" ".join(_texts(part.teeth)), "Muted", 1.35))
	add_child(_line("Cassette", controls))
	if typed:
		add_child(_line("", [_fields(CASSETTE, part, 0)]))
	_say_refusal(CASSETTE)


## The gear that the chain is in on the trainer: found out while riding, or said
## by its chainring and then by its sprocket.
func _on_trainer(said: CoreTypes.TrainerGearState) -> void:
	var picked: String = _other.get(ON_TRAINER, "")
	var typed := not picked.is_empty() or said.own.is_chosen
	var controls: Array = [_cog_list("chainring", [said.learn] + said.chainrings, picked == "chainring")]
	if not said.is_learned:
		controls.append(UI.label("×", "Muted"))
		controls.append(_cog_list("sprocket", said.sprockets, picked == "sprocket"))
	if said.development_text != null:
		controls.append(UI.label("%s a turn" % said.development_text, "SmallMuted"))
	add_child(_line("On the trainer", controls))
	if typed:
		add_child(_line("", [_cog_fields(said)]))
	_say_refusal(ON_TRAINER)
	add_child(_line("", [UI.expand(UI.paragraph(said.about_text, "TinyMuted", 1.3))]))


## The offers for one of its two cogs, and "Other teeth".
func _cog_list(cog: String, offers: Array, asked: bool) -> OptionButton:
	var list := _dropdown("%s %s" % [ON_TRAINER, cog], 210 if cog == "chainring" else 150)
	var chosen := -1
	for offer: CoreTypes.Offer in offers:
		if offer.is_chosen:
			chosen = list.item_count
		list.add_item(offer.label if offer.about_text == null else "%s · %s" % [offer.label, offer.about_text])
	list.add_separator()
	var other := list.item_count
	list.add_item(OTHER)
	list.select(other if asked or chosen < 0 else chosen)
	list.item_selected.connect(func(index: int) -> void:
		if index == other:
			_other[ON_TRAINER] = cog
			rebuild()
		else:
			_choose(ON_TRAINER, offers[index].command))
	return list


## A field for the chainring and one for the sprocket.
func _cog_fields(said: CoreTypes.TrainerGearState) -> Control:
	var had: Array = [said.chainring, said.sprocket].map(
		func(teeth: Variant) -> String: return "" if teeth == null else str(int(teeth)))
	var texts: Array = _typed.get(ON_TRAINER, had).duplicate()
	var row := UI.flow(6)
	row.add_child(_field(ON_TRAINER, 0, texts, had))
	row.add_child(UI.label("×", "Muted"))
	row.add_child(_field(ON_TRAINER, 1, texts, had))
	UI.expand(row)
	var box := UI.vbox(4, [row, UI.paragraph(said.limits_text, "TinyMuted", 1.3)])
	UI.expand(box)
	return box


## A field for the teeth of one cog, the `i`th of `texts`; `had` is what the
## bicycle has.
func _field(key: String, i: int, texts: Array, had: Array) -> LineEdit:
	var field := LineEdit.new()
	field.text = texts[i]
	field.alignment = HORIZONTAL_ALIGNMENT_CENTER
	field.custom_minimum_size = Vector2(44, HIGH)
	field.add_theme_font_size_override("font_size", Tokens.size("body"))
	for state in ["normal", "read_only"]:
		field.add_theme_stylebox_override(state, ThemeBuilder.pad(
			ThemeBuilder.box(Tokens.c("panel"), Tokens.c("line_strong"), 6), 4, 2))
	field.set_meta("focus_key", "%s %d" % [key, i])
	field.text_changed.connect(func(text: String) -> void:
		texts[i] = text
		_typed[key] = texts)
	field.text_submitted.connect(func(_text: String) -> void: _give(key, texts))
	field.focus_exited.connect(func() -> void:
		if not _making and field.is_inside_tree():
			_give(key, texts))
	KeptFocus.when_given_up(field, func() -> void:
		# With nothing else typed there is nothing left to send.
		if texts == had:
			_typed.erase(key))
	return field


func _texts(teeth: Array) -> Array:
	return teeth.map(func(t: Variant) -> String: return str(int(t)))


## The core's offers in groups, and "Other teeth". `words` makes an offer's line.
func _list(key: String, part: CoreTypes.GearingPart, groups: Array[CoreTypes.GearingPresets], typed: bool,
		words: Callable) -> OptionButton:
	var list := _dropdown(key, 230)
	var offers := {}
	var chosen := -1
	for group in groups:
		if groups.size() > 1:
			list.add_separator(group.name)
		for offer in group.offers:
			if offer.is_chosen and not typed:
				chosen = list.item_count
			offers[list.item_count] = offer
			list.add_item(str(words.call(group.name, offer)))
	var other := -1
	if part.own != null:
		list.add_separator()
		other = list.item_count
		list.add_item(OTHER)
		if typed:
			chosen = other
	list.select(chosen)
	if chosen < 0:
		list.text = "Choose…"
	list.item_selected.connect(func(index: int) -> void:
		if index == other:
			choose_other(key)
		else:
			_choose(key, offers[index].command))
	return list


func _dropdown(key: String, wide: float) -> OptionButton:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(wide, HIGH)
	list.set_meta("focus_key", key)
	return list


## A field for each cog. With `count` 0 there are as many as the rider likes.
func _fields(key: String, part: CoreTypes.GearingPart, count: int) -> Control:
	var texts: Array = _typed.get(key, _texts(part.teeth)).duplicate()
	if count > 0:
		texts.resize(mini(texts.size(), count))
		while texts.size() < count:
			texts.append("")
	var row := UI.flow(6)
	for i in texts.size():
		row.add_child(_field(key, i, texts, _texts(part.teeth)))
	if count == 0:
		var fewer := UI.button("Remove", "", func() -> void:
			_typed[key] = texts.slice(0, -1)
			rebuild()
			_give(key, _typed[key]), HIGH)
		fewer.set_meta("focus_key", "remove " + key)
		fewer.disabled = texts.size() <= 1
		var another := UI.button("Add", "", func() -> void:
			_typed[key] = texts + [""]
			rebuild(), HIGH)
		another.set_meta("focus_key", "add " + key)
		another.disabled = texts.size() >= part.count_max
		row.add_child(fewer)
		row.add_child(another)
	UI.expand(row)
	var box := UI.vbox(4, [row, UI.paragraph(part.limits_text, "TinyMuted", 1.3)])
	UI.expand(box)
	return box


## Sends what was typed once every field holds a number. Which teeth there can be
## is for the core to say.
func _give(key: String, texts: Array) -> void:
	if not _typed.has(key):
		return
	var teeth: Array = []
	for text: String in texts:
		var one := text.strip_edges()
		if one.is_empty():
			return
		# What the wire can carry at all; the rest is the core's to refuse.
		if not one.is_valid_int() or one.to_int() < 0 or one.to_int() > 0xffff:
			_refuse(key, "“%s” is not a number of teeth." % one)
			return
		teeth.append(one.to_int())
	if key == ON_TRAINER:
		_take(key, {"set_trainer_gear": {"chainring": teeth[0], "sprocket": teeth[1]}})
	else:
		_take(key, {"set_chainrings" if key == CHAINRINGS else "set_cassette": {"teeth": teeth}})


## One of the presets: the list says it from now on.
func _choose(key: String, command: Variant) -> void:
	_other.erase(key)
	_typed.erase(key)
	_take(key, command)


func _take(key: String, command: Variant) -> void:
	var result: Dictionary = await core.send(command)
	if result.get("ok", false):
		_typed.erase(key)
		_refused.erase(key)
		if key == CHAINRINGS and core.object("gearing").get(key, {}).get("teeth", []).size() == _rings:
			_rings = 0
		rebuild()
	else:
		var failure: Dictionary = result.get("failure", {})
		_refuse(key, str(failure.get("message", "The core refused the command.")))


func _refuse(key: String, why: String) -> void:
	_refused[key] = why
	rebuild()


func _say_refusal(key: String) -> void:
	if not _refused.has(key):
		return
	var why := UI.paragraph(_refused[key], "Small", 1.35)
	why.add_theme_color_override("font_color", Tokens.c("bad_text"))
	why.set_meta("refusal", key)
	add_child(_line("", [why]))


func _line(name_of: String, controls: Array) -> Control:
	var label := UI.label(name_of)
	label.custom_minimum_size = Vector2(96, HIGH)
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	for control: Control in controls:
		control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.hbox(10, [label] + controls)


func _result(gearing: CoreTypes.GearingState) -> void:
	var gears := gearing.gears
	if gears.is_empty():
		return
	var several: bool = gearing.chainrings.teeth.size() > 1
	var head := UI.label("Gears in synchro, easiest to hardest" if several else "Gears, easiest to hardest")
	var span := UI.label("%s to %s per crank turn" % [gears[0].development_text, gears[-1].development_text],
		"SmallMuted")
	add_child(UI.hbox(10, [UI.expand(head), span]))
	add_child(Bars.new(gears, gearing.chainrings.teeth))
	add_child(UI.paragraph(gearing.gears_text, "SmallMuted", 1.35))


## A bar for each gear, as high as the road a turn of the cranks covers, in the
## colour of its chainring.
class Bars extends Control:
	var gears: Array[CoreTypes.GearLine]
	var rings: Array

	func _init(list: Array[CoreTypes.GearLine], chainrings: Array) -> void:
		gears = list
		rings = chainrings.map(func(t: Variant) -> int: return int(t))
		custom_minimum_size.y = 72
		resized.connect(queue_redraw)

	func colour_of(gear: CoreTypes.GearLine) -> Color:
		var inks: Array[Color] = [Tokens.c("accent")]
		if rings.size() == 2:
			inks = [Tokens.c("good"), Tokens.c("accent")]
		elif rings.size() > 2:
			inks = [Tokens.c("good"), Tokens.c("accent"), Tokens.c("warning")]
		return inks[clampi(rings.find(gear.front), 0, inks.size() - 1)]

	func _draw() -> void:
		var wide := size.x / gears.size()
		var most := 0.0
		for gear in gears:
			most = maxf(most, gear.development_m)
		for i in gears.size():
			var high := size.y * gears[i].development_m / maxf(most, 0.001)
			draw_rect(Rect2(i * wide + 1.0, size.y - high, maxf(wide - 2.0, 1.0), high), colour_of(gears[i]))
