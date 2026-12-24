class_name WorldsFolder
extends Node
## Tells the core where the worlds are, as the launcher says (`--worlds=`),
## unless the rider's own setting names a folder that exists. The host has no
## default for it; once it has, this can go.

const KEY := "worlds.directory"

var _core: CoreProxy
var _directory: String


func _init(core: CoreProxy, directory: String) -> void:
	_core = core
	_directory = directory
	core.changed.connect(_on_area)


func _on_area(area: String) -> void:
	if area != "settings":
		return
	for item in _core.object("settings").get("items", []):
		if str(item.key) != KEY:
			continue
		_core.changed.disconnect(_on_area)
		var chosen := str(item.value).strip_edges()
		if chosen.is_empty() or not DirAccess.dir_exists_absolute(chosen):
			await _core.act("set_setting", {"key": KEY, "value": _directory})
			await _core.act("reload_worlds")
		return
