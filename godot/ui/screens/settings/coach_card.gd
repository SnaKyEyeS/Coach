extends VBoxContainer
## The chosen provider, as its card says it: where it stands, the one thing to do
## about it, its model and effort, and what is said of the account and of the
## data. Every word and every command is the card's.
##
## It is made once and drawn in place as the card is told again: a control is
## replaced only when it becomes another kind of thing, as the button of another
## deed, so that a press in flight on one that stays is not lost.
##
## A status with something to do has a line for it, one without has none. A look,
## which passes, takes the shape of what was there before it.

## The least height of the line that says where it stands: two lines of text.
const SAID := 40
## The height of the model's and the effort's rows together, and of the steps of
## a sign-in that stand in their place.
const CHOICES := 2 * Tokens.TARGET_LARGE + 14
const LIST := 260

var shell: Shell
var chat: CoachChat
## Whether it has the line under where it stands.
var has_row := false
## What it was last drawn from.
var _drawn := ""
## The keyboard's place on a button that is gone for a moment, as during a look.
var _waiting: KeptFocus.Held


func _init(in_shell: Shell) -> void:
	shell = in_shell
	chat = shell.chat
	name = "CoachCard"
	add_theme_constant_override("separation", 14)


## Draws the card as it is now; nothing is made or freed where nothing changed.
func show_card(card: Dictionary, words: Dictionary) -> void:
	var now := var_to_str([card, words, chat.is_pressed, chat.signing_in])
	if now == _drawn:
		return
	_drawn = now
	var held := KeptFocus.hold(self)
	var status := str(card.status)
	var is_looking: bool = status == "checking" and card.offers.is_empty()
	has_row = status != "ready" and (not is_looking or has_row)
	# An agent that opens the browser itself tells no address: nothing to show then.
	var signs_in := status == "signing_in" and str(chat.signing_in.get("url", "")) != ""
	var has_choices: bool = not (card.get("models", []) as Array).is_empty() \
		or not (card.get("efforts", []) as Array).is_empty()
	Slots.fill(self, [
		["said " + ("ready" if status == "ready" else "other"), _make_said.bind(status == "ready"),
			_tell_said.bind(card, is_looking and not has_row)],
		["action", _make_action, _tell_action.bind(card)] if has_row else null,
		["sign in", _make_sign_in, _tell_sign_in] if signs_in else null,
		["choices", _make_choices, _tell_choices.bind(card, words)] if has_choices and not signs_in else null,
		["quiet", _make_quiet, _tell_quiet.bind(card)]])
	_keep_keyboard(held)


## The keyboard stays where it was, or comes back to the button that was gone.
func _keep_keyboard(held: KeptFocus.Held) -> void:
	if get_viewport().gui_get_focus_owner() != null:
		_waiting = null
		return
	if held == null:
		held = _waiting
	# The button of a deed that is done goes: the keyboard goes on to what the
	# card offers next.
	if held == null or KeptFocus.give_back(self, held) or held.key == "coach sign_out" \
			and KeptFocus.give_back(self, KeptFocus.on("coach action", held.is_ring_shown)):
		_waiting = null
	elif held.is_ring_shown and held.key in ["coach action", "coach sign_out"]:
		_waiting = held


# --- Where it stands. ---------------------------------------------------------

func _make_said(is_ready: bool) -> Control:
	var line := UI.hbox(10)
	line.name = "Said"
	# As high with a button at its end as without.
	line.custom_minimum_size.y = maxf(SAID, Tokens.TARGET)
	line.add_child(DeviceStatus.Dot.new(Tokens.c("good" if is_ready else "muted"), not is_ready))
	line.get_child(0).set_meta(Slots.SLOT, "dot")
	return line


## The dot and the sentence; of a ready one its version after it, and another look.
func _tell_said(line: Control, card: Dictionary, shows_dots: bool) -> void:
	var wanted: Array = [["dot", Callable(), func(_node: Control) -> void: pass]]
	var said := str(card.status_text)
	if str(card.status) != "ready":
		wanted.append(["said", func() -> Control: return UI.expand(UI.paragraph("", "", 1.4)), _write.bind(said)])
		if shows_dots:
			wanted.append(["dots", _dots, func(_node: Control) -> void: pass])
	else:
		var version := Format.text(card, "detail_text")
		wanted.append(["ready", func() -> Control:
			var label := UI.label("")
			label.add_theme_font_override("font", Fonts.face("semibold"))
			return label, _write.bind(said)])
		wanted.append(["version", func() -> Control: return UI.expand(UI.label("", "Muted")),
			_write.bind("· " + version if version else "")])
		# Each by its deed: a look is a sign at the line's end, anything else a
		# quiet button of its words before it.
		var looks: Array = []
		for offer: Dictionary in card.offers:
			if str(offer.action) == "try_again":
				looks.append(["again", _make_again, _tell_again.bind(offer)])
			else:
				wanted.append(["deed " + str(offer.action), _make_deed.bind(str(offer.action)),
					_tell_deed.bind(offer)])
		wanted.append_array(looks)
	Slots.fill(line, wanted)


func _make_again() -> Control:
	var again := SignButton.new(Tokens.TARGET, SignButton.Sign.AGAIN)
	again.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_wire(again)
	return again


func _tell_again(again: Button, offer: Dictionary) -> void:
	again.tooltip_text = str(offer.label)
	again.accessibility_name = str(offer.label)
	_arm(again, offer)


func _make_deed(action: String) -> Control:
	var button := UI.button("", "Quiet")
	button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_wire(button)
	# Its own place: the keyboard of "Look again" never comes to it.
	button.set_meta("focus_key", "coach " + action)
	return button


func _tell_deed(button: Button, offer: Dictionary) -> void:
	button.text = str(offer.label)
	_arm(button, offer)


# --- The one thing to do. -----------------------------------------------------

## It is as high whatever it holds, so that a download keeps one line from its
## start to its end.
func _make_action() -> Control:
	var row := UI.hbox(12)
	row.name = "Action"
	row.custom_minimum_size.y = Tokens.TARGET
	return row


func _tell_action(row: Control, card: Dictionary) -> void:
	var status := str(card.status)
	var offer: Variant = card.offers[0] if not card.offers.is_empty() else null
	var at_end := offer != null and str(offer.action) == "call_off"
	var button: Variant = null
	if offer != null:
		button = ["button " + str(offer.action), _make_button, _tell_button.bind(offer)]
	var page := ""
	if status == "signing_in" and str(chat.signing_in.get("url", "")).begins_with("https://"):
		page = str(chat.signing_in.url)
	var link := Format.text(card, "link")
	var wanted: Array = [null if at_end else button]
	if offer != null and offer.refused_text != null:
		wanted.append(["refused", func() -> Control: return UI.expand(UI.paragraph("", "SmallMuted", 1.4)),
			_write.bind(str(offer.refused_text))])
	if status == "downloading":
		wanted.append(["bar", _make_bar, _tell_bar.bind(card.get("progress"))])
	elif status in ["checking", "signing_in"]:
		wanted.append(["dots", _dots, func(_node: Control) -> void: pass])
	if page:
		wanted.append(["page " + page, func() -> Control:
			var open := SignInSteps.link(chat, shell)
			open.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			return open, func(_node: Control) -> void: pass])
	if link:
		wanted.append(["link", _make_link, _tell_link.bind(link, str(card.link_text))])
	if at_end:
		if status != "downloading":
			wanted.append(["room", func() -> Control: return UI.expand(Control.new()),
				func(_node: Control) -> void: pass])
		wanted.append(button)
	Slots.fill(row, wanted)


func _make_button() -> Control:
	var button := UI.button("", "")
	button.custom_minimum_size.x = 96
	_wire(button)
	return button


func _tell_button(button: Button, offer: Dictionary) -> void:
	button.text = str(offer.label)
	button.theme_type_variation = "Primary" if offer.is_advised else ""
	_arm(button, offer)


## One name whatever it offers: the keyboard stays on it as the status changes,
## except that a click's unseen place does not go on to another deed.
func _wire(button: Button) -> void:
	button.set_meta("focus_key", "coach action")
	button.pressed.connect(func() -> void:
		button.disabled = true
		# Drawn again from the card even if the card says the same.
		_drawn = ""
		chat.press(button.get_meta("command")))


func _arm(button: Button, offer: Dictionary) -> void:
	button.set_meta("command", offer.command)
	button.set_meta("deed", str(offer.action))
	button.disabled = chat.is_pressed or offer.refused_text != null


func _make_link() -> Control:
	var open := UI.button("", "Link")
	open.set_meta("focus_key", "coach link")
	open.pressed.connect(func() -> void: shell.open_outside.call(str(open.get_meta("url"))))
	return open


func _tell_link(open: Button, url: String, words: String) -> void:
	open.text = words
	open.set_meta("url", url)


## A slim bar of how much of the download is here.
func _make_bar() -> Control:
	var bar := ProgressBar.new()
	bar.name = "Download"
	bar.show_percentage = false
	bar.max_value = 1.0
	bar.step = 0.0
	bar.custom_minimum_size = Vector2(120, 4)
	bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	bar.add_theme_stylebox_override("background", ThemeBuilder.box(Tokens.c("line"), Color.TRANSPARENT, 2))
	bar.add_theme_stylebox_override("fill", ThemeBuilder.box(Tokens.c("accent"), Color.TRANSPARENT, 2))
	return UI.expand(bar)


func _tell_bar(bar: ProgressBar, progress: Variant) -> void:
	bar.value = 0.0 if progress == null else float(progress)


func _dots() -> Control:
	var dots := WorkingDots.new()
	dots.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return dots


func _write(label: Label, text: String) -> void:
	label.text = text


# --- The model and the effort. ------------------------------------------------

func _make_choices() -> Control:
	var rows := UI.vbox(14)
	rows.name = "Choices"
	rows.custom_minimum_size.y = CHOICES
	return rows


func _tell_choices(rows: Control, card: Dictionary, words: Dictionary) -> void:
	var wanted: Array = []
	for choice: Array in [["models", "model", "coach.model"], ["efforts", "effort", "coach.effort"]]:
		var offers: Array = card.get(choice[0], [])
		if offers.is_empty():
			continue
		var named := str(words.get(choice[1], ""))
		wanted.append([choice[2], _make_choice.bind(choice[2]), _tell_choice.bind(named, offers)])
		var why := ""
		for offer: Dictionary in offers:
			if offer.refused_text != null:
				why = str(offer.refused_text)
		if why and offers.all(func(one: Dictionary) -> bool: return one.refused_text != null):
			wanted.append(["why " + str(choice[2]), func() -> Control: return UI.paragraph("", "SmallMuted", 1.4),
				_write.bind(why)])
	Slots.fill(rows, wanted)


## A name and a list of the card's offers.
func _make_choice(key: String) -> Control:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.custom_minimum_size = Vector2(LIST, Tokens.TARGET)
	list.set_meta("focus_key", key)
	UI.cut_list(list)
	UI.core_list(list, func(index: int) -> void: shell.carry_out(list.get_meta("offers")[index].command))
	return UI.hbox(10, [UI.expand(UI.label("")), list])


## The list is off, with why under it, when none can be taken.
func _tell_choice(row: Control, named: String, offers: Array) -> void:
	(row.get_child(0) as Label).text = named
	var list := row.get_child(1) as OptionButton
	list.accessibility_name = named
	list.set_meta("offers", offers)
	if list.item_count != offers.size():
		list.clear()
		for i in offers.size():
			list.add_item("")
	var chosen := -1
	for i in offers.size():
		if list.get_item_text(i) != str(offers[i].label):
			list.set_item_text(i, str(offers[i].label))
		list.set_item_disabled(i, offers[i].refused_text != null)
		if offers[i].is_chosen:
			chosen = i
	list.disabled = offers.all(func(one: Dictionary) -> bool: return one.refused_text != null)
	UI.choose_item(list, chosen)


# --- A sign-in's steps, and what is said of the account. -----------------------

## The address of the sign-in page and the field for its code, where the model
## and the effort stand, and as high.
func _make_sign_in() -> Control:
	var rows := UI.vbox(14)
	rows.name = "SignIn"
	rows.custom_minimum_size.y = CHOICES
	var address := SignInSteps.address(chat)
	address.custom_minimum_size.y = Tokens.TARGET
	var code := UI.expand(SignInSteps.code(chat, SignInSteps.HINT)) as LineEdit
	code.custom_minimum_size.y = Tokens.TARGET
	rows.add_child(address)
	rows.add_child(UI.hbox(8, [code, SignInSteps.send(chat)]))
	return rows


func _tell_sign_in(rows: Control) -> void:
	var address := rows.get_child(0) as LineEdit
	var url := str(chat.signing_in.get("url", ""))
	if address.text != url:
		address.text = url
	SignInSteps.tell_send(rows.get_child(1).get_child(1) as Button, chat)


func _make_quiet() -> Control:
	var quiet := UI.vbox(2)
	quiet.name = "Quiet"
	return quiet


func _tell_quiet(quiet: Control, card: Dictionary) -> void:
	var wanted: Array = []
	for key: String in ["sign_in_note", "note"]:
		var said := str(card.get(key, ""))
		if said:
			wanted.append([key, func() -> Control:
				var line := UI.paragraph("", "SmallMuted", 1.45)
				line.name = key
				return line, _write.bind(said)])
	Slots.fill(quiet, wanted)
