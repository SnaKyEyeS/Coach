extends Node
## Runs every `test_*.gd` beside this file. Any script error the engine reports
## fails the run at once, and a test that does not end is cut off, so that a
## mistake cannot hang it. Exit code 0 only if everything passed.
## `-- --only=NAME` runs the files whose name contains NAME.

const LIMIT := 30.0


class Trap extends Logger:
	var errors: Array[String] = []

	func _log_error(function: String, file: String, line: int, code: String, rationale: String,
			_editor_notify: bool, error_type: int, _backtraces: Array) -> void:
		if error_type == ERROR_TYPE_WARNING:
			return
		errors.append("%s (%s:%d in %s)" % [rationale if rationale else code, file, line, function])

	func _log_message(_message: String, _error: bool) -> void:
		pass


var _trap := Trap.new()
var _clock := 0.0
var _running := ""


func _ready() -> void:
	OS.add_logger(_trap)
	var only := ""
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--only="):
			only = argument.trim_prefix("--only=")
	var passed := 0
	var failed := 0
	var checks := 0
	var files := Array(DirAccess.get_files_at("res://ui/tests"))
	files.sort()
	for file in files:
		if not (file.begins_with("test_") and file.ends_with(".gd") and file != "test_case.gd" and (only.is_empty() or only in file)):
			continue
		var script: GDScript = load("res://ui/tests/" + file)
		if script == null or not script.can_instantiate():
			print("FAIL  %s does not compile" % file)
			failed += 1
			continue
		for method in script.get_script_method_list():
			if not method.name.begins_with("test_"):
				continue
			var test: TestCase = script.new()
			add_child(test)
			_running = "%s %s" % [file.trim_suffix(".gd"), method.name]
			_clock = 0.0
			await test.call(method.name)
			test.close()
			checks += test.checks
			if test.checks == 0:
				test.failures.append("checked nothing (did it stop early?)")
			for error in _trap.errors:
				test.failures.append("script error: " + error)
			_trap.errors.clear()
			if test.failures.is_empty():
				passed += 1
				print("ok    ", _running)
			else:
				failed += 1
				print("FAIL  ", _running)
				for failure in test.failures:
					print("        ", failure)
			test.queue_free()
			await get_tree().process_frame
	_running = ""
	print("%d passed, %d failed, %d checks" % [passed, failed, checks])
	get_tree().quit(1 if failed or passed == 0 else 0)


func _process(delta: float) -> void:
	if _running:
		_clock += delta
		if _clock > LIMIT:
			print("FAIL  %s did not end within %d s" % [_running, int(LIMIT)])
			for error in _trap.errors:
				print("        script error: ", error)
			get_tree().quit(2)
