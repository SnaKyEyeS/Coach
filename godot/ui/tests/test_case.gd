class_name TestCase
extends Node
## One file of tests: every method named `test_…` is run, each on a fresh stage
## if it asks for one with `open`.

var failures: Array[String] = []
var checks := 0
var _stage: Stage


func check(ok: bool, what: String) -> void:
	checks += 1
	if not ok:
		failures.append(what)


func equal(got: Variant, wanted: Variant, what: String) -> void:
	check(typeof(got) == typeof(wanted) and got == wanted, "%s: got %s, wanted %s" % [what, got, wanted])


func open(window := Vector2i(1440, 900), scenario := "mockup", status := "ready", theme := "dark") -> Stage:
	close()
	_stage = Stage.new(window, scenario, status, theme)
	add_child(_stage)
	await _stage.frames(4)
	return _stage


func close() -> void:
	if _stage:
		remove_child(_stage)
		_stage.queue_free()
		_stage = null
