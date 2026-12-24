extends Node
## Loads every script of the interface, so that each parse error is printed.


func _ready() -> void:
	var failed := 0
	var queue := ["res://ui"]
	while not queue.is_empty():
		var dir: String = queue.pop_back()
		for sub in DirAccess.get_directories_at(dir):
			queue.append(dir + "/" + sub)
		for file in DirAccess.get_files_at(dir):
			if file.ends_with(".gd"):
				var script: GDScript = load(dir + "/" + file)
				if script == null or not script.can_instantiate():
					print("BROKEN ", dir + "/" + file)
					failed += 1
	print("check: %d broken script(s)" % failed)
	get_tree().quit(1 if failed else 0)
