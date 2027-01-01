extends VBoxContainer
## The chosen provider, as its card says it: where it stands, the one thing to do
## about it, its model and effort, and what is said of the account and of the
## data. Every word and every command is the card's.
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


## `had_row`: whether the card shown before this one had that line.
func _init(in_shell: Shell, card: Dictionary, words: Dictionary, had_row := false) -> void:
	shell = in_shell
	chat = shell.chat
	name = "CoachCard"
	add_theme_constant_override("separation", 14)
	var status := str(card.status)
	var is_looking: bool = status == "checking" and card.offers.is_empty()
	has_row = status != "ready" and (not is_looking or had_row)
	var said := _said(card)
	add_child(said)
	if has_row:
		add_child(_action(card))
	elif is_looking:
		said.add_child(_dots())
	# An agent that opens the browser itself tells no address: nothing to show then.
	var signs_in := status == "signing_in" and str(chat.signing_in.get("url", "")) != ""
	var choices := _sign_in() if signs_in else _choices(card, words)
	if choices:
		add_child(choices)
	var quiet := UI.vbox(2)
	quiet.name = "Quiet"
	for key: String in ["sign_in_note", "note"]:
		if str(card.get(key, "")):
			var line := UI.paragraph(str(card[key]), "SmallMuted", 1.45)
			line.name = key
			quiet.add_child(line)
	add_child(quiet)


## The dot and the sentence; of a ready one its version after it, and another look.
func _said(card: Dictionary) -> Control:
	var is_ready := str(card.status) == "ready"
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if is_ready else "muted"), not is_ready)
	var line := UI.hbox(10, [dot])
	line.name = "Said"
	# As high with a button at its end as without.
	line.custom_minimum_size.y = maxf(SAID, Tokens.TARGET)
	if not is_ready:
		line.add_child(UI.expand(UI.paragraph(str(card.status_text), "", 1.4)))
		return line
	var said := UI.label(str(card.status_text))
	said.add_theme_font_override("font", Fonts.face("semibold"))
	line.add_child(said)
	var version := Format.text(card, "detail_text")
	line.add_child(UI.expand(UI.label("· " + version if version else "", "Muted")))
	for offer: Dictionary in card.offers:
		var again := SignButton.new(Tokens.TARGET, SignButton.Sign.AGAIN)
		again.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		again.tooltip_text = str(offer.label)
		again.accessibility_name = str(offer.label)
		line.add_child(_wired(again, offer))
	return line


func _dots() -> Control:
	var dots := WorkingDots.new()
	dots.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return dots


## The one thing the card offers, with what goes with it. It is as high whatever
## it holds, so that a download keeps one line from its start to its end.
func _action(card: Dictionary) -> Control:
	var row := UI.hbox(12)
	row.name = "Action"
	row.custom_minimum_size.y = Tokens.TARGET
	var status := str(card.status)
	var offer: Variant = card.offers[0] if not card.offers.is_empty() else null
	var button: Button = null
	if offer != null:
		button = UI.button(str(offer.label), "Primary" if offer.is_advised else "")
		button.custom_minimum_size.x = 96
		_wired(button, offer)
	var at_end := offer != null and str(offer.action) == "call_off"
	if button and not at_end:
		row.add_child(button)
	if offer != null and offer.refused_text != null:
		row.add_child(UI.expand(UI.paragraph(str(offer.refused_text), "SmallMuted", 1.4)))
	if status == "downloading":
		row.add_child(_bar(card.get("progress")))
	elif status in ["checking", "signing_in"]:
		row.add_child(_dots())
	if status == "signing_in" and not chat.signing_in.is_empty():
		var page := SignInSteps.link(chat, shell)
		if page:
			page.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			row.add_child(page)
	var link := Format.text(card, "link")
	if link:
		var open := UI.button(str(card.link_text), "Link", func() -> void: shell.open_outside.call(link))
		open.set_meta("focus_key", "coach link")
		row.add_child(open)
	if button and at_end:
		if status != "downloading":
			row.add_child(UI.expand(Control.new()))
		row.add_child(button)
	return row


func _wired(button: Button, offer: Dictionary) -> Button:
	# One name whatever it offers: the keyboard stays on it as the status changes.
	button.set_meta("focus_key", "coach action")
	button.disabled = chat.is_pressed or offer.refused_text != null
	var command: Variant = offer.command
	button.pressed.connect(func() -> void:
		button.disabled = true
		chat.press(command))
	return button


## A slim bar of how much of the download is here.
func _bar(progress: Variant) -> Control:
	var bar := ProgressBar.new()
	bar.name = "Download"
	bar.show_percentage = false
	bar.max_value = 1.0
	bar.step = 0.0
	bar.value = 0.0 if progress == null else float(progress)
	bar.custom_minimum_size = Vector2(120, 4)
	bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	bar.add_theme_stylebox_override("background", ThemeBuilder.box(Tokens.c("line"), Color.TRANSPARENT, 2))
	bar.add_theme_stylebox_override("fill", ThemeBuilder.box(Tokens.c("accent"), Color.TRANSPARENT, 2))
	return UI.expand(bar)


func _choices(card: Dictionary, words: Dictionary) -> Control:
	var rows := UI.vbox(14)
	rows.name = "Choices"
	for choice: Array in [["models", "model", "coach.model"], ["efforts", "effort", "coach.effort"]]:
		var offers: Array = card.get(choice[0], [])
		if not offers.is_empty():
			_add_choice(rows, str(words.get(choice[1], "")), offers, choice[2])
	if rows.get_child_count() == 0:
		rows.free()
		return null
	rows.custom_minimum_size.y = CHOICES
	return rows


## A list of the card's offers; off, with why, when none can be taken.
func _add_choice(rows: Control, named: String, offers: Array, key: String) -> void:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(LIST, Tokens.TARGET)
	list.set_meta("focus_key", key)
	list.accessibility_name = named
	var chosen := -1
	var why := ""
	var open := 0
	for i in offers.size():
		list.add_item(str(offers[i].label))
		var refused: Variant = offers[i].refused_text
		list.set_item_disabled(i, refused != null)
		if refused == null:
			open += 1
		else:
			why = str(refused)
		if offers[i].is_chosen:
			chosen = i
	list.select(chosen)
	list.disabled = open == 0
	list.item_selected.connect(func(index: int) -> void: shell.carry_out(offers[index].command))
	rows.add_child(UI.hbox(10, [UI.expand(UI.label(named)), list]))
	if open == 0 and why:
		rows.add_child(UI.paragraph(why, "SmallMuted", 1.4))


## The address of the sign-in page and the field for its code, where the model
## and the effort stand, and as high.
func _sign_in() -> Control:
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
