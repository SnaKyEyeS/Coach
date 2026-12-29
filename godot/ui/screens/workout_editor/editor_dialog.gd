extends Popover
## The workout editor as a dialog over the page it was opened from: a box of a
## fixed size in the middle, or all the room there is in a small window. It is
## not the shell's `popover`, so that a question or a menu goes on top of it.
## Every way out is the editor's own (`cancel`), which asks first.

const Editor := preload("res://ui/screens/workout_editor/workout_editor_screen.gd")

## The box, in design pixels, and the least left of the page around it.
const BOX := Vector2(1200, 640)
const AROUND := 16.0

var editor: Editor
var _shell: Shell
## What lies above the box's room: a notice or a banner, which it leaves in sight.
var _top := 0.0


func _init(shell: Shell) -> void:
	_shell = shell
	editor = Editor.new()
	editor.setup(shell.core, shell)
	super(editor, BOX.x)
	name = "EditorDialog"
	close_requested.connect(editor.cancel)


## The room it has: from `top` down, and `bottom` of the window's left below.
func fit(top: float, bottom: float) -> void:
	_top = top
	offset_bottom = -bottom
	_place()


func _place() -> void:
	if size.x <= 0:
		return
	var room := Rect2(0.0, _top, size.x, size.y - _top)
	var box := room
	if room.size.x >= BOX.x + 2.0 * AROUND and room.size.y >= BOX.y + 2.0 * AROUND:
		box = Rect2((room.position + (room.size - BOX) / 2.0).round(), BOX)
	var padding := _panel.get_theme_stylebox("panel").get_minimum_size().y
	editor.custom_minimum_size.y = box.size.y - padding - 2 * RING
	_panel.position = box.position
	_panel.size = box.size


## A question or a menu on top has the keyboard and its keys to itself.
func _is_covered() -> bool:
	return _shell.popover != null or _shell.closing_box != null


func _on_focus(control: Control) -> void:
	if not _is_covered():
		super(control)


func _bring_back() -> void:
	if not _is_covered():
		super()


func _input(event: InputEvent) -> void:
	if not _is_covered():
		super(event)
