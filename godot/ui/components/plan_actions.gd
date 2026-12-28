class_name PlanActions
extends Node
## What can be done with a plan: the menu behind its "…", made of the core's
## offers, and what some of them ask first (a name, a yes, the dialog of
## following, a file to write). A screen that has plans adds one, as an internal
## child so that it outlasts the screen's being made anew.

const MENU_WIDTH := 200.0
const DIALOG_WIDTH := 500.0

var core: CoreProxy
var shell: Shell
var _export := ""
var _save: FileDialog


func _init(with_core: CoreProxy, in_shell: Shell) -> void:
	core = with_core
	shell = in_shell


## Hangs the menu of `plan` (its `id`, `name`, `file_name` and `offers`, as the
## core has them) under `button`.
func menu(button: Control, plan: Dictionary) -> void:
	var entries := UI.vbox(2)
	for one: Dictionary in plan.offers:
		var offer := CoreTypes.Offer.new(one)
		var takes_away := offer.action == CoreTypes.Action.DELETE
		if takes_away:
			entries.add_child(UI.rule())
		var entry := UI.button(offer.label, "EntryWarning" if takes_away else "Entry",
			press.bind(offer, plan), Tokens.BAR_BUTTON)
		entry.alignment = HORIZONTAL_ALIGNMENT_LEFT
		entry.disabled = offer.refused_text != null or not shell.is_ready_for_commands()
		entry.tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
		entry.set_meta("focus_key", "menu " + offer.action)
		entries.add_child(entry)
	shell.open_menu(entries, button.get_global_rect().end, MENU_WIDTH)


## Does what an offer of `plan` says, asking first where it has to.
func press(offer: CoreTypes.Offer, plan: Dictionary) -> void:
	match offer.action:
		CoreTypes.Action.OPEN:
			shell.go("plan", {"open": offer.command})
		CoreTypes.Action.FOLLOW:
			follow(offer.command)
		CoreTypes.Action.EDIT:
			shell.go("plan_grid", {"open": str(plan.id)})
		CoreTypes.Action.RENAME:
			_ask_name(plan)
		CoreTypes.Action.EXPORT:
			shell.close_popover()
			_export_plan(offer.command, str(plan.file_name))
		_:
			if offer.confirm_text != null:
				_confirm(offer)
			else:
				shell.close_popover()
				shell.carry_out(offer.command)


## The dialog of following; `ask` is the offer's command that asks the core for it.
func follow(ask: Variant) -> void:
	var dialog := FollowDialog.new(core, ask)
	dialog.done.connect(shell.close_popover)
	shell.open_popover(Popover.new(dialog, DIALOG_WIDTH))


func _confirm(offer: CoreTypes.Offer) -> void:
	var cancel := UI.button("Cancel", "", shell.close_popover, Tokens.TARGET_LARGE)
	cancel.set_meta("focus_key", "no")
	var yes := UI.button(offer.label, "Primary", func() -> void:
		shell.close_popover()
		shell.carry_out(offer.command), Tokens.TARGET_LARGE)
	yes.set_meta("focus_key", "yes")
	# "No" is chosen already.
	cancel.ready.connect(func() -> void: cancel.grab_focus())
	_dialog([UI.paragraph(str(offer.confirm_text), "Lead", 1.4)], [cancel, yes])


func _ask_name(plan: Dictionary) -> void:
	var field := LineEdit.new()
	field.text = str(plan.name)
	field.custom_minimum_size.y = Tokens.TARGET
	field.set_meta("focus_key", "plan name")
	var rename := func() -> void:
		var name_ := field.text.strip_edges()
		if name_.is_empty():
			return
		shell.close_popover()
		core.act("rename_plan", {"id": str(plan.id), "name": name_})
	field.text_submitted.connect(func(_text: String) -> void: rename.call())
	field.ready.connect(func() -> void:
		field.grab_focus()
		field.edit()
		field.select_all())
	var cancel := UI.button("Cancel", "", shell.close_popover, Tokens.TARGET_LARGE)
	var yes := UI.button("Rename", "Primary", rename, Tokens.TARGET_LARGE)
	yes.set_meta("focus_key", "yes")
	_dialog([UI.label("Rename the plan", "Title"), field], [cancel, yes])


func _dialog(content: Array, buttons: Array) -> void:
	var box := UI.vbox(14, content)
	box.add_child(UI.hbox(8, [UI.spacer()] + buttons))
	shell.open_popover(Popover.new(box, DIALOG_WIDTH))


## The export comes back as the file's text: where it goes is the rider's choice.
func _export_plan(command: Variant, file_name: String) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", "The plan could not be exported.")))
		return
	var answer: Variant = result.get("answer")
	if not is_inside_tree() or not answer is Dictionary:
		return
	_export = str((answer as Dictionary).get("text", ""))
	if _save == null:
		_save = UI.file_dialog("Export the plan", PackedStringArray(["*.json ; Coach plans"]), write_export)
		_save.file_mode = FileDialog.FILE_MODE_SAVE_FILE
		add_child(_save)
	_save.current_file = file_name
	_save.popup_centered(Vector2i(800, 560))


func write_export(path: String) -> void:
	var file := FileAccess.open(path, FileAccess.WRITE)
	if not file:
		core.failed.emit("The file could not be written: %s" % error_string(FileAccess.get_open_error()))
		return
	file.store_string(_export)
