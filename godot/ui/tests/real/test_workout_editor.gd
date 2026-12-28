extends RealCase
## A workout made, changed and saved through the real host: every kind of
## command the editor sends is taken as it is sent.


func _editor() -> Dictionary:
	var editor: Variant = _stage.core.object("workout_editor").get("editor")
	return editor if editor is Dictionary else {}


func _rows() -> Array:
	return _editor().get("rows", []).map(func(row: Dictionary) -> String:
		return "%s %s" % [row.length_text, row.target_text])


func _named(node: String) -> Node:
	return _stage.shell.editor_dialog.find_child(node, true, false) if _stage.shell.editor_dialog \
		else _stage.shell.screen.find_child(node, true, false)


func test_a_workout_is_made_changed_and_saved() -> void:
	var stage := await open_real("editor")
	stage.shell.go("workouts")
	await stage.frames(5)
	(_named("New") as Button).pressed.emit()
	await until(func() -> bool: return stage.shell.editor_dialog != null and not _editor().is_empty(),
		"the editor")
	await stage.frames(3)
	var name_field := _named("Name") as LineEdit
	name_field.text = "By hand"
	name_field.text_changed.emit("By hand")
	(_named("Adds").get_child(4) as Button).pressed.emit()
	await until(func() -> bool: return _rows().size() == 3, "intervals")
	await stage.frames(3)
	# What an offer of the core sends, numbers as the client read them.
	var steppers := _named("Fields")
	(steppers.find_child("Times", true, false) as Stepper).more.pressed.emit()
	await until(func() -> bool: return _rows().front() == "5 × repeat · 35 min in all", "once more")
	var list := _named("Steps") as StepList
	list.row_of(int(_editor().rows[1].id)).pressed.emit()
	await until(func() -> bool: return _editor().chosen.kind == "step", "a step is chosen")
	await stage.frames(3)
	(steppers.find_child("kind", true, false) as Segmented).chosen.emit("1")
	await until(func() -> bool: return _editor().chosen.step.kind == "range", "a range")
	await stage.frames(3)
	var shape := _named("Shape") as ShapeView
	shape.changed.emit({"drag_start": {"block": 0, "edge": "length"}})
	shape.changed.emit({"drag": 0.2})
	shape.changed.emit({"drag_end": {"keep": true}})
	await until(func() -> bool: return not str(_rows()[1]).begins_with("4 min"), "pulled longer")
	await stage.frames(3)
	(list.row_of(int(_editor().rows[1].id)).find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(3)
	(stage.shell.popover.find_child("duplicate", true, false) as Button).pressed.emit()
	await until(func() -> bool: return _rows().size() == 4, "a copy")
	await stage.frames(3)
	(_named("Save") as Button).pressed.emit()
	await until(func() -> bool: return stage.shell.editor_dialog == null, "saved and back")
	await until(func() -> bool: return says("By hand"), "in the library")
