extends "res://ui/screens/settings/setting_rows.gd"
## The Strava card of General: the link to the rider's account and, under it,
## the settings the core gives for it. One block that changes in place and keeps
## its height. Reads `strava`, and the settings of the group "strava".

## The group of the core's settings that stand in this card.
const GROUP := "strava"
## The height of the card under its heading, whatever it says: that of the
## tallest of its states, the one without a link.
const BODY := 236.0
## The height of the first line, which holds two lines of text.
const LINE := 36.0
const MAIN_WIDE := 120.0

## The two codes. The secret's field is kept from one rebuild to the next, as the
## intervals.icu key's is; once sent, the field is thrown away for a new one, and
## with it what it could bring back by undo. The secret is in no other place here.
var _client_id := ""
var _secret := _secret_field()
## Why the last command of the card was refused, in the core's words.
var _refused := ""


static func _secret_field() -> LineEdit:
	var field := LineEdit.new()
	field.secret = true
	field.custom_minimum_size.y = Tokens.TARGET
	field.set_meta("focus_key", "strava client secret")
	return field


func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE and is_instance_valid(_secret) and not _secret.get_parent():
		_secret.free()


func refresh() -> void:
	# Taken out before the page it is on is thrown away.
	if _secret.get_parent():
		_secret.get_parent().remove_child(_secret)
	super()


func _on_changed(area: String) -> void:
	# What was refused belonged to how things stood.
	if area == "strava":
		_refused = ""
	super(area)


## Null where the core has not said how the account stands.
func _strava(items: Array) -> Control:
	var account := core.object("strava")
	if account.is_empty():
		return null
	var link := str(account.link)
	var offers: Array = account.offers
	var unlink: Array = offers.filter(func(offer: Dictionary) -> bool: return offer.action == "unlink")
	var main: Array = offers.filter(func(offer: Dictionary) -> bool: return offer.action != "unlink")
	var rows: Array = items.map(func(item: Dictionary) -> Control: return _setting(item, 150.0))
	var parts: Array = [_strava_line(account, unlink)]
	if link in ["not_linked", "signing_in"]:
		parts.append(_codes(link == "signing_in"))
		parts.append(_strava_buttons(account, main))
		parts.append_array(rows)
	else:
		parts.append_array(rows)
		var note := Format.text(account, "visibility_note")
		if note:
			parts.append(UI.paragraph(note, "SmallMuted", 1.35))
		if not main.is_empty():
			# At the foot, where the buttons of the other states are.
			parts.append(UI.expand_down(Control.new()))
			parts.append(_strava_buttons(account, main))
	var body := UI.vbox(14, parts)
	body.name = "StravaBody"
	body.custom_minimum_size.y = BODY
	return UI.card("Strava", [body], 14)


## The first line: how the link stands, or in one sentence what is wrong.
func _strava_line(account: Dictionary, unlink: Array) -> Control:
	var link := str(account.link)
	var trouble := _refused if _refused else Format.text(account, "problem_text")
	var said := trouble
	var mark: Control = null
	if not trouble:
		match link:
			"not_linked":
				said = Format.text(account, "intro")
			"signing_in":
				mark = WorkingDots.new()
				said = str(account.link_text)
			"linked":
				mark = DeviceStatus.Dot.new(Tokens.c("good"), false)
				said = str(account.link_text)
			_:
				said = str(account.link_text)
	var words := UI.paragraph(said, "", 1.3)
	words.name = "StravaSays"
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	if trouble:
		words.add_theme_color_override("font_color", Tokens.c("warning"))
	var parts: Array = [mark, words] if mark else [words]
	for offer: Dictionary in unlink:
		var button := UI.button(str(offer.label), "Quiet", _confirm.bind(offer), 32)
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		button.set_meta("focus_key", "strava unlink")
		parts.append(button)
	if mark:
		mark.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.hbox(10, parts)
	row.custom_minimum_size.y = LINE
	return row


func _codes(is_waiting: bool) -> Control:
	var id := TextField.new("Client ID", _client_id, "strava client id")
	id.edit.text_changed.connect(func(text: String) -> void: _client_id = text)
	id.edit.editable = not is_waiting
	id.edit.placeholder_text = ""
	_secret.editable = not is_waiting
	_secret.placeholder_text = "" if is_waiting else "paste it here"
	if _secret.get_parent():
		_secret.get_parent().remove_child(_secret)
	var secret := UI.vbox(6, [UI.label("Client secret", "SmallMuted"), _secret])
	return UI.hbox(12, [UI.expand(id, 1.0), UI.expand(secret, 2.0)])


func _strava_buttons(account: Dictionary, offers: Array) -> Control:
	var row := UI.hbox(10)
	for offer: Dictionary in offers:
		var primary := str(offer.action) in ["link", "sign_in"]
		var button := UI.button(str(offer.label), "Primary" if primary else "", _take.bind(offer))
		button.custom_minimum_size.x = MAIN_WIDE
		button.disabled = offer.refused_text != null
		button.set_meta("focus_key", "strava main")
		row.add_child(button)
	row.add_child(UI.spacer())
	var page := Format.text(account, "sign_in_url")
	if page:
		var again := UI.button(Format.text(account, "open_again"), "Link",
			func() -> void: shell.open_outside.call(page), 32)
		again.set_meta("focus_key", "strava again")
		row.add_child(again)
	# The core words how to set it up only while there is something to set up.
	var title := Format.text(account, "help_title")
	if title:
		var help := UI.button(title, "Link", _show_help.bind(account), 32)
		help.set_meta("focus_key", "strava help")
		row.add_child(help)
	for button: Control in row.get_children():
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return row


func _take(offer: Dictionary) -> void:
	if offer.command == null:
		_link()
	else:
		_send_strava(offer.command)


## Sends the two codes as typed, the core saying what is wrong with them, and
## lets go of the secret.
func _link() -> void:
	var id := _client_id.strip_edges()
	var secret := _secret.text.strip_edges()
	var sent := _secret
	_secret = _secret_field()
	sent.clear()
	if sent.get_parent():
		sent.get_parent().remove_child(sent)
	sent.queue_free()
	_send_strava({"link_strava": {"client_id": id, "client_secret": secret}})


func _send_strava(command: Variant) -> void:
	_say_refused("")
	_carry(core, command, _say_refused)


func _say_refused(why: String) -> void:
	_refused = why
	queue_refresh()


## Static, so that an answer after the page has gone is let fall.
static func _carry(proxy: CoreProxy, command: Variant, refused: Callable) -> void:
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false) and refused.is_valid():
		var failure: Dictionary = result.get("failure", {})
		refused.call(str(failure.get("message", CoreProxy.REFUSED)))


## The core's question before the link is undone.
func _confirm(offer: Dictionary) -> void:
	if offer.confirm_text == null:
		_take(offer)
		return
	var yes := UI.button(str(offer.label), "", func() -> void:
		shell.close_popover()
		_take(offer))
	var no := UI.button("Cancel", "Primary", func() -> void: shell.close_popover())
	no.ready.connect(no.grab_focus)
	shell.open_popover(Popover.new(UI.vbox(18, [UI.paragraph(str(offer.confirm_text), "Lead", 1.4),
		UI.flow(10, [no, yes])]), 420.0))


## How to set it up: the core's steps and note, and the page where the codes are
## found.
func _show_help(account: Dictionary) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	var steps := UI.vbox(10)
	var said: Array = account.help_steps
	for i in said.size():
		var number := UI.label(str(i + 1), "Muted")
		number.custom_minimum_size.x = 14
		steps.add_child(UI.hbox(10, [number, UI.expand(UI.paragraph(str(said[i]), "", 1.35))]))
	var page := str(account.application_url)
	var open := UI.button(str(account.application_text), "Primary", func() -> void: shell.open_outside.call(page),
		Tokens.TARGET_LARGE)
	open.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	shell.open_popover(Popover.new(UI.vbox(16, [
		UI.hbox(12, [UI.expand(UI.label(str(account.help_title), "Title")), close]), steps,
		UI.paragraph(str(account.help_note), "SmallMuted", 1.35), open]), 660.0))
