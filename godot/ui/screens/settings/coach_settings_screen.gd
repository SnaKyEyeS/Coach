extends "res://ui/screens/settings/setting_rows.gd"
## The coach's page of the settings: how it stands, then what the core lets the
## rider decide of it. Reads `settings` and `system`.


func watched() -> Array[String]:
	return ["settings", "system"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func compose() -> Control:
	var items: Array = core.object("settings").get("items", [])
	if items.is_empty():
		return page(UI.label("Waiting for the settings…", "Muted"))
	var columns := BoxContainer.new()
	columns.vertical = layout_key() == "narrow"
	columns.add_theme_constant_override("separation", 24)
	# In the first of two columns, as wide as General's cards.
	var mine := _coach(items.filter(func(item: Dictionary) -> bool: return str(item.section) == COACH))
	mine.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	columns.add_child(UI.expand(mine))
	columns.add_child(UI.expand(Control.new()))
	return page(columns)


func _coach(items: Array) -> Control:
	var ready := str(core.object("system").get("coach_state", "unknown")) == "ready"
	var said := Format.text(core.object("system"), "coach_text", Format.text(core.object("system"), "coach_state_text"))
	var broken := shell.chat.broken()
	if broken:
		said = broken
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if ready and not broken else "muted"), not ready)
	var before: Array = [UI.hbox(10, [dot, UI.expand(UI.paragraph(said, "", 1.4))]),
		UI.paragraph("Uses your Claude Code sign-in. No account is stored here.", "SmallMuted", 1.45)]
	var buttons: Array = [UI.button("Check again", "", func() -> void: shell.chat.check()),
		UI.button("Open the coach", "", func() -> void: shell.ask_coach())]
	if broken:
		buttons.push_front(UI.button("Start it again", "Primary", func() -> void: shell.chat.restart()))
	before.append(UI.flow(10, buttons))
	return _card(COACH, items, before)
